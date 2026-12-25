//! The native feedback counter resets without replacing its decoded surface.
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
fn drawn(g: &TrackingGame) -> u32 {
    let frame = compose(
        &content(),
        &json!({"pending":{"kind":"minigame","game":"tracking","state":g}}),
        &PresentationState {
            screen: Screen::Game,
            ..Default::default()
        },
    );
    frame
        .sprites
        .iter()
        .find(|s| s.id == "tracking-feedback")
        .unwrap()
        .frame
}
fn feedback(correct: bool) -> (TrackingGame, ReplayRng) {
    let mut rng = ReplayRng::new(42);
    let mut g = TrackingGame::new(&mut rng);
    g.start(&mut rng).unwrap();
    for _ in 0..320 {
        g.tick(17, &mut rng).unwrap();
    }
    assert_eq!(g.phase, TrackingPhase::Memorize);
    g.start_shuffle(&mut rng).unwrap();
    g.tick(1000, &mut rng).unwrap();
    g.tick(4000, &mut rng).unwrap();
    for _ in 0..200 {
        if g.phase == TrackingPhase::Choose {
            break;
        }
        g.tick(17, &mut rng).unwrap();
    }
    assert_eq!(g.phase, TrackingPhase::Choose);
    g.choose(if correct {
        g.target
    } else {
        (g.target + 1) % 5
    })
    .unwrap();
    for _ in 0..3 {
        g.tick(115, &mut rng).unwrap();
    }
    assert_eq!(g.feedback_loops, 1);
    assert_eq!(g.animations[0].frame, 0);
    assert_eq!(drawn(&g), 2);
    (g, rng)
}
#[test]
fn both_answers_retain_the_last_feedback_surface_across_two_logical_resets_and_strict_deadlines() {
    for correct in [false, true] {
        let (mut g, mut rng) = feedback(correct);
        for loops in 1..=2 {
            let last = g.animations[0].last_tick;
            g.tick(1, &mut rng).unwrap();
            assert_eq!(g.feedback_loops, loops);
            assert_eq!(g.animations[0].frame, 0);
            assert_eq!(drawn(&g), 2);
            g.tick(113, &mut rng).unwrap();
            assert_eq!(g.animations[0].last_tick, last);
            assert_eq!(drawn(&g), 2);
            g.tick(1, &mut rng).unwrap();
            assert_eq!(g.animations[0].frame, 1);
            assert_eq!(drawn(&g), 1);
            g.tick(115, &mut rng).unwrap();
            assert_eq!(g.feedback_loops, loops + 1);
            assert_eq!(drawn(&g), 2);
        }
        assert!(
            g.feedback_exit && g.feedback_visible,
            "the third final drawing remains visible before exit"
        );
    }
}
#[test]
fn the_retained_feedback_surface_survives_serialization_inside_the_decode_deadline() {
    let (mut g, mut rng) = feedback(true);
    let mut restored: TrackingGame =
        serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
    let mut saved_rng = rng.clone();
    for (dt, expected) in [(1, 2), (113, 2), (1, 1)] {
        g.tick(dt, &mut rng).unwrap();
        restored.tick(dt, &mut saved_rng).unwrap();
        assert_eq!(g, restored);
        assert_eq!(rng, saved_rng);
        assert_eq!(drawn(&restored), expected);
    }
}
#[test]
fn a_legacy_capture_without_feedback_pixels_keeps_its_projection_until_the_next_decode() {
    let (g, mut rng) = feedback(true);
    let mut legacy = json!(&g);
    legacy.as_object_mut().unwrap().remove("feedbackFrame");
    let mut restored: TrackingGame = serde_json::from_value(legacy).unwrap();
    assert_eq!(drawn(&restored), 0);
    restored.tick(114, &mut rng).unwrap();
    assert_eq!(
        drawn(&restored),
        0,
        "cannot infer an unrecorded historical surface"
    );
    restored.tick(1, &mut rng).unwrap();
    assert_eq!(drawn(&restored), 1);
}
#[test]
fn original_stationary_actor_covers_the_flying_feedback_actor_even_in_an_earlier_slot() {
    let (mut game, _) = feedback(true);
    game.selected = Some(4);
    game.target = 4;
    game.feedback_exit = true;
    game.feedback_visible = false;
    game.exit_direction = 2;
    game.exit_draw_position = [game.objects[0].x, game.objects[0].y];
    let snapshot = json!({"pending":{"kind":"minigame","game":"tracking","state":game}});
    let content = content();
    let mut scene = compose(
        &content,
        &snapshot,
        &PresentationState {
            screen: Screen::Game,
            ..Default::default()
        },
    );
    scene.sprites.retain(|sprite| {
        matches!(
            sprite.id.as_str(),
            "tracking-object-0" | "tracking-object-4"
        )
    });
    let standing = scene
        .sprites
        .iter()
        .find(|sprite| sprite.id == "tracking-object-0")
        .unwrap();
    let flying = scene
        .sprites
        .iter()
        .find(|sprite| sprite.id == "tracking-object-4")
        .unwrap();
    let mut bank = crate::pixels::ImageBank::default();
    for sprite in [standing, flying] {
        let sha = &content.manifest["resources"][&sprite.resource_id]["sha256"];
        let path = content.manifest["objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|object| &object["sha256"] == sha)
            .unwrap()["path"]
            .as_str()
            .unwrap();
        let data = virtual_life_integration::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(path),
        )
        .unwrap();
        bank.insert(sprite.resource_id.clone(), data);
    }
    let actor = bank.image(&standing.resource_id, standing.frame).unwrap();
    let exit = bank.image(&flying.resource_id, flying.frame).unwrap();
    let indices = actor.indices.as_ref().unwrap();
    let exit_indices = exit.indices.as_ref().unwrap();
    let mut canvas = crate::pixels::PixelCanvas::default();
    canvas.compose(&scene, &mut bank);
    let mut witnesses = 0;
    for y in 0..actor.height.min(exit.height) {
        for x in 0..actor.width.min(exit.width) {
            let a = (y * actor.width + x) as usize;
            let b = (y * exit.width + x) as usize;
            if indices[a] == indices[0] || exit_indices[b] == exit_indices[0] {
                continue;
            }
            let expected = &actor.rgba[4 * a..4 * a + 4];
            if expected == &exit.rgba[4 * b..4 * b + 4] {
                continue;
            }
            let offset = 4 * ((standing.y as u32 + y) * 640 + standing.x as u32 + x) as usize;
            assert_eq!(&canvas.rgba[offset..offset + 4], expected);
            witnesses += 1;
        }
    }
    assert!(witnesses > 100);
}

#[test]
fn original_feedback_draw_precedes_counter_reset_and_no_decode_occurs_before_the_deadline() {
    let e = read("tests/fixtures/original-tracking-feedback.json");
    assert_eq!(
        e["source"]["sha256"],
        "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
    );
    assert_eq!(e["animationName"], "gbs\\gbs05.flc");
    assert_eq!(
        e["animation"]["sha256"],
        "336f4ec61077ed1f54623e017bad75adfbe3c9d2322d361759a4da152315582b"
    );
    assert_eq!(
        (
            e["animation"]["frames"].as_u64(),
            e["animation"]["intervalMs"].as_u64()
        ),
        (Some(3), Some(114))
    );
    for (group, address, instruction) in [
        ("feedbackLoop", "00428BA1", "call 004585C0"),
        ("feedbackLoop", "00428BBB", "call 00458570"),
        ("feedbackLoop", "00428BD4", "mov dword ptr [eax+1Ch],ebp"),
        ("animationClock", "004585D8", "jbe 0045860A"),
        ("animationClock", "00458605", "call 00458610"),
        ("drawSurface", "0045858A", "call dword ptr [edx+1Ch]"),
    ] {
        assert_eq!(
            e[group]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["address"] == address)
                .unwrap()["instruction"],
            instruction
        );
    }
}
