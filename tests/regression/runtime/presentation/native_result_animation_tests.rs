//! Original result FLC update order, using static PE evidence and real ticks.
use super::*;
use std::{path::PathBuf, sync::OnceLock};
use virtual_life_core::{
    bonus::BonusAnimation,
    hammer::{HammerGame, HammerPhase},
    rng::ReplayRng,
};

fn read(path: &str) -> Value {
    serde_json::from_slice(
        &virtual_life_integration::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(path),
        )
        .unwrap(),
    )
    .unwrap()
}
fn content() -> SceneContent<'static> {
    static DATA: OnceLock<(Value, Value, Value)> = OnceLock::new();
    let (manifest, maps, rules) = DATA.get_or_init(|| {
        (
            read("assets/manifest.json"),
            read("assets/catalog/maps.json"),
            read("assets/catalog/rules.json"),
        )
    });
    SceneContent {
        manifest,
        maps,
        rules,
    }
}
fn hammer(game: &HammerGame) -> Value {
    json!({"pending":{"kind":"minigame","game":"hammer","state":game}})
}
fn won() -> (HammerGame, ReplayRng) {
    let mut game = HammerGame::with_morality(1000);
    game.start().unwrap();
    game.score = 80;
    let mut rng = ReplayRng::new(42);
    game.tick(45_501, &mut rng).unwrap();
    assert_eq!(game.phase, HammerPhase::Won);
    (game, rng)
}
fn bonus_snapshot(kind: &str, bonus: &BonusAnimation) -> Value {
    if let Some(number) = kind.strip_prefix("battle-") {
        json!({"pending":{"kind":"battle","game":"ordinary","state":{"phase":"reward","bonusKind":number.parse::<u8>().unwrap(),"bonus":bonus}}})
    } else {
        json!({"pending":{"kind":"minigame","game":kind,"state":{"phase":"reward","reward":bonus,"rewardStarted":true}}})
    }
}
fn bonus_id(kind: &str) -> String {
    if let Some(number) = kind.strip_prefix("battle-") {
        format!("battle-bonus-animation-{number}")
    } else {
        "bonus-animation".into()
    }
}

#[test]
fn hammer_winning_iteration_draws_the_zero_surface_then_decodes_zero_on_the_next_update() {
    let (mut game, mut rng) = won();
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    update_presentation(&content(), &hammer(&game), &mut ui, 45_501);
    let frame = compose(&content(), &hammer(&game), &ui);
    let blank = frame
        .fills
        .iter()
        .find(|f| f.id == "hammer-win-initial")
        .expect("00458890 clears the surface; the winning iteration skips 004585C0");
    assert_eq!(blank.bounds, Rect::new(213, 179, 224, 46));
    assert_eq!(blank.palette_index, Some(0));
    assert!(!frame.sprites.iter().any(|s| s.id == "hammer-win"));
    // An original visible iteration can share its millisecond endpoint.
    game.tick(0, &mut rng).unwrap();
    update_presentation(&content(), &hammer(&game), &mut ui, 0);
    let frame = compose(&content(), &hammer(&game), &ui);
    let win = frame.sprites.iter().find(|s| s.id == "hammer-win").unwrap();
    assert_eq!(win.frame, 0);
    assert!(win.playback.is_none());
    assert!(!frame.fills.iter().any(|f| f.id == "hammer-win-initial"));
}

#[test]
fn hammer_win_clock_has_strict_boundaries_one_advance_and_a_five_frame_wrap() {
    let (mut game, mut rng) = won();
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    for (dt, expected) in [
        (500, 0),
        (100, 0),
        (1, 1),
        (501, 2),
        (101, 3),
        (101, 4),
        (101, 0),
    ] {
        game.tick(dt, &mut rng).unwrap();
        update_presentation(&content(), &hammer(&game), &mut ui, dt);
        let frame = compose(&content(), &hammer(&game), &ui);
        assert_eq!(
            frame
                .sprites
                .iter()
                .find(|s| s.id == "hammer-win")
                .unwrap()
                .frame,
            expected,
            "step {dt}"
        );
        let mut restored: HammerGame = serde_json::from_value(json!(&game)).unwrap();
        let mut original = game.clone();
        let mut rr = rng.clone();
        let mut ro = rng.clone();
        restored.tick(1, &mut rr).unwrap();
        original.tick(1, &mut ro).unwrap();
        assert_eq!(restored, original);
        assert_eq!(rr, ro);
    }
    let now = game.clock_ms;
    game.tick(3000 - (now - game.result_at), &mut rng).unwrap();
    assert_eq!(game.phase, HammerPhase::Won);
    game.tick(1, &mut rng).unwrap();
    assert_eq!(game.phase, HammerPhase::Reward);
}

#[test]
fn all_nine_bonus_presentations_decode_zero_before_advancing_on_a_delayed_first_draw() {
    let mut errors = Vec::new();
    for kind in [
        "hammer", "fist", "gas", "firebee", "fire", "tracking", "battle-0", "battle-1", "battle-2",
    ] {
        let mut bonus = BonusAnimation::new(1000, 50);
        let mut rng = ReplayRng::new(42);
        let mut ui = PresentationState {
            screen: Screen::Game,
            ..Default::default()
        };
        assert!(bonus.tick(10000, &mut rng, false));
        assert!(bonus.tick(10001, &mut rng, false));
        let before = bonus_snapshot(kind, &bonus);
        update_presentation(&content(), &before, &mut ui, 1);
        let mut now = 10001;
        let id = bonus_id(kind);
        for (dt, expected) in [(500, 0), (40, 0), (1, 1), (200, 2)] {
            now += dt;
            assert!(bonus.tick(now, &mut rng, false));
            let snapshot = bonus_snapshot(kind, &bonus);
            update_presentation(&content(), &snapshot, &mut ui, dt);
            let frame = compose(&content(), &snapshot, &ui);
            let sprite = frame.sprites.iter().find(|s| s.id == id).unwrap();
            if sprite.frame != expected {
                errors.push((kind, dt, expected, sprite.frame));
            }
        }
    }
    assert!(
        errors.is_empty(),
        "native first-decode boundaries: {errors:?}"
    );
}

#[test]
fn saved_bonus_frame_zero_keeps_its_already_elapsed_deadline() {
    let mut bonus = BonusAnimation::new(1000, 50);
    bonus.visible = true;
    bonus.value_phase = 1;
    bonus.increment_phase = 1;
    for kind in ["hammer", "battle-0"] {
        let state = bonus_snapshot(kind, &bonus);
        let mut ui = PresentationState {
            screen: Screen::Game,
            ..Default::default()
        };
        let frame = compose(&content(), &state, &ui);
        let id = bonus_id(kind);
        let sprite = frame.sprites.iter().find(|s| s.id == id).unwrap();
        // Existing captures can have displayed frame zero for 39ms while the
        // old generic initial flag still means "not yet advanced".
        ui.runtime.animations.insert(
            id.clone(),
            AnimationClock {
                resource: sprite.resource_id.clone(),
                frame: 0,
                elapsed_ms: 39,
                initial: true,
                finished: false,
            },
        );
        let mut restored: PresentationState = serde_json::from_value(json!(ui)).unwrap();
        clocks::update_animations(&content(), &state, &mut restored, 1);
        assert_eq!(restored.runtime.animations[&id].frame, 0);
        clocks::update_animations(&content(), &state, &mut restored, 1);
        assert_eq!(
            restored.runtime.animations[&id].frame, 1,
            "preserve existing frame/deadline on restore"
        );
    }
}

#[test]
fn existing_won_capture_keeps_its_recorded_presentation_when_native_clock_is_missing() {
    let (game, mut rng) = won();
    let mut legacy = json!(game);
    legacy.as_object_mut().unwrap().remove("winAnimation");
    let mut game: HammerGame = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(json!(&game), legacy);
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    ui.runtime.animations.insert(
        "hammer-win".into(),
        AnimationClock {
            resource: "install/hammer/win.flc".into(),
            frame: 3,
            elapsed_ms: 99,
            initial: false,
            finished: false,
        },
    );
    game.tick(1, &mut rng).unwrap();
    update_presentation(&content(), &hammer(&game), &mut ui, 1);
    assert!(json!(&game).get("winAnimation").is_none());
    let frame = compose(&content(), &hammer(&game), &ui);
    assert_eq!(
        frame
            .sprites
            .iter()
            .find(|s| s.id == "hammer-win")
            .unwrap()
            .frame,
        3
    );
}

#[test]
fn original_result_construction_and_first_decode_are_fixed_in_pe_evidence() {
    let native = read("tests/fixtures/original-result-animations.json");
    assert_eq!(
        native["source"]["sha256"],
        "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
    );
    for (group, needle) in [
        ("hammerConstruction", "push 64h"),
        ("bonusConstruction", "push 28h"),
        ("animationClock", "call 00458610"),
        ("surfaceConstruction", "call 00458EF0"),
        ("surfaceClear", "push 1000400h"),
    ] {
        assert!(
            native[group]
                .as_array()
                .unwrap()
                .iter()
                .any(|row| row["instruction"] == needle),
            "{group}: {needle}"
        );
    }
    let m = content().media("install/hammer/win.flc");
    assert_eq!(m["frameCount"], 5);
    assert_eq!((n(&m, "/width"), n(&m, "/height")), (224, 46));
    let c = content();
    let h = s(&c.manifest["resources"]["install/hammer/bk.bmp"], "/sha256");
    let o = c.manifest["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["sha256"] == h)
        .unwrap();
    let raw = virtual_life_integration::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(s(o, "/path")),
    )
    .unwrap();
    assert_eq!(&raw[54..57], &[0, 0, 0], "installed index zero is black");
}

#[test]
fn public_hammer_route_reaches_win_using_only_exposed_target_strikes() {
    let entry = read("tests/fixtures/browser-hammer-public.json");
    let mut game: HammerGame =
        serde_json::from_value(entry["state"]["pending"]["state"].clone()).unwrap();
    let mut rng: ReplayRng = serde_json::from_value(entry["state"]["rng"].clone()).unwrap();
    assert_eq!(game.phase, HammerPhase::Playing);
    let mut strikes = 0;
    while game.clock_ms - game.started_at < 45_480 && game.score < 80 {
        game.tick(17, &mut rng).unwrap();
        for i in 0..9 {
            while game.targets[i].phase == 2 && game.targets[i].kind != 2 {
                game.strike_index(i).unwrap();
                strikes += 1;
            }
        }
    }
    assert!(
        game.score >= 80,
        "score {} after {strikes} legal strikes",
        game.score
    );
    game.tick(45_501 - (game.clock_ms - game.started_at), &mut rng)
        .unwrap();
    assert_eq!(game.phase, HammerPhase::Won);
    assert!(!game.win_animation.as_ref().unwrap().decoded);
}
