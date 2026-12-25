//! Original map light columns, whole-frame event zooms and mission stationery.
//! Coordinates and loops follow 00419fa0/0041a230, 00410610/00410760,
//! 0041a4a0/0041adb0/0041aa70 respectively.
use super::*;
use std::collections::VecDeque;

const MISSION_MAP_RELEASE: u32 = 0x0041031c;
pub(crate) const MISSION_PAPER_END: u32 = 0x0041aa0d;
pub(crate) const MISSION_MAP_RETURN: u32 = 0x0041ad51;
const MISSION_MAP_RELEASE_CUE: &str = "mission-map-release";
pub(crate) const NEW_GAME_MAP: &str = "new-game-map";
pub(crate) const NEW_GAME_GUIDE: &str = "new-game-guide";
pub(crate) const NEW_GAME_MAP_FRONT: u32 = 0x00414ab6;
pub(crate) const NEW_GAME_GUIDE_END: u32 = 0x00410ac1;
const NEW_GAME_GUIDE_PAGES: [&str; 2] = ["install/help/pm0a01.flc", "install/help/pm0a02.flc"];

pub(crate) fn new_game_guide_active(ui: &PresentationState) -> bool {
    ui.screen == Screen::Game
        && ui
            .runtime
            .sequence
            .as_ref()
            .and_then(|sequence| sequence.cues.front())
            .is_some_and(|cue| cue.kind == NEW_GAME_GUIDE)
}

pub(crate) fn finish_new_game_guide_submission(frame: &SceneFrame, ui: &mut PresentationState) {
    let kind = ui
        .runtime
        .sequence
        .as_ref()
        .and_then(|sequence| sequence.cues.front())
        .map(|cue| cue.kind.as_str());
    if matches!(
        (kind, frame.submission),
        (Some(NEW_GAME_MAP), Some(NEW_GAME_MAP_FRONT))
            | (Some(NEW_GAME_GUIDE), Some(NEW_GAME_GUIDE_END))
    ) {
        ui.runtime.new_game_guide_input = NewGameGuideInput::default();
        super::events::advance(ui);
    }
}

pub(crate) fn mission_input_phase(ui: &PresentationState) -> Option<&str> {
    let kind = ui.runtime.sequence.as_ref()?.cues.front()?.kind.as_str();
    (ui.screen == Screen::Game
        && matches!(
            kind,
            MISSION_MAP_RELEASE_CUE | "mission-open" | "mission-paper" | "mission-close"
        ))
    .then_some(kind)
}

pub(crate) fn finish_mission_submission(frame: &SceneFrame, ui: &mut PresentationState) {
    let cue = ui
        .runtime
        .sequence
        .as_ref()
        .and_then(|sequence| sequence.cues.front());
    match (frame.submission, cue.map(|cue| cue.kind.as_str())) {
        (Some(MISSION_MAP_RELEASE), Some(MISSION_MAP_RELEASE_CUE)) => super::events::advance(ui),
        (Some(MISSION_PAPER_END), Some("mission-paper")) => {
            ui.runtime.mission_input = MissionInput::default();
            super::events::advance(ui);
        }
        (Some(MISSION_MAP_RETURN), Some("mission-close")) => {
            super::events::advance(ui);
            if ui.runtime.sequence.is_none() {
                ui.runtime.mission_input.return_poll = true;
            } else {
                ui.runtime.mission_input = MissionInput::default();
            }
        }
        _ => {}
    }
}

fn context(snapshot: &Value, effect: &Value) -> Value {
    with_context(snapshot, &effect["context"])
}
fn with_context(snapshot: &Value, fields: &Value) -> Value {
    let mut result = snapshot.clone();
    if let Some(fields) = fields.as_object() {
        for (key, value) in fields {
            result[key] = value.clone();
        }
    }
    result["pending"] = Value::Null;
    result["scene"] = Value::Null;
    result
}
fn cue(kind: &str, snapshot: Value) -> NativeCue {
    let mut data = json!({"snapshot":snapshot});
    if matches!(kind, "mission-open" | "mission-close") {
        data["submissionVersion"] = json!(1);
    }
    NativeCue {
        kind: kind.into(),
        data,
        ..Default::default()
    }
}
fn letter_cues(snapshot: Value, letter: Value, review: bool) -> Vec<NativeCue> {
    let mut result = Vec::new();
    if review {
        result.push(cue("mission-open", snapshot.clone()));
    }
    let mut paper = cue("mission-paper", snapshot.clone());
    paper.data["letter"] = letter;
    result.push(paper);
    result.push(cue("mission-close", snapshot));
    result
}
pub fn start_mission_letter(ui: &mut PresentationState, snapshot: &Value, review: bool) {
    let opened_by_mouse = std::mem::take(&mut ui.runtime.mission_open_release);
    if snapshot["missionLetter"].is_null() {
        return;
    }
    let mut cues = letter_cues(snapshot.clone(), snapshot["missionLetter"].clone(), review);
    ui.runtime.mission_input = MissionInput::default();
    if review && opened_by_mouse {
        // 00414F92 submits the released button before 00415858 opens the letter.
        cues[0].data["releasedHud"] = json!(true);
        cues.insert(0, cue(MISSION_MAP_RELEASE_CUE, snapshot.clone()));
    }
    for (i, cue) in cues.iter_mut().enumerate() {
        cue.serial = ui.runtime.frame_number * 1024 + i as u64;
        cue.map_music_stopped = Some(ui.runtime.map_music_stopped);
        cue.map_music_generation = Some(ui.runtime.map_music_generation);
    }
    ui.runtime.sequence = Some(NativeSequence {
        snapshot: snapshot.clone(),
        cues: VecDeque::from(cues),
    });
}
/// Original 0040f330 calls 00419fa0 after restoring the map, before its music.
pub fn start_native_load(ui: &mut PresentationState, snapshot: &Value) {
    let mut entry = cue("light-enter", snapshot.clone());
    entry.data["useLoadedCamera"] = json!(true);
    entry.serial = ui.runtime.frame_number;
    entry.map_music_stopped = Some(true);
    entry.map_music_generation = Some(ui.runtime.map_music_generation);
    ui.runtime.map_music_stopped = false;
    ui.runtime.sequence = Some(NativeSequence {
        snapshot: snapshot.clone(),
        cues: VecDeque::from([entry]),
    });
}

pub(crate) fn defer_map_entry_light(frame: &mut SceneFrame) {
    // 0041A030 flips the bare map before constructing LIGHT01 and its sound.
    let light = &native_shell::data()["light"];
    let deferred = [s(light, "/enter/resource"), s(light, "/sound")];
    frame
        .required_resources
        .retain(|id| !deferred.contains(&id.as_str()));
}
pub(super) fn cues(previous: &Value, next: &Value, effect: &Value) -> Vec<NativeCue> {
    match s(effect, "/type") {
        "missionAccepted" => letter_cues(context(next, effect), effect["letter"].clone(), false),
        "eventSceneEntered" => vec![cue("zoom-enter", context(previous, effect))],
        "eventSceneLeft" => vec![cue("zoom-leave", context(next, effect))],
        // 004162f2 is the only call to the outgoing light: a timed stage end,
        // before any school exam. Travel/map reloads have no light transition.
        "mapDeparture" => vec![cue("light-leave", context(previous, effect))],
        "newGameStarted" => {
            // 00414870 submits the ordinary map after the light, then calls
            // the opening guide before starting the map music.
            let snapshot = context(next, effect);
            let mut second = cue(NEW_GAME_GUIDE, snapshot.clone());
            second.frame = 1;
            vec![
                cue("light-enter", snapshot.clone()),
                cue(NEW_GAME_MAP, snapshot.clone()),
                cue(NEW_GAME_GUIDE, snapshot),
                second,
            ]
        }
        _ => vec![],
    }
}
pub(super) fn valid(cue: &NativeCue) -> bool {
    match cue.kind.as_str() {
        "mission-open" => super::events::valid_submission(cue, 19, 20),
        "mission-close" => super::events::valid_submission(cue, 11, 12),
        "mission-paper" => cue.data["letter"]["text"].is_string(),
        MISSION_MAP_RELEASE_CUE => {
            cue.frame == 0 && cue.data["snapshot"]["missionLetter"].is_object()
        }
        "light-enter" => cue.frame < 34,
        NEW_GAME_MAP => cue.frame == 0 && cue.data["snapshot"]["mapId"].is_string(),
        NEW_GAME_GUIDE => {
            (cue.frame as usize) < NEW_GAME_GUIDE_PAGES.len()
                && cue.data["snapshot"]["mapId"].is_string()
        }
        "light-leave" => cue.frame < 33,
        "zoom-enter" => cue.frame < 41,
        "zoom-leave" => cue.frame < 41,
        _ => false,
    }
}
/// The first map picture precedes Play. Older saved cues retain that offset;
/// after binding a device, its cursor advances only through sink feedback.
pub(super) fn light_audio_position(cue: &NativeCue) -> u64 {
    if cue.frame == 0 {
        return 0;
    }
    cue.elapsed_ms
        .saturating_sub(cue.data["soundStartedMs"].as_u64().unwrap_or(0))
}
pub(super) fn update(cue: &mut NativeCue, dt: u32) -> bool {
    super::events::prepare_submission(cue);
    let count = match cue.kind.as_str() {
        "mission-open" => 20,
        "mission-close" => 12,
        "light-enter" => 34,
        "light-leave" => 33,
        "zoom-enter" | "zoom-leave" => 41,
        "mission-paper" | MISSION_MAP_RELEASE_CUE | NEW_GAME_MAP | NEW_GAME_GUIDE => return false,
        _ => return true,
    };
    let delay = match cue.kind.as_str() {
        "mission-open" if cue.frame == 0 => 5,
        "mission-open" if cue.frame <= 11 => 10,
        "mission-close" if cue.frame == 11 => return false,
        "mission-close" if cue.frame >= 6 => 10,
        "mission-open" | "mission-close" => 5,
        "light-enter" if cue.frame == 33 => 100,
        _ => 0,
    };
    let first = !b(&cue.data, "/clockStarted");
    cue.data["clockStarted"] = json!(true);
    if !first {
        let time = n(&cue.data, "/stepMs").max(0) as u64 + u64::from(dt);
        if time >= delay {
            cue.frame += 1;
            if cue.frame == 1 && cue.kind.starts_with("light-") {
                cue.data["soundStartedMs"] = json!(cue.elapsed_ms);
            }
            cue.data["stepMs"] = json!(0);
        } else {
            cue.data["stepMs"] = json!(time);
        }
    }
    cue.frame >= count
}
pub(super) fn compose(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    ui: &PresentationState,
    cue: &NativeCue,
) -> bool {
    if !valid(cue) {
        return false;
    }
    let snapshot = &cue.data["snapshot"];
    if matches!(cue.kind.as_str(), "zoom-enter" | "zoom-leave")
        && ui.runtime.event_map_frame.is_some()
    {
        let key = std::mem::take(&mut f.key);
        *f = ui.runtime.event_map_frame.as_ref().unwrap().clone();
        f.key = key;
    } else if matches!(
        cue.kind.as_str(),
        "zoom-enter"
            | "zoom-leave"
            | "mission-open"
            | "mission-paper"
            | "mission-close"
            | MISSION_MAP_RELEASE_CUE
            | NEW_GAME_MAP
            | NEW_GAME_GUIDE
    ) {
        // Saved cues without a captured front and letters use the live map viewport.
        map::compose(f, c, snapshot, ui);
    } else {
        let mut frozen = ui.clone();
        // 0041A025 and 0041A10A draw with the map camera restored by 0040F330.
        if cue.kind != "light-enter" || !b(&cue.data, "/useLoadedCamera") {
            frozen.camera = (0, 0);
            frozen.profile["_cameraManual"] = json!(false);
        }
        map::compose(f, c, snapshot, &frozen);
    }
    if cue.kind == MISSION_MAP_RELEASE_CUE
        || cue.kind == "mission-open" && b(&cue.data, "/releasedHud")
    {
        // The opening draws with 00410030(0, 1), keeping the last mouse record.
        if let Some(button) = f.sprites.iter_mut().find(|sp| sp.id == "hud-mission") {
            button.frame = 2;
        }
    }
    let returning = cue.kind == "mission-close" && super::events::submission_frame(cue) == 11;
    // After the final standalone letter draw, the normal map loop uses these bounds.
    let keeps_map_controls = returning
        && ui
            .runtime
            .sequence
            .as_ref()
            .is_some_and(|q| q.cues.len() == 1);
    if cue.kind == MISSION_MAP_RELEASE_CUE {
        for control in &mut f.controls {
            control.enabled = false;
        }
    } else if !keeps_map_controls {
        f.controls.clear();
    }
    match cue.kind.as_str() {
        NEW_GAME_MAP => {
            f.submission = Some(NEW_GAME_MAP_FRONT);
            f.hold_while_loading = true;
            f.tick = None;
        }
        NEW_GAME_GUIDE => {
            f.hold_while_loading = true;
            f.tick = None;
            // 00410940 constructs both FLCs before the first page. They share
            // the installed map palette and use transparent index 1.
            f.required_resources
                .extend(NEW_GAME_GUIDE_PAGES.map(str::to_owned));
            sprite(
                f,
                "new-game-guide-page",
                NEW_GAME_GUIDE_PAGES[cue.frame as usize],
                129,
                66,
                300,
            );
            control(
                f,
                "new-game-guide-continue",
                "继续开局说明",
                Rect::new(0, 0, 640, 480),
                Action::Ui(UiAction::AdvancePresentation),
                &["Enter", "Space", "Escape"],
            );
            let input = &ui.runtime.new_game_guide_input;
            if input.key_confirm || input.mouse_release || input.requested {
                // Apply the buffered confirmation after drawing this page.
                f.submission = Some(NEW_GAME_GUIDE_END);
            }
        }
        MISSION_MAP_RELEASE_CUE => {
            f.submission = Some(MISSION_MAP_RELEASE);
            f.hold_while_loading = true;
        }
        "zoom-enter" | "zoom-leave" => {
            let step = if cue.kind == "zoom-enter" {
                cue.frame
            } else {
                40 - cue.frame
            };
            let x = step as i32 * 8;
            let y = step as i32 * 6;
            f.transform = Some(FrameTransform {
                source: Rect::new(
                    x,
                    y,
                    (640 - x * 2).max(0) as u32,
                    (480 - y * 2).max(0) as u32,
                ),
                destination: Rect::new(0, 0, 640, 480),
            });
        }
        "light-enter" | "light-leave" => {
            let enter = cue.kind == "light-enter";
            let native_read = enter && b(&cue.data, "/useLoadedCamera");
            f.hold_while_loading |= enter;
            let frame = cue.frame.saturating_sub(1);
            let key = if enter { "enter" } else { "leave" };
            let light = &native_shell::data()["light"][key];
            f.sprites.retain(|sp| {
                sp.id == "map-player"
                    || sp
                        .id
                        .strip_prefix("map-")
                        .is_some_and(|id| id.parse::<usize>().is_ok())
            });
            f.texts.clear();
            f.fills.clear();
            f.tick = None;
            native_terrain::palette(
                f,
                c,
                snapshot,
                if enter {
                    native_terrain::Phase::NativeLoad
                } else {
                    native_terrain::Phase::Ready
                },
            );
            f.required_resources.push(s(light, "/resource").into());
            f.required_resources
                .push(s(native_shell::data(), "/light/sound").into());
            if cue.frame > 0 {
                f.palette_overrides.clear();
                let range = &light["paletteRange"];
                f.palette_sections.push((
                    s(light, "/resource").into(),
                    n(range, "/first") as u8,
                    n(range, "/last") as u8,
                ));
            }
            let mut y = if enter { -200 } else { 96 };
            let mut velocity = if enter { 32 } else { 8 };
            for step in 0..frame {
                if enter {
                    y = (y + velocity).min(96);
                    velocity = (velocity - 1).max(8);
                } else if step > 6 {
                    y = (y - velocity).max(-200);
                    velocity = (velocity + 1).min(32);
                }
            }
            if enter && cue.frame == 0 {
                // The saved-map loader constructs the actor before 0041A025.
                if native_read
                    && let Some(actor) = f.sprites.iter().find(|sp| sp.id == "map-player")
                {
                    f.required_resources.push(actor.resource_id.clone());
                }
                f.sprites.retain(|sp| sp.id != "map-player");
            } else if let Some(actor) = f.sprites.iter_mut().find(|sp| sp.id == "map-player") {
                actor.y = y;
                actor.clip = Some(Rect::new(0, 0, 640, 480));
            }
            if (1..=32).contains(&cue.frame) {
                let i = image(f, "map-light-column", light, 90).unwrap();
                f.sprites[i].frame = frame;
            }
            if cue.frame > 0
                && !(ui.runtime.device_audio
                    && cue.audio.as_ref().is_some_and(|audio| audio.finished))
            {
                sound(
                    f,
                    "map-light",
                    s(native_shell::data(), "/light/sound"),
                    false,
                    cue.serial,
                );
                let sound = f.sounds.last_mut().unwrap();
                sound.position_ms = Some(if ui.runtime.device_audio {
                    cue.audio
                        .as_ref()
                        .map_or_else(|| light_audio_position(cue), |audio| audio.position_ms)
                } else {
                    light_audio_position(cue)
                });
                sound.preserve_cursor = true;
            }
        }
        "mission-paper" => {
            // 0041A964 submits stationery, text and the cursor together.
            f.hold_while_loading = true;
            let r = &native_shell::data()["mission"];
            image(f, "mission-paper", &r["paper"], 200);
            image(f, "mission-letter", &r["letter"], 201);
            let value = s(&cue.data, "/letter/text");
            let (encoded, _, _) = encoding_rs::GBK.encode(value);
            for (i, bytes) in encoded.chunks(24).enumerate() {
                let (value, _, _) = encoding_rs::GBK.decode(bytes);
                text(
                    f,
                    &format!("mission-text-{i}"),
                    value,
                    Rect::new(221, 203 + i as i32 * 18, 192, 16),
                    [0, 0, 0, 255],
                );
                let t = f.texts.last_mut().unwrap();
                t.font = TextFont::Original;
                t.z = 202;
                t.palette = Some(s(r, "/paper/resource").into());
                t.palette_index = Some(0);
            }
            let remaining = format!(
                "{}{}{}",
                s(r, "/remainingPrefix"),
                n(&cue.data, "/letter/remainingTurns"),
                s(r, "/remainingSuffix")
            );
            let (encoded, _, _) = encoding_rs::GBK.encode(&remaining);
            let x = 221 + (24 - encoded.len() as i32) * 4;
            text(
                f,
                "mission-remaining",
                remaining,
                Rect::new(x, 295, 220, 16),
                [0, 0, 0, 255],
            );
            let t = f.texts.last_mut().unwrap();
            t.font = TextFont::Original;
            t.z = 202;
            t.palette = Some(s(r, "/paper/resource").into());
            t.palette_index = Some(223);
            control(
                f,
                "mission-continue",
                "收起任务信件",
                Rect::new(0, 0, 640, 480),
                Action::Ui(UiAction::AdvancePresentation),
                &["Enter", "Escape"],
            );
        }
        "mission-open" | "mission-close" => {
            let r = &native_shell::data()["mission"];
            let opening = cue.kind == "mission-open";
            let frame = super::events::submission_frame(cue);
            if opening && frame == 0 || !opening && frame == 11 {
                // 0041AF59 precedes Sleep5; 0041AD51 precedes the next cue.
                // Both submit only the already composed map.
                if returning {
                    f.submission = Some(MISSION_MAP_RETURN);
                    f.hold_while_loading = true;
                }
            } else if opening && frame <= 11 || !opening && frame >= 6 {
                let key = if opening { "open" } else { "close" };
                let i = image(f, "mission-envelope", &r[key], 200).unwrap();
                f.sprites[i].frame = if opening { frame - 1 } else { frame - 6 };
            } else {
                let step = if opening { frame - 12 } else { frame };
                let (x, y, w, h) = if opening {
                    let k = step as i32;
                    (8 + 23 * k, 438 - 9 * k * (k + 1) / 2, 28 * k, 18 * k)
                } else {
                    let k = step as i32;
                    (
                        192 - 23 * k,
                        154 + 9 * k * (k + 1) / 2,
                        256 - 28 * k,
                        171 - 18 * k,
                    )
                };
                let i = sprite(
                    f,
                    "mission-paper-moving",
                    s(r, "/paper/resource"),
                    x,
                    y,
                    200,
                );
                f.sprites[i].source = Some(Rect::new(0, 0, 256, 171));
                f.sprites[i].width = Some(w.max(0) as u32);
                f.sprites[i].height = Some(h.max(0) as u32);
                image(f, "mission-letter", &r["letter"], 201);
            }
        }
        _ => return false,
    }
    f.requests.push(SceneRequest::CursorHidden(!matches!(
        cue.kind.as_str(),
        "mission-paper" | MISSION_MAP_RELEASE_CUE | NEW_GAME_MAP
    )));
    true
}

#[cfg(all(test, not(framework_regression)))]
mod tests {
    use super::*;
    #[test]
    fn first_mission_skips_unfold_but_review_unfolds_and_both_wait_before_folding() {
        let snapshot = json!({"missionLetter":{"index":0,"text":"任务正文","remainingTurns":17}});
        let mut ui = PresentationState::default();
        start_mission_letter(&mut ui, &snapshot, false);
        assert_eq!(
            ui.runtime
                .sequence
                .as_ref()
                .unwrap()
                .cues
                .iter()
                .map(|cue| cue.kind.as_str())
                .collect::<Vec<_>>(),
            ["mission-paper", "mission-close"]
        );
        assert!(!update(
            ui.runtime
                .sequence
                .as_mut()
                .unwrap()
                .cues
                .front_mut()
                .unwrap(),
            100_000
        ));
        start_mission_letter(&mut ui, &snapshot, true);
        let mut opened = ui
            .runtime
            .sequence
            .as_mut()
            .unwrap()
            .cues
            .pop_front()
            .unwrap();
        assert_eq!(opened.kind, "mission-open");
        assert!(!update(&mut opened, 100_000));
        assert_eq!(opened.frame, 0);
        assert!(!update(&mut opened, 100_000));
        assert_eq!(
            opened.frame, 1,
            "Native frame clock advances once, without catch-up"
        );
        opened.frame = 19;
        assert!(update(&mut opened, 10));
        assert_eq!(
            ui.runtime
                .sequence
                .as_ref()
                .unwrap()
                .cues
                .front()
                .unwrap()
                .data["letter"]["remainingTurns"],
            17
        );
    }
    #[test]
    fn zoom_and_light_cues_keep_their_own_map_and_pre_event_stats() {
        let previous = json!({"mapId":"old","stats":{"money":5},"player":{"name":"甲"}});
        let next = json!({"mapId":"new","stats":{"money":1000},"player":{"name":"甲"}});
        let entry = cues(
            &previous,
            &next,
            &json!({"type":"eventSceneEntered","context":{"mapId":"old","stats":{"money":9}}}),
        );
        assert_eq!(entry[0].data["snapshot"]["stats"]["money"], 9);
        let departure = cues(
            &previous,
            &next,
            &json!({"type":"mapDeparture","context":{"mapId":"landed"}}),
        );
        assert_eq!(departure.len(), 1);
        assert_eq!(departure[0].kind, "light-leave");
        assert_eq!(departure[0].data["snapshot"]["mapId"], "landed");
        assert!(entry.iter().chain(departure.iter()).all(valid));
        for kind in [
            "stageChanged",
            "travelStarted",
            "travelEnded",
            "studyStarted",
            "studyEnded",
            "reincarnated",
        ] {
            assert!(
                cues(&previous, &next, &json!({"type":kind})).is_empty(),
                "{kind}"
            );
        }
    }
}
