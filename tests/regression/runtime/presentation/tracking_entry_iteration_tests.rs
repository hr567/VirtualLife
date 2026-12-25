//! Each automatically entered native function performs its first drawing loop.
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
fn completed(round: u8, correct: u8) -> (TrackingGame, ReplayRng, PresentationState) {
    let mut rng = ReplayRng::new(42);
    let mut g = TrackingGame::new(&mut rng);
    g.phase = TrackingPhase::RoundResult;
    g.round = round;
    g.correct = correct;
    g.clock_ms = 10000;
    g.feedback_finished = true;
    g.feedback_exit = true;
    g.selected = Some(0);
    g.outcomes = (0..round).map(|i| i < correct).collect();
    (
        g,
        rng,
        PresentationState {
            screen: Screen::Game,
            ..Default::default()
        },
    )
}
fn tick(g: &mut TrackingGame, rng: &mut ReplayRng, ui: &mut PresentationState, ms: u32) {
    let old = snapshot(g);
    g.tick(ms, rng).unwrap();
    let next = snapshot(g);
    accept_response(&content(), &old, &next, &[], ui);
    ui.time_ms += u64::from(ms);
    ui.scene_ms += u64::from(ms);
    update_presentation(&content(), &next, ui, ms);
}
fn actor(g: &TrackingGame, ui: &PresentationState, i: usize) -> SceneSprite {
    compose(&content(), &snapshot(g), ui)
        .sprites
        .into_iter()
        .find(|p| p.id == format!("tracking-object-{i}"))
        .unwrap()
}
#[test]
fn both_automatic_next_round_entries_execute_the_first_reveal_move_immediately() {
    for round in [1, 2] {
        let (mut g, mut rng, mut ui) = completed(round, round);
        let draws = rng.draws;
        tick(&mut g, &mut rng, &mut ui, 17);
        assert_eq!(g.round, round + 1);
        assert_eq!(g.phase, TrackingPhase::Reveal);
        assert_eq!(g.clock_ms, 10017);
        assert_eq!(g.phase_elapsed_ms, 0);
        assert_eq!(rng.draws, draws + 1);
        for (i, o) in g.objects.iter().enumerate() {
            assert_eq!((o.x, o.y, o.sprite), (459 + i as i32 * 70, 220, 1));
            assert_eq!(o.destination, i);
        }
    }
}
#[test]
fn an_automatic_entry_submits_460_then_459_instead_of_repeating_460() {
    let (mut g, mut rng, mut ui) = completed(1, 1);
    tick(&mut g, &mut rng, &mut ui, 17);
    for i in 0..5 {
        assert_eq!(actor(&g, &ui, i).x, 460 + i as i32 * 70);
    }
    tick(&mut g, &mut rng, &mut ui, 17);
    for i in 0..5 {
        assert_eq!(actor(&g, &ui, i).x, 459 + i as i32 * 70);
    }
    tick(&mut g, &mut rng, &mut ui, 17);
    for i in 0..5 {
        assert_eq!(actor(&g, &ui, i).x, 458 + i as i32 * 70);
    }
}
#[test]
fn automatic_reveals_submit_exactly_320_iterations_before_memorize() {
    for round in [1, 2] {
        let (mut g, mut rng, mut ui) = completed(round, round);
        tick(&mut g, &mut rng, &mut ui, 17);
        let target = g.revealed_target;
        for draw in 2..=320 {
            assert_eq!(g.phase, TrackingPhase::Reveal);
            tick(&mut g, &mut rng, &mut ui, 17);
            let i = (target + 1) % 5;
            assert_eq!(actor(&g, &ui, i).x, 461 + i as i32 * 70 - draw);
        }
        assert_eq!(g.phase, TrackingPhase::Memorize);
        for (i, o) in g.objects.iter().enumerate() {
            assert_eq!((o.x, o.sprite), (140 + i as i32 * 70, 0));
        }
    }
}
#[test]
fn the_public_next_round_command_remains_a_pre_iteration_initializer() {
    let (mut g, mut rng, mut ui) = completed(1, 1);
    let old = snapshot(&g);
    g.next_round(&mut rng).unwrap();
    let next = snapshot(&g);
    accept_response(&content(), &old, &next, &[], &mut ui);
    assert_eq!(g.objects[0].x, 460);
    assert!(ui.runtime.tracking_actor_frame.is_none());
    tick(&mut g, &mut rng, &mut ui, 17);
    assert_eq!((g.objects[0].x, actor(&g, &ui, 0).x), (459, 460));
}
#[test]
fn automatic_success_summaries_update_wina_on_the_entry_iteration() {
    for correct in [1, 2, 3] {
        let (mut g, mut rng, mut ui) = completed(3, correct);
        let before = rng.clone();
        tick(&mut g, &mut rng, &mut ui, 17);
        assert_eq!(g.phase, TrackingPhase::Summary);
        assert_eq!(g.phase_elapsed_ms, 0);
        assert!(!g.animations[7].initial);
        assert_eq!(g.animations[7].last_tick, g.clock_ms);
        assert_eq!(g.animations[7].frame, 0);
        assert_eq!(rng, before);
    }
}
#[test]
fn wina_entry_has_the_original_strict_71ms_deadline_and_advances_once_after_a_long_gap() {
    let (mut g, mut rng, mut ui) = completed(3, 3);
    tick(&mut g, &mut rng, &mut ui, 17);
    let entry = g.clock_ms;
    tick(&mut g, &mut rng, &mut ui, 71);
    assert_eq!(g.animations[7].frame, 0);
    assert_eq!(g.animations[7].last_tick, entry);
    tick(&mut g, &mut rng, &mut ui, 1);
    assert_eq!(g.animations[7].frame, 1);
    assert_eq!(g.animations[7].last_tick, entry + 72);
    tick(&mut g, &mut rng, &mut ui, 7200);
    assert_eq!(g.animations[7].frame, 2);
    assert_eq!(g.animations[7].last_tick, entry + 7272);
}
#[test]
fn loss_summary_entry_does_not_update_the_win_or_finished_feedback_objects() {
    let (mut g, mut rng, mut ui) = completed(3, 0);
    let animations = g.animations.clone();
    let before = rng.clone();
    tick(&mut g, &mut rng, &mut ui, 17);
    assert_eq!(g.phase, TrackingPhase::Summary);
    assert_eq!(g.drawn_summary_y, Some(0));
    assert_eq!(g.summary_y, 10);
    assert_eq!(g.animations, animations);
    assert_eq!(rng, before);
}
#[test]
fn entry_draw_history_roundtrips_and_missing_legacy_history_keeps_its_existing_projection() {
    let (mut g, mut rng, mut ui) = completed(1, 1);
    tick(&mut g, &mut rng, &mut ui, 17);
    let saved_g = serde_json::to_string(&g).unwrap();
    let mut restored: PresentationState = serde_json::from_value(json!(&ui)).unwrap();
    let restored_g: TrackingGame = serde_json::from_str(&saved_g).unwrap();
    assert_eq!(actor(&restored_g, &restored, 0).x, 460);
    assert_eq!(actor(&restored_g, &restored, 0), actor(&g, &ui, 0));
    let mut missing = json!(&ui);
    missing["runtime"]
        .as_object_mut()
        .unwrap()
        .remove("tracking_actor_frame");
    let legacy: PresentationState = serde_json::from_value(missing).unwrap();
    assert_eq!(actor(&g, &legacy, 0).x, g.objects[0].x);
    tick(&mut g, &mut rng, &mut restored, 17);
    assert_eq!(actor(&g, &restored, 0).x, 459);
}
#[test]
fn original_driver_calls_new_functions_and_their_updaters_before_display() {
    let e = read("tests/fixtures/original-tracking-entry-iterations.json");
    assert_eq!(
        e["source"]["sha256"],
        "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
    );
    let d = e["driver"].as_array().unwrap();
    let pos = |address: &str, instruction: &str| {
        d.iter()
            .position(|r| r["address"] == address && r["instruction"] == instruction)
            .unwrap()
    };
    assert!(pos("00429421", "call 00427F50") < pos("0042943D", "call 00428A80"));
    let calls = d
        .iter()
        .filter(|r| r["instruction"] == "call 004585C0")
        .collect::<Vec<_>>();
    assert_eq!(calls.len(), 1);
    let win = d
        .iter()
        .position(|r| r["instruction"] == "call 004585C0")
        .unwrap();
    let submit = d
        .iter()
        .enumerate()
        .find(|(i, r)| *i > win && r["instruction"] == "call 00456C20")
        .unwrap()
        .0;
    assert!(win < submit);
    for (address, instruction) in [
        ("0042805C", "call 00458570"),
        ("00428063", "dec dword ptr [eax+0Ch]"),
        ("0042827A", "call 00456C20"),
    ] {
        assert!(
            e["reveal"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["address"] == address && r["instruction"] == instruction)
        );
    }
    let w = e["actorMedia"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["resource"] == "install/gbs/wina.flc")
        .unwrap();
    assert_eq!(
        (w["frames"].as_u64(), w["intervalMs"].as_u64()),
        (Some(5), Some(71))
    );
}
