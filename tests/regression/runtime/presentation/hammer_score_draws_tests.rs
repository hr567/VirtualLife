//! Controlled score lifecycles and the original retained source rectangle.
use super::*;
use std::{path::PathBuf, sync::OnceLock};
use virtual_life_core::{hammer::HammerGame, rng::ReplayRng};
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
fn score_y(g: &HammerGame) -> i32 {
    let frame = compose(
        &content(),
        &json!({"pending":{"kind":"minigame","game":"hammer","state":g}}),
        &PresentationState {
            screen: Screen::Game,
            ..Default::default()
        },
    );
    frame
        .sprites
        .iter()
        .find(|s| s.id == "hammer-score-0")
        .unwrap()
        .source
        .unwrap()
        .y
}
fn strike(g: &mut HammerGame, kind: i32) {
    // Explicit test setup; the browser counterpart earns both scores naturally.
    g.targets[0].kind = kind;
    g.targets[0].phase = 2;
    g.targets[0].hits = 0;
    for _ in 0..if kind == 1 { 3 } else { 1 } {
        g.strike_index(0).unwrap();
    }
    assert_eq!(g.targets[0].score_frame, Some(0));
}
fn ended(kind: i32) -> (HammerGame, ReplayRng) {
    let mut g = HammerGame::new();
    g.start().unwrap();
    let mut rng = ReplayRng::new(42);
    strike(&mut g, kind);
    for frame in 1..12 {
        g.tick(51, &mut rng).unwrap();
        assert_eq!(g.targets[0].score_frame, Some(frame));
        assert_eq!(score_y(&g), i32::from(frame % 2) * 25);
    }
    g.tick(51, &mut rng).unwrap();
    assert_eq!(g.targets[0].score_frame, None);
    (g, rng)
}
#[test]
fn repeated_scores_of_all_kinds_keep_the_last_crop_through_the_strict_fifty_ms_boundary() {
    for old_kind in 0..3 {
        for kind in 0..3 {
            let (mut g, mut rng) = ended(old_kind);
            strike(&mut g, kind);
            assert_eq!(score_y(&g), 25, "old kind {old_kind}, new kind {kind}");
            g.tick(50, &mut rng).unwrap();
            assert_eq!(g.targets[0].score_frame, Some(0));
            assert_eq!(score_y(&g), 25);
            g.tick(1, &mut rng).unwrap();
            assert_eq!(g.targets[0].score_frame, Some(1));
            assert_eq!(score_y(&g), 25);
            g.tick(51, &mut rng).unwrap();
            assert_eq!(g.targets[0].score_frame, Some(2));
            assert_eq!(score_y(&g), 0);
        }
    }
}
#[test]
fn the_hidden_score_retains_its_crop_and_roundtrip_keeps_the_known_history() {
    let (mut g, _) = ended(0);
    assert_eq!(json!(&g)["targets"][0]["scoreSourceRow"], 1);
    let mut restored: HammerGame =
        serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
    assert_eq!(g, restored);
    strike(&mut g, 1);
    strike(&mut restored, 1);
    assert_eq!(g, restored);
    assert_eq!(score_y(&restored), 25);
}
#[test]
fn old_captures_keep_their_previous_projection_until_a_real_score_crop_write() {
    let (mut g, mut rng) = ended(0);
    strike(&mut g, 0);
    let mut legacy = json!(&g);
    for target in legacy["targets"].as_array_mut().unwrap() {
        target.as_object_mut().unwrap().remove("scoreSourceRow");
    }
    let mut restored: HammerGame = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(json!(&restored), legacy);
    assert_eq!(
        score_y(&restored),
        0,
        "old missing history must not be guessed"
    );
    restored.tick(50, &mut rng).unwrap();
    assert_eq!(score_y(&restored), 0);
    restored.tick(1, &mut rng).unwrap();
    assert_eq!(score_y(&restored), 25);
    assert_eq!(json!(&restored)["targets"][0]["scoreSourceRow"], 1);
    let fresh = json!(HammerGame::new());
    assert!(
        fresh["targets"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t.get("scoreSourceRow").is_none())
    );
}
#[test]
fn score_hit_and_decode_use_the_original_independent_source_rectangle() {
    let e = read("tests/fixtures/original-hammer-score-draws.json");
    assert_eq!(
        e["source"]["sha256"],
        "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
    );
    for (group, address, instruction) in [
        ("hit", "0045489D", "mov dword ptr [esi+58h],ebp"),
        ("update", "00454AAD", "jbe 00454ADE"),
        ("update", "00454AC6", "mov dword ptr [esi+64h],eax"),
        ("update", "00454ADB", "mov byte ptr [esi+54h],bl"),
        ("drawScore", "00454BED", "call dword ptr [edx+14h]"),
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
    assert_eq!(
        e["scoreFrames"],
        json!([
            [0, 50],
            [1, 50],
            [0, 50],
            [1, 50],
            [0, 50],
            [1, 50],
            [0, 50],
            [1, 50],
            [0, 50],
            [1, 50],
            [0, 50],
            [1, 50]
        ])
    );
    for group in ["construction", "hit"] {
        assert!(
            e[group].as_array().unwrap().iter().all(|r| {
                let op = r["instruction"].as_str().unwrap();
                !op.starts_with("mov dword ptr [esi+64h],")
                    && !op.starts_with("mov dword ptr [esi+6Ch],")
            }),
            "no known initial crop and no reset of the crop on a hit"
        );
    }
}
