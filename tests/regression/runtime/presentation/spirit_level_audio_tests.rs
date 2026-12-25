//! Isolated presentation boundaries derived from the four original x86 cases.
//! Inputs select those cases; they are not natural gameplay-route evidence.
//! Cursor/finished writes model feedback. Real sinks are tested separately.
use super::*;
use std::{collections::VecDeque, path::PathBuf};

struct Content {
    manifest: Value,
    maps: Value,
    rules: Value,
    native: Value,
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
            native: read("tests/fixtures/original-spirit-level-audio.json"),
        }
    }
    fn scene(&self) -> SceneContent<'_> {
        SceneContent {
            manifest: &self.manifest,
            maps: &self.maps,
            rules: &self.rules,
        }
    }
    fn case(&self, name: &str) -> &Value {
        self.native["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["case"]["name"] == name)
            .unwrap()
    }
}
fn snapshot(spirit: i32) -> Value {
    json!({"revision":42,"lastSeq":42,"phase":"playing","mapId":"lost","tileId":42,"mapFacing":0,
        "player":{"sex":"male"},"life":{"stage":5,"profession":-1,"lifeLevel":2,"traveling":false},
        "stats":{"experience":202,"maxHp":112},"spirits":{"active":spirit,"positions":[]},
        "pending":{"kind":"choice","spirit":spirit,"options":[{"index":0,"text":"继续"}]}})
}
fn queued(c: &Content, snapshot: &Value, effect: Value, device: bool) -> PresentationState {
    let mut cues = native_map_events::cues(&c.scene(), snapshot, snapshot, &effect);
    assert_eq!(cues.len(), 1);
    cues[0].serial = 42777;
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    ui.runtime.device_audio = device;
    ui.runtime.sequence = Some(NativeSequence {
        snapshot: snapshot.clone(),
        cues: VecDeque::from(cues),
    });
    ui
}
fn front(ui: &PresentationState) -> &NativeCue {
    ui.runtime.sequence.as_ref().unwrap().cues.front().unwrap()
}
fn sounds(c: &Content, snapshot: &Value, ui: &PresentationState) -> Vec<SceneSound> {
    compose(&c.scene(), snapshot, ui)
        .sounds
        .into_iter()
        .filter(|sound| sound.id.starts_with("spirit-") || sound.id == "level-change")
        .collect()
}
fn to_description(c: &Content, snapshot: &Value, ui: &mut PresentationState) {
    for _ in 0..300 {
        if !sequence_active(ui) {
            return;
        }
        update_presentation(&c.scene(), snapshot, ui, 50);
    }
    panic!("appearance did not hand off within its original frames");
}
fn roundtrip(ui: &PresentationState, device: bool) -> PresentationState {
    let mut restored: PresentationState =
        serde_json::from_str(&serde_json::to_string(ui).unwrap()).unwrap();
    assert!(valid_sequence(&restored));
    restored.runtime.device_audio = device;
    restored
}

#[test]
fn original_spirit_wrappers_keep_both_objects_until_the_final_help_or_description_boundary() {
    let c = Content::load();
    for (name, spirit, end) in [
        ("spirit1-immediate-enter", 1, 1376),
        ("spirit0-die-help", 0, 1576),
    ] {
        let row = c.case(name);
        let calls = row["calls"].as_array().unwrap();
        let top = calls
            .iter()
            .filter(|call| call["kind"] == "wrapperEntry" && call["parentWrapper"].is_null())
            .collect::<Vec<_>>();
        assert_eq!(
            top.iter()
                .map(|call| call["method"].as_str().unwrap())
                .collect::<Vec<_>>(),
            [
                "Constructor",
                "Load",
                "Constructor",
                "Load",
                "Play",
                "Play",
                "Stop",
                "Stop",
                "Release",
                "Release"
            ]
        );
        assert_ne!(top[0]["object"], top[2]["object"]);
        assert_eq!(top[4]["at"], 0);
        assert_eq!(top[5]["at"], 1360);
        for call in &top[6..] {
            assert_eq!(call["at"], end);
        }
        assert_eq!(top[6]["object"], top[0]["object"]);
        assert_eq!(top[8]["object"], top[2]["object"]);
        assert!(!calls.iter().any(|call| call["method"] == "GetStatus"));
        let state = snapshot(spirit);
        let mut ui = queued(
            &c,
            &state,
            json!({"type":"spiritAttached","spiritId":spirit}),
            true,
        );
        update_presentation(&c.scene(), &state, &mut ui, 0);
        let identities = spirit_audio_identities(ui.runtime.spirit_audio.as_ref().unwrap());
        assert_eq!(
            identities[0],
            ("spirit-appearance", top[1]["resource"].as_str().unwrap())
        );
        assert_eq!(
            identities[1],
            ("spirit-description", top[3]["resource"].as_str().unwrap())
        );
        assert_eq!(
            sounds(&c, &state, &ui)[0].resource_id,
            top[1]["resource"].as_str().unwrap()
        );
        to_description(&c, &state, &mut ui);
        let playing = sounds(&c, &state, &ui);
        assert_eq!(playing.len(), 2);
        assert_eq!(playing[1].resource_id, top[3]["resource"].as_str().unwrap());
    }
}

#[test]
fn suspended_spirit_buffers_keep_independent_cursors_across_description_and_help() {
    let c = Content::load();
    let state = snapshot(0);
    let mut ui = queued(
        &c,
        &state,
        json!({"type":"spiritAttached","spiritId":0}),
        true,
    );
    update_presentation(&c.scene(), &state, &mut ui, 0);
    ui.runtime
        .spirit_audio
        .as_mut()
        .unwrap()
        .appearance
        .position_ms = 321;
    to_description(&c, &state, &mut ui);
    let audio = ui.runtime.spirit_audio.as_mut().unwrap();
    assert_eq!(audio.appearance.position_ms, 321);
    assert_eq!(audio.description.as_ref().unwrap().position_ms, 0);
    audio.description.as_mut().unwrap().position_ms = 123;
    update_presentation(&c.scene(), &state, &mut ui, 20_000);
    let playing = sounds(&c, &state, &ui);
    assert_eq!(
        playing
            .iter()
            .map(|sound| sound.position_ms)
            .collect::<Vec<_>>(),
        [Some(321), Some(123)]
    );
    assert!(
        playing
            .iter()
            .all(|sound| sound.preserve_cursor && sound.restart_serial == 42)
    );
    let restored = roundtrip(&ui, true);
    assert_eq!(
        sounds(&c, &state, &restored)
            .iter()
            .map(|sound| sound.position_ms)
            .collect::<Vec<_>>(),
        [Some(321), Some(123)]
    );
    let mut next = state.clone();
    next["revision"] = json!(43);
    next["pending"] = Value::Null;
    let cue = native_map_events::cues(
        &c.scene(),
        &state,
        &next,
        &json!({"type":"spiritEncounterFinished","spiritId":0}),
    )
    .pop()
    .unwrap();
    ui.runtime.sequence = Some(NativeSequence {
        snapshot: next.clone(),
        cues: VecDeque::from([cue]),
    });
    update_presentation(&c.scene(), &next, &mut ui, 0);
    // Native map-only Flip before help0 has no intervening Sleep.
    update_presentation(&c.scene(), &next, &mut ui, 0);
    for _ in 0..10 {
        update_presentation(&c.scene(), &next, &mut ui, 10);
    }
    assert_eq!(front(&ui).frame, 11);
    assert_eq!(sounds(&c, &next, &ui).len(), 2);
    update_presentation(&c.scene(), &next, &mut ui, 99);
    assert_eq!(sounds(&c, &next, &ui).len(), 2);
    update_presentation(&c.scene(), &next, &mut ui, 1);
    assert!(ui.runtime.spirit_audio.is_none());
    assert!(sounds(&c, &next, &ui).is_empty());
}

#[test]
fn finished_spirit_voice_is_not_recreated_on_handoff_or_first_restored_draw() {
    let c = Content::load();
    let state = snapshot(1);
    let mut ui = queued(
        &c,
        &state,
        json!({"type":"spiritAttached","spiritId":1}),
        true,
    );
    update_presentation(&c.scene(), &state, &mut ui, 0);
    ui.runtime
        .spirit_audio
        .as_mut()
        .unwrap()
        .appearance
        .finished = true;
    to_description(&c, &state, &mut ui);
    assert_eq!(
        sounds(&c, &state, &ui)
            .iter()
            .map(|sound| sound.id.as_str())
            .collect::<Vec<_>>(),
        ["spirit-description"]
    );
    ui.runtime
        .spirit_audio
        .as_mut()
        .unwrap()
        .description
        .as_mut()
        .unwrap()
        .finished = true;
    assert!(sounds(&c, &state, &roundtrip(&ui, true)).is_empty());
    update_presentation(&c.scene(), &state, &mut ui, 10_000);
    assert!(sounds(&c, &state, &ui).is_empty());
    let mut next = state.clone();
    next["revision"] = json!(43);
    next["pending"] = Value::Null;
    accept_response(
        &c.scene(),
        &state,
        &next,
        &[json!({"type":"spiritEncounterFinished","spiritId":1})],
        &mut ui,
    );
    assert!(ui.runtime.spirit_audio.is_none());
}

#[test]
fn no_device_spirit_model_starts_description_at_zero_and_does_not_replay_completed_audio() {
    let c = Content::load();
    let state = snapshot(1);
    let mut ui = queued(
        &c,
        &state,
        json!({"type":"spiritAttached","spiritId":1}),
        false,
    );
    update_presentation(&c.scene(), &state, &mut ui, 0);
    to_description(&c, &state, &mut ui);
    let audio = ui.runtime.spirit_audio.as_ref().unwrap();
    assert!(audio.appearance.position_ms > 0);
    assert_eq!(audio.description.as_ref().unwrap().position_ms, 0);
    update_presentation(&c.scene(), &state, &mut ui, 100);
    assert_eq!(
        ui.runtime
            .spirit_audio
            .as_ref()
            .unwrap()
            .description
            .as_ref()
            .unwrap()
            .position_ms,
        100
    );
    update_presentation(&c.scene(), &state, &mut ui, 30_000);
    assert!(sounds(&c, &state, &ui).is_empty());
    assert!(sounds(&c, &state, &roundtrip(&ui, false)).is_empty());
}

#[test]
fn original_level_strict_timeout_keeps_a_suspended_cursor_then_releases_it() {
    let c = Content::load();
    let mut state = snapshot(1);
    state["pending"] = Value::Null;
    let native = c.case("level0-strict-timeout");
    let calls = native["calls"].as_array().unwrap();
    let terminal = calls
        .iter()
        .find(|call| {
            call["kind"] == "wrapperEntry"
                && call["method"] == "Stop"
                && call["parentWrapper"].is_null()
        })
        .unwrap();
    assert_eq!(terminal["at"], 6141);
    let mut ui = queued(
        &c,
        &state,
        json!({"type":"experienceLevelChanged","beforeLevel":1,"afterLevel":2}),
        true,
    );
    update_presentation(&c.scene(), &state, &mut ui, 0);
    for _ in 0..24 {
        let dt = if front(&ui).frame == 9 { 0 } else { 10 };
        update_presentation(&c.scene(), &state, &mut ui, dt);
    }
    assert_eq!(front(&ui).frame, 24);
    update_presentation(&c.scene(), &state, &mut ui, 1000);
    assert_eq!(front(&ui).frame, 25);
    for dt in [4999, 1] {
        update_presentation(&c.scene(), &state, &mut ui, dt);
        let sound = &sounds(&c, &state, &ui)[0];
        assert_eq!(sound.id, "level-change");
        assert_eq!(sound.position_ms, Some(0));
        assert!(sound.preserve_cursor);
    }
    update_presentation(&c.scene(), &state, &mut ui, 1);
    assert!(!sequence_active(&ui));
    assert!(sounds(&c, &state, &ui).is_empty());
}

#[test]
fn level_cursor_and_finished_state_survive_restore_and_input_closes_before_timeout() {
    let c = Content::load();
    let mut state = snapshot(1);
    state["pending"] = Value::Null;
    let native = c.case("level1-early-enter");
    assert!(
        native["calls"]
            .as_array()
            .unwrap()
            .iter()
            .any(|call| call["kind"] == "COM" && call["method"] == "Release" && call["at"] == 1141)
    );
    let mut ui = queued(
        &c,
        &state,
        json!({"type":"experienceLevelChanged","beforeLevel":2,"afterLevel":1}),
        true,
    );
    update_presentation(&c.scene(), &state, &mut ui, 0);
    ui.runtime.sequence.as_mut().unwrap().cues[0]
        .audio
        .as_mut()
        .unwrap()
        .position_ms = 456;
    let restored = roundtrip(&ui, true);
    assert_eq!(sounds(&c, &state, &restored)[0].position_ms, Some(456));
    ui.runtime.sequence.as_mut().unwrap().cues[0]
        .audio
        .as_mut()
        .unwrap()
        .finished = true;
    assert!(sounds(&c, &state, &roundtrip(&ui, true)).is_empty());
    for _ in 0..24 {
        let dt = if front(&ui).frame == 9 { 0 } else { 10 };
        update_presentation(&c.scene(), &state, &mut ui, dt);
    }
    update_presentation(&c.scene(), &state, &mut ui, 1000);
    let frame = compose(&c.scene(), &state, &ui);
    assert!(frame.controls.iter().any(|control| control.id == "level-continue" && control.keys.contains(&"Enter".into())));
    advance_sequence(&mut ui);
    assert!(!sequence_active(&ui));
    assert!(sounds(&c, &state, &ui).is_empty());
}

#[test]
fn saved_spirit_state_rejects_invalid_catalog_indices_and_extreme_cursors() {
    let c = Content::load();
    let state = snapshot(1);
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    update_presentation(&c.scene(), &state, &mut ui, 0);
    let audio = ui.runtime.spirit_audio.clone().unwrap();
    ui.runtime.spirit_audio.as_mut().unwrap().attachment_index = usize::MAX;
    assert!(!valid_sequence(&ui));
    ui.runtime.spirit_audio = Some(audio.clone());
    ui.runtime
        .spirit_audio
        .as_mut()
        .unwrap()
        .appearance
        .position_ms = 604_800_001;
    assert!(!valid_sequence(&ui));
    ui.runtime.spirit_audio = Some(audio);
    ui.runtime
        .spirit_audio
        .as_mut()
        .unwrap()
        .description
        .as_mut()
        .unwrap()
        .position_ms = 604_800_001;
    assert!(!valid_sequence(&ui));
}

#[test]
fn legacy_spirit_description_without_cursors_retains_explicit_zero_position_fallback() {
    let c = Content::load();
    let state = snapshot(2);
    let ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    let original = serde_json::to_string(&ui).unwrap();
    assert!(!original.contains("spirit_audio"));
    let restored = roundtrip(&ui, true);
    let playing = sounds(&c, &state, &restored);
    assert_eq!(playing.len(), 2);
    assert!(
        playing
            .iter()
            .all(|sound| sound.position_ms == Some(0) && sound.preserve_cursor)
    );
}
