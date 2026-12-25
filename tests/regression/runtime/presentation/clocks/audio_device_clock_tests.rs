//! Presentation/device ownership boundaries. Physical sink behavior is covered
//! separately by the real AudioContext suspend/resume browser regression.
use super::*;
use std::{collections::VecDeque, path::PathBuf};

const FINAL_RESOURCE: &str = "install/sound/f0/f0sd15.wav";
const FINAL_ID: &str = "final-cue-install/sound/f0/f0sd15.wav";
const CLICK_RESOURCE: &str = "install/wav/btndown.wav";

struct Fixture {
    manifest: Value,
    rules: Value,
}

impl Fixture {
    fn original() -> Self {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut manifest: Value = serde_json::from_slice(
            &virtual_life_integration::read(root.join("assets/manifest.json")).unwrap(),
        )
        .unwrap();
        let mut durations = serde_json::Map::new();
        for resource in [FINAL_RESOURCE, CLICK_RESOURCE] {
            let hash = &manifest["resources"][resource]["sha256"];
            let object = manifest["objects"]
                .as_array()
                .unwrap()
                .iter()
                .find(|object| object["sha256"] == *hash)
                .unwrap();
            let bytes = virtual_life_integration::read(root.join(object["path"].as_str().unwrap()))
                .unwrap();
            let duration = crate::audio::WaveInfo::parse(&bytes).unwrap().duration();
            let milliseconds = duration.as_millis() as u64
                + u64::from(!duration.subsec_nanos().is_multiple_of(1_000_000));
            assert!(
                milliseconds > 321,
                "The saved cursor must lie inside the original WAV"
            );
            durations.insert(resource.into(), json!(milliseconds));
        }
        manifest["_audioDurations"] = Value::Object(durations);
        manifest["_nativeProfile"] = serde_json::from_str(include_str!(
            "../../../../../framework/data/catalog/native-profile.json"
        ))
        .unwrap();
        Self {
            manifest,
            rules: serde_json::from_str(include_str!(
                "../../../../../framework/data/catalog/rules.json"
            ))
            .unwrap(),
        }
    }

    fn content(&self) -> SceneContent<'_> {
        SceneContent {
            manifest: &self.manifest,
            maps: &Value::Null,
            rules: &self.rules,
        }
    }

    fn duration(&self, resource: &str) -> u32 {
        self.manifest["_audioDurations"][resource].as_u64().unwrap() as u32
    }
}

#[derive(Clone, Copy, Debug)]
enum Path {
    Ui,
    Game,
    Sequence,
}

fn final_state(serial: u64, plays: &[&str], stops: &[&str]) -> Value {
    json!({"pending":{"kind":"battle","game":"final","state":{
        "phase":"playing","clockMs":serial,"soundSerial":serial,
        "sounds":plays,"soundStops":stops
    }}})
}

fn step(c: &SceneContent<'_>, snapshot: &Value, ui: &mut PresentationState, dt: u32) {
    // The outer app presentation entry point selects the normal clock route
    // or the blocking-sequence route; no direct advance_cues invocation.
    super::super::update_presentation(c, snapshot, ui, dt);
}

fn started(c: &SceneContent<'_>, path: Path, device: bool) -> (PresentationState, Value) {
    let mut ui = PresentationState::default();
    assert!(
        !ui.runtime.device_audio,
        "Device-less/headless behavior is the default"
    );
    ui.runtime.device_audio = device;
    let snapshot = match path {
        Path::Ui => {
            ui.screen = Screen::Profile;
            ui.profile["_uiClickControl"] = json!("profile-confirm");
            ui.profile["_uiClickSerial"] = json!(1);
            step(c, &Value::Null, &mut ui, 0);
            Value::Null
        }
        Path::Game => {
            ui.screen = Screen::Game;
            step(c, &final_state(1, &[FINAL_RESOURCE], &[]), &mut ui, 0);
            let cleared = final_state(2, &[], &[]);
            step(c, &cleared, &mut ui, 0);
            cleared
        }
        Path::Sequence => {
            ui.screen = Screen::Game;
            queue_sound(&mut ui, FINAL_ID, FINAL_RESOURCE, 71);
            ui.runtime.sequence = Some(NativeSequence {
                snapshot: Value::Null,
                cues: VecDeque::from([NativeCue {
                    kind: "birthday".into(),
                    started: true,
                    ..Default::default()
                }]),
            });
            Value::Null
        }
    };
    assert_eq!(
        ui.runtime.one_shots.len(),
        1,
        "{path:?} must create one real queue entry"
    );
    (ui, snapshot)
}

fn restore_old_cursor(ui: &mut PresentationState, position: u64) {
    let sound = &ui.runtime.one_shots[0];
    // Old saved cues lack playback-policy fields. Loading their initial seek
    // must not turn device ownership into elapsed-time ownership.
    ui.runtime.one_shots[0] = serde_json::from_value(json!({
        "id":sound.id,"resource_id":sound.resource_id,"looped":false,
        "paused":sound.paused,"position_ms":position,"restart_serial":sound.restart_serial
    }))
    .unwrap();
}

fn assert_same_cursor(ui: &PresentationState, original: &SceneSound, position: u64, paused: bool) {
    assert_eq!(ui.runtime.one_shots.len(), 1);
    let retained = &ui.runtime.one_shots[0];
    assert_eq!(retained.id, original.id);
    assert_eq!(retained.resource_id, original.resource_id);
    assert_eq!(retained.restart_serial, original.restart_serial);
    assert_eq!(retained.position_ms, Some(position));
    assert_eq!(retained.paused, paused);
}

fn device_retains(path: Path) {
    let fixture = Fixture::original();
    let c = fixture.content();
    for saved_position in [0, 321] {
        let (mut ui, snapshot) = started(&c, path, true);
        if saved_position != 0 {
            restore_old_cursor(&mut ui, saved_position);
        }
        let original = ui.runtime.one_shots[0].clone();
        let dt = fixture.duration(&original.resource_id) + 250;
        step(&c, &snapshot, &mut ui, dt);
        assert_same_cursor(&ui, &original, saved_position, false);
        if matches!(path, Path::Sequence) {
            let cue = ui.runtime.sequence.as_ref().unwrap().cues.front().unwrap();
            assert_eq!(
                cue.elapsed_ms,
                u64::from(dt),
                "The sequence itself must still advance"
            );
            assert!(super::super::sequence_active(&ui));
        }
    }
}

#[test]
fn device_owned_ui_tail_keeps_initial_and_saved_cursor_past_the_wav_duration() {
    device_retains(Path::Ui);
}

#[test]
fn device_owned_game_tail_survives_event_clear_without_consuming_its_initial_seek() {
    device_retains(Path::Game);
}

#[test]
fn device_owned_tail_survives_while_the_blocking_sequence_clock_advances() {
    device_retains(Path::Sequence);
}

#[test]
fn device_owned_native_stop_play_keeps_identity_but_module_exit_still_destroys_buffers() {
    let fixture = Fixture::original();
    let c = fixture.content();
    let (mut ui, _) = started(&c, Path::Game, true);
    restore_old_cursor(&mut ui, 321);
    let original = ui.runtime.one_shots[0].clone();
    let dt = fixture.duration(FINAL_RESOURCE) + 250;
    step(&c, &final_state(3, &[], &[FINAL_RESOURCE]), &mut ui, dt);
    assert_same_cursor(&ui, &original, 321, true);
    step(&c, &final_state(4, &[], &[]), &mut ui, dt);
    assert_same_cursor(&ui, &original, 321, true);
    step(&c, &final_state(5, &[FINAL_RESOURCE], &[]), &mut ui, dt);
    assert_same_cursor(&ui, &original, 321, false);
    step(&c, &json!({"pending":null}), &mut ui, 0);
    assert!(
        ui.runtime.one_shots.is_empty(),
        "Real device ownership does not retain exited-module buffers"
    );
}

#[test]
fn device_ownership_is_not_saved_or_restored_but_the_old_initial_seek_is() {
    let fixture = Fixture::original();
    let c = fixture.content();
    let (mut ui, snapshot) = started(&c, Path::Game, true);
    restore_old_cursor(&mut ui, 321);
    let original = ui.runtime.one_shots[0].clone();
    let mut encoded = serde_json::to_value(&ui).unwrap();
    assert!(encoded["runtime"].get("device_audio").is_none());
    let restored: PresentationState = serde_json::from_value(encoded.clone()).unwrap();
    assert!(!restored.runtime.device_audio);
    assert_same_cursor(&restored, &original, 321, false);
    // A saved container also cannot claim that this new process has a device.
    encoded["runtime"]["device_audio"] = json!(true);
    let mut restored: PresentationState = serde_json::from_value(encoded).unwrap();
    assert!(!restored.runtime.device_audio);
    step(
        &c,
        &snapshot,
        &mut restored,
        fixture.duration(FINAL_RESOURCE),
    );
    assert!(
        restored.runtime.one_shots.is_empty(),
        "Restoring without a real device retains deterministic lifetime behavior"
    );
}

#[test]
fn default_model_clock_still_exhausts_ui_game_and_sequence_tails() {
    let fixture = Fixture::original();
    let c = fixture.content();
    for path in [Path::Ui, Path::Game, Path::Sequence] {
        let (mut ui, snapshot) = started(&c, path, false);
        let duration = fixture.duration(&ui.runtime.one_shots[0].resource_id);
        step(&c, &snapshot, &mut ui, duration - 1);
        assert_eq!(
            ui.runtime.one_shots[0].position_ms,
            Some(u64::from(duration - 1)),
            "{path:?}"
        );
        step(&c, &snapshot, &mut ui, 1);
        assert!(
            ui.runtime.one_shots.is_empty(),
            "{path:?} still ends at the verified WAV duration"
        );
    }
}
