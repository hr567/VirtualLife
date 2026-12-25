//! Original SetFrame calls and retained SHUT FLC surface.
use super::*;
use std::{path::PathBuf, sync::OnceLock};
use virtual_life_core::{
    fist::{FistGame, FistPhase},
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
fn frame(g: &FistGame) -> SceneFrame {
    compose(
        &content(),
        &json!({"pending":{"kind":"minigame","game":"fist","state":g}}),
        &PresentationState {
            screen: Screen::Game,
            ..Default::default()
        },
    )
}
fn restart() -> (FistGame, ReplayRng) {
    let mut g = FistGame::new(1000);
    g.start().unwrap();
    let mut r = ReplayRng::new(42);
    g.input(false, false, true);
    g.tick(151, &mut r).unwrap();
    assert_eq!(g.strike_frame, 0);
    for _ in 0..7 {
        g.tick(151, &mut r).unwrap();
    }
    assert_eq!((g.player_state, g.strike_frame, g.misses), (0, -1, 1));
    g.input(false, false, true);
    g.tick(1, &mut r).unwrap();
    assert_eq!((g.player_state, g.strike_frame), (3, -1));
    (g, r)
}
#[test]
fn fast_second_punch_retains_frame_seven_through_the_strict_150ms_deadline() {
    let (mut g, mut r) = restart();
    assert_eq!(
        frame(&g)
            .sprites
            .iter()
            .find(|s| s.id == "fist-punch")
            .unwrap()
            .frame,
        7
    );
    g.tick(149, &mut r).unwrap();
    assert_eq!(g.strike_frame, -1);
    assert_eq!(
        frame(&g)
            .sprites
            .iter()
            .find(|s| s.id == "fist-punch")
            .unwrap()
            .frame,
        7
    );
    g.tick(1, &mut r).unwrap();
    assert_eq!(g.strike_frame, 0);
    assert_eq!(
        frame(&g)
            .sprites
            .iter()
            .find(|s| s.id == "fist-punch")
            .unwrap()
            .frame,
        0
    );
}
#[test]
fn punch_surface_roundtrip_and_help_return_preserve_the_previously_decoded_image() {
    let (g, mut r) = restart();
    let encoded = serde_json::to_string(&g).unwrap();
    let mut restored: FistGame = serde_json::from_str(&encoded).unwrap();
    assert_eq!(
        frame(&restored)
            .sprites
            .iter()
            .find(|s| s.id == "fist-punch")
            .unwrap()
            .frame,
        7
    );
    restored.show_help().unwrap();
    assert_eq!(restored.phase, FistPhase::Help);
    restored.start().unwrap();
    restored.tick(1, &mut r).unwrap();
    assert_eq!(
        frame(&restored)
            .sprites
            .iter()
            .find(|s| s.id == "fist-punch")
            .unwrap()
            .frame,
        7
    );
    let mut legacy = json!(&g);
    legacy.as_object_mut().unwrap().remove("strikeSurfaceFrame");
    let old: FistGame = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(json!(&old), legacy);
    assert_eq!(
        frame(&old)
            .sprites
            .iter()
            .find(|s| s.id == "fist-punch")
            .unwrap()
            .frame,
        0
    );
}
#[test]
fn a_new_punch_object_keeps_its_explicitly_predecoded_zero_frame() {
    let mut g = FistGame::new(1000);
    g.start().unwrap();
    g.input(false, false, true);
    g.tick(1, &mut ReplayRng::new(1)).unwrap();
    assert_eq!((g.player_state, g.strike_frame), (3, -1));
    assert_eq!(
        frame(&g)
            .sprites
            .iter()
            .find(|s| s.id == "fist-punch")
            .unwrap()
            .frame,
        0
    );
}
#[test]
fn native_punch_construction_and_strict_decode_calls_are_fixed_in_pe_evidence() {
    let e = read("tests/fixtures/original-fist-punch-surface.json");
    assert_eq!(
        e["source"]["sha256"],
        "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
    );
    for (k, address, op) in [
        ("construction", "0040D21C", "call 004585A0"),
        ("punchClockAndDecode", "0040D78F", "jle 0040D807"),
        ("punchClockAndDecode", "0040D7FE", "call 004585A0"),
        ("punchDraw", "0040DC38", "call 00458550"),
    ] {
        assert_eq!(
            e[k].as_array()
                .unwrap()
                .iter()
                .find(|r| r["address"] == address)
                .unwrap()["instruction"],
            op
        );
    }
}
