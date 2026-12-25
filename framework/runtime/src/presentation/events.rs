//! Blocking original N1 transitions, map notices, payroll and opening movies.
//! Rules have already settled; these saved cues prevent later UI/ticks from
//! overtaking the original visible sequence. No cue consumes gameplay RNG.
use super::*;
use std::{collections::VecDeque, sync::OnceLock};

pub(crate) const PAYROLL_PASSED_MAP: u32 = 0x00415a3e;
pub(crate) const PAYROLL_LANDED_MAP: u32 = 0x00415bf5;

pub(crate) fn reward_confirmation_active(ui: &PresentationState) -> bool {
    ui.runtime
        .sequence
        .as_ref()
        .and_then(|sequence| sequence.cues.front())
        .is_some_and(|cue| matches!(cue.kind.as_str(), "skill-award" | "mission-multiplier"))
}

fn data() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../../../data/catalog/native-events.json")).unwrap()
    })
}
pub fn blocking(ui: &PresentationState) -> bool {
    ui.runtime.motion.is_some()
        || ui
            .runtime
            .sequence
            .as_ref()
            .is_some_and(|q| !q.cues.is_empty())
}
fn with_map_music(mut cue: NativeCue, stopped: bool) -> NativeCue {
    cue.map_music_stopped = Some(stopped);
    cue
}

/// Version 1 adds native submissions omitted by the original web cue layout.
/// Old ordinals retain their current picture; only future boundaries are added.
pub(super) fn submission_frame(cue: &NativeCue) -> u32 {
    if cue.data.get("submissionVersion").is_some() {
        return cue.frame;
    }
    match cue.kind.as_str() {
        "mission-open" | "spirit-die-help" => cue.frame.saturating_add(1),
        "level-change" if cue.frame >= 9 => cue.frame.saturating_add(1),
        _ => cue.frame,
    }
}
pub(super) fn valid_submission(cue: &NativeCue, old_count: u32, count: u32) -> bool {
    cue.data.is_object()
        && match cue.data.get("submissionVersion") {
            None => cue.frame < old_count,
            Some(version) if version.as_u64() == Some(1) => cue.frame < count,
            _ => false,
        }
}
pub(super) fn prepare_submission(cue: &mut NativeCue) {
    if cue.data.get("submissionVersion").is_some() {
        return;
    }
    let old_count = match cue.kind.as_str() {
        "mission-open" => 19,
        "mission-close" | "spirit-die-help" => 11,
        "level-change" => 25,
        _ => return,
    };
    if !valid_submission(cue, old_count, old_count) {
        return;
    }
    cue.frame = submission_frame(cue);
    cue.data["submissionVersion"] = json!(1);
}
pub(super) fn finish_map_music(
    frame: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
) {
    let cue = ui
        .runtime
        .sequence
        .as_ref()
        .and_then(|sequence| sequence.cues.front());
    let stopped = if super::motion_active(ui) {
        false
    } else {
        cue.and_then(|cue| cue.map_music_stopped)
            .unwrap_or(ui.runtime.map_music_stopped)
    };
    if stopped
        && ui.screen == Screen::Game
        && !frame.sounds.iter().any(|sound| sound.id == "map-music")
    {
        // N1 scenes own their music, but the native map buffer stays stopped
        // behind them. Keep that same player so returning resumes its cursor.
        let map = cue
            .map(|cue| &cue.data["snapshot"])
            .filter(|value| value["mapId"].is_string())
            .or_else(|| {
                ui.runtime
                    .sequence
                    .as_ref()
                    .map(|sequence| &sequence.snapshot)
                    .filter(|value| value["mapId"].is_string())
            })
            .unwrap_or(snapshot);
        if map["mapId"].is_string() {
            map::music(frame, c, map);
        }
    }
    for sound in &mut frame.sounds {
        if sound.id == "map-music" {
            sound.paused = stopped;
            sound.restart_serial = cue
                .and_then(|cue| cue.map_music_generation)
                .unwrap_or(ui.runtime.map_music_generation);
        }
    }
}
pub(super) fn migrate_motion(ui: &mut PresentationState) {
    let Some(motion) = ui.runtime.motion.take() else {
        return;
    };
    if motion.cursor >= motion.frames.len() {
        return;
    }
    let snapshot = motion.snapshot.clone();
    let cue = NativeCue {
        kind: "motion".into(),
        started: motion.started,
        motion: Some(motion),
        ..Default::default()
    };
    if let Some(sequence) = &mut ui.runtime.sequence {
        sequence.cues.push_front(cue);
    } else {
        ui.runtime.sequence = Some(NativeSequence {
            snapshot,
            cues: VecDeque::from([cue]),
        });
    }
}

pub(super) fn context(snapshot: &Value, fields: &Value) -> Value {
    let mut snapshot = snapshot.clone();
    if let Some(fields) = fields.as_object() {
        for (key, value) in fields {
            snapshot[key] = value.clone();
        }
    }
    snapshot["pending"] = Value::Null;
    snapshot["scene"] = Value::Null;
    snapshot
}
/// Only these events own a single native buffer and consume device feedback.
/// Resource identity comes from the original catalog, never from saved audio state.
pub fn audio_identity(cue: &NativeCue) -> Option<(&'static str, &'static str)> {
    match cue.kind.as_str() {
        "birthday" => Some(("birthday-sound", s(data(), "/birthdaySound"))),
        "light-enter" | "light-leave" => {
            Some(("map-light", s(super::native_shell::data(), "/light/sound")))
        }
        "career-transformation" => Some((
            "career-transformation",
            s(super::native_shell::data(), "/transformation/sound"),
        )),
        "spirit-leave" if cue.frame == 0 => Some((
            "spirit-departure",
            super::native_map_events::departure_voice(cue),
        )),
        "level-change" => Some(("level-change", super::native_map_events::level_voice(cue))),
        _ => None,
    }
}

pub fn valid_sequence(ui: &PresentationState) -> bool {
    if !super::native_map_events::valid_spirit_audio(ui) {
        return false;
    }
    if !super::native_payroll::valid(ui) {
        return false;
    }
    ui.runtime.sequence.as_ref().is_none_or(|sequence| {
        sequence.cues.len() <= 256
            && sequence.cues.iter().all(|cue| {
                if cue.elapsed_ms > 604_800_000
                    || cue.frame > 4096
                    || cue
                        .audio
                        .as_ref()
                        .is_some_and(|audio| audio.position_ms > 604_800_000)
                    || cue.kind != "final-battle-ending" && cue.final_ending.is_some()
                {
                    return false;
                }
                match cue.kind.as_str() {
                    "final-battle-ending" => super::final_ending::valid(cue),
                    "motion" => cue.motion.as_ref().is_some_and(|motion| {
                        !motion.frames.is_empty()
                            && motion.frames.len() <= 2048
                            && motion.cursor < motion.frames.len()
                            && motion.snapshot.is_object()
                    }),
                    "low-hp-warning" | "allocation-return" => cue.data["snapshot"].is_object(),
                    "payroll-return" => {
                        cue.frame == 0
                            && cue.data["landed"].is_boolean()
                            && cue.data["snapshot"]["mapId"].is_string()
                    }
                    super::competition::ARRIVAL_MAP => super::competition::valid_arrival_map(cue),
                    super::competition::RETURN_MAP => super::competition::valid_return_map(cue),
                    super::competition::CLEAR_RETURN => super::competition::valid_clear_return(cue),
                    super::competition::CLEAR_RANK_ENTRY => {
                        super::competition::valid_clear_rank_entry(cue)
                    }
                    super::competition::OPENING_END => super::competition::valid_opening_end(cue),
                    super::competition::PODIUM_END => super::competition::valid_podium_end(cue),
                    super::competition::QUIZ_INTRO_END => {
                        super::competition::valid_quiz_intro_end(cue)
                    }
                    super::competition::QUIZ_ROUND => super::competition::valid_quiz_round(cue),
                    super::competition::QUIZ_EXIT_CURSOR => {
                        super::competition::valid_quiz_exit_cursor(cue)
                    }
                    "competition-award-frame" => super::competition::valid_award_frame(cue),
                    "firebee-gameplay-frame" => super::minigames::valid_firebee_frame(cue),
                    "minigame-reward-frame" => super::minigames::valid_reward_frame(cue),
                    "hammer-loss-frame" => super::minigames::valid_hammer_loss_frame(cue),
                    "fire-loss-frame" => super::minigames::valid_fire_loss_frame(cue),
                    "skill-award" => {
                        cue.frame == 0
                            && cue.motion.is_none()
                            && cue.audio.is_none()
                            && rewards::valid_skill(&cue.data["effect"])
                    }
                    "mission-multiplier" => {
                        cue.frame == 0
                            && cue.motion.is_none()
                            && cue.audio.is_none()
                            && has_mission_multiplier(&cue.data)
                    }
                    "travel-flight" | "health-recovery" => {
                        cue.frame == 0
                            && cue.motion.is_none()
                            && cue.data["snapshot"]["mapId"].is_string()
                    }
                    "battle-frame" => {
                        let pending = &cue.data["snapshot"]["pending"];
                        pending["kind"] == "battle"
                            && pending["game"] == "ordinary"
                            && pending["state"]["phase"] == "finished"
                            && ["intro", "result"]
                                .contains(&s(&pending["state"], "/drawnScene/phase"))
                    }
                    "battle-help-frame" => {
                        let pending = &cue.data["snapshot"]["pending"];
                        let after = &cue.data["afterSnapshot"]["pending"];
                        pending["kind"] == "battle"
                            && pending["game"] == "ordinary"
                            && pending["state"]["help"] == true
                            && pending["state"]["drawnHelp"].is_object()
                            && after["kind"] == "battle"
                            && after["game"] == "ordinary"
                            && after["state"]["helpBackdrop"].is_object()
                    }
                    "background" => {
                        (1..=1024).contains(&n(&cue.data, "/frames"))
                            && cue.frame < n(&cue.data, "/frames") as u32
                    }
                    "portraits" => {
                        (1..=1024).contains(&a(&cue.data, "/positions").len())
                            && (cue.frame as usize) < a(&cue.data, "/positions").len()
                    }
                    "payroll" | "mastered" => {
                        (1..=4096).contains(&a(&cue.data, "/steps").len())
                            && (cue.frame as usize) < a(&cue.data, "/steps").len()
                            && (cue.kind == "mastered"
                                || (0..=2).contains(&n(&cue.data, "/mode"))
                                    && (-1..=24).contains(&n(&cue.data, "/career")))
                    }
                    "birthday" => s(&cue.data, "/resource").starts_with("install/bmp/"),
                    "lifeNotice" => (0..=1).contains(&n(&cue.data, "/index")),
                    "opening" => true,
                    "ending-movie-clear" => cue.frame == 0,
                    "prologue" => {
                        cue.data["movie"].is_null()
                            || serde_json::from_value::<virtual_life_core::epilogue::EndingMovie>(
                                cue.data["movie"].clone(),
                            )
                            .is_ok_and(|movie| movie.segment < 2 && movie.subtitle_index <= 17)
                    }
                    _ => {
                        super::native_interstitial::valid(cue)
                            || super::native_transformation::valid(cue)
                            || super::native_map_events::valid(cue)
                    }
                }
            })
    })
}
pub fn advance(ui: &mut PresentationState) {
    migrate_motion(ui);
    if let Some(q) = &mut ui.runtime.sequence {
        q.cues.pop_front();
        if q.cues.is_empty() {
            ui.runtime.sequence = None;
        }
    }
}

pub(crate) fn finish_payroll_return(frame: &SceneFrame, ui: &mut PresentationState) {
    if matches!(
        frame.submission,
        Some(PAYROLL_PASSED_MAP | PAYROLL_LANDED_MAP)
    ) && ui
        .runtime
        .sequence
        .as_ref()
        .and_then(|sequence| sequence.cues.front())
        .is_some_and(|cue| cue.kind == "payroll-return")
    {
        advance(ui);
    }
}

pub fn start_movie(ui: &mut PresentationState, kind: &str, snapshot: Value) {
    migrate_motion(ui);
    if kind == "prologue"
        && let Some(sequence) = &mut ui.runtime.sequence
    {
        sequence.cues.push_front(NativeCue {
            kind: kind.into(),
            serial: ui.runtime.frame_number,
            ..Default::default()
        });
        return;
    }
    ui.runtime.sequence = Some(NativeSequence {
        snapshot,
        cues: VecDeque::from([NativeCue {
            kind: kind.into(),
            serial: ui.runtime.frame_number,
            ..Default::default()
        }]),
    });
}

fn payroll_steps(c: &SceneContent<'_>, mode: usize) -> Vec<Value> {
    let r = &data()["payroll"];
    let panel = c.media(s(&r["panels"][mode], ""));
    let h = n(&panel, "/height");
    let unit = h / 16;
    let mut steps = Vec::new();
    for i in 0..9 {
        steps.push(json!({"kind":"open","top":(8-i)*unit,"height":i*unit*2,"delayMs":10}));
    }
    steps.push(json!({"kind":"panel","delayMs":500}));
    for frame in 0..n(&c.media(s(r, "/counter")), "/frameCount") {
        steps.push(json!({"kind":"counter","frame":frame,"delayMs":25}));
    }
    steps.push(json!({"kind":"panel","delayMs":500}));
    let count = n(&c.media(s(&r["animations"][mode], "")), "/frameCount");
    if mode == 2 {
        // 00423b70: the demotion bitmap falls with increasing 16px steps.
        steps.push(json!({"kind":"fall","y":0,"delayMs":0}));
        let (mut y, mut velocity) = (16, 16);
        while y < 254 {
            steps.push(json!({"kind":"fall","y":y,"delayMs":0}));
            velocity += 16;
            y += velocity;
        }
        // 00423F63..00423F88 submits map + panel before capturing the front
        // buffer for the bounce. A zero Sleep still has its own submission.
        steps.push(json!({"kind":"panel","delayMs":0}));
        for observed in a(r, "/demotionBounce") {
            let mut step = observed.clone();
            step["kind"] = json!("bounce");
            steps.push(step);
        }
        steps.push(json!({"kind":"map","delayMs":1000}));
    } else {
        for frame in 0..count - 1 {
            steps.push(json!({"kind":"animation","frame":frame,"delayMs":25}));
        }
        if mode == 1 {
            // 00423B70 submits the map, then its caller waits before Stop L.
            steps.push(json!({"kind":"map","delayMs":1000}));
        }
    }
    steps
}

fn payroll_held_counter(cue: &NativeCue) -> Option<&Value> {
    let steps = a(&cue.data, "/steps");
    let index = cue.frame as usize;
    (s(steps.get(index)?, "/kind") == "panel")
        .then(|| {
            index
                .checked_sub(1)
                .and_then(|previous| steps.get(previous))
        })
        .flatten()
        .filter(|step| s(step, "/kind") == "counter")
}

fn migrate_payroll(c: &SceneContent<'_>, ui: &mut PresentationState) {
    let Some(cue) = ui
        .runtime
        .sequence
        .as_mut()
        .and_then(|sequence| sequence.cues.front_mut())
    else {
        return;
    };
    // Only the exact historical array is recognized. Preserve the selected
    // frame, partial wait and audio ownership; never insert a missed past frame.
    if cue.kind != "payroll"
        || n(&cue.data, "/mode") != 2
        || a(&cue.data, "/steps").len() != 62
        || cue.frame >= 31
    {
        return;
    }
    let mut legacy = payroll_steps(c, 2);
    let Some(index) = legacy
        .windows(2)
        .position(|pair| s(&pair[0], "/kind") == "fall" && s(&pair[1], "/kind") == "panel")
        .map(|index| index + 1)
    else {
        return;
    };
    let postfall = legacy.remove(index);
    if (cue.frame as usize) < index && a(&cue.data, "/steps") == legacy {
        cue.data["steps"]
            .as_array_mut()
            .unwrap()
            .insert(index, postfall);
    }
}

mod actions;
pub use actions::*;

mod lifecycle;
pub use lifecycle::*;

pub fn compose(f: &mut SceneFrame, c: &SceneContent<'_>, ui: &PresentationState) -> bool {
    let Some(sequence) = &ui.runtime.sequence else {
        return false;
    };
    let Some(cue) = sequence.cues.front() else {
        return false;
    };
    f.key = format!("native-presentation:{}:{}", cue.kind, cue.serial);
    if super::native_interstitial::compose(f, c, ui, cue)
        || super::native_transformation::compose(f, c, ui, cue)
        || super::native_map_events::compose(f, c, ui, cue)
    {
        return true;
    }
    match cue.kind.as_str() {
        "skill-award" => rewards::skill(f, c, &sequence.snapshot, cue),
        "mission-multiplier" => rewards::multiplier(f, cue),
        "travel-flight" | "health-recovery" => {
            let snapshot = &cue.data["snapshot"];
            map::compose(f, c, snapshot, ui);
            f.controls.clear();
            f.hold_while_loading = true;
            if cue.kind == "travel-flight" {
                const TITLE: &str = "install/ani/flyword.flc";
                const PLANE: &str = "install/ani/flyball.flc";
                f.required_resources.extend([TITLE.into(), PLANE.into()]);
                if cue.elapsed_ms < 550 {
                    let title = sprite(f, "flight-title", TITLE, 56, 183, 210);
                    f.sprites[title].frame = (cue.elapsed_ms / 50) as u32;
                } else {
                    let elapsed = (cue.elapsed_ms - 550).min(1350) as i32;
                    let width = n(&c.media(PLANE), "/width").max(1);
                    let plane = sprite(
                        f,
                        "flight-plane",
                        PLANE,
                        -width + (640 + width) * elapsed / 1350,
                        140,
                        210,
                    );
                    f.sprites[plane].frame =
                        (elapsed as u32 / 65) % n(&c.media(PLANE), "/frameCount").max(1) as u32;
                    f.sprites[plane].clip = Some(Rect::new(0, 30, 640, 450));
                }
                skip(f, "跳过飞行", true);
            } else {
                // 00415F0D redraws the recovered map and HUD. Keep the cost
                // accessible without covering the map with another panel.
                f.description = format!("生命恢复，支付 {} 元", n(&cue.data, "/recoveryCost"));
            }
        }
        "ending-movie-clear" => f.requests.push(SceneRequest::CursorHidden(true)),
        super::competition::ARRIVAL_MAP => super::competition::compose_arrival_map(f, c, ui, cue),
        super::competition::CLEAR_RETURN | super::competition::CLEAR_RANK_ENTRY => {
            f.submission = Some(if cue.kind == super::competition::CLEAR_RETURN {
                super::competition::CLEAR_RETURN_SUBMISSION
            } else {
                super::competition::CLEAR_RANK_ENTRY_SUBMISSION
            });
            f.requests.push(SceneRequest::CursorHidden(true));
        }
        super::competition::RETURN_MAP => {
            f.submission = Some(super::competition::RETURN_MAP_SUBMISSION);
            f.hold_while_loading = true;
            map::compose(f, c, &cue.data["snapshot"], ui);
            for control in &mut f.controls {
                control.enabled = false;
            }
            f.tick = None;
        }
        super::competition::OPENING_END
        | super::competition::PODIUM_END
        | super::competition::QUIZ_INTRO_END
        | super::competition::QUIZ_ROUND
        | super::competition::QUIZ_EXIT_CURSOR => {
            super::competition::compose_terminal_frame(f, c, ui, cue)
        }
        "minigame-reward-frame" => super::minigames::compose_reward_frame(f, c, cue, ui),
        "hammer-loss-frame" => super::minigames::compose_hammer_loss_frame(f, c, cue, ui),
        "fire-loss-frame" => super::minigames::compose_fire_loss_frame(f, c, cue, ui),
        "firebee-gameplay-frame" => {
            super::minigames::compose(f, c, &cue.data["snapshot"], ui);
            f.controls.clear();
            f.tick = None;
        }
        "competition-award-frame" => {
            super::competition::compose(f, c, &cue.data["snapshot"], ui);
            if cue.data["snapshot"]["pending"]["state"]["phase"] == "moneyPrize" {
                f.submission = Some(super::competition::MONEY_END_SUBMISSION);
            }
            f.controls.clear();
            f.tick = None;
        }
        "battle-frame" | "battle-help-frame" => {
            super::battle::compose(f, c, &cue.data["snapshot"], ui);
            f.controls.clear();
            f.tick = None;
        }
        "low-hp-warning" => {
            map::compose(f, c, &cue.data["snapshot"], ui);
            f.controls.clear();
            f.tick = None;
        }
        "allocation-return" => {
            map::compose(f, c, &cue.data["snapshot"], ui);
            for control in &mut f.controls {
                control.enabled = false;
            }
            f.tick = None;
            f.hold_while_loading = true;
        }
        "background" | "portraits" => {
            let mut snapshot = sequence.snapshot.clone();
            snapshot["scene"] = cue.scene.clone();
            snapshot["pending"] = json!({"kind":"dialogue","text":""});
            let restored = cue
                .n1_surfaces
                .is_none()
                .then(|| N1Surfaces::restored(c, &cue.scene));
            map::event(
                f,
                c,
                &snapshot,
                ui,
                cue.n1_surfaces.as_ref().or(restored.as_ref()),
            );
            f.texts.clear();
            f.controls.clear();
            f.requests.push(SceneRequest::CursorHidden(true));
            f.sprites
                .retain(|sp| !sp.id.starts_with("event-talk") && !sp.id.starts_with("event-next"));
            if cue.kind == "portraits" {
                f.hold_while_loading = true;
                let mode = n(&cue.data, "/transition");
                let x = cue.data["positions"][cue.frame as usize]
                    .as_i64()
                    .unwrap_or(70) as i32;
                if mode != 1 && mode != 2 && x != 70 {
                    f.sprites.retain(|sp| !sp.id.contains("PortraitResource"));
                } else if mode == 1 {
                    for sp in &mut f.sprites {
                        if sp.id == "leftPortraitResource" {
                            sp.x = x;
                        } else if sp.id == "rightPortraitResource" {
                            sp.x = 640 - x - 88;
                        }
                    }
                }
            }
        }
        "payroll-return" => {
            map::compose(f, c, &cue.data["snapshot"], ui);
            f.controls.clear();
            f.submission = Some(if b(&cue.data, "/landed") {
                PAYROLL_LANDED_MAP
            } else {
                PAYROLL_PASSED_MAP
            });
            f.hold_while_loading = true;
        }
        "birthday" | "lifeNotice" | "payroll" | "mastered" => {
            let snapshot = if cue.data["snapshot"].is_object() {
                &cue.data["snapshot"]
            } else {
                &sequence.snapshot
            };
            if !snapshot["mapId"].is_null() {
                let mut map_snapshot = snapshot.clone();
                if matches!(cue.kind.as_str(), "payroll" | "mastered")
                    && let Some(money) = payroll_hud_money(cue, snapshot)
                {
                    map_snapshot["stats"]["money"] = json!(money);
                }
                map::compose(f, c, &map_snapshot, ui);
            }
            f.controls.clear();
            if cue.kind == "payroll" {
                payroll(f, c, cue, snapshot);
                super::native_payroll::compose(f, c, ui, cue);
            } else if cue.kind == "mastered" {
                f.hold_while_loading = true;
                let path = s(&data()["payroll"], "/masteredAnimation");
                let i = sprite(f, "career-mastered", path, 220, 0, 220);
                f.sprites[i].frame = cue
                    .frame
                    .min(n(&c.media(path), "/frameCount").saturating_sub(1) as u32);
                f.sprites[i].transparent = Transparency::FirstPixel;
                super::native_payroll::compose(f, c, ui, cue);
            } else {
                f.hold_while_loading = snapshot["_actorFrame"].is_u64();
                let resource = if cue.kind == "birthday" {
                    s(&cue.data, "/resource")
                } else {
                    s(&data()["lifeNotices"][n(&cue.data, "/index") as usize], "")
                };
                let i = sprite(f, "map-notice", resource, 195, 120, 220);
                f.sprites[i].transparent = Transparency::FirstPixel;
                if cue.kind == "birthday"
                    && !(ui.runtime.device_audio
                        && cue.audio.as_ref().is_some_and(|audio| audio.finished))
                {
                    positioned_sound(
                        f,
                        "birthday-sound",
                        s(data(), "/birthdaySound"),
                        if ui.runtime.device_audio {
                            cue.audio
                                .as_ref()
                                .map_or(cue.elapsed_ms, |audio| audio.position_ms)
                        } else {
                            cue.elapsed_ms
                        },
                        false,
                        cue.serial,
                    );
                    f.sounds.last_mut().unwrap().preserve_cursor = true;
                }
                skip(f, "继续人生", true);
            }
        }
        "opening" | "prologue" => {
            let r = &data()["prologue"];
            if cue.kind == "opening" || cue.data["movie"].is_null() {
                let prefix = if cue.kind == "opening" {
                    "opening"
                } else {
                    "movie"
                };
                let fps = s(&r[format!("{prefix}Metadata")], "/frameRate")
                    .split('/')
                    .next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(24);
                f.video = Some(SceneVideo {
                    resource_id: s(r, &format!("/{prefix}")).into(),
                    time_ms: cue.elapsed_ms,
                    fps,
                    bounds: Rect::new(0, 60, 640, 360),
                });
                let audio = if cue.kind == "opening" {
                    s(r, "/openingAudio")
                } else {
                    s(&c.rules["epilogue"], "/music")
                };
                if c.manifest["resources"].get(audio).is_some() {
                    positioned_sound(
                        f,
                        if cue.kind == "opening" {
                            "opening-audio"
                        } else {
                            "prologue-music"
                        },
                        audio,
                        cue.elapsed_ms,
                        cue.kind == "prologue",
                        cue.serial,
                    );
                }
            } else {
                // During a clip handoff keep the already submitted picture on
                // the canvas until the successor has decoded its first frame.
                f.hold_while_loading = true;
                ending::movie(
                    f,
                    &json!({"movie":cue.data["movie"],"victory":false}),
                    &movie_rules(c),
                );
                // The reused renderer also adds an ending-domain action;
                // opening input belongs solely to this presentation queue.
                f.controls.clear();
                if let Some(music) = f
                    .sounds
                    .iter_mut()
                    .find(|sound| sound.id == "ending-movie-music")
                {
                    music.id = "prologue-music".into();
                    music.position_ms = Some(cue.elapsed_ms);
                    music.restart_serial = cue.serial;
                }
            }
            skip(f, "跳过开场影片", false);
            if cue.kind == "opening" {
                // Startup Escape is polled as held input by the input system.
                f.controls.last_mut().unwrap().keys.clear();
            }
        }
        _ => {}
    }
    true
}

mod payroll;
use payroll::*;

pub fn background(f: &mut SceneFrame, c: &SceneContent<'_>, scene: &Value, ui: &PresentationState) {
    let mode = n(scene, "/backgroundMode");
    let frame = ui.runtime.background.frame;
    if mode == 7 && frame >= 41 {
        return;
    }
    let resource = c.resolve(s(scene, "/backgroundResource"));
    if resource.is_empty() {
        return;
    }
    f.camera = CameraState::new(format!(
        "event/{}",
        resource
            .rsplit('/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
    ));
    let meta = c.media(&resource);
    let framed = n(&meta, "/width") == 500 && n(&meta, "/height") == 268;
    let (x, y) = if framed { (70, 31) } else { (0, 0) };
    let clip = Rect::new(
        x,
        y,
        n(&meta, "/width").max(0) as u32,
        n(&meta, "/height").max(0) as u32,
    );
    if mode == 2 && frame % 21 < 5 || mode == 3 && (frame % 41 + 1) < 2 {
        f.fills.push(SceneFill {
            id: "event-background-flash".into(),
            bounds: clip,
            color: [255; 4],
            z: 2,
            ..Default::default()
        });
        return;
    }
    if (mode == 5 || mode == 6) && framed {
        let progress = frame.min(100);
        let progress = if mode == 5 { progress } else { 100 - progress };
        for row in 0..268 {
            let wave = n(
                &data()["background"]["wave"],
                &format!("/{}", (frame as usize % 67 + row as usize % 67) % 67),
            );
            let offset = (wave as f64
                * progress as f64
                * data()["background"]["waveFactor"].as_f64().unwrap()
                + data()["background"]["waveOrigin"].as_f64().unwrap())
            .trunc() as i32;
            let i = sprite(
                f,
                &format!("event-background-row-{row}"),
                &resource,
                offset,
                y + row,
                2,
            );
            f.sprites[i].role = Role::Event;
            f.sprites[i].source = Some(Rect::new(0, row, 500, 1));
            f.sprites[i].clip = Some(clip);
            f.sprites[i].transparent = Transparency::Opaque;
        }
        return;
    }
    let dy = if mode == 1 {
        [-2, 0, 2][frame as usize % 3]
    } else {
        0
    };
    let i = sprite(f, "event-background", resource, x, y + dy, 2);
    let sp = &mut f.sprites[i];
    sp.role = Role::Event;
    sp.transparent = Transparency::Opaque;
    sp.clip = Some(clip);
    sp.palette_effect = super::n1_palette::background_effect(mode, frame);
}

#[cfg(all(test, framework_regression))]
crate::regression!("presentation/events");
