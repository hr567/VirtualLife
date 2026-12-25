//! Real FireGame transitions and original WAV durations. Seeded boundary
//! routes are controlled tests, not a historical sound-device recording.
use super::*;
use virtual_life_core::{
    fire::{FireGame, FireInput},
    rng::ReplayRng,
};

struct Fixture {
    manifest: Value,
}
impl Fixture {
    fn new() -> Self {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut manifest: Value = serde_json::from_slice(
            &virtual_life_integration::read(root.join("assets/manifest.json")).unwrap(),
        )
        .unwrap();
        let mut durations = serde_json::Map::new();
        for number in [1, 4, 5, 6, 7, 8] {
            let resource = format!("install/fire/sound/gbse{number:02}.wav");
            let hash = &manifest["resources"][&resource]["sha256"];
            let object = manifest["objects"]
                .as_array()
                .unwrap()
                .iter()
                .find(|o| o["sha256"] == *hash)
                .unwrap();
            let bytes = virtual_life_integration::read(root.join(object["path"].as_str().unwrap()))
                .unwrap();
            let duration = crate::audio::WaveInfo::parse(&bytes).unwrap().duration();
            durations.insert(
                resource,
                json!(
                    duration.as_millis() as u64
                        + u64::from(!duration.subsec_nanos().is_multiple_of(1_000_000))
                ),
            );
        }
        manifest["_audioDurations"] = Value::Object(durations);
        Self { manifest }
    }
    fn content(&self) -> SceneContent<'_> {
        SceneContent {
            manifest: &self.manifest,
            maps: &Value::Null,
            rules: &Value::Null,
        }
    }
}
fn snapshot(game: &FireGame) -> Value {
    json!({"pending":{"kind":"minigame","game":"fire","state":game}})
}
fn playing(game: &FireGame) -> PresentationState {
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    ui.runtime.previous_snapshot = snapshot(game);
    ui
}
fn step(
    c: &SceneContent<'_>,
    game: &mut FireGame,
    rng: &mut ReplayRng,
    ui: &mut PresentationState,
    dt: u32,
) {
    game.tick(dt, rng).unwrap();
    let next = snapshot(game);
    ui.runtime.frame_number += 1;
    update_sounds(c, &next, ui, dt);
    ui.runtime.previous_snapshot = next;
}
fn sound(ui: &PresentationState, number: u8) -> &SceneSound {
    let resource = format!("install/fire/sound/gbse{number:02}.wav");
    ui.runtime
        .one_shots
        .iter()
        .find(|s| s.resource_id == resource)
        .unwrap_or_else(|| panic!("missing {number}: {:?}", ui.runtime.one_shots))
}

#[test]
fn alternating_hands_resume_the_unfinished_buffer_and_replay_after_natural_end() {
    let f = Fixture::new();
    let c = f.content();
    let mut game = FireGame::new(450);
    game.start().unwrap();
    let mut rng = ReplayRng::new(32);
    let mut ui = playing(&game);
    game.input(FireInput::Right).unwrap();
    step(&c, &mut game, &mut rng, &mut ui, 1);
    assert!(
        ui.runtime.one_shots.is_empty(),
        "the inactive hand makes no Play call"
    );
    game.input(FireInput::Left).unwrap();
    step(&c, &mut game, &mut rng, &mut ui, 1);
    let serial = sound(&ui, 1).restart_serial;
    game.input(FireInput::ReleaseLeft).unwrap();
    step(&c, &mut game, &mut rng, &mut ui, 10);
    game.input(FireInput::Right).unwrap();
    step(&c, &mut game, &mut rng, &mut ui, 10);
    assert_eq!(
        sound(&ui, 1).restart_serial,
        serial,
        "00451465 has no seek or new object"
    );
    assert_eq!(sound(&ui, 1).position_ms, Some(20));
    ui = serde_json::from_value(json!(&ui)).unwrap();
    game.input(FireInput::Left).unwrap();
    step(&c, &mut game, &mut rng, &mut ui, 10);
    assert_eq!(sound(&ui, 1).restart_serial, serial);
    assert_eq!(sound(&ui, 1).position_ms, Some(30));
    step(&c, &mut game, &mut rng, &mut ui, 36);
    assert!(
        ui.runtime.one_shots.is_empty(),
        "original WAV ends at 65.805ms"
    );
    game.input(FireInput::Right).unwrap();
    step(&c, &mut game, &mut rng, &mut ui, 1);
    assert_ne!(sound(&ui, 1).restart_serial, serial);
    assert_eq!(sound(&ui, 1).position_ms, Some(0));
}

#[test]
fn lightning_buffers_coexist_and_repeated_long_thunder_keeps_its_cursor() {
    let f = Fixture::new();
    let c = f.content();
    let mut game = FireGame::new(450);
    game.start().unwrap();
    let mut rng = ReplayRng::new(32);
    let mut ui = playing(&game);
    step(&c, &mut game, &mut rng, &mut ui, 1491);
    assert!(game.lightning_active);
    assert_eq!(game.lightning_sound, 6);
    let serial = sound(&ui, 6).restart_serial;
    // Old presentation saves had one shared ID. Preserve the known sample and
    // its cursor; no missing second voice or old sample is reconstructed.
    ui.runtime
        .one_shots
        .iter_mut()
        .find(|s| s.resource_id.ends_with("gbse06.wav"))
        .unwrap()
        .id = "fire-lightning".into();
    ui = serde_json::from_value(json!(&ui)).unwrap();
    for _ in 0..4 {
        step(&c, &mut game, &mut rng, &mut ui, 81);
    }
    assert!(!game.lightning_active);
    step(&c, &mut game, &mut rng, &mut ui, 1176);
    assert_eq!(game.lightning_sound, 5);
    assert!(game.lightning_active);
    assert_eq!(sound(&ui, 6).restart_serial, serial);
    assert_eq!(sound(&ui, 6).position_ms, Some(1500));
    assert_eq!(sound(&ui, 6).id, "fire-lightning-6");
    assert_eq!(sound(&ui, 5).id, "fire-lightning-5");
    for _ in 0..4 {
        step(&c, &mut game, &mut rng, &mut ui, 81);
    }
    step(&c, &mut game, &mut rng, &mut ui, 1176);
    assert_eq!(game.lightning_sound, 6);
    assert_eq!(sound(&ui, 6).restart_serial, serial);
    assert_eq!(sound(&ui, 6).position_ms, Some(3000));
    assert!(
        !ui.runtime
            .one_shots
            .iter()
            .any(|s| s.resource_id.ends_with("gbse05.wav")),
        "short thunder has naturally ended"
    );
    update_sounds(&c, &json!({"pending":null}), &mut ui, 1);
    assert!(
        ui.runtime.one_shots.is_empty(),
        "leaving the module releases its buffers"
    );
}

#[test]
fn repeated_shake_uses_device_owned_unfinished_sample_without_restarting() {
    let f = Fixture::new();
    let c = f.content();
    let mut game = FireGame::new(450);
    game.start().unwrap();
    let mut rng = ReplayRng::new(32);
    let mut ui = playing(&game);
    ui.runtime.device_audio = true;
    let mut first = None;
    let mut count = 0;
    for _ in 0..100 {
        let was = game.shake_active;
        step(&c, &mut game, &mut rng, &mut ui, 101);
        if !was && game.shake_active {
            count += 1;
            if let Some(serial) = first {
                assert_eq!(sound(&ui, 4).restart_serial, serial);
                break;
            }
            first = Some(sound(&ui, 4).restart_serial);
        }
    }
    assert_eq!(count, 2);
}

#[test]
fn static_fire_calls_use_six_fixed_buffers_and_never_seek_on_play() {
    let source: Value = serde_json::from_str(include_str!(
        "../../../../fixtures/original-fire-audio.json"
    ))
    .unwrap();
    for (group, address, instruction) in [
        ("hands", "00451424", "call 0045A370"),
        ("hands", "00451465", "call 0045A370"),
        ("shake", "004501F4", "call 0045A370"),
        ("lightning", "00450404", "lea ecx,[esi+00002F70h]"),
        ("lightning", "0045040C", "lea ecx,[esi+00002F7Ch]"),
        ("lightning", "00450412", "call 0045A370"),
        ("winning", "00450010", "call 0045A370"),
        ("lossPlay", "00451289", "call 0045A370"),
        ("play", "0045A397", "call 0045A3E0"),
        ("play", "0045A3CD", "call dword ptr [edx+30h]"),
    ] {
        assert!(
            source[group]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["address"] == address && r["instruction"] == instruction),
            "{address}"
        );
    }
    for (index, number) in [1, 4, 5, 6, 7, 8].into_iter().enumerate() {
        assert_eq!(
            source["sounds"][index]["name"],
            format!("Fire\\Sound\\gbse{number:02}.wav")
        );
    }
    assert!(
        source["play"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| !s(r, "/instruction").contains("+34h"))
    );
}
