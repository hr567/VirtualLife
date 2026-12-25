//! Isolated audio ownership at the public `accept_response` presentation boundary.
//! These controlled careerChanged events are not a natural gameplay route.
//! The existing public career-select captures enter adulthood; that path does
//! not emit careerChanged, so it cannot stand in for a later career change.
//!
//! Existing VS disassembly anchors for 00419740: Play at 00419849, terminal
//! Stop at 00419CB9 and Release at 00419CDF. The routine does not wait for
//! audio completion. This suite does not lock the still-reviewed initial
//! picture/Play ordering or pretend to execute the original sound wrapper.
//! Cursor/finished assignments model device feedback; no AudioSink or epoch
//! filtering is exercised here. The visual contract remains 72 FLIC frames
//! and its existing final captured-map frame, independent of PCM progress.
use super::*;
use std::path::PathBuf;

struct Content {
    manifest: Value,
    maps: Value,
    rules: Value,
}

impl Content {
    fn load() -> Self {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |path: &str| {
            serde_json::from_slice(&virtual_life_integration::read(root.join(path)).unwrap())
                .unwrap()
        };
        Self {
            manifest: read("assets/manifest.json"),
            maps: read("assets/catalog/maps.json"),
            rules: read("assets/catalog/rules.json"),
        }
    }

    fn scene(&self) -> SceneContent<'_> {
        SceneContent {
            manifest: &self.manifest,
            maps: &self.maps,
            rules: &self.rules,
        }
    }

    fn compose(&self, snapshot: &Value, ui: &PresentationState) -> SceneFrame {
        compose(&self.scene(), snapshot, ui)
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

fn voice(frame: &SceneFrame) -> Option<&SceneSound> {
    let mut sounds = frame
        .sounds
        .iter()
        .filter(|sound| sound.id == "career-transformation");
    let first = sounds.next();
    assert!(sounds.next().is_none(), "the transformation owns one voice");
    first
}

fn transformation(content: &Content, device: bool) -> (Value, PresentationState) {
    let before = json!({
        "revision":42,"lastSeq":42,"phase":"playing","mapId":"social","tileId":97,
        "mapFacing":0,"player":{"name":"声音边界","sex":"female"},
        "life":{"stage":6,"profession":4,"professionLevel":1,"lifeLevel":1,"traveling":false},
        "stats":{"hp":100,"maxHp":100,"money":9000,"experience":140},
        "spirits":{"active":-1,"positions":[]},"pending":null,"scene":null
    });
    let mut after = before.clone();
    after["revision"] = json!(43);
    after["lastSeq"] = json!(43);
    after["life"]["profession"] = json!(10);
    let event = json!({
        "type":"careerChanged","career":10,"beforeCareer":4,"afterCareer":10,
        "beforeContext":before,"afterContext":after
    });
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    ui.runtime.device_audio = device;
    accept_response(&content.scene(), &before, &after, &[event], &mut ui);
    let cue = front(&ui).expect("careerChanged must enter the real presentation queue");
    assert_eq!(cue.kind, "career-transformation");
    eprintln!(
        "career first observation: started={}, frame={}, elapsed_ms={}",
        cue.started, cue.frame, cue.elapsed_ms
    );
    // Do not reset the queue's started/frame fields or require an invented
    // blank first frame. Audio expectations below start after its real update.
    if !cue.started {
        update_presentation(&content.scene(), &after, &mut ui, 0);
    }
    assert!(valid_sequence(&ui));
    (after, ui)
}

fn round_trip(ui: &PresentationState, device: bool) -> PresentationState {
    let encoded = serde_json::to_value(ui).unwrap();
    assert!(encoded["runtime"].get("device_audio").is_none());
    assert!(encoded["runtime"].get("audio_disabled").is_none());
    let mut restored: PresentationState = serde_json::from_value(encoded).unwrap();
    assert!(valid_sequence(&restored));
    assert!(!restored.runtime.device_audio && !restored.runtime.audio_disabled);
    restored.runtime.device_audio = device;
    restored
}

#[test]
fn career_audio_pending_and_suspended_devices_keep_their_cursor_while_visual_frames_advance() {
    let content = Content::load();
    let (snapshot, mut ui) = transformation(&content, true);
    let serial = front(&ui).unwrap().serial;
    assert_eq!(
        native_cue_audio_identity(front(&ui).unwrap()),
        Some(("career-transformation", "install/wav/yy12.wav"))
    );
    for dt in [0, 700, 9000] {
        let previous = front(&ui).unwrap().frame;
        update_presentation(&content.scene(), &snapshot, &mut ui, dt);
        let cue = front(&ui).unwrap();
        assert_eq!(
            cue.frame,
            previous + 1,
            "one original visual iteration, without catch-up"
        );
        let audio = cue
            .audio
            .as_ref()
            .expect("a pending device needs a saved zero cursor");
        assert_eq!(
            audio.position_ms, 0,
            "missing sink feedback does not spend PCM time"
        );
        assert!(!audio.finished, "a missing sink is not a completed buffer");
        let frame = content.compose(&snapshot, &ui);
        let sound = voice(&frame).unwrap();
        assert_eq!(sound.position_ms, Some(0));
        assert_eq!(sound.restart_serial, serial);
        assert!(sound.preserve_cursor && !sound.looped);
    }
    front_mut(&mut ui).audio = Some(NativeCueAudio {
        position_ms: 51,
        finished: false,
    });
    for dt in [0, 777] {
        update_presentation(&content.scene(), &snapshot, &mut ui, dt);
        let frame = content.compose(&snapshot, &ui);
        assert_eq!(
            voice(&frame).unwrap().position_ms,
            Some(51),
            "a suspended device keeps its last reported cursor"
        );
        assert!(voice(&frame).unwrap().preserve_cursor);
    }
}

#[test]
fn career_audio_restore_uses_the_saved_cursor_on_its_first_draw() {
    let content = Content::load();
    let (snapshot, mut ui) = transformation(&content, true);
    update_presentation(&content.scene(), &snapshot, &mut ui, 900);
    front_mut(&mut ui).audio = Some(NativeCueAudio {
        position_ms: 51,
        finished: false,
    });
    let serial = front(&ui).unwrap().serial;
    let mut restored = round_trip(&ui, true);
    let saved = serde_json::to_value(&restored).unwrap();
    for _ in 0..2 {
        let frame = content.compose(&snapshot, &restored);
        let sound = voice(&frame).unwrap();
        assert_eq!(sound.position_ms, Some(51));
        assert_eq!(sound.restart_serial, serial);
        assert!(sound.preserve_cursor);
        assert_eq!(
            serde_json::to_value(&restored).unwrap(),
            saved,
            "restored first draws do not invent device feedback"
        );
    }
    update_presentation(&content.scene(), &snapshot, &mut restored, 1200);
    let frame = content.compose(&snapshot, &restored);
    assert_eq!(voice(&frame).unwrap().position_ms, Some(51));
    assert_eq!(
        front(&restored)
            .unwrap()
            .audio
            .as_ref()
            .unwrap()
            .position_ms,
        51
    );
}

#[test]
fn career_audio_completed_buffers_do_not_requeue_on_restore_or_later_frames() {
    let content = Content::load();
    let (snapshot, mut ui) = transformation(&content, true);
    // Completion is authoritative even if a coarse device observation leaves
    // the stored cursor below the exact WAV duration.
    front_mut(&mut ui).audio = Some(NativeCueAudio {
        position_ms: 51,
        finished: true,
    });
    let mut restored = round_trip(&ui, true);
    for dt in [None, Some(0), Some(5000)] {
        if let Some(dt) = dt {
            let previous = front(&restored).unwrap().frame;
            update_presentation(&content.scene(), &snapshot, &mut restored, dt);
            assert_eq!(
                front(&restored).unwrap().frame,
                previous + 1,
                "completed audio must not complete the animation"
            );
        }
        assert!(voice(&content.compose(&snapshot, &restored)).is_none());
        assert!(front(&restored).unwrap().audio.as_ref().unwrap().finished);
    }
}

#[test]
fn career_audio_old_sequences_initialize_from_the_saved_offset_before_the_incoming_delta() {
    let content = Content::load();
    let (snapshot, mut ui) = transformation(&content, false);
    for dt in [317, 271] {
        update_presentation(&content.scene(), &snapshot, &mut ui, dt);
    }
    let saved_offset = front(&ui).unwrap().elapsed_ms;
    assert_eq!(saved_offset, 588);
    let mut encoded = serde_json::to_value(&ui).unwrap();
    encoded["runtime"]["sequence"]["cues"][0]
        .as_object_mut()
        .unwrap()
        .remove("audio");
    let mut restored: PresentationState = serde_json::from_value(encoded).unwrap();
    restored.runtime.device_audio = true;
    assert!(valid_sequence(&restored));
    let first = content.compose(&snapshot, &restored);
    assert_eq!(
        voice(&first).unwrap().position_ms,
        Some(saved_offset),
        "old saves have only the legacy elapsed offset on their first draw"
    );
    update_presentation(&content.scene(), &snapshot, &mut restored, 1000);
    let cue = front(&restored).unwrap();
    assert_eq!(cue.elapsed_ms, saved_offset + 1000);
    let audio = cue
        .audio
        .as_ref()
        .expect("legacy device ownership initializes once");
    assert_eq!(
        audio.position_ms, saved_offset,
        "the interval before the new device exists is not an observed PCM advance"
    );
    assert!(!audio.finished);
    assert_eq!(
        voice(&content.compose(&snapshot, &restored))
            .unwrap()
            .position_ms,
        Some(saved_offset)
    );
    update_presentation(&content.scene(), &snapshot, &mut restored, 1500);
    assert_eq!(
        front(&restored)
            .unwrap()
            .audio
            .as_ref()
            .unwrap()
            .position_ms,
        saved_offset
    );
}

#[test]
fn career_audio_no_device_keeps_the_deterministic_elapsed_model() {
    let content = Content::load();
    let (snapshot, mut ui) = transformation(&content, false);
    let mut restored = round_trip(&ui, false);
    for dt in [0, 500, 7000] {
        let previous = front(&ui).unwrap().frame;
        update_presentation(&content.scene(), &snapshot, &mut ui, dt);
        update_presentation(&content.scene(), &snapshot, &mut restored, dt);
        let cue = front(&ui).unwrap();
        assert_eq!(cue.frame, previous + 1);
        assert!(
            cue.audio.is_none(),
            "model mode does not manufacture device feedback"
        );
        let expected = content.compose(&snapshot, &ui);
        let actual = content.compose(&snapshot, &restored);
        assert_eq!(voice(&expected).unwrap().position_ms, Some(cue.elapsed_ms));
        assert_eq!(
            voice(&actual).unwrap().position_ms,
            voice(&expected).unwrap().position_ms
        );
        assert_eq!(front(&restored).unwrap().frame, cue.frame);
    }
}

#[test]
fn career_audio_model_restore_ignores_saved_device_feedback() {
    let content = Content::load();
    for finished in [false, true] {
        let (snapshot, mut ui) = transformation(&content, true);
        update_presentation(&content.scene(), &snapshot, &mut ui, 900);
        front_mut(&mut ui).audio = Some(NativeCueAudio {
            position_ms: 51,
            finished,
        });
        let mut restored = round_trip(&ui, false);
        for dt in [None, Some(17)] {
            if let Some(dt) = dt {
                update_presentation(&content.scene(), &snapshot, &mut restored, dt);
            }
            let frame = content.compose(&snapshot, &restored);
            let sound = voice(&frame).expect("model mode does not consume device completion");
            assert_eq!(
                sound.position_ms,
                Some(front(&restored).unwrap().elapsed_ms)
            );
            assert!(!sound.preserve_cursor);
        }
    }
}

#[test]
fn career_audio_animation_ends_without_waiting_for_pcm_in_every_device_mode() {
    let content = Content::load();
    for mode in ["pending", "finished", "model", "disabled"] {
        let device = mode == "pending" || mode == "finished";
        let (snapshot, mut ui) = transformation(&content, device);
        ui.runtime.audio_disabled = mode == "disabled";
        if mode == "finished" {
            front_mut(&mut ui).audio = Some(NativeCueAudio {
                position_ms: 51,
                finished: true,
            });
        }
        let mut updates = 0;
        while front(&ui).unwrap().frame < 73 {
            update_presentation(&content.scene(), &snapshot, &mut ui, 0);
            updates += 1;
            assert!(
                updates <= 74,
                "{mode}: audio must not stall a visual iteration"
            );
        }
        let final_frame = content.compose(&snapshot, &ui);
        assert!(
            final_frame.controls.is_empty(),
            "the transformation has no input wait"
        );
        assert!(
            !final_frame
                .sprites
                .iter()
                .any(|sprite| sprite.id == "career-transformation"),
            "the existing final captured map follows the 72 FLIC pictures"
        );
        if mode == "finished" {
            assert!(voice(&final_frame).is_none());
        } else {
            assert!(
                voice(&final_frame).is_some(),
                "unfinished sound belongs to the terminal frame"
            );
        }
        update_presentation(&content.scene(), &snapshot, &mut ui, 0);
        assert!(
            front(&ui).is_none(),
            "{mode}: neither PCM completion nor elapsed time gates Stop"
        );
        assert!(voice(&content.compose(&snapshot, &ui)).is_none());
    }
}
