//! Original logical reset and retained decoded FLC surfaces.
use super::*;
use std::{path::PathBuf, sync::OnceLock};
use virtual_life_core::{
    gas::{GasGame, GasPhase},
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
    static C: OnceLock<(Value, Value, Value)> = OnceLock::new();
    let (m, a, r) = C.get_or_init(|| {
        (
            read("assets/manifest.json"),
            read("assets/catalog/maps.json"),
            read("assets/catalog/rules.json"),
        )
    });
    SceneContent {
        manifest: m,
        maps: a,
        rules: r,
    }
}
fn frame(game: &GasGame) -> SceneFrame {
    compose(
        &content(),
        &json!({"pending":{"kind":"minigame","game":"gas","state":game}}),
        &PresentationState {
            screen: Screen::Game,
            ..Default::default()
        },
    )
}
fn second_miss() -> (GasGame, ReplayRng) {
    let mut g = GasGame::new(1000);
    g.start().unwrap();
    let mut r = ReplayRng::new(42);
    g.tick(100, &mut r).unwrap();
    g.throw().unwrap();
    g.tick(1, &mut r).unwrap();
    assert_eq!(g.phase, GasPhase::Miss);
    for _ in 0..15 {
        g.tick(72, &mut r).unwrap();
    }
    assert_eq!(g.animations[5].frame, 15);
    g.tick(1, &mut r).unwrap();
    assert_eq!(g.phase, GasPhase::Playing);
    g.throw().unwrap();
    g.tick(1, &mut r).unwrap();
    assert_eq!(g.phase, GasPhase::Miss);
    assert_eq!(g.animations[5].frame, 0);
    (g, r)
}
#[test]
fn second_miss_retains_last_decoded_frame_until_the_strict_timer_expires() {
    let (mut g, mut r) = second_miss();
    let last = g.animations[5].last_tick;
    assert_eq!(
        frame(&g)
            .sprites
            .iter()
            .find(|s| s.id == "gas-player")
            .unwrap()
            .frame,
        15
    );
    let remaining = 71 - (g.clock_ms - last);
    g.tick(remaining, &mut r).unwrap();
    assert_eq!(g.animations[5].frame, 0);
    assert_eq!(
        frame(&g)
            .sprites
            .iter()
            .find(|s| s.id == "gas-player")
            .unwrap()
            .frame,
        15
    );
    g.tick(1, &mut r).unwrap();
    assert_eq!(g.animations[5].frame, 1);
    assert_eq!(
        frame(&g)
            .sprites
            .iter()
            .find(|s| s.id == "gas-player")
            .unwrap()
            .frame,
        1
    );
}
#[test]
fn gameplay_draws_visible_actors_before_the_first_clock_decode() {
    let mut game = GasGame::new(1000);
    let ready = frame(&game);
    for animation in [&game.animations[0], &game.targets[0]] {
        assert!(ready.required_resources.contains(&animation.resource));
    }
    game.start().unwrap();
    let mut rng = ReplayRng::new(42);
    for step in [0, 71, 1] {
        game.tick(step, &mut rng).unwrap();
        let scene = frame(&game);
        for (id, animation) in [
            ("gas-player", &game.animations[0]),
            ("gas-target", &game.targets[0]),
        ] {
            let actor = scene.sprites.iter().find(|sprite| sprite.id == id).unwrap();
            assert_eq!(actor.resource_id, animation.resource);
            assert_eq!(actor.frame, 0);
        }
        assert!(
            scene
                .fills
                .iter()
                .all(|fill| !fill.id.ends_with("-initial"))
        );
    }
}

#[test]
fn defeat_keeps_the_bear_in_front_of_the_fish_and_below_the_foreground() {
    let mut game = GasGame::new(1000);
    for phase in [GasPhase::Lost, GasPhase::LostFall] {
        game.phase = phase;
        let scene = frame(&game);
        let layer = |id| {
            scene
                .sprites
                .iter()
                .find(|sprite| sprite.id == id)
                .unwrap()
                .z
        };
        assert!(layer("gas-target") < layer("gas-player"));
        assert!(layer("gas-player") < layer("gas-front"));
    }
}
#[test]
fn retained_decoded_frames_roundtrip_while_legacy_captures_keep_their_recorded_projection() {
    let (g, mut r) = second_miss();
    let encoded = serde_json::to_string(&g).unwrap();
    let mut restored: GasGame = serde_json::from_str(&encoded).unwrap();
    assert_eq!(
        frame(&restored)
            .sprites
            .iter()
            .find(|s| s.id == "gas-player")
            .unwrap()
            .frame,
        15
    );
    let mut legacy = json!(&g);
    for array in ["animations", "targets"] {
        for a in legacy[array].as_array_mut().unwrap() {
            a.as_object_mut().unwrap().remove("decodedFrame");
        }
    }
    let old: GasGame = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(json!(&old), legacy);
    assert_eq!(
        frame(&old)
            .sprites
            .iter()
            .find(|s| s.id == "gas-player")
            .unwrap()
            .frame,
        0
    );
    restored.tick(72, &mut r).unwrap();
    assert_eq!(
        frame(&restored)
            .sprites
            .iter()
            .find(|s| s.id == "gas-player")
            .unwrap()
            .frame,
        1
    );
}
#[test]
fn native_reset_does_not_decode_or_reset_the_deadline() {
    let e = read("tests/fixtures/original-gas-retained.json");
    assert_eq!(
        e["source"]["sha256"],
        "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
    );
    let reset = e["animationReset"].as_array().unwrap();
    assert!(
        reset
            .iter()
            .any(|r| r["instruction"] == "mov dword ptr [esi+1Ch],edi")
    );
    assert!(!reset.iter().any(|r| r["instruction"] == "call 00458610"
        || r["instruction"].as_str().unwrap().contains("[esi+28h]")));
    for (k, op) in [
        ("animationClock", "jbe 0045860A"),
        ("hitResetAndDraw", "call 00458770"),
        ("missResetAndDraw", "call 00458770"),
        ("surfaceConstruction", "call 00458EF0"),
    ] {
        assert!(
            e[k].as_array()
                .unwrap()
                .iter()
                .any(|r| r["instruction"] == op),
            "{k}"
        );
    }
}

#[test]
fn throwing_during_yawn_submits_the_already_decoded_yawn_before_returning_to_idle() {
    let mut g = GasGame::new(1000);
    g.start().unwrap();
    let mut r = ReplayRng::new(42);
    while g.player_state != 1 {
        g.tick(17, &mut r).unwrap();
    }
    for _ in 0..5 {
        g.tick(143, &mut r).unwrap();
    }
    let decoded = g.animations[1].frame;
    assert!(decoded > 0 && decoded < 27);
    g.throw().unwrap();
    g.tick(1, &mut r).unwrap();
    assert_eq!(g.phase, GasPhase::Playing);
    assert_eq!(g.player_state, 0);
    assert_eq!(g.animations[1].frame, 0);
    let f = frame(&g);
    let p = f.sprites.iter().find(|s| s.id == "gas-player").unwrap();
    assert_eq!(p.resource_id, "install/gas/gau06.flc");
    assert_eq!(p.frame, decoded as u32);
    let mut restored: GasGame = serde_json::from_value(json!(&g)).unwrap();
    restored.tick(1, &mut r).unwrap();
    assert_eq!(
        frame(&restored)
            .sprites
            .iter()
            .find(|s| s.id == "gas-player")
            .unwrap()
            .resource_id,
        "install/gas/gau01.flc"
    );
}
