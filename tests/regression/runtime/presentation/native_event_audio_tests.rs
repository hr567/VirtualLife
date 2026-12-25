//! Original event ownership boundaries. The birthday starts from an unchanged
//! public save. The departure cue is an explicitly isolated native observation;
//! its fixture is not presented as a public gameplay route or physical device.
//! Keyboard vectors exercise composed presentation controls, not InputPlugin.
use super::*;
use std::path::PathBuf;
use virtual_life_core::{GameCommand, GameSession};

struct Content {
    root: PathBuf,
    manifest: Value,
    catalog: Value,
    original_audio: Value,
}
impl Content {
    fn load() -> Self {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |path: &str| {
            serde_json::from_slice::<Value>(
                &virtual_life_integration::read(root.join(path)).unwrap(),
            )
            .unwrap()
        };
        let mut catalog = read("assets/catalog/maps.json");
        for name in ["rules", "events", "questionnaires"] {
            catalog[name] = read(&format!("assets/catalog/{name}.json"));
        }
        Self {
            manifest: read("assets/manifest.json"),
            original_audio: read("tests/fixtures/original-map-event-audio.json"),
            catalog,
            root,
        }
    }
    fn scene(&self) -> SceneContent<'_> {
        SceneContent {
            manifest: &self.manifest,
            maps: &self.catalog,
            rules: &self.catalog["rules"],
        }
    }
    fn restore(&self, file: &str) -> GameSession {
        let payload = virtual_life_integration::read_to_string(self.root.join(file)).unwrap();
        let mut session = GameSession::from_content(self.catalog.clone()).unwrap();
        let restored = session.restore(&payload);
        assert!(
            restored.ok,
            "unmodified public checkpoint: {:?}",
            restored.error
        );
        assert_eq!(
            session.save(),
            payload,
            "source payload must remain canonical and unmodified"
        );
        session
    }
}

fn public_birthday(content: &Content) -> (Value, PresentationState) {
    let mut session =
        content.restore("output/life-probes/activities/native-fortune-question.state.json");
    let before = json!(session.snapshot());
    assert_eq!(before["turn"], 4);
    assert_eq!(before["nativeView"]["exitIndex"], 4);
    let command: GameCommand = serde_json::from_value(json!({
        "seq": before["lastSeq"].as_u64().unwrap() + 1,
        "type": "chooseOption", "index": 4
    }))
    .unwrap();
    let response = session.send(command);
    assert!(
        response.ok,
        "normal fortune cancellation: {:?}",
        response.error
    );
    let after = json!(response.snapshot);
    let effects = response
        .events
        .iter()
        .map(|event| json!(event))
        .collect::<Vec<_>>();
    assert!(effects.iter().any(|event| event["type"] == "birthday"));
    assert_eq!(after["turn"], 5);
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    ui.runtime.device_audio = true;
    accept_response(&content.scene(), &before, &after, &effects, &mut ui);
    for _ in 0..4096 {
        if front(&ui).is_some_and(|cue| cue.kind == "birthday") {
            // events::update can start the next cue in the same update that
            // ends its predecessor. Observe that state; never reset its clock.
            if !front(&ui).unwrap().started {
                update_presentation(&content.scene(), &after, &mut ui, 0);
            }
            let cue = front(&ui).unwrap();
            assert!(cue.started);
            assert!(
                cue.elapsed_ms <= 16,
                "first observed birthday: {} ms",
                cue.elapsed_ms
            );
            eprintln!(
                "public birthday first observation: started={}, elapsed_ms={}",
                cue.started, cue.elapsed_ms
            );
            return (after, ui);
        }
        assert!(
            sequence_active(&ui),
            "birthday must follow the real exit sequence"
        );
        update_presentation(&content.scene(), &after, &mut ui, 16);
    }
    panic!("real birthday cue was not reached");
}

fn front(ui: &PresentationState) -> Option<&NativeCue> {
    ui.runtime.sequence.as_ref()?.cues.front()
}

fn front_mut(ui: &mut PresentationState) -> &mut NativeCue {
    ui.runtime
        .sequence
        .as_mut()
        .unwrap()
        .cues
        .front_mut()
        .unwrap()
}

fn native_case<'a>(content: &'a Content, section: &str, name: &str) -> &'a Value {
    content.original_audio[section]["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["name"] == name || row["case"]["name"] == name)
        .unwrap()
}

fn calls(row: &Value) -> &[Value] {
    row["calls"].as_array().unwrap()
}

fn native_call<'a>(row: &'a Value, kind: &str) -> &'a Value {
    calls(row).iter().find(|call| call["kind"] == kind).unwrap()
}

fn birthday_audio_resource(row: &Value) -> &str {
    // Read actual executed wrapper/device calls, not the producer's passed flag.
    let device = calls(row)
        .iter()
        .filter(|call| call["kind"] == "COM")
        .collect::<Vec<_>>();
    assert_eq!(
        device
            .iter()
            .map(|call| call["method"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["Stop", "Play", "Stop", "Release"]
    );
    assert_eq!(device[1]["elapsedMs"], 0);
    assert_eq!(device[1]["arguments"], json!([0, 0, 0]));
    let exit = &native_call(row, "exitBranch")["nativeElapsedMs"];
    assert_eq!(&device[2]["elapsedMs"], exit);
    assert_eq!(&device[3]["elapsedMs"], exit);
    assert!(!calls(row).iter().any(|call| call["method"] == "IsFinished"));
    native_call(row, "soundLoad")["resource"].as_str().unwrap()
}

fn advance_birthday_to(
    content: &Content,
    snapshot: &Value,
    ui: &mut PresentationState,
    target: u64,
) {
    let cue = front(ui).unwrap();
    assert_eq!(cue.kind, "birthday");
    let observed = cue.elapsed_ms;
    assert!(
        observed <= target,
        "cannot move observed birthday time {observed} back to {target}"
    );
    update_presentation(
        &content.scene(),
        snapshot,
        ui,
        u32::try_from(target - observed).unwrap(),
    );
}

#[test]
fn public_birthday_preserves_its_native_cursor_but_keeps_the_strict_notification_deadline() {
    let content = Content::load();
    let native = native_case(&content, "birthday", "timeout-3000-continues");
    let resource = birthday_audio_resource(native);
    let comparisons = calls(native)
        .iter()
        .filter(|call| call["kind"] == "timeoutCompare")
        .map(|call| call["nativeElapsedMs"].as_u64().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(comparisons, [3000, 3001]);
    let (snapshot, mut ui) = public_birthday(&content);
    assert_eq!(
        front(&ui).unwrap().data["resource"],
        native_call(native, "pictureLoad")["resource"]
    );
    let serial = front(&ui).unwrap().serial;
    let mut cursor_policies = Vec::new();
    for target in [front(&ui).unwrap().elapsed_ms, 1200, 1600, comparisons[0]] {
        advance_birthday_to(&content, &snapshot, &mut ui, target);
        let cue = front(&ui).unwrap();
        assert_eq!(cue.kind, "birthday");
        assert_eq!(cue.elapsed_ms, target);
        let frame = compose(&content.scene(), &snapshot, &ui);
        let sound = frame
            .sounds
            .iter()
            .find(|sound| sound.id == "birthday-sound")
            .unwrap();
        assert_eq!(sound.resource_id, resource);
        assert_eq!(sound.restart_serial, serial);
        cursor_policies.push((cue.elapsed_ms, sound.preserve_cursor));
    }
    assert_eq!(
        front(&ui).unwrap().elapsed_ms,
        3000,
        "exactly 3000 ms still draws"
    );
    advance_birthday_to(&content, &snapshot, &mut ui, comparisons[1]);
    assert!(!front(&ui).is_some_and(|cue| cue.kind == "birthday"));
    assert!(
        !compose(&content.scene(), &snapshot, &ui)
            .sounds
            .iter()
            .any(|sound| sound.id == "birthday-sound")
    );
    assert!(
        cursor_policies.iter().all(|(_, preserve)| *preserve),
        "original Play is once; notification time is not a repeated PCM seek: {cursor_policies:?}"
    );
}

#[test]
fn public_birthday_replays_native_timeout_comparisons_without_resetting_its_clock() {
    let content = Content::load();
    // Both native sexes execute this timeout loop. Product inputs remain the
    // unchanged female public route; this does not claim a public male route.
    for name in [
        "timeout-2999-continues",
        "timeout-3000-continues",
        "timeout-3001-exits",
    ] {
        let native = native_case(&content, "birthday", name);
        let resource = birthday_audio_resource(native);
        let exit = native_call(native, "exitBranch")["nativeElapsedMs"]
            .as_u64()
            .unwrap();
        assert_eq!(exit, 3001);
        let (snapshot, mut ui) = public_birthday(&content);
        for comparison in calls(native)
            .iter()
            .filter(|call| call["kind"] == "timeoutCompare")
        {
            let target = comparison["nativeElapsedMs"].as_u64().unwrap();
            assert_eq!(comparison["threshold"], 3000);
            advance_birthday_to(&content, &snapshot, &mut ui, target);
            let active = front(&ui).is_some_and(|cue| cue.kind == "birthday");
            let native_timed_out = calls(native)
                .iter()
                .any(|call| call["kind"] == "timeoutFlagSet" && call["nativeElapsedMs"] == target);
            assert_eq!(active, !native_timed_out, "{name}: {target} ms");
            let frame = compose(&content.scene(), &snapshot, &ui);
            assert_eq!(
                frame
                    .sounds
                    .iter()
                    .any(|sound| sound.id == "birthday-sound" && sound.resource_id == resource),
                active
            );
            assert_eq!(
                frame.sprites.iter().any(|sprite| sprite.id == "map-notice"),
                active
            );
        }
    }
}

#[test]
fn public_birthday_skip_releases_its_sound_even_without_device_completion() {
    let content = Content::load();
    for name in ["escape-press-250-exits", "escape-release-250-does-not-exit"] {
        let native = native_case(&content, "birthday", name);
        let resource = birthday_audio_resource(native);
        let input = &native_call(native, "inputAcquisition")["injectedLastEvent"];
        assert_eq!(input["scanCode"], 1);
        let pressed = input["pressed"].as_bool().unwrap();
        let query = calls(native)
            .iter()
            .find(|call| call["kind"] == "keyQueryReturn" && call["scanCode"] == 1)
            .unwrap();
        assert_eq!(query["result"], u32::from(pressed));
        let at = query["elapsedMs"].as_u64().unwrap();
        assert_eq!(at, 250);
        let (snapshot, mut ui) = public_birthday(&content);
        advance_birthday_to(&content, &snapshot, &mut ui, at);
        let frame = compose(&content.scene(), &snapshot, &ui);
        assert!(
            frame
                .sounds
                .iter()
                .any(|sound| sound.id == "birthday-sound" && sound.resource_id == resource)
        );
        let key = if pressed { "Escape" } else { "Escape:up" };
        let control = frame
            .controls
            .iter()
            .find(|control| control.keys.iter().any(|value| value == key));
        assert_eq!(
            control.is_some(),
            pressed,
            "original buffered press bit controls skip"
        );
        if let Some(control) = control {
            assert_eq!(control.id, "native-presentation-continue");
            assert!(matches!(
                control.action,
                Action::Ui(UiAction::AdvancePresentation)
            ));
            advance_sequence(&mut ui);
        }
        assert_eq!(
            front(&ui).is_some_and(|cue| cue.kind == "birthday"),
            !pressed
        );
        let next = compose(&content.scene(), &snapshot, &ui);
        assert_eq!(
            next.sounds.iter().any(|sound| sound.id == "birthday-sound"),
            !pressed
        );
        if !pressed {
            let timeout = native_call(native, "exitBranch")["nativeElapsedMs"]
                .as_u64()
                .unwrap();
            advance_birthday_to(&content, &snapshot, &mut ui, timeout);
        }
        assert!(
            !compose(&content.scene(), &snapshot, &ui)
                .sounds
                .iter()
                .any(|sound| sound.id == "birthday-sound")
        );
        assert!(
            !ui.runtime
                .one_shots
                .iter()
                .any(|sound| sound.id == "birthday-sound")
        );
    }
}

fn isolated_departure(content: &Content, device: bool) -> (Value, PresentationState, u32) {
    isolated_departure_mode(content, device, false)
}

fn isolated_departure_mode(
    content: &Content,
    device: bool,
    disabled: bool,
) -> (Value, PresentationState, u32) {
    let session = content.restore("output/life-probes/lost/maps/social.state.json");
    let snapshot = json!(session.snapshot());
    let native = native_case(content, "spirit", "playing-eight-queries-then-finished");
    let expected = &native["projection"];
    let catalog: Value = serde_json::from_slice(
        &virtual_life_integration::read(content.root.join("assets/catalog/native-map-events.json"))
            .unwrap(),
    )
    .unwrap();
    let index = catalog["leave"]
        .as_array()
        .unwrap()
        .iter()
        .position(|row| {
            row["stage"] == expected["stage"]
                && row["spirit"] == expected["spirit"]
                && row["facing"] == expected["facing"]
        })
        .unwrap();
    let duration = catalog["leave"][index]["sounds"][0]["durationMs"]
        .as_u64()
        .unwrap() as u32;
    assert_eq!(
        catalog["leave"][index], *expected,
        "complete native projection, not only a validation flag"
    );
    assert_eq!(duration, 2785);
    let cue = NativeCue {
        kind: "spirit-leave".into(),
        serial: 41,
        data: json!({"index":index,"voiceMs":duration,"snapshot":snapshot}),
        ..Default::default()
    };
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    ui.runtime.device_audio = device;
    ui.runtime.audio_disabled = disabled;
    ui.runtime.sequence = Some(NativeSequence {
        snapshot: snapshot.clone(),
        cues: [cue].into(),
    });
    assert!(valid_sequence(&ui));
    update_presentation(&content.scene(), &snapshot, &mut ui, 0);
    (snapshot, ui, duration)
}

#[test]
fn departure_waits_for_device_completion_instead_of_elapsed_wave_metadata() {
    let content = Content::load();
    let native = native_case(&content, "spirit", "playing-eight-queries-then-finished");
    let statuses = calls(native)
        .iter()
        .filter(|call| call["method"] == "GetStatus")
        .collect::<Vec<_>>();
    assert_eq!(statuses.len(), 9);
    assert!(
        statuses[..8]
            .iter()
            .all(|call| call["status"] == 1 && call["submittedFrames"] == 0)
    );
    assert_eq!(statuses[8]["status"], 0);
    assert_eq!(native_call(native, "waitComplete")["submittedFrames"], 0);
    let wait_end = calls(native)
        .iter()
        .position(|call| call["kind"] == "waitComplete")
        .unwrap();
    assert!(
        !calls(native)[..wait_end]
            .iter()
            .any(|call| call["kind"] == "departureDrawEntry")
    );
    let (snapshot, mut ui, duration) = isolated_departure(&content, true);
    update_presentation(&content.scene(), &snapshot, &mut ui, duration + 1000);
    assert_eq!(
        front(&ui).unwrap().frame,
        0,
        "0042014D..00420161 must keep waiting while the actual buffer is not finished"
    );
    let frame = compose(&content.scene(), &snapshot, &ui);
    let sound = frame
        .sounds
        .iter()
        .find(|sound| sound.id == "spirit-departure")
        .unwrap();
    assert!(sound.preserve_cursor);
    assert_eq!(
        sound.resource_id,
        native_call(native, "load")["resource"].as_str().unwrap()
    );
    assert!(
        !frame
            .sprites
            .iter()
            .any(|sprite| sprite.id == "spirit-departing")
    );
}

#[test]
fn departure_preserves_the_cursor_of_its_single_native_play_call() {
    let content = Content::load();
    let native = native_case(&content, "spirit", "playing-eight-queries-then-finished");
    let play = calls(native)
        .iter()
        .filter(|call| call["kind"] == "COM" && call["method"] == "Play")
        .collect::<Vec<_>>();
    assert_eq!(play.len(), 1);
    assert_eq!(play[0]["arguments"], json!([0, 0, 0]));
    let (snapshot, mut ui, _) = isolated_departure(&content, true);
    let serial = front(&ui).unwrap().serial;
    for dt in [0, 400, 800] {
        update_presentation(&content.scene(), &snapshot, &mut ui, dt);
        assert_eq!(front(&ui).unwrap().frame, 0);
        let frame = compose(&content.scene(), &snapshot, &ui);
        let sound = frame
            .sounds
            .iter()
            .find(|sound| sound.id == "spirit-departure")
            .unwrap();
        assert_eq!(
            sound.resource_id,
            native_call(native, "load")["resource"].as_str().unwrap()
        );
        assert_eq!(sound.restart_serial, serial);
        assert!(
            sound.preserve_cursor,
            "native Play occurs once; repeated rendering does not seek"
        );
    }
}

#[test]
fn model_departure_keeps_the_existing_deterministic_voice_and_frame_boundaries() {
    let content = Content::load();
    let native = native_case(&content, "spirit", "playing-eight-queries-then-finished");
    let rows = native["projection"]["frames"].as_array().unwrap();
    let step =
        u32::try_from(rows[1]["at"].as_u64().unwrap() - rows[0]["at"].as_u64().unwrap()).unwrap();
    assert_eq!(step, 10);
    let (snapshot, mut ui, duration) = isolated_departure(&content, false);
    update_presentation(&content.scene(), &snapshot, &mut ui, duration - 1);
    assert_eq!(front(&ui).unwrap().frame, 0);
    update_presentation(&content.scene(), &snapshot, &mut ui, 1);
    assert_eq!(front(&ui).unwrap().frame, 1);
    let frame = compose(&content.scene(), &snapshot, &ui);
    assert!(
        frame
            .sprites
            .iter()
            .any(|sprite| sprite.id == "spirit-departing")
    );
    assert!(
        !frame
            .sounds
            .iter()
            .any(|sound| sound.id == "spirit-departure")
    );
    update_presentation(&content.scene(), &snapshot, &mut ui, step - 1);
    assert_eq!(front(&ui).unwrap().frame, 1);
    update_presentation(&content.scene(), &snapshot, &mut ui, 1);
    assert_eq!(front(&ui).unwrap().frame, 2);
}

// These tests inject an already observed audio cursor/completion at the
// presentation boundary. Client epoch/resource/serial filtering and physical
// sink sampling require separate web-client tests; no fixture flag proves them.
fn round_trip_device_sequence(ui: &PresentationState) -> PresentationState {
    let mut encoded = serde_json::to_value(ui).unwrap();
    assert!(encoded["runtime"].get("device_audio").is_none());
    assert!(encoded["runtime"].get("audio_disabled").is_none());
    // Neither a device nor a device failure can be imported from a save.
    encoded["runtime"]["device_audio"] = json!(true);
    encoded["runtime"]["audio_disabled"] = json!(true);
    let mut restored: PresentationState = serde_json::from_value(encoded).unwrap();
    assert!(!restored.runtime.device_audio);
    assert!(!restored.runtime.audio_disabled);
    assert!(valid_sequence(&restored));
    // The real host restores this process setting after deserialization. This
    // helper covers sequence serialization, not the save-slot/platform route.
    restored.runtime.device_audio = true;
    restored
}

#[test]
fn birthday_saved_audio_cursor_is_independent_of_notification_elapsed_and_process_modes() {
    let content = Content::load();
    let (snapshot, mut ui) = public_birthday(&content);
    advance_birthday_to(&content, &snapshot, &mut ui, 1600);
    let cue = front_mut(&mut ui);
    assert_eq!(
        cue.audio.as_ref().unwrap().position_ms,
        0,
        "waiting for the first observation must not invent a device cursor"
    );
    cue.audio = Some(NativeCueAudio {
        position_ms: 321,
        finished: false,
    });
    let serial = cue.serial;
    let mut restored = round_trip_device_sequence(&ui);
    assert_eq!(front(&restored).unwrap().elapsed_ms, 1600);
    for dt in [0, 400] {
        update_presentation(&content.scene(), &snapshot, &mut restored, dt);
        let cue = front(&restored).unwrap();
        assert_eq!(cue.audio.as_ref().unwrap().position_ms, 321);
        assert!(!cue.audio.as_ref().unwrap().finished);
        let frame = compose(&content.scene(), &snapshot, &restored);
        let sound = frame
            .sounds
            .iter()
            .find(|sound| sound.id == "birthday-sound")
            .unwrap();
        assert_eq!(sound.position_ms, Some(321));
        assert_eq!(sound.restart_serial, serial);
        assert!(sound.preserve_cursor);
    }
    assert_eq!(front(&restored).unwrap().elapsed_ms, 2000);
}

#[test]
fn birthday_completion_survives_restore_without_shortening_the_native_notification() {
    let content = Content::load();
    let native = native_case(&content, "birthday", "timeout-3000-continues");
    assert!(
        !calls(native)
            .iter()
            .any(|call| call["method"] == "IsFinished")
    );
    let (snapshot, mut ui) = public_birthday(&content);
    advance_birthday_to(&content, &snapshot, &mut ui, 1200);
    // Completion is authoritative even if the final sampled cursor is coarse.
    front_mut(&mut ui).audio = Some(NativeCueAudio {
        position_ms: 321,
        finished: true,
    });
    let mut restored = round_trip_device_sequence(&ui);
    let initial = compose(&content.scene(), &snapshot, &restored);
    assert!(
        !initial
            .sounds
            .iter()
            .any(|sound| sound.id == "birthday-sound"),
        "restore composition can precede the next presentation update"
    );
    assert!(
        initial
            .sprites
            .iter()
            .any(|sprite| sprite.id == "map-notice")
    );
    assert_eq!(front(&restored).unwrap().elapsed_ms, 1200);
    for comparison in calls(native)
        .iter()
        .filter(|call| call["kind"] == "timeoutCompare")
    {
        let target = comparison["nativeElapsedMs"].as_u64().unwrap();
        advance_birthday_to(&content, &snapshot, &mut restored, target);
        let active = target == 3000;
        assert_eq!(
            front(&restored).is_some_and(|cue| cue.kind == "birthday"),
            active
        );
        let frame = compose(&content.scene(), &snapshot, &restored);
        assert!(
            !frame
                .sounds
                .iter()
                .any(|sound| sound.id == "birthday-sound")
        );
        assert_eq!(
            frame.sprites.iter().any(|sprite| sprite.id == "map-notice"),
            active
        );
    }
}

#[test]
fn completed_departure_voice_does_not_reappear_when_restore_composes_before_advancing() {
    let content = Content::load();
    let (snapshot, mut ui, _) = isolated_departure(&content, true);
    update_presentation(&content.scene(), &snapshot, &mut ui, 400);
    assert_eq!(front(&ui).unwrap().frame, 0);
    front_mut(&mut ui).audio = Some(NativeCueAudio {
        position_ms: 321,
        finished: true,
    });
    let mut restored = round_trip_device_sequence(&ui);
    assert_eq!(front(&restored).unwrap().frame, 0);
    assert!(front(&restored).unwrap().audio.as_ref().unwrap().finished);
    for _ in 0..2 {
        let frame = compose(&content.scene(), &snapshot, &restored);
        assert!(
            !frame
                .sounds
                .iter()
                .any(|sound| sound.id == "spirit-departure"),
            "a completed saved voice must not be requeued on a discarded/frozen restore frame"
        );
        assert!(
            !frame
                .sprites
                .iter()
                .any(|sprite| sprite.id == "spirit-departing")
        );
    }
    update_presentation(&content.scene(), &snapshot, &mut restored, 0);
    assert_eq!(
        front(&restored).unwrap().frame,
        1,
        "finished voice releases the wait without metadata time"
    );
    let native = native_case(&content, "spirit", "already-finished");
    assert_eq!(native_call(native, "waitComplete")["submittedFrames"], 0);
    let frame = compose(&content.scene(), &snapshot, &restored);
    let departing = frame
        .sprites
        .iter()
        .find(|sprite| sprite.id == "spirit-departing")
        .unwrap();
    assert_eq!(
        departing.resource_id,
        native["projection"]["frames"][0]["layers"][0]["resource"]
    );
    assert!(
        !frame
            .sounds
            .iter()
            .any(|sound| sound.id == "spirit-departure")
    );
    assert!(
        native_cue_audio_identity(front(&restored).unwrap()).is_none(),
        "the visual departure phase no longer consumes voice feedback"
    );
}

#[test]
fn explicit_audio_disable_bypasses_departure_wait_but_default_model_retains_its_delay() {
    let content = Content::load();
    let native = native_case(&content, "spirit", "device-disabled");
    assert_eq!(native["enabled"], 0);
    assert!(!calls(native).iter().any(|call| call["kind"] == "COM"));
    assert_eq!(native_call(native, "waitComplete")["at"], 0);
    let (snapshot, disabled, _) = isolated_departure_mode(&content, false, true);
    assert_eq!(front(&disabled).unwrap().elapsed_ms, 0);
    assert_eq!(
        front(&disabled).unwrap().frame,
        1,
        "known disabled device takes the native immediate path"
    );
    let frame = compose(&content.scene(), &snapshot, &disabled);
    assert!(
        frame
            .sprites
            .iter()
            .any(|sprite| sprite.id == "spirit-departing")
    );
    assert!(
        !frame
            .sounds
            .iter()
            .any(|sound| sound.id == "spirit-departure")
    );
    let encoded = serde_json::to_value(&disabled).unwrap();
    assert!(encoded["runtime"].get("audio_disabled").is_none());
    let (snapshot, mut model, duration) = isolated_departure_mode(&content, false, false);
    assert_eq!(front(&model).unwrap().frame, 0);
    update_presentation(&content.scene(), &snapshot, &mut model, duration - 1);
    assert_eq!(front(&model).unwrap().frame, 0);
    update_presentation(&content.scene(), &snapshot, &mut model, 1);
    assert_eq!(front(&model).unwrap().frame, 1);
}

#[test]
fn old_native_event_sequences_initialize_the_saved_cursor_once_on_device_resume() {
    let content = Content::load();
    let birthday = public_birthday(&content);
    let (departure_snapshot, departure, _) = isolated_departure(&content, true);
    for (snapshot, mut ui) in [birthday, (departure_snapshot, departure)] {
        update_presentation(&content.scene(), &snapshot, &mut ui, 321);
        assert_eq!(front(&ui).unwrap().elapsed_ms, 321);
        let mut encoded = serde_json::to_value(&ui).unwrap();
        encoded["runtime"]["sequence"]["cues"][0]
            .as_object_mut()
            .unwrap()
            .remove("audio");
        let mut restored: PresentationState = serde_json::from_value(encoded).unwrap();
        assert!(front(&restored).unwrap().audio.is_none());
        assert!(valid_sequence(&restored));
        restored.runtime.device_audio = true;
        update_presentation(&content.scene(), &snapshot, &mut restored, 0);
        assert_eq!(
            front(&restored)
                .unwrap()
                .audio
                .as_ref()
                .unwrap()
                .position_ms,
            321
        );
        update_presentation(&content.scene(), &snapshot, &mut restored, 400);
        let cue = front(&restored).unwrap();
        assert_eq!(cue.elapsed_ms, 721);
        assert_eq!(cue.audio.as_ref().unwrap().position_ms, 321);
        assert!(!cue.audio.as_ref().unwrap().finished);
        let (id, resource) = native_cue_audio_identity(cue).unwrap();
        let frame = compose(&content.scene(), &snapshot, &restored);
        let sound = frame.sounds.iter().find(|sound| sound.id == id).unwrap();
        assert_eq!(sound.resource_id, resource);
        assert_eq!(sound.position_ms, Some(321));
    }
}
