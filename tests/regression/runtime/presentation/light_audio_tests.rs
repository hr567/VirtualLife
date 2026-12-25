//! Light Play/Stop ownership without changing the original visual clock.
//! Entry starts with an actual NewGame response. Departure below is explicitly
//! an isolated presentation-boundary mapDeparture input, not a gameplay route.
//! Cursor/finished assignments stand for already observed device feedback;
//! these tests do not instantiate AudioSink or prove epoch filtering.
//!
//! Original anchors: enter Play 0041A0E2, final map/Sleep(100)/Stop
//! 0041A1EB..0041A1FA; leave Play 0041A39B, Stop 0041A465 without a final
//! sleep. Both original FLIC resources contain 32 frames. Neither routine
//! waits for sound completion or accepts an input to end the light sequence.
use super::*;
use std::path::PathBuf;
use virtual_life_core::{GameCommand, GameSession};

struct Content {
    manifest: Value,
    catalog: Value,
    shell: Value,
    original_light: Value,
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
        let content = Self {
            manifest: read("assets/manifest.json"),
            shell: read("assets/catalog/native-shell.json"),
            catalog,
            original_light: read("tests/fixtures/original-light-audio.json"),
        };
        for kind in ["light-enter", "light-leave"] {
            content.assert_original_calls(kind);
        }
        content
    }

    fn scene(&self) -> SceneContent<'_> {
        SceneContent {
            manifest: &self.manifest,
            maps: &self.catalog,
            rules: &self.catalog["rules"],
        }
    }

    fn compose(&self, snapshot: &Value, ui: &PresentationState) -> SceneFrame {
        let frame = compose(&self.scene(), snapshot, ui);
        if let Some(cue) =
            front(ui).filter(|cue| matches!(cue.kind.as_str(), "light-enter" | "light-leave"))
        {
            self.assert_original_frame(&cue.kind, cue.frame, &frame);
        }
        frame
    }

    fn columns(&self, kind: &str) -> u32 {
        let key = if kind == "light-enter" {
            "enter"
        } else {
            "leave"
        };
        let art = &self.shell["light"][key];
        let frames = art["frameCount"].as_u64().unwrap() as u32;
        assert_eq!(frames, 32, "original light01/light02 FLIC frame count");
        assert_eq!(
            self.scene().media(art["resource"].as_str().unwrap())["frameCount"],
            frames,
        );
        let original_columns = self.original(kind)["frames"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|frame| frame["layers"].as_array().unwrap())
            .filter(|layer| layer["resource"] == art["resource"])
            .collect::<Vec<_>>();
        assert_eq!(original_columns.len(), frames as usize);
        for (index, column) in original_columns.iter().enumerate() {
            assert_eq!(column["frame"], index);
        }
        frames
    }

    fn original(&self, kind: &str) -> &Value {
        let mode = match kind {
            "light-enter" => "enter",
            "light-leave" => "leave",
            _ => panic!("not light"),
        };
        self.original_light["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["mode"] == mode)
            .unwrap()
    }

    fn assert_original_calls(&self, kind: &str) {
        let case = self.original(kind);
        let calls = case["calls"].as_array().unwrap();
        let frames = case["frames"].as_array().unwrap();
        let wrappers = calls
            .iter()
            .filter(|call| call["kind"] == "wrapper")
            .collect::<Vec<_>>();
        assert_eq!(
            wrappers
                .iter()
                .map(|call| call["method"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["Constructor", "Load", "Play", "Stop", "Stop"]
        );
        assert_eq!(wrappers[1]["resource"], self.sound());
        let play = wrappers[2];
        let stop_before_play = wrappers[3];
        let terminal_stop = wrappers[4];
        let enter = kind == "light-enter";
        assert_eq!(
            play["nativeCallSite"],
            if enter { 0x0041_a0e2 } else { 0x0041_a39b }
        );
        assert_eq!(
            play["submittedFrames"], 1,
            "native Play follows the initial picture"
        );
        assert_eq!(play["loopFlag"], 0);
        assert_eq!(
            stop_before_play["nativeCallSite"], 0x0045_a397,
            "the first Stop is inside Play, not the light's terminal boundary"
        );
        assert_eq!(
            terminal_stop["nativeCallSite"],
            if enter { 0x0041_a1fa } else { 0x0041_a465 }
        );
        assert_eq!(terminal_stop["submittedFrames"], frames.len());
        assert_eq!(frames.len(), if enter { 34 } else { 33 });
        assert_eq!(play["object"], terminal_stop["object"]);
        assert_eq!(play["buffer"], terminal_stop["buffer"]);

        let submissions = calls
            .iter()
            .filter(|call| call["kind"] == "controlledSubmit")
            .collect::<Vec<_>>();
        assert_eq!(submissions.len(), frames.len());
        for (index, submission) in submissions.iter().enumerate() {
            assert_eq!(submission["frameIndex"], index);
            assert_eq!(submission["submittedFrames"], index + 1);
            assert_eq!(frames[index]["index"], index);
        }
        let call_index = |call: &Value| call["index"].as_u64().unwrap();
        assert!(call_index(submissions[0]) < call_index(play));
        assert!(call_index(play) < call_index(submissions[1]));
        let final_submission = *submissions.last().unwrap();
        assert!(call_index(final_submission) < call_index(terminal_stop));

        let device = calls
            .iter()
            .filter(|call| call["kind"] == "controlledCOM")
            .collect::<Vec<_>>();
        assert_eq!(
            device
                .iter()
                .map(|call| call["method"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["Stop", "Play", "Stop"]
        );
        assert_eq!(device[0]["slot"], 18);
        assert_eq!(device[1]["slot"], 12);
        assert_eq!(device[1]["arguments"], json!([0, 0, 0]));
        assert_eq!(device[2]["slot"], 18);
        assert!(call_index(stop_before_play) < call_index(device[0]));
        assert!(call_index(device[0]) < call_index(device[1]));
        assert!(call_index(terminal_stop) < call_index(device[2]));
        assert!(calls.iter().all(|call| call["method"] != "GetStatus"));

        let sleeps = calls
            .iter()
            .filter(|call| call["kind"] == "Sleep")
            .collect::<Vec<_>>();
        if enter {
            assert_eq!(sleeps.len(), 1);
            assert_eq!(sleeps[0]["delayMs"], 100);
            assert_eq!(sleeps[0]["submittedFrames"], frames.len());
            assert!(call_index(final_submission) < call_index(sleeps[0]));
            assert!(call_index(sleeps[0]) < call_index(terminal_stop));
            assert_eq!(terminal_stop["atMs"], 100);
        } else {
            assert!(sleeps.is_empty());
            assert_eq!(call_index(terminal_stop), call_index(final_submission) + 1);
            assert_eq!(terminal_stop["atMs"], 0);
        }
        // These are controlled submission and explicit Sleep boundaries only;
        // the native fixture does not measure render cost or PCM duration.
    }

    fn assert_original_frame(&self, kind: &str, index: u32, actual: &SceneFrame) {
        let expected = &self.original(kind)["frames"][index as usize];
        let layers = expected["layers"].as_array().unwrap();
        let key = if kind == "light-enter" {
            "enter"
        } else {
            "leave"
        };
        let light_resource = &self.shell["light"][key]["resource"];
        let light = layers
            .iter()
            .find(|layer| layer["resource"] == *light_resource);
        let column = actual
            .sprites
            .iter()
            .find(|sprite| sprite.id == "map-light-column");
        assert_eq!(
            column.is_some(),
            light.is_some(),
            "{kind} native frame {index}"
        );
        if let (Some(column), Some(light)) = (column, light) {
            assert_eq!(column.resource_id, light["resource"].as_str().unwrap());
            assert_eq!(column.frame as u64, light["frame"].as_u64().unwrap());
            assert_eq!(i64::from(column.x), light["x"].as_i64().unwrap());
            assert_eq!(i64::from(column.y), light["y"].as_i64().unwrap());
        }
        let actor = layers
            .iter()
            .find(|layer| layer["resource"] != *light_resource);
        let player = actual
            .sprites
            .iter()
            .find(|sprite| sprite.id == "map-player");
        assert_eq!(
            player.is_some(),
            actor.is_some(),
            "{kind} native frame {index}"
        );
        if let (Some(player), Some(actor)) = (player, actor) {
            // Native preloads a controlled actor. Compare the routine's
            // position, without claiming public character selection parity.
            assert_eq!(i64::from(player.x), actor["x"].as_i64().unwrap());
            assert_eq!(i64::from(player.y), actor["y"].as_i64().unwrap());
        }
    }

    fn sound(&self) -> &str {
        let resource = self.shell["light"]["sound"].as_str().unwrap();
        assert_eq!(resource, "install/wav/light.wav");
        resource
    }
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

fn light_sound(frame: &SceneFrame) -> Option<&SceneSound> {
    let mut matching = frame.sounds.iter().filter(|sound| sound.id == "map-light");
    let first = matching.next();
    assert!(
        matching.next().is_none(),
        "one Play owns one light declaration"
    );
    first
}

fn light(content: &Content, kind: &str, device: bool) -> (Value, PresentationState) {
    let mut session = GameSession::from_content(content.catalog.clone()).unwrap();
    let previous = json!(session.snapshot());
    let response = session.send(GameCommand::NewGame {
        seq: 0,
        seed: 1,
        length_preset: None,
        profile: serde_json::from_value(json!({
            "name":"光柱边界", "sex":"male", "birthMonth":1,
            "birthDay":1, "bloodType":"A"
        }))
        .unwrap(),
    });
    assert!(response.ok, "public NewGame: {:?}", response.error);
    let snapshot = json!(response.snapshot);
    let events = response
        .events
        .iter()
        .map(|event| json!(event))
        .collect::<Vec<_>>();
    assert!(events.iter().any(|event| event["type"] == "newGameStarted"));
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    ui.runtime.device_audio = device;
    if kind == "light-enter" {
        accept_response(&content.scene(), &previous, &snapshot, &events, &mut ui);
    } else {
        assert_eq!(kind, "light-leave");
        // The domain is not edited or advanced to manufacture a departure.
        // This isolated input tests the existing public presentation boundary.
        accept_response(
            &content.scene(),
            &snapshot,
            &snapshot,
            &[json!({"type":"mapDeparture", "context":snapshot})],
            &mut ui,
        );
    }
    let observed = front(&ui).unwrap();
    eprintln!(
        "{kind} first observation: started={}, frame={}, elapsed_ms={}",
        observed.started, observed.frame, observed.elapsed_ms,
    );
    assert_eq!(observed.kind, kind);
    assert_eq!(
        observed.frame, 0,
        "the initial background precedes native Play"
    );
    // A handoff is allowed to have started the cue already. Do not reset its
    // started/elapsed fields to manufacture the old test-helper precondition.
    if !observed.started {
        update_presentation(&content.scene(), &snapshot, &mut ui, 0);
    }
    assert_eq!(front(&ui).unwrap().frame, 0);
    assert!(light_sound(&content.compose(&snapshot, &ui)).is_none());
    (snapshot, ui)
}

fn first_column(content: &Content, snapshot: &Value, ui: &mut PresentationState) {
    // Intentionally separate the cue's initial picture from the Play point.
    // This makes elapsed_ms an incorrect initial PCM offset, observably.
    update_presentation(&content.scene(), snapshot, ui, 509);
    let cue = front(ui).unwrap();
    assert_eq!(cue.frame, 1);
    assert_eq!(cue.data["soundStartedMs"], cue.elapsed_ms);
    assert!(cue.elapsed_ms > 0);
    content.compose(snapshot, ui);
}

fn round_trip(ui: &PresentationState) -> PresentationState {
    let encoded = serde_json::to_value(ui).unwrap();
    assert!(encoded["runtime"].get("device_audio").is_none());
    assert!(encoded["runtime"].get("audio_disabled").is_none());
    let mut restored: PresentationState = serde_json::from_value(encoded).unwrap();
    assert!(!restored.runtime.device_audio && !restored.runtime.audio_disabled);
    assert!(valid_sequence(&restored));
    // Process binding, not a saved flag; this is not a native save-slot test.
    restored.runtime.device_audio = true;
    restored
}

fn to_frame(content: &Content, snapshot: &Value, ui: &mut PresentationState, target: u32) {
    for _ in 0..64 {
        let cue = front(ui).expect("light ended before the native visual boundary");
        content.compose(snapshot, ui);
        if cue.frame == target {
            return;
        }
        assert!(cue.frame < target);
        update_presentation(&content.scene(), snapshot, ui, 0);
    }
    panic!("light did not reach the native visual boundary");
}

#[test]
fn public_light_entry_requests_play_only_at_its_first_column_with_zero_pcm_offset() {
    let content = Content::load();
    let (snapshot, mut ui) = light(&content, "light-enter", true);
    let before = front(&ui).unwrap();
    assert_eq!(
        before.audio.as_ref().map(|audio| audio.position_ms),
        Some(0),
        "frame 0 prepares a pending cursor without requesting Play"
    );
    let serial = before.serial;
    first_column(&content, &snapshot, &mut ui);
    let frame = content.compose(&snapshot, &ui);
    let sound = light_sound(&frame).unwrap();
    assert_eq!(sound.resource_id, content.sound());
    assert_eq!(sound.restart_serial, serial);
    assert_eq!(
        sound.position_ms,
        Some(0),
        "native Play starts after the cue's first picture"
    );
    assert!(
        sound.preserve_cursor,
        "subsequent visual frames must not issue seeks"
    );
    assert!(!sound.looped);
    assert_eq!(
        frame
            .sprites
            .iter()
            .find(|sprite| sprite.id == "map-light-column")
            .unwrap()
            .frame,
        0
    );
}

#[test]
fn pending_light_devices_do_not_spend_pcm_time_or_reseek_when_visual_deltas_vary() {
    let content = Content::load();
    for kind in ["light-enter", "light-leave"] {
        let (snapshot, mut ui) = light(&content, kind, true);
        first_column(&content, &snapshot, &mut ui);
        let serial = front(&ui).unwrap().serial;
        for dt in [0, 300, 5000] {
            let previous_frame = front(&ui).unwrap().frame;
            update_presentation(&content.scene(), &snapshot, &mut ui, dt);
            let cue = front(&ui).unwrap();
            assert_eq!(
                cue.frame,
                previous_frame + 1,
                "one native submission per update; no catch-up"
            );
            assert_eq!(
                cue.audio.as_ref().unwrap().position_ms,
                0,
                "no sink feedback exists, even after game time exceeds light.wav"
            );
            assert!(!cue.audio.as_ref().unwrap().finished);
            let frame = content.compose(&snapshot, &ui);
            let sound = light_sound(&frame).unwrap();
            assert_eq!(sound.position_ms, Some(0));
            assert_eq!(sound.restart_serial, serial);
            assert!(sound.preserve_cursor);
        }
        assert!(front(&ui).unwrap().elapsed_ms > 3778);
        // A real device can then report a cursor unrelated to visual elapsed.
        front_mut(&mut ui).audio = Some(NativeCueAudio {
            position_ms: 321,
            finished: false,
        });
        update_presentation(&content.scene(), &snapshot, &mut ui, 777);
        let frame = content.compose(&snapshot, &ui);
        assert_eq!(light_sound(&frame).unwrap().position_ms, Some(321));
        assert_eq!(light_sound(&frame).unwrap().restart_serial, serial);
    }
}

#[test]
fn light_restore_uses_the_saved_device_cursor_before_any_presentation_update() {
    let content = Content::load();
    for kind in ["light-enter", "light-leave"] {
        let (snapshot, mut ui) = light(&content, kind, true);
        first_column(&content, &snapshot, &mut ui);
        update_presentation(&content.scene(), &snapshot, &mut ui, 700);
        front_mut(&mut ui).audio = Some(NativeCueAudio {
            position_ms: 321,
            finished: false,
        });
        let serial = front(&ui).unwrap().serial;
        let elapsed = front(&ui).unwrap().elapsed_ms;
        let mut restored = round_trip(&ui);
        for dt in [None, Some(0), Some(400)] {
            if let Some(dt) = dt {
                update_presentation(&content.scene(), &snapshot, &mut restored, dt);
            }
            let cue = front(&restored).unwrap();
            assert_eq!(cue.audio.as_ref().unwrap().position_ms, 321);
            let frame = content.compose(&snapshot, &restored);
            let sound = light_sound(&frame).unwrap();
            assert_eq!(sound.position_ms, Some(321));
            assert_eq!(sound.restart_serial, serial);
            assert!(sound.preserve_cursor);
        }
        assert_eq!(front(&restored).unwrap().elapsed_ms, elapsed + 400);
    }
}

#[test]
fn old_light_saves_acquire_the_relative_play_offset_once_and_keep_model_clocks() {
    let content = Content::load();
    for kind in ["light-enter", "light-leave"] {
        let (snapshot, mut ui) = light(&content, kind, false);
        first_column(&content, &snapshot, &mut ui);
        update_presentation(&content.scene(), &snapshot, &mut ui, 700);
        let elapsed = front(&ui).unwrap().elapsed_ms;
        let play_at = front(&ui).unwrap().data["soundStartedMs"].as_u64().unwrap();
        assert_eq!(elapsed - play_at, 700);
        assert!(play_at > 0, "legacy offset must not be cue elapsed");
        let mut encoded = serde_json::to_value(&ui).unwrap();
        encoded["runtime"]["sequence"]["cues"][0]
            .as_object_mut()
            .unwrap()
            .remove("audio");
        let mut device: PresentationState = serde_json::from_value(encoded.clone()).unwrap();
        let mut model: PresentationState = serde_json::from_value(encoded).unwrap();
        assert!(valid_sequence(&device) && valid_sequence(&model));
        device.runtime.device_audio = true;
        let frame = content.compose(&snapshot, &device);
        assert_eq!(
            light_sound(&frame).unwrap().position_ms,
            Some(700),
            "a legacy restore may compose before its migration update"
        );
        update_presentation(&content.scene(), &snapshot, &mut device, 0);
        update_presentation(&content.scene(), &snapshot, &mut model, 0);
        assert_eq!(
            front(&device).unwrap().audio.as_ref().unwrap().position_ms,
            700
        );
        for dt in [400, 777] {
            update_presentation(&content.scene(), &snapshot, &mut device, dt);
            update_presentation(&content.scene(), &snapshot, &mut model, dt);
            assert_eq!(front(&device).unwrap().frame, front(&model).unwrap().frame);
            assert_eq!(
                front(&device).unwrap().elapsed_ms,
                front(&model).unwrap().elapsed_ms
            );
            let real_frame = content.compose(&snapshot, &device);
            let model_frame = content.compose(&snapshot, &model);
            assert_eq!(light_sound(&real_frame).unwrap().position_ms, Some(700));
            assert_eq!(
                light_sound(&model_frame).unwrap().position_ms,
                Some(front(&model).unwrap().elapsed_ms - play_at)
            );
        }
    }
}

#[test]
fn completed_light_audio_does_not_revive_on_restore_or_advance_the_visual_sequence() {
    let content = Content::load();
    for kind in ["light-enter", "light-leave"] {
        let (snapshot, mut ui) = light(&content, kind, true);
        first_column(&content, &snapshot, &mut ui);
        front_mut(&mut ui).audio = Some(NativeCueAudio {
            position_ms: 321,
            finished: true,
        });
        let mut completed = round_trip(&ui);
        let mut unfinished = completed.clone();
        front_mut(&mut unfinished).audio.as_mut().unwrap().finished = false;
        let before = front(&completed).unwrap().frame;
        for _ in 0..2 {
            assert!(
                light_sound(&content.compose(&snapshot, &completed)).is_none(),
                "finished is authoritative even with a coarse cursor; do not requeue on restore"
            );
            assert!(light_sound(&content.compose(&snapshot, &unfinished)).is_some());
            assert_eq!(front(&completed).unwrap().frame, before);
        }
        update_presentation(&content.scene(), &snapshot, &mut completed, 5000);
        update_presentation(&content.scene(), &snapshot, &mut unfinished, 5000);
        assert_eq!(front(&completed).unwrap().frame, before + 1);
        assert_eq!(
            front(&completed).unwrap().frame,
            front(&unfinished).unwrap().frame
        );
        assert_eq!(
            front(&completed).unwrap().elapsed_ms,
            front(&unfinished).unwrap().elapsed_ms
        );
        assert!(front(&completed).unwrap().audio.as_ref().unwrap().finished);
        assert!(light_sound(&content.compose(&snapshot, &completed)).is_none());
    }
}

#[test]
fn light_stop_keeps_entry_final_100ms_and_exit_no_extra_wait_for_every_device_mode() {
    let content = Content::load();
    for kind in ["light-enter", "light-leave"] {
        let columns = content.columns(kind);
        for mode in ["model", "pending", "finished", "disabled"] {
            let (snapshot, mut ui) = light(&content, kind, mode == "pending" || mode == "finished");
            ui.runtime.audio_disabled = mode == "disabled";
            first_column(&content, &snapshot, &mut ui);
            if mode == "finished" {
                front_mut(&mut ui).audio = Some(NativeCueAudio {
                    position_ms: 321,
                    finished: true,
                });
            }
            to_frame(&content, &snapshot, &mut ui, columns);
            let final_column = content.compose(&snapshot, &ui);
            assert_eq!(
                final_column
                    .sprites
                    .iter()
                    .find(|sprite| sprite.id == "map-light-column")
                    .unwrap()
                    .frame,
                columns - 1
            );
            assert!(
                final_column.controls.is_empty(),
                "light is not an input wait"
            );
            if mode != "finished" {
                assert!(
                    light_sound(&final_column).is_some(),
                    "unfinished audio still belongs to the light"
                );
            }
            if kind == "light-enter" {
                update_presentation(&content.scene(), &snapshot, &mut ui, 0);
                assert_eq!(front(&ui).unwrap().frame, columns + 1);
                let held = content.compose(&snapshot, &ui);
                assert!(
                    !held
                        .sprites
                        .iter()
                        .any(|sprite| sprite.id == "map-light-column")
                );
                assert_eq!(
                    held.sprites
                        .iter()
                        .find(|sprite| sprite.id == "map-player")
                        .unwrap()
                        .y,
                    96
                );
                update_presentation(&content.scene(), &snapshot, &mut ui, 99);
                assert_eq!(
                    front(&ui).unwrap().frame,
                    columns + 1,
                    "enter keeps its original final Sleep(100)"
                );
                if mode != "finished" {
                    assert!(light_sound(&content.compose(&snapshot, &ui)).is_some());
                }
                update_presentation(&content.scene(), &snapshot, &mut ui, 1);
            } else {
                // Native 0041A465 follows the final column immediately; there
                // is no enter-style 100ms or device-empty wait on departure.
                update_presentation(&content.scene(), &snapshot, &mut ui, 0);
            }
            let next = (kind == "light-enter").then_some(super::native_interstitial::NEW_GAME_MAP);
            assert_eq!(
                front(&ui).map(|cue| cue.kind.as_str()),
                next,
                "{kind}/{mode}: audio must neither shorten nor extend the light"
            );
            assert!(light_sound(&content.compose(&snapshot, &ui)).is_none());
        }
    }
}
