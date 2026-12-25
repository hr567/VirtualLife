//! Submission boundaries from 0041ADB0/0041AA70, 004104E0/00424AE0 and
//! the retained spirit-0 catalog. The level catalog stubs the opening helper:
//! its extra full-panel Flip comes from disassembly, not a recorded GUI run.
//! These are controlled app-entry regressions, not natural route evidence.
use super::*;
use std::{collections::VecDeque, path::PathBuf, sync::OnceLock};

fn read(path: &str) -> Value {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    serde_json::from_slice(&virtual_life_integration::read(root.join(path)).unwrap()).unwrap()
}
fn content() -> SceneContent<'static> {
    static DATA: OnceLock<(Value, Value, Value)> = OnceLock::new();
    let (manifest, maps, rules) = DATA.get_or_init(|| {
        (
            read("assets/manifest.json"),
            read("assets/catalog/maps.json"),
            read("assets/catalog/rules.json"),
        )
    });
    SceneContent {
        manifest,
        maps,
        rules,
    }
}
fn native() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| read("assets/catalog/native-map-events.json"))
}
fn spirit_index() -> usize {
    native()["attach"]
        .as_array()
        .unwrap()
        .iter()
        .position(|row| {
            row["stage"] == 5 && row["sex"] == 0 && row["spirit"] == 0 && row["traveling"] == false
        })
        .unwrap()
}
fn snapshot() -> Value {
    json!({"revision":42,"lastSeq":42,"phase":"playing","mapId":"lost","tileId":42,"mapFacing":0,
        "player":{"name":"提交边界","sex":"male"},
        "life":{"stage":5,"profession":-1,"lifeLevel":2,"traveling":false},
        "stats":{"experience":202,"hp":112,"maxHp":112,"money":1234},
        "spirits":{"active":null,"positions":[]},"pending":null,"scene":null,
        "missionLetter":{"index":0,"text":"任务正文","remainingTurns":17}})
}
fn playing() -> PresentationState {
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    ui.runtime.frame_number = 40;
    ui.runtime.device_audio = true;
    ui
}
fn front(ui: &PresentationState) -> &NativeCue {
    ui.runtime.sequence.as_ref().unwrap().cues.front().unwrap()
}
fn draw(c: &SceneContent<'_>, state: &Value, ui: &PresentationState) -> SceneFrame {
    let saved = serde_json::to_value(ui).unwrap();
    let frame = compose(c, state, ui);
    assert_eq!(
        serde_json::to_value(ui).unwrap(),
        saved,
        "compose must remain read-only, including legacy projection"
    );
    frame
}
fn tick(c: &SceneContent<'_>, state: &Value, ui: &mut PresentationState, dt: u32) -> i32 {
    let before = n(&ui.profile, "/_fpsFrames");
    let time = ui.profile["_fpsTime"].as_u64().unwrap_or(0);
    update_presentation(c, state, ui, dt);
    // 00410030 increments the map counter even for consecutive same-clock
    // submits. Include its completed bucket when a long wait crosses 1000ms.
    let reset = time + u64::from(dt) >= 1000 && ui.profile["_fpsTime"] == 0;
    n(&ui.profile, "/_fpsFrames") + if reset { n(&ui.profile, "/_fps") } else { 0 } - before
}
fn visual(frame: &SceneFrame) -> Value {
    // The input wait restores the native input cursor. It is independent of
    // the retained front buffer; controls are asserted separately below.
    let sprites: Vec<_> = frame
        .sprites
        .iter()
        .filter(|sprite| sprite.id != "shell-cursor")
        .collect();
    json!({"sprites":sprites,"texts":frame.texts,"fills":frame.fills,
        "palette":frame.palette,"sections":frame.palette_sections,"rgba":frame.palette_rgba,
        "overrides":frame.palette_overrides,"scale":frame.color_scale,"transform":frame.transform,
        "video":frame.video,"summary":frame.summary})
}
fn map_display(ui: &PresentationState) -> Value {
    let mut map = serde_json::to_value(&ui.runtime.map).unwrap();
    map.as_object_mut().unwrap().remove("clock");
    map
}
fn sprite<'a>(frame: &'a SceneFrame, id: &str) -> &'a SceneSprite {
    let matching: Vec<_> = frame
        .sprites
        .iter()
        .filter(|sprite| sprite.id == id)
        .collect();
    assert_eq!(matching.len(), 1, "missing or duplicate {id}");
    matching[0]
}
fn overlay_ids(frame: &SceneFrame) -> Vec<&str> {
    frame
        .sprites
        .iter()
        .filter(|sprite| {
            sprite.id.starts_with("mission-")
                || sprite.id.starts_with("level-")
                || matches!(
                    sprite.id.as_str(),
                    "spirit-die-help" | "spirit-description" | "spirit-description-actor"
                )
        })
        .map(|sprite| sprite.id.as_str())
        .collect()
}
fn envelope(frame: &SceneFrame, opening: bool, index: u32) {
    assert_eq!(overlay_ids(frame), ["mission-envelope"]);
    let sprite = sprite(frame, "mission-envelope");
    assert_eq!(
        sprite.resource_id,
        if opening {
            "install/ani/letter.flc"
        } else {
            "install/ani/letter1.flc"
        }
    );
    assert_eq!((sprite.x, sprite.y, sprite.frame), (5, 405, index));
    assert_eq!((sprite.width, sprite.height), (Some(81), Some(67)));
    assert_eq!(sprite.transparent, Transparency::Index(1));
}
fn moving_paper(frame: &SceneFrame, opening: bool, k: i32) {
    // Integer recurrence and crop from the two original stationery loops.
    let (x, y, width, height) = if opening {
        (8 + 23 * k, 438 - 9 * k * (k + 1) / 2, 28 * k, 18 * k)
    } else {
        (
            192 - 23 * k,
            154 + 9 * k * (k + 1) / 2,
            256 - 28 * k,
            171 - 18 * k,
        )
    };
    assert_eq!(
        overlay_ids(frame),
        ["mission-paper-moving", "mission-letter"]
    );
    let moving = sprite(frame, "mission-paper-moving");
    assert_eq!(moving.resource_id, "install/bmp/mission.bmp");
    assert_eq!((moving.x, moving.y), (x, y));
    assert_eq!(
        (moving.width, moving.height),
        (Some(width as u32), Some(height as u32))
    );
    assert_eq!(moving.source, Some(Rect::new(0, 0, 256, 171)));
    let letter = sprite(frame, "mission-letter");
    assert_eq!(
        (letter.resource_id.as_str(), letter.x, letter.y),
        ("install/bmp/letter1.bmp", 8, 438)
    );
}
fn level_panel(frame: &SceneFrame, mode: usize, opening: Option<u32>, effect: Option<u32>) {
    let height = opening.map_or(450, |step| step * 56);
    if height == 0 {
        assert!(overlay_ids(frame).is_empty());
    } else {
        let top = opening.map_or(0, |step| (8 - step) as i32 * 28);
        let panel = sprite(frame, "level-panel");
        assert_eq!(
            panel.resource_id,
            native()["levels"][mode]["resources"][0]["resource"]
                .as_str()
                .unwrap()
        );
        assert_eq!(
            (panel.x, panel.y, panel.width, panel.height),
            (155, 15 + top, Some(330), Some(height))
        );
        assert_eq!(panel.source, Some(Rect::new(0, top, 330, height)));
        let numbers: Vec<_> = frame
            .texts
            .iter()
            .filter(|text| text.id.starts_with("level-number-"))
            .collect();
        assert_eq!(numbers.len(), 4);
        assert!(
            numbers
                .iter()
                .all(|text| text.clip == Some(Rect::new(155, 15 + top, 330, height)))
        );
    }
    if let Some(index) = effect {
        let layer = &native()["levels"][mode]["frames"][index as usize]["layers"][1];
        let effect = sprite(frame, "level-effect");
        assert_eq!(effect.resource_id, layer["resource"].as_str().unwrap());
        assert_eq!(
            (effect.x, effect.y, effect.frame),
            (n(layer, "/x"), n(layer, "/y"), index)
        );
        assert_eq!(
            (effect.width, effect.height),
            (
                Some(n(layer, "/width") as u32),
                Some(n(layer, "/height") as u32)
            )
        );
    } else {
        assert!(
            !frame
                .sprites
                .iter()
                .any(|sprite| sprite.id == "level-effect"),
            "the helper's complete-panel Flip precedes effect0"
        );
    }
}
fn level_start(mode: usize) -> (Value, PresentationState) {
    let c = content();
    let mut state = snapshot();
    state["life"]["lifeLevel"] = json!(if mode == 0 { 2 } else { 1 });
    let mut ui = playing();
    accept_response(
        &c,
        &state,
        &state,
        &[json!({"type":"experienceLevelChanged",
        "beforeLevel":if mode == 0 { 1 } else { 2 },"afterLevel":state["life"]["lifeLevel"],"context":state})],
        &mut ui,
    );
    assert_eq!(tick(&c, &state, &mut ui, 0), 1);
    (state, ui)
}
fn accepted_letter() -> (Value, PresentationState) {
    let c = content();
    let mut before = snapshot();
    before["life"]["lifeLevel"] = json!(1);
    let mut state = before.clone();
    state["life"]["lifeLevel"] = json!(2);
    let mut ui = playing();
    // Reachable order: host::finish_turn emits the deferred mission before
    // settling experience (host.rs 1276..1289). The core regression
    // accepting_a_mission_waits_for_map_return_and_spirit_departure exercises
    // LegacyVm(23730), experience450 and confirms this same event ordering.
    accept_response(
        &c,
        &before,
        &state,
        &[
            json!({"type":"missionAccepted","index":0,"letter":state["missionLetter"],"context":before}),
            json!({"type":"experienceLevelChanged","beforeLevel":1,"afterLevel":2,"context":state}),
        ],
        &mut ui,
    );
    assert_eq!(
        ui.runtime
            .sequence
            .as_ref()
            .unwrap()
            .cues
            .iter()
            .map(|cue| cue.kind.as_str())
            .collect::<Vec<_>>(),
        ["mission-paper", "mission-close", "level-change"]
    );
    assert_eq!(tick(&c, &state, &mut ui, 0), 1);
    let frame = draw(&c, &state, &ui);
    assert!(
        frame
            .controls
            .iter()
            .any(|control| control.id == "mission-continue"
                && matches!(control.action, Action::Ui(UiAction::AdvancePresentation)))
    );
    advance_sequence(&mut ui);
    assert_eq!(tick(&c, &state, &mut ui, 0), 1);
    (state, ui)
}
fn help_start() -> (Value, PresentationState) {
    let c = content();
    let mut before = snapshot();
    before["spirits"]["active"] = json!(0);
    before["pending"] = json!({"kind":"choice","spirit":0,"options":[{"index":0,"text":"继续"}]});
    let mut ui = playing();
    update_presentation(&c, &before, &mut ui, 0);
    let audio = ui.runtime.spirit_audio.as_mut().unwrap();
    audio.appearance.position_ms = 321;
    audio.description.as_mut().unwrap().position_ms = 123;
    let mut state = before.clone();
    state["revision"] = json!(43);
    state["pending"] = Value::Null;
    accept_response(
        &c,
        &before,
        &state,
        &[json!({"type":"spiritEncounterFinished","spiritId":0,"context":before})],
        &mut ui,
    );
    assert_eq!(tick(&c, &state, &mut ui, 0), 1);
    (state, ui)
}
fn spirit_sounds(frame: &SceneFrame) -> Value {
    json!(
        frame
            .sounds
            .iter()
            .filter(|sound| sound.id.starts_with("spirit-"))
            .map(|sound| (
                &sound.id,
                &sound.resource_id,
                sound.restart_serial,
                sound.position_ms,
                sound.preserve_cursor
            ))
            .collect::<Vec<_>>()
    )
}
fn help(frame: &SceneFrame, index: u32) {
    let expected = &native()["attach"][spirit_index()]["frames"][22 + index as usize]["layers"][0];
    let help = sprite(frame, "spirit-die-help");
    assert_eq!(help.resource_id, expected["resource"].as_str().unwrap());
    assert_eq!(
        (help.x, help.y, help.frame),
        (n(expected, "/x"), n(expected, "/y"), index)
    );
    assert_eq!(
        (help.width, help.height),
        (
            Some(n(expected, "/width") as u32),
            Some(n(expected, "/height") as u32)
        )
    );
}

#[test]
fn mission_review_submits_map_then_eleven_envelopes_and_eight_paper_frames() {
    let c = content();
    let state = snapshot();
    let domain = state.clone();
    let mut ui = playing();
    ui.camera = (220, 860);
    let map_player = sprite(&draw(&c, &state, &ui), "map-player").clone();
    start_mission_letter(&mut ui, &state, true);
    assert_eq!(tick(&c, &state, &mut ui, 0), 1);
    assert!(
        overlay_ids(&draw(&c, &state, &ui)).is_empty(),
        "0041AF4B/59 submits map before Sleep5"
    );
    assert_eq!(sprite(&draw(&c, &state, &ui), "map-player"), &map_player);
    let first = visual(&draw(&c, &state, &ui));
    assert_eq!(tick(&c, &state, &mut ui, 4), 0);
    assert_eq!(visual(&draw(&c, &state, &ui)), first);
    assert_eq!(tick(&c, &state, &mut ui, 1), 1);
    for index in 0..11 {
        envelope(&draw(&c, &state, &ui), true, index);
        assert_eq!(tick(&c, &state, &mut ui, 10), 1);
    }
    for index in 0..8 {
        moving_paper(&draw(&c, &state, &ui), true, index);
        assert_eq!(tick(&c, &state, &mut ui, 5), 1);
    }
    assert_eq!(front(&ui).kind, "mission-paper");
    assert_eq!(
        ui.runtime.map.clock, 155,
        "5 + 11*10 + 8*5 original Sleep milliseconds"
    );
    assert_eq!(
        n(&ui.profile, "/_fpsFrames"),
        21,
        "20 open submissions plus the input paper"
    );
    let frame = draw(&c, &state, &ui);
    assert_eq!(overlay_ids(&frame), ["mission-paper", "mission-letter"]);
    assert!(
        frame
            .controls
            .iter()
            .any(|control| control.id == "mission-continue")
    );
    assert_eq!(sprite(&frame, "map-player"), &map_player);
    advance_sequence(&mut ui);
    assert_eq!(front(&ui).kind, "mission-close");
    assert_eq!(sprite(&draw(&c, &state, &ui), "map-player"), &map_player);
    assert_eq!(state, domain);
}

#[test]
fn accepted_letter_closes_with_a_map_submission_before_the_following_level() {
    let c = content();
    let (state, mut ui) = accepted_letter();
    let domain = state.clone();
    let baseline = n(&ui.profile, "/_fpsFrames") - 1;
    for index in 0..6 {
        moving_paper(&draw(&c, &state, &ui), false, index);
        assert_eq!(tick(&c, &state, &mut ui, 5), 1);
    }
    for index in 0..5 {
        envelope(&draw(&c, &state, &ui), false, index);
        assert_eq!(tick(&c, &state, &mut ui, 10), 1);
    }
    assert_eq!(
        front(&ui).kind,
        "mission-close",
        "the queued successor must not swallow 0041AD43/51's map Flip"
    );
    let closing_map = draw(&c, &state, &ui);
    assert!(overlay_ids(&closing_map).is_empty());
    assert_eq!(n(&ui.profile, "/_fpsFrames") - baseline, 12);
    assert_eq!(ui.runtime.map.clock, 80);
    assert!(!ui.runtime.sequence.as_ref().unwrap().cues[1].started);
    finish_mission_submission(&closing_map, &mut ui);
    assert_eq!(
        tick(&c, &state, &mut ui, 0),
        1,
        "the closing map has no extra Sleep"
    );
    assert_eq!(front(&ui).kind, "level-change");
    assert!(
        draw(&c, &state, &ui)
            .sounds
            .iter()
            .any(|sound| sound.id == "level-change")
    );
    assert_eq!(state, domain);
}

#[test]
fn both_level_modes_submit_full_panel_before_effect_and_freeze_the_final_waits() {
    let c = content();
    for mode in 0..2 {
        let (state, mut ui) = level_start(mode);
        let domain = state.clone();
        for step in 0..9 {
            level_panel(&draw(&c, &state, &ui), mode, Some(step), None);
            assert_eq!(tick(&c, &state, &mut ui, 10), 1);
        }
        level_panel(&draw(&c, &state, &ui), mode, None, None);
        assert_eq!(
            n(&ui.profile, "/_fpsFrames"),
            10,
            "nine helper crops and its complete-panel Flip"
        );
        assert_eq!(tick(&c, &state, &mut ui, 0), 1);
        for index in 0..14 {
            level_panel(&draw(&c, &state, &ui), mode, None, Some(index));
            if index < 13 {
                assert_eq!(tick(&c, &state, &mut ui, 10), 1);
            }
        }
        assert_eq!(
            n(&ui.profile, "/_fpsFrames"),
            24,
            "ten helper submissions plus fourteen effect submissions"
        );
        let final_frame = draw(&c, &state, &ui);
        let held = visual(&final_frame);
        let map = map_display(&ui);
        let sound = final_frame
            .sounds
            .iter()
            .find(|sound| sound.id == "level-change")
            .unwrap()
            .clone();
        for dt in [9, 1, 999] {
            assert_eq!(tick(&c, &state, &mut ui, dt), 0);
            let frame = draw(&c, &state, &ui);
            assert_eq!(visual(&frame), held);
            assert_eq!(map_display(&ui), map);
            assert!(
                !frame
                    .controls
                    .iter()
                    .any(|control| control.id == "level-continue")
            );
        }
        assert_eq!(tick(&c, &state, &mut ui, 1), 0);
        assert!(
            draw(&c, &state, &ui)
                .controls
                .iter()
                .any(|control| control.id == "level-continue")
        );
        for dt in [4999, 1] {
            assert_eq!(tick(&c, &state, &mut ui, dt), 0);
            let frame = draw(&c, &state, &ui);
            assert_eq!(visual(&frame), held);
            assert_eq!(map_display(&ui), map);
            let current = frame
                .sounds
                .iter()
                .find(|sound| sound.id == "level-change")
                .unwrap();
            assert_eq!(
                (
                    current.resource_id.as_str(),
                    current.restart_serial,
                    current.position_ms
                ),
                (sound.resource_id.as_str(), sound.restart_serial, Some(0))
            );
        }
        assert!(
            sequence_active(&ui),
            "native timeout is strictly greater than 5000"
        );
        assert_eq!(tick(&c, &state, &mut ui, 1), 1);
        assert!(!sequence_active(&ui));
        assert!(
            !draw(&c, &state, &ui)
                .sounds
                .iter()
                .any(|sound| sound.id == "level-change")
        );
        assert_eq!(state, domain);
    }
}

#[test]
fn spirit_zero_keeps_the_empty_catalog_submission_and_both_audio_owners() {
    let c = content();
    let (state, mut ui) = help_start();
    let domain = state.clone();
    // help_start first draws the description to establish its two sounds,
    // then asserts the map-only submission adds exactly one map draw.
    let baseline = n(&ui.profile, "/_fpsFrames") - 1;
    let frames = native()["attach"][spirit_index()]["frames"]
        .as_array()
        .unwrap();
    assert!(frames[21]["layers"].as_array().unwrap().is_empty());
    assert_eq!(
        frames[21]["at"], frames[22]["at"],
        "map then help0 have no intervening Sleep"
    );
    assert!(overlay_ids(&draw(&c, &state, &ui)).is_empty());
    let sounds = spirit_sounds(&draw(&c, &state, &ui));
    assert_eq!(
        sounds,
        json!([
            [
                "spirit-appearance",
                "cd/data/spirit/ghost1.wav",
                42,
                321,
                true
            ],
            [
                "spirit-description",
                "cd/data/spirit/gcc01.wav",
                42,
                123,
                true
            ],
        ])
    );
    assert_eq!(tick(&c, &state, &mut ui, 0), 1);
    for index in 0..10 {
        let frame = draw(&c, &state, &ui);
        help(&frame, index);
        assert_eq!(spirit_sounds(&frame), sounds);
        if index < 9 {
            assert_eq!(tick(&c, &state, &mut ui, 10), 1);
        }
    }
    assert_eq!(
        n(&ui.profile, "/_fpsFrames") - baseline,
        11,
        "one empty map and ten help submissions"
    );
    let held = visual(&draw(&c, &state, &ui));
    let map = map_display(&ui);
    for dt in [10, 99] {
        assert_eq!(tick(&c, &state, &mut ui, dt), 0);
        let frame = draw(&c, &state, &ui);
        assert_eq!(visual(&frame), held);
        assert_eq!(map_display(&ui), map);
        assert_eq!(spirit_sounds(&frame), sounds);
    }
    assert_eq!(tick(&c, &state, &mut ui, 1), 1);
    assert!(!sequence_active(&ui));
    assert!(ui.runtime.spirit_audio.is_none());
    assert_eq!(spirit_sounds(&draw(&c, &state, &ui)), json!([]));
    assert_eq!(state, domain);
}

fn restore_at(c: &SceneContent<'_>, state: &Value, ui: &PresentationState, times: &[u32]) {
    let mut running = ui.clone();
    let saved = serde_json::to_value(ui).unwrap();
    let mut restored: PresentationState = serde_json::from_value(saved.clone()).unwrap();
    restored.runtime.device_audio = ui.runtime.device_audio;
    restored.runtime.audio_disabled = ui.runtime.audio_disabled;
    assert!(valid_sequence(&restored));
    assert_eq!(serde_json::to_value(&restored).unwrap(), saved);
    assert_eq!(
        serde_json::to_value(draw(c, state, &restored)).unwrap(),
        serde_json::to_value(draw(c, state, ui)).unwrap()
    );
    for dt in times {
        assert_eq!(
            tick(c, state, &mut restored, *dt),
            tick(c, state, &mut running, *dt)
        );
        assert_eq!(
            serde_json::to_value(&restored).unwrap(),
            serde_json::to_value(&running).unwrap(),
            "saved queue, remaining wait and map at +{dt}ms"
        );
        assert_eq!(
            serde_json::to_value(draw(c, state, &restored)).unwrap(),
            serde_json::to_value(draw(c, state, &running)).unwrap()
        );
    }
}

#[test]
fn new_submission_boundaries_round_trip_before_and_after_their_zero_sleep_handoffs() {
    let c = content();
    let state = snapshot();
    let mut ui = playing();
    start_mission_letter(&mut ui, &state, true);
    assert_eq!(tick(&c, &state, &mut ui, 0), 1);
    assert_eq!(tick(&c, &state, &mut ui, 4), 0);
    assert!(overlay_ids(&draw(&c, &state, &ui)).is_empty());
    restore_at(&c, &state, &ui, &[0, 1, 9, 1]);
    assert_eq!(tick(&c, &state, &mut ui, 1), 1);
    envelope(&draw(&c, &state, &ui), true, 0);
    restore_at(&c, &state, &ui, &[0, 9, 1]);

    let (state, mut ui) = accepted_letter();
    for _ in 0..6 {
        tick(&c, &state, &mut ui, 5);
    }
    for _ in 0..4 {
        tick(&c, &state, &mut ui, 10);
    }
    tick(&c, &state, &mut ui, 9);
    envelope(&draw(&c, &state, &ui), false, 4);
    restore_at(&c, &state, &ui, &[0, 1, 0, 10]);
    assert_eq!(tick(&c, &state, &mut ui, 1), 1);
    assert_eq!(front(&ui).kind, "mission-close");
    assert!(overlay_ids(&draw(&c, &state, &ui)).is_empty());
    restore_at(&c, &state, &ui, &[0, 9, 1]);

    for mode in 0..2 {
        let (state, mut ui) = level_start(mode);
        for _ in 0..8 {
            tick(&c, &state, &mut ui, 10);
        }
        tick(&c, &state, &mut ui, 9);
        level_panel(&draw(&c, &state, &ui), mode, Some(8), None);
        restore_at(&c, &state, &ui, &[0, 1, 0, 9, 1]);
        assert_eq!(tick(&c, &state, &mut ui, 1), 1);
        level_panel(&draw(&c, &state, &ui), mode, None, None);
        restore_at(&c, &state, &ui, &[0, 9, 1]);
    }
    let (state, mut ui) = help_start();
    assert!(overlay_ids(&draw(&c, &state, &ui)).is_empty());
    restore_at(&c, &state, &ui, &[0, 9, 1]);
    assert_eq!(tick(&c, &state, &mut ui, 0), 1);
    help(&draw(&c, &state, &ui), 0);
    restore_at(&c, &state, &ui, &[0, 9, 1]);
}

fn legacy(kind: &str, frame: u32) -> (Value, PresentationState) {
    let c = content();
    let state = snapshot();
    let mut ui = playing();
    update_presentation(&c, &state, &mut ui, 0);
    // Actual historical schema only. No new producer data or synthetic steps
    // are copied in, and no test relies on a new format/version field name.
    let index = if kind == "spirit-die-help" {
        spirit_index()
    } else {
        0
    };
    let cue: NativeCue = serde_json::from_value(json!({"kind":kind,"scene":null,
        "data":{"snapshot":state,"index":index,"audioSerial":42,"clockStarted":true,"stepMs":3},
        "frame":frame,"elapsed_ms":137,"started":true,"serial":731,
        "audio":if kind == "level-change" { json!({"position_ms":456,"finished":false}) } else { Value::Null },
        "map_music_stopped":true,"map_music_generation":7})).unwrap();
    let mut cues = VecDeque::from([cue]);
    if kind == "mission-close" {
        let (_, next) = level_start(0);
        let mut successor = front(&next).clone();
        successor.started = false;
        successor.data["clockStarted"] = json!(false);
        successor.serial = 732;
        cues.push_back(successor);
    }
    ui.runtime.sequence = Some(NativeSequence {
        snapshot: state.clone(),
        cues,
    });
    prepare_spirit_audio(&state, &mut ui);
    if let Some(audio) = ui.runtime.spirit_audio.as_mut() {
        audio.appearance.position_ms = 321;
        audio.description.as_mut().unwrap().position_ms = 123;
    }
    (state, ui)
}

#[test]
fn old_saved_frames_keep_their_current_picture_and_only_add_future_submissions() {
    let c = content();
    // New boundary slots must not broaden the accepted historical domain.
    // These are the first invalid ordinals in the actual old cue formats.
    for (kind, frame) in [
        ("mission-open", 19),
        ("mission-close", 11),
        ("level-change", 25),
        ("spirit-die-help", 11),
    ] {
        let (_, ui) = legacy(kind, frame);
        assert!(
            !valid_sequence(&ui),
            "invalid historical {kind} frame {frame} must remain rejected"
        );
    }
    for (kind, old_frame) in [
        ("mission-open", 0),
        ("level-change", 8),
        ("level-change", 9),
        ("spirit-die-help", 0),
        ("mission-close", 10),
    ] {
        let (state, ui) = legacy(kind, old_frame);
        let mut restored: PresentationState =
            serde_json::from_value(serde_json::to_value(&ui).unwrap()).unwrap();
        restored.runtime.device_audio = true;
        assert!(valid_sequence(&restored));
        let first = draw(&c, &state, &restored);
        match kind {
            "mission-open" => envelope(&first, true, 0),
            "mission-close" => envelope(&first, false, 4),
            "spirit-die-help" => help(&first, 0),
            "level-change" if old_frame == 8 => level_panel(&first, 0, Some(8), None),
            _ => level_panel(&first, 0, None, Some(0)),
        }
        let picture = visual(&first);
        let audio = serde_json::to_value(&first.sounds).unwrap();
        let map = map_display(&restored);
        assert_eq!(
            tick(&c, &state, &mut restored, 0),
            0,
            "migration must not replay a past map submission"
        );
        assert_eq!(front(&restored).elapsed_ms, 137);
        assert_eq!(front(&restored).data["stepMs"], 3);
        assert_eq!(front(&restored).serial, 731);
        assert_eq!(front(&restored).map_music_stopped, Some(true));
        assert_eq!(front(&restored).map_music_generation, Some(7));
        assert_eq!(visual(&draw(&c, &state, &restored)), picture);
        assert_eq!(
            serde_json::to_value(draw(&c, &state, &restored).sounds).unwrap(),
            audio
        );
        assert_eq!(map_display(&restored), map);
        assert_eq!(tick(&c, &state, &mut restored, 6), 0);
        assert_eq!(visual(&draw(&c, &state, &restored)), picture);
        assert_eq!(
            tick(&c, &state, &mut restored, 1),
            1,
            "only the seven remaining milliseconds are consumed"
        );
        let next = draw(&c, &state, &restored);
        match kind {
            "mission-open" => envelope(&next, true, 1),
            "spirit-die-help" => help(&next, 1),
            "level-change" if old_frame == 8 => {
                level_panel(&next, 0, None, None);
                assert_eq!(tick(&c, &state, &mut restored, 0), 1);
                level_panel(&draw(&c, &state, &restored), 0, None, Some(0));
            }
            "level-change" => level_panel(&next, 0, None, Some(1)),
            "mission-close" => {
                assert_eq!(front(&restored).kind, "mission-close");
                assert!(overlay_ids(&next).is_empty());
                finish_mission_submission(&next, &mut restored);
                assert_eq!(tick(&c, &state, &mut restored, 0), 1);
                assert_eq!(front(&restored).kind, "level-change");
            }
            _ => unreachable!(),
        }
    }
}
