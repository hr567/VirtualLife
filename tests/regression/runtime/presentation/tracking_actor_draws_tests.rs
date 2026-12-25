//! Native draw-before-move positions and the final reveal/transform submission.
use super::*;
use std::{path::PathBuf, sync::OnceLock};
use virtual_life_core::{
    minigames::{TrackingGame, TrackingPhase},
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
fn snapshot(g: &TrackingGame) -> Value {
    json!({"pending":{"kind":"minigame","game":"tracking","state":g}})
}
fn setup() -> (TrackingGame, ReplayRng, PresentationState) {
    let mut rng = ReplayRng::new(42);
    let mut g = TrackingGame::new(&mut rng);
    let before = snapshot(&g);
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    update_presentation(&content(), &before, &mut ui, 0);
    g.start(&mut rng).unwrap();
    accept_response(&content(), &before, &snapshot(&g), &[], &mut ui);
    (g, rng, ui)
}
fn tick(g: &mut TrackingGame, r: &mut ReplayRng, ui: &mut PresentationState, dt: u32) {
    let before = snapshot(g);
    g.tick(dt, r).unwrap();
    let next = snapshot(g);
    accept_response(&content(), &before, &next, &[], ui);
    ui.time_ms += u64::from(dt);
    ui.scene_ms += u64::from(dt);
    update_presentation(&content(), &next, ui, dt);
}
fn actor(g: &TrackingGame, ui: &PresentationState, index: usize) -> SceneSprite {
    compose(&content(), &snapshot(g), ui)
        .sprites
        .into_iter()
        .find(|s| s.id == format!("tracking-object-{index}"))
        .unwrap()
}
fn reach_last_transform(g: &mut TrackingGame, r: &mut ReplayRng, ui: &mut PresentationState) {
    for _ in 0..319 {
        tick(g, r, ui, 17);
        if ui
            .runtime
            .animations
            .values()
            .any(|c| c.resource == "install/gbs/gbu12.flc" && c.finished)
        {
            return;
        }
    }
    panic!("the real reveal route did not decode the last transform frame");
}
#[test]
fn reveal_draws_each_actor_before_its_native_one_pixel_move() {
    let (mut g, mut r, mut ui) = setup();
    for _ in 0..25 {
        let positions = g.objects.clone();
        tick(&mut g, &mut r, &mut ui, 17);
        for (i, p) in positions.iter().enumerate() {
            assert_eq!(actor(&g, &ui, i).x, p.x);
            assert_eq!(g.objects[i].x, p.x - 1);
        }
    }
}
#[test]
fn the_last_transform_is_drawn_once_before_walking_and_survives_help_and_roundtrip() {
    let (mut g, mut r, mut ui) = setup();
    reach_last_transform(&mut g, &mut r, &mut ui);
    let target = g.revealed_target;
    let last = actor(&g, &ui, target);
    assert_eq!(last.resource_id, "install/gbs/gbu12.flc");
    assert_eq!(last.frame, 16);
    assert_eq!(last.y, 200);
    let mut restored: PresentationState =
        serde_json::from_str(&serde_json::to_string(&ui).unwrap()).unwrap();
    assert_eq!(actor(&g, &restored, target), last);
    let before = snapshot(&g);
    g.show_help().unwrap();
    accept_response(&content(), &before, &snapshot(&g), &[], &mut restored);
    tick(&mut g, &mut r, &mut restored, 500);
    let before = snapshot(&g);
    g.start(&mut r).unwrap();
    accept_response(&content(), &before, &snapshot(&g), &[], &mut restored);
    assert_eq!(
        actor(&g, &restored, target),
        last,
        "returning help cannot replace the last submitted actor"
    );
    let x = g.objects[target].x;
    tick(&mut g, &mut r, &mut restored, 17);
    let next = actor(&g, &restored, target);
    assert_eq!(
        (next.resource_id.as_str(), next.x, next.y, next.frame),
        ("install/gbs/gbu02.flc", x, 220, 0)
    );
}
#[test]
fn the_final_reveal_draw_precedes_memorize_and_a_direct_shuffle_primes_the_standing_surface() {
    let (mut g, mut r, mut ui) = setup();
    while g.phase == TrackingPhase::Reveal {
        tick(&mut g, &mut r, &mut ui, 17);
    }
    assert_eq!(g.phase, TrackingPhase::Memorize);
    let i = (g.revealed_target + 1) % 5;
    let last = actor(&g, &ui, i);
    assert_eq!(
        (last.resource_id.as_str(), last.x),
        ("install/gbs/gbu02.flc", 141 + i as i32 * 70)
    );
    let (mut ordinary, mut ordinary_rng, mut ordinary_ui) = (g.clone(), r.clone(), ui.clone());
    tick(&mut ordinary, &mut ordinary_rng, &mut ordinary_ui, 17);
    let standing = actor(&ordinary, &ordinary_ui, i);
    assert_eq!(
        (standing.resource_id.as_str(), standing.x, standing.frame),
        ("install/gbs/gbu01.flc", 140 + i as i32 * 70, 0)
    );
    let before = snapshot(&g);
    g.start_shuffle(&mut r).unwrap();
    accept_response(&content(), &before, &snapshot(&g), &[], &mut ui);
    let waiting = actor(&g, &ui, i);
    assert_eq!(
        (waiting.resource_id.as_str(), waiting.x, waiting.frame),
        ("install/gbs/gbu01.flc", 140 + i as i32 * 70, 0)
    );
    tick(&mut g, &mut r, &mut ui, 999);
    assert_eq!(actor(&g, &ui, i), waiting);
}
#[test]
fn missing_or_stale_reveal_history_keeps_the_existing_projection_until_a_known_draw() {
    let (mut g, mut r, mut ui) = setup();
    tick(&mut g, &mut r, &mut ui, 17);
    let mut saved = json!(&ui);
    assert!(saved["runtime"].get("tracking_actor_frame").is_some());
    saved["runtime"]
        .as_object_mut()
        .unwrap()
        .remove("tracking_actor_frame");
    let mut legacy: PresentationState = serde_json::from_value(saved).unwrap();
    let i = (g.revealed_target + 1) % 5;
    assert_eq!(actor(&g, &legacy, i).x, g.objects[i].x);
    let x = g.objects[i].x;
    tick(&mut g, &mut r, &mut legacy, 17);
    assert_eq!(actor(&g, &legacy, i).x, x);
    let captured = legacy.clone();
    g.objects[i].x += 20;
    assert_eq!(
        actor(&g, &captured, i).x,
        g.objects[i].x,
        "a cached draw cannot match a changed actor array"
    );
}
#[test]
fn shuffle_and_settle_keep_the_pre_move_actor_and_commit_the_last_draw_before_choose() {
    let (mut g, mut r, mut ui) = setup();
    while g.phase == TrackingPhase::Reveal {
        tick(&mut g, &mut r, &mut ui, 17);
    }
    let before = snapshot(&g);
    g.start_shuffle(&mut r).unwrap();
    accept_response(&content(), &before, &snapshot(&g), &[], &mut ui);
    tick(&mut g, &mut r, &mut ui, 1000);
    assert_eq!(g.phase, TrackingPhase::Shuffle);
    let names = [
        "gbu01", "gbu02", "gbu09", "gbu03", "gbu10", "gbu07", "gbu08", "gbu04", "gbu05", "gbu06",
    ];
    let mut steps = 0;
    while matches!(g.phase, TrackingPhase::Shuffle | TrackingPhase::Settle) {
        let old = g.objects.clone();
        tick(&mut g, &mut r, &mut ui, 17);
        steps += 1;
        assert!(steps < 500);
        for (i, o) in old.iter().enumerate() {
            let s = actor(&g, &ui, i);
            assert_eq!((s.x, s.y), (o.x, o.y));
            assert_eq!(
                s.resource_id,
                format!("install/gbs/{}.flc", names[usize::from(o.sprite)])
            );
        }
    }
    assert_eq!(g.phase, TrackingPhase::Choose);
    let frame = compose(&content(), &snapshot(&g), &ui);
    for (i, o) in g.objects.iter().enumerate() {
        assert_eq!(
            frame
                .controls
                .iter()
                .find(|c| c.id == format!("tracking-choose-{i}"))
                .unwrap()
                .bounds
                .x,
            o.x
        );
    }
    tick(&mut g, &mut r, &mut ui, 17);
    for (i, o) in g.objects.iter().enumerate() {
        assert_eq!(actor(&g, &ui, i).x, o.x);
        assert_eq!(actor(&g, &ui, i).resource_id, "install/gbs/gbu01.flc");
    }
}
#[test]
fn original_reveal_instructions_draw_then_move_and_transform_then_switch_on_the_following_iteration()
 {
    let e = read("tests/fixtures/original-tracking-actor-draws.json");
    assert_eq!(
        e["source"]["sha256"],
        "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
    );
    for (address, instruction) in [
        ("0042805C", "call 00458570"),
        ("00428063", "dec dword ptr [eax+0Ch]"),
        ("004280D1", "call 00458570"),
        ("004280DF", "mov dword ptr [eax+0Ch],edi"),
        ("004280FE", "mov byte ptr [esp+13h],2"),
        ("004281BD", "mov bl,1"),
        ("00428222", "call 00428810"),
        ("0042827A", "call 00456C20"),
    ] {
        assert_eq!(
            e["reveal"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["address"] == address)
                .unwrap()["instruction"],
            instruction
        );
    }
}

#[test]
fn the_sleep_return_executes_one_shuffle_iteration_and_settle_facing_stays_fixed() {
    let mut r = ReplayRng::new(42);
    let mut g = TrackingGame::new(&mut r);
    g.phase = TrackingPhase::Memorize;
    for (i, o) in g.objects.iter_mut().enumerate() {
        o.x = 140 + i as i32 * 70;
        o.sprite = 0;
    }
    g.start_shuffle(&mut r).unwrap();
    let old = g.objects.clone();
    g.tick(999, &mut r).unwrap();
    assert_eq!(g.objects, old);
    g.tick(1, &mut r).unwrap();
    assert_eq!(g.phase, TrackingPhase::Shuffle);
    for (i, o) in old.iter().enumerate() {
        assert_eq!(g.objects[i].x, o.x + if o.sprite == 3 { -6 } else { 6 });
        assert_eq!(g.objects[i].y, o.y + o.vertical_direction * 6);
    }
    // Controlled first settling iteration: X arrives before Y; native local_40
    // sets the facing once and retains it until both coordinates arrive.
    g.phase = TrackingPhase::Settle;
    g.objects[0].x = 134;
    g.objects[0].y = 190;
    g.objects[0].destination = 0;
    g.objects[0].settled = false;
    g.objects[0].sprite = 3;
    for _ in 0..4 {
        g.tick(1, &mut r).unwrap();
        assert_eq!(g.objects[0].x, 140);
        assert_eq!(g.objects[0].sprite, 4);
    }
}
