//! Controlled presentation clocks, separate from the public browser movement route.
use super::*;
use std::{path::PathBuf, sync::OnceLock};
use virtual_life_core::{minigames::TrackingGame, rng::ReplayRng};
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
fn setup(phase: &str, sprite: u8) -> (Value, PresentationState) {
    let mut g = TrackingGame::new(&mut ReplayRng::new(42));
    for o in &mut g.objects {
        o.sprite = sprite;
    }
    let mut v = json!({"pending":{"kind":"minigame","game":"tracking","state":g}});
    v["pending"]["state"]["phase"] = json!(phase);
    (
        v,
        PresentationState {
            screen: Screen::Game,
            ..Default::default()
        },
    )
}
fn step(v: &Value, ui: &mut PresentationState, ms: u32) {
    ui.time_ms += u64::from(ms);
    ui.scene_ms += u64::from(ms);
    update_presentation(&content(), v, ui, ms);
}
fn actor(v: &Value, ui: &PresentationState, i: usize) -> SceneSprite {
    compose(&content(), v, ui)
        .sprites
        .into_iter()
        .find(|p| p.id == format!("tracking-object-{i}"))
        .unwrap()
}
fn pose(v: &mut Value, i: usize, sprite: u8) {
    v["pending"]["state"]["objects"][i]["sprite"] = json!(sprite);
}
fn phase(v: &mut Value, p: &str) {
    v["pending"]["state"]["phase"] = json!(p);
}
fn idle(v: &mut Value, p: Option<(usize, u8)>) {
    v["pending"]["state"]["idleAnimation"] = json!(p);
    for i in 0..5 {
        pose(v, i, 0);
    }
    if let Some((i, s)) = p {
        pose(v, i, s);
        if s == 8 {
            pose(v, i + 1, 9);
        }
    }
}
#[test]
fn changing_direction_returns_to_its_own_previous_frame() {
    let (mut v, mut ui) = setup("shuffle", 4);
    step(&v, &mut ui, 0);
    step(&v, &mut ui, 15);
    step(&v, &mut ui, 15);
    assert_eq!(actor(&v, &ui, 0).frame, 2);
    pose(&mut v, 0, 3);
    step(&v, &mut ui, 17);
    assert_eq!(actor(&v, &ui, 0).frame, 0);
    pose(&mut v, 0, 4);
    step(&v, &mut ui, 17);
    assert_eq!(actor(&v, &ui, 0).frame, 3);
}
#[test]
fn an_inactive_resource_observes_the_same_strict_deadline_on_return() {
    let (mut v, mut ui) = setup("shuffle", 4);
    step(&v, &mut ui, 0);
    step(&v, &mut ui, 15);
    pose(&mut v, 0, 3);
    step(&v, &mut ui, 7);
    pose(&mut v, 0, 4);
    step(&v, &mut ui, 7);
    assert_eq!(actor(&v, &ui, 0).frame, 1, "14ms does not decode");
    step(&v, &mut ui, 1);
    assert_eq!(actor(&v, &ui, 0).frame, 2);
}
#[test]
fn each_actor_has_a_separate_instance_of_the_same_resource() {
    let (mut v, mut ui) = setup("shuffle", 1);
    pose(&mut v, 0, 4);
    step(&v, &mut ui, 0);
    step(&v, &mut ui, 15);
    step(&v, &mut ui, 15);
    pose(&mut v, 0, 3);
    step(&v, &mut ui, 15);
    pose(&mut v, 0, 4);
    pose(&mut v, 1, 4);
    step(&v, &mut ui, 0);
    assert_eq!((actor(&v, &ui, 0).frame, actor(&v, &ui, 1).frame), (3, 0));
}
#[test]
fn standing_instances_survive_the_next_reveal_and_round() {
    let (mut v, mut ui) = setup("memorize", 0);
    step(&v, &mut ui, 0);
    phase(&mut v, "reveal");
    for i in 0..5 {
        pose(&mut v, i, 1);
    }
    step(&v, &mut ui, 143);
    v["pending"]["state"]["round"] = json!(2);
    step(&v, &mut ui, 1);
    phase(&mut v, "memorize");
    for i in 0..5 {
        pose(&mut v, i, 0);
    }
    step(&v, &mut ui, 1);
    assert_eq!(actor(&v, &ui, 0).frame, 1);
}
#[test]
fn a_settled_standing_actor_uses_its_destination_instances_clock() {
    let (mut v, mut ui) = setup("memorize", 0);
    step(&v, &mut ui, 0);
    // Only destination slot 1 remains standing while slot 0 uses another object.
    pose(&mut v, 0, 4);
    step(&v, &mut ui, 143);
    assert_eq!(actor(&v, &ui, 1).frame, 1);
    phase(&mut v, "settle");
    pose(&mut v, 0, 0);
    pose(&mut v, 1, 4);
    v["pending"]["state"]["objects"][0]["destination"] = json!(1);
    v["pending"]["state"]["objects"][0]["settled"] = json!(true);
    step(&v, &mut ui, 0);
    assert_eq!(actor(&v, &ui, 0).frame, 1);
}
#[test]
fn the_target_before_transformation_is_one_shared_object_across_round_targets() {
    let (mut v, mut ui) = setup("reveal", 1);
    v["pending"]["state"]["revealedTarget"] = json!(0);
    v["pending"]["state"]["objects"][0]["x"] = json!(740);
    step(&v, &mut ui, 0);
    step(&v, &mut ui, 101);
    step(&v, &mut ui, 101);
    assert_eq!(actor(&v, &ui, 0).frame, 2);
    v["pending"]["state"]["round"] = json!(2);
    v["pending"]["state"]["revealedTarget"] = json!(4);
    step(&v, &mut ui, 101);
    assert_eq!(
        (
            actor(&v, &ui, 4).resource_id.as_str(),
            actor(&v, &ui, 4).frame
        ),
        ("install/gbs/gbn02.flc", 3)
    );
}
#[test]
fn the_explicit_transform_jump_preserves_initial_and_the_last_update_deadline() {
    let (mut v, mut ui) = setup("reveal", 1);
    v["pending"]["state"]["revealedTarget"] = json!(0);
    v["pending"]["state"]["objects"][0]["x"] = json!(560);
    step(&v, &mut ui, 0);
    for _ in 0..16 {
        step(&v, &mut ui, 101);
    }
    assert!(ui.runtime.tracking_transformed);
    v["pending"]["state"]["round"] = json!(2);
    step(&v, &mut ui, 101);
    assert_eq!(
        (
            actor(&v, &ui, 0).resource_id.as_str(),
            actor(&v, &ui, 0).frame
        ),
        ("install/gbs/gbu12.flc", 1)
    );
}
#[test]
fn explicit_paired_idle_jumps_do_not_reset_their_time_or_initial_flags() {
    let (mut v, mut ui) = setup("memorize", 0);
    idle(&mut v, Some((0, 8)));
    step(&v, &mut ui, 0);
    assert_eq!(actor(&v, &ui, 0).frame, 0);
    step(&v, &mut ui, 1000);
    idle(&mut v, None);
    step(&v, &mut ui, 1000);
    idle(&mut v, Some((0, 8)));
    step(&v, &mut ui, 0);
    assert_eq!((actor(&v, &ui, 0).frame, actor(&v, &ui, 1).frame), (1, 1));
}
#[test]
fn a_completed_idle_is_checked_before_the_next_draw_and_is_not_recreated() {
    let (mut v, mut ui) = setup("memorize", 0);
    idle(&mut v, Some((0, 5)));
    let meta = content().media("install/gbs/gbu07.flc");
    let frames = n(&meta, "/frameCount");
    let delay = n(&meta, "/frameDelayMs") as u32;
    step(&v, &mut ui, 0);
    for _ in 1..frames {
        step(&v, &mut ui, delay + 1);
    }
    let last = actor(&v, &ui, 0);
    assert_eq!(
        (last.resource_id.as_str(), last.frame),
        ("install/gbs/gbu07.flc", frames as u32 - 1)
    );
    step(&v, &mut ui, 0);
    assert_eq!(actor(&v, &ui, 0).resource_id, "install/gbs/gbu01.flc");
    assert!(
        compose(&content(), &v, &ui).requests.iter().any(
            |r| matches!(r,SceneRequest::AfterAnimation{elapsed_ms,..}if *elapsed_ms==u64::MAX)
        )
    );
    idle(&mut v, None);
    step(&v, &mut ui, 7000);
    idle(&mut v, Some((0, 5)));
    step(&v, &mut ui, 0);
    assert_eq!(actor(&v, &ui, 0).resource_id, "install/gbs/gbu01.flc");
}
#[test]
fn known_resource_clocks_survive_serialization_and_legacy_active_clock_seeding() {
    let (mut v, mut ui) = setup("shuffle", 4);
    step(&v, &mut ui, 0);
    step(&v, &mut ui, 15);
    step(&v, &mut ui, 15);
    let mut restored: PresentationState = serde_json::from_value(json!(&ui)).unwrap();
    let mut old = json!(&ui);
    old["runtime"]
        .as_object_mut()
        .unwrap()
        .remove("tracking_actor_clocks");
    let mut legacy: PresentationState = serde_json::from_value(old).unwrap();
    pose(&mut v, 0, 3);
    for u in [&mut restored, &mut legacy] {
        step(&v, u, 15);
    }
    pose(&mut v, 0, 4);
    for u in [&mut restored, &mut legacy] {
        step(&v, u, 0);
        assert_eq!(actor(&v, u, 0).frame, 3);
    }
}
#[test]
fn inactive_time_allows_one_decode_without_catching_up_and_a_new_game_clears_ownership() {
    let (mut v, mut ui) = setup("shuffle", 4);
    step(&v, &mut ui, 0);
    step(&v, &mut ui, 15);
    pose(&mut v, 0, 3);
    step(&v, &mut ui, 10000);
    pose(&mut v, 0, 4);
    step(&v, &mut ui, 0);
    assert_eq!(actor(&v, &ui, 0).frame, 2);
    step(&Value::Null, &mut ui, 100);
    step(&v, &mut ui, 0);
    assert_eq!(actor(&v, &ui, 0).frame, 0);
}
#[test]
fn help_preserves_dormant_clocks_and_return_observes_elapsed_time_once() {
    let (mut v, mut ui) = setup("shuffle", 4);
    step(&v, &mut ui, 0);
    step(&v, &mut ui, 15);
    pose(&mut v, 0, 3);
    step(&v, &mut ui, 1);
    phase(&mut v, "help");
    v["pending"]["state"]["helpResume"] = json!("shuffle");
    step(&v, &mut ui, 1000);
    phase(&mut v, "shuffle");
    pose(&mut v, 0, 4);
    step(&v, &mut ui, 0);
    assert_eq!(actor(&v, &ui, 0).frame, 2);
}
#[test]
fn original_objects_and_jump_instructions_do_not_reconstruct_clocks_on_direction_or_round_changes()
{
    let e = read("tests/fixtures/original-tracking-clock-ownership.json");
    assert_eq!(
        e["source"]["sha256"],
        "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
    );
    let rows = |key: &str| {
        e[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["instruction"].as_str().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        rows("rounds")
            .iter()
            .filter(|s| s.contains("call 00427550"))
            .count(),
        1
    );
    assert!(rows("construction").iter().any(|s| s.contains("47AA04")));
    assert!(rows("construction").iter().any(|s| s.contains("4B6960")));
    let jump = rows("setFrame");
    assert!(jump.iter().any(|s| s.contains("[ecx+1Ch]")));
    assert!(
        !jump
            .iter()
            .any(|s| s.contains("+28h]") || s.contains("+30h]"))
    );
    let clock = rows("animationClock");
    assert!(clock.iter().any(|s| s.contains("+28h]")));
    assert!(clock.iter().any(|s| s.contains("+30h]")));
    assert_eq!(e["actorMedia"].as_array().unwrap().len(), 12);
}
