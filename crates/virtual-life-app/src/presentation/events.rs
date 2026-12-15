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
        serde_json::from_str(include_str!(
            "../../../../assets/catalog/native-events.json"
        ))
        .unwrap()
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
pub(crate) fn audio_identity(cue: &NativeCue) -> Option<(&'static str, &'static str)> {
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
                            && skill_award(&cue.data["effect"]).is_some()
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

pub fn accept(
    c: &SceneContent<'_>,
    previous: &Value,
    next: &Value,
    effects: &[Value],
    ui: &mut PresentationState,
) {
    // StartGame receives its successful response while still in Profile.
    // Keep that entry behind the prologue which the caller prepends afterward.
    // Rejected profiles have no newGameStarted event and retain the old screen.
    let new_game = effects
        .iter()
        .any(|effect| s(effect, "/type") == "newGameStarted");
    if ui.screen != Screen::Game && !new_game {
        return;
    }
    migrate_motion(ui);
    // 00419d20 recreates the map buffer even when the map ID is unchanged.
    // Decoration serials record each actual load, including multi-effect replies.
    let old_generation = ui.runtime.map_music_generation;
    let old_load = previous
        .pointer("/mapDecorations/loadSerial")
        .and_then(Value::as_u64);
    let new_load = next
        .pointer("/mapDecorations/loadSerial")
        .and_then(Value::as_u64);
    let reloads = if new_game {
        1
    } else {
        match (old_load, new_load) {
            (Some(old), Some(new)) if old != new => new.checked_sub(old).unwrap_or(1),
            _ => 0,
        }
    };
    ui.runtime.map_music_generation = old_generation.wrapping_add(reloads);
    let mut cues = VecDeque::new();
    let mut n1_palettes = super::n1_palette::N1PalettePlan::new(c, previous, ui);
    let mut visible = context(previous, &Value::Null);
    let mut map_music_stopped = ui.runtime.map_music_stopped;
    if let Some(draws) = super::competition::quiz_exit_cues(previous, next, effects, ui) {
        cues.extend(
            draws
                .into_iter()
                .map(|cue| with_map_music(cue, map_music_stopped)),
        );
    }
    let mut allocation_return = false;
    let mut last_walk = None;
    let mut payday_walk = None;
    let mut entry_walk = false;
    let new_competition =
        super::competition::is_arrival(next) && !super::competition::is_arrival(previous);
    let mut arrival_map = false;
    for effect in effects {
        let kind = s(effect, "/type");
        n1_palettes.opcode(c, effect, next);
        if kind == "statsAllocated" {
            allocation_return = true;
        }
        if kind == "diceRolled" {
            map_music_stopped = false;
        } else if matches!(
            kind,
            "newGameStarted"
                | "reincarnated"
                | "eventSceneEntered"
                | "eventSceneLeft"
                | "spiritAttached"
                | "spiritEncounterFinished"
                | "spiritDeparted"
                | "experienceLevelChanged"
                | "careerChanged"
                | "lowHpWarning"
                | "birthday"
                | "lifeNotice"
                | "missionAccepted"
                | "stageChanged"
                | "mapDeparture"
                | "travelStarted"
                | "travelEnded"
                | "studyStarted"
                | "studyEnded"
        ) || matches!(kind, "tileTriggered" | "payday") && b(effect, "/landed")
        {
            // These native calls run after 004159a0's final-tile Stop, or
            // before the first map Play during startup. Manual map panels and
            // re-reading a mission never enter this event path.
            map_music_stopped = true;
        }
        if effect["context"].is_object() {
            visible = context(&visible, &effect["context"]);
        }
        if matches!(kind, "diceRolled" | "moved") {
            last_walk = None;
            payday_walk = None;
            if kind == "diceRolled" {
                entry_walk = b(effect, "/entryStep");
            }
            let first_entry_step = kind == "moved" && std::mem::take(&mut entry_walk);
            if let Some(cue) = super::clocks::motion_cue(
                c,
                &visible,
                effect,
                !next["pending"].is_null(),
                first_entry_step,
            ) {
                if kind == "moved"
                    && std::mem::take(&mut allocation_return)
                    && let Some(motion) = &cue.motion
                {
                    // 00415A39 submits the settled map and cursor
                    // before 00415A57 advances the walker.
                    cues.push_back(with_map_music(
                        NativeCue {
                            kind: "allocation-return".into(),
                            data: json!({"snapshot":motion.snapshot}),
                            ..Default::default()
                        },
                        false,
                    ));
                }
                if let Some(pose) = cue
                    .motion
                    .as_ref()
                    .and_then(|motion| motion.frames.last())
                    .filter(|pose| pose.walking)
                    && let Some(tile) = a(effect, "/tiles").last()
                {
                    last_walk = Some((visible["mapId"].clone(), tile.clone(), pose.clone()));
                }
                cues.push_back(with_map_music(cue, false));
            }
            if kind == "moved" {
                if let Some(tile) = a(effect, "/tiles").last() {
                    visible["tileId"] = tile.clone();
                }
                if !effect["facing"].is_null() {
                    visible["mapFacing"] = effect["facing"].clone();
                }
                if b(effect, "/landed") {
                    map_music_stopped = true;
                }
            }
            continue;
        }
        for mut cue in super::native_interstitial::cues(previous, next, effect)
            .into_iter()
            .chain(super::native_map_events::cues(c, previous, next, effect))
            .chain(super::native_transformation::cues(previous, next, effect))
        {
            match cue.kind.as_str() {
                "zoom-enter" => {
                    let snapshot = &mut cue.data["snapshot"];
                    if let Some((_, _, pose)) = last_walk.as_ref().filter(|(map, tile, _)| {
                        *map == snapshot["mapId"] && *tile == snapshot["tileId"]
                    }) {
                        map::apply_pose(snapshot, pose);
                    }
                }
                "career-transformation" => {
                    let before = &mut cue.data["before"];
                    if let Some((_, _, pose)) = last_walk.as_ref().filter(|(map, tile, _)| {
                        *map == before["mapId"] && *tile == before["tileId"]
                    }) {
                        map::apply_pose(before, pose);
                    } else if cues.iter().any(|cue| cue.kind == "zoom-leave")
                        && let Some(actor) =
                            ui.runtime.event_map_frame.as_ref().and_then(|frame| {
                                frame.sprites.iter().find(|sp| sp.id == "map-player")
                            })
                    {
                        // The lander's animation survives the event window and the return zoom.
                        // 0041991F draws that old object before 00419AB0 creates its replacement.
                        before["_actorFrame"] = json!(actor.frame);
                    }
                }
                _ => {}
            }
            cues.push_back(with_map_music(cue, map_music_stopped));
        }
        if kind != "payday" && effect["afterContext"].is_object() {
            visible = context(&visible, &effect["afterContext"]);
        }
        let mut cue = NativeCue {
            scene: effect["scene"].clone(),
            data: effect.clone(),
            ..Default::default()
        };
        match kind {
            "skillApplied" if skill_award(&effect["effect"]).is_some() => {
                cue.kind = "skill-award".into()
            }
            "missionResolved" if has_mission_multiplier(effect) => {
                cue.kind = "mission-multiplier".into()
            }
            "turnCompleted" if new_competition => {
                arrival_map = true;
                if b(effect, "/outcome/recoveredFromZeroHp") {
                    // 00415F0D redraws after recovery, before the birthday check.
                    let mut snapshot = next.clone();
                    snapshot["stats"]["age"] = previous["stats"]["age"].clone();
                    snapshot["life"]["year"] = previous["life"]["year"].clone();
                    cues.push_back(with_map_music(
                        NativeCue {
                            kind: super::competition::ARRIVAL_MAP.into(),
                            data: json!({"snapshot":snapshot,"recovery":true}),
                            ..Default::default()
                        },
                        map_music_stopped,
                    ));
                }
                continue;
            }
            "turnCompleted" if effect["recoveryContext"]["mapId"].is_string() => {
                cue.kind = "health-recovery".into();
                cue.data["snapshot"] = context(&visible, &effect["recoveryContext"]);
            }
            "travelStarted" if effect["beforeContext"]["mapId"].is_string() => {
                cue.kind = "travel-flight".into();
                cue.data["snapshot"] = context(&visible, &effect["beforeContext"]);
            }
            "reincarnated"
                if s(previous, "/pending/kind") == "ending"
                    && s(previous, "/pending/state/phase") == "movie"
                    && !b(previous, "/pending/state/victory") =>
            {
                // 00452258 clears the front before the caller paints the next life.
                cue.kind = "ending-movie-clear".into();
                cues.push_front(with_map_music(cue, true));
                continue;
            }
            "minigameCompleted" if effect["rewardFrame"].is_object() => {
                cue.kind = "minigame-reward-frame".into();
                let mut snapshot = previous.clone();
                snapshot["pending"] =
                    json!({"kind":"minigame","game":effect["game"],"state":effect["rewardFrame"]});
                cue.data = json!({"snapshot":snapshot});
                if effect["game"] == "hammer" {
                    cue.data["pointer"] = json!([ui.pointer.0, ui.pointer.1]);
                    cue.data["pressed"] = json!(ui.pressed.is_some());
                }
                if !super::minigames::valid_reward_frame(&cue) {
                    continue;
                }
            }
            "minigameCompleted"
                if effect["game"] == "hammer" && effect["lossFrame"].is_object() =>
            {
                cue.kind = "hammer-loss-frame".into();
                let mut snapshot = previous.clone();
                snapshot["pending"] =
                    json!({"kind":"minigame","game":"hammer","state":effect["lossFrame"]});
                cue.data = json!({"snapshot":snapshot,"pointer":[ui.pointer.0,ui.pointer.1],"pressed":ui.pressed.is_some()});
                if !super::minigames::valid_hammer_loss_frame(&cue) {
                    continue;
                }
            }
            "minigameCompleted" if effect["game"] == "fire" && effect["lossFrame"].is_object() => {
                cue.kind = "fire-loss-frame".into();
                let mut snapshot = previous.clone();
                snapshot["pending"] =
                    json!({"kind":"minigame","game":"fire","state":effect["lossFrame"]});
                cue.data = json!({"snapshot":snapshot});
                if !super::minigames::valid_fire_loss_frame(&cue) {
                    continue;
                }
            }
            "finalBattleCompleted" => {
                cue = super::final_ending::cue(c, previous, effect, ui);
                if !super::final_ending::valid(&cue) {
                    continue;
                }
            }
            "firebeeGameplayFrame" => {
                cue.kind = "firebee-gameplay-frame".into();
                let mut snapshot = previous.clone();
                snapshot["pending"] =
                    json!({"kind":"minigame","game":"firebee","state":effect["drawnState"]});
                snapshot["pending"]["state"]["phase"] = json!("playing");
                cue.data = json!({"snapshot":snapshot,"completed":effect["completed"]});
                if !super::minigames::valid_firebee_frame(&cue) {
                    continue;
                }
            }
            "competitionPodiumFrame" => {
                let Some(frame) = super::competition::podium_end_cue(previous, effect) else {
                    continue;
                };
                cue = frame;
            }
            "competitionAwardFrame" => {
                cue.kind = "competition-award-frame".into();
                let mut snapshot = previous.clone();
                let state = &mut snapshot["pending"]["state"];
                state["phase"] = effect["phase"].clone();
                state["animation"] = effect["animation"].clone();
                state["clockMs"] = effect["clockMs"].clone();
                cue.data = json!({"snapshot":snapshot,"completed":effect["completed"]});
            }
            "competitionCompleted" => {
                if n(effect, "/prize") <= 0 {
                    // Without a money fade, the module still clears both surfaces at 0044C800.
                    cues.push_back(with_map_music(
                        NativeCue {
                            kind: super::competition::CLEAR_RETURN.into(),
                            data: json!({"snapshot":previous}),
                            ..Default::default()
                        },
                        map_music_stopped,
                    ));
                }
                // 00416003 draws a fresh map before the normal map loop can dispatch buttons.
                cue.kind = super::competition::RETURN_MAP.into();
                cue.data = json!({"snapshot":next});
                if super::competition::valid_return_map(&cue) {
                    cues.push_back(with_map_music(cue, false));
                }
                continue;
            }
            "battleHelpReturned" => {
                cue.kind = "battle-help-frame".into();
                let mut after = previous.clone();
                after["pending"] =
                    json!({"kind":"battle","game":"ordinary","state":effect["drawnState"]});
                let mut snapshot = after.clone();
                let state = &mut snapshot["pending"]["state"];
                state["help"] = json!(true);
                state["helpBackdrop"] = Value::Null;
                state["drawnScene"] = Value::Null;
                state["sounds"] = json!([]);
                state["soundStops"] = json!([]);
                state["soundSerial"] = previous["pending"]["state"]["soundSerial"].clone();
                cue.data = json!({"snapshot":snapshot,"afterSnapshot":after});
            }
            "battleCompleted" if effect["drawnState"].is_object() => {
                cue.kind = "battle-frame".into();
                let mut snapshot = previous.clone();
                snapshot["pending"] =
                    json!({"kind":"battle","game":"ordinary","state":effect["drawnState"]});
                cue.data = json!({"snapshot":snapshot});
            }
            "background" => {
                cue.kind = "background".into();
                cue.data["frames"] = json!(45);
            }
            "portraits" => {
                cue.kind = "portraits".into();
                let (mut x, mut speed) = (0, 24);
                let mut xs = Vec::new();
                loop {
                    xs.push(x);
                    x += speed / 2;
                    speed = (speed - 1).max(2);
                    if x > 69 {
                        break;
                    }
                }
                xs.extend(std::iter::repeat_n(70, 50));
                cue.data["positions"] = json!(xs);
                cue.data["frames"] = json!(xs.len());
            }
            "clearPortraits" => {
                if n(effect, "/holdFrames") == 0 {
                    continue;
                }
                cue.kind = "background".into();
                cue.data["frames"] = effect["holdFrames"].clone();
            }
            "birthday" | "lifeNotice" => {
                cue.kind = kind.into();
                let mut snapshot = visible.clone();
                if !effect["context"].is_object() {
                    snapshot["stats"] = next["stats"].clone();
                    snapshot["life"]["year"] = next["life"]["year"].clone();
                }
                if let Some((view, pose)) = &payday_walk
                    && same_payday_actor(view, &snapshot)
                {
                    map::apply_pose(&mut snapshot, pose);
                }
                cue.data["snapshot"] = snapshot;
            }
            "lowHpWarning" => {
                cue.kind = "low-hp-warning".into();
                cue.data["snapshot"] = visible.clone();
            }
            "payday" => {
                let payroll_owner = n(next, "/lastSeq") as u64 * 1024 + cues.len() as u64;
                cue.data["payrollOwner"] = json!(payroll_owner);
                let outcome = &effect["outcome"];
                let mut before = context(&visible, &effect["beforeContext"]);
                let mut after = context(&before, &effect["afterContext"]);
                let hud_money = before["stats"]["money"].clone();
                if !effect["afterContext"].is_object() {
                    // Compatibility with historical effect recordings; current
                    // domain responses provide both original-time contexts.
                    after["stats"]["money"] =
                        json!(n(&before, "/stats/money") + n(outcome, "/total"));
                    after["life"]["professionLevel"] = outcome["level"].clone();
                }
                let mut pay_map = after.clone();
                let mut return_map = context(&after, &effect["returnContext"]);
                let walk = last_walk
                    .as_ref()
                    .filter(|(map, tile, _)| *map == after["mapId"] && *tile == after["tileId"]);
                if let Some((_, _, pose)) = walk {
                    // The salary draw and the immediate caller redraw reuse
                    // the animation object selected by the last walking step.
                    map::apply_pose(&mut before, pose);
                    map::apply_pose(&mut pay_map, pose);
                    map::apply_pose(&mut return_map, pose);
                    if b(effect, "/landed") {
                        payday_walk = Some((return_map.clone(), pose.clone()));
                    }
                }
                cue.data["snapshot"] = pay_map.clone();
                cue.data["hudMoney"] = hud_money.clone();
                if outcome["level"] != outcome["previousLevel"] {
                    let mode = if n(outcome, "/level") > n(outcome, "/previousLevel") {
                        1
                    } else {
                        2
                    };
                    let mut change = cue.clone();
                    change.data["snapshot"] = before;
                    change.kind = "payroll".into();
                    change.data["mode"] = json!(mode);
                    change.data["steps"] = json!(payroll_steps(c, mode));
                    cues.push_back(with_map_music(change, map_music_stopped));
                }
                cue.kind = "payroll".into();
                cue.data["mode"] = json!(0);
                cue.data["steps"] = json!(payroll_steps(c, 0));
                cues.push_back(with_map_music(cue, map_music_stopped));
                if b(outcome, "/mastered") {
                    let count = n(
                        &c.media(s(&data()["payroll"], "/masteredAnimation")),
                        "/frameCount",
                    );
                    let mut steps: Vec<_> = (0..count).map(|_| json!({"delayMs":25})).collect();
                    steps.push(json!({"delayMs":500}));
                    cues.push_back(with_map_music(
                        NativeCue {
                            kind: "mastered".into(),
                            data: json!({"steps":steps,"snapshot":pay_map,"landed":effect["landed"],
                            "payrollOwner":payroll_owner,"hudMoney":hud_money}),
                            ..Default::default()
                        },
                        map_music_stopped,
                    ));
                }
                if walk.is_some() {
                    cues.push_back(with_map_music(
                        NativeCue {
                            kind: "payroll-return".into(),
                            data: json!({"snapshot":return_map,"landed":b(effect,"/landed")}),
                            ..Default::default()
                        },
                        map_music_stopped,
                    ));
                }
                visible = context(&after, &effect["returnContext"]);
                continue;
            }
            _ => continue,
        }
        if matches!(cue.kind.as_str(), "background" | "portraits") {
            n1_palettes.record_cue(&mut cue);
        }
        cues.push_back(with_map_music(cue, map_music_stopped));
    }
    ui.runtime.n1_surfaces = n1_palettes.surfaces;
    if arrival_map {
        // 00415FF2 redraws after the turn notices and before loading the balloon.
        cues.push_back(with_map_music(
            NativeCue {
                kind: super::competition::ARRIVAL_MAP.into(),
                data: json!({"snapshot":next,"recovery":false}),
                ..Default::default()
            },
            map_music_stopped,
        ));
    }
    if let Some(cue) = super::competition::frame_boundary_cue(previous, next) {
        cues.push_back(with_map_music(cue, map_music_stopped));
    }
    // A settled domain response can precede its final visible cues. Those cues
    // retain the stopped state above; only their exhausted queue exposes Play.
    ui.runtime.map_music_stopped = map_music_stopped && s(next, "/phase") != "playing";
    if cues.is_empty() {
        return;
    }
    for (i, cue) in cues.iter_mut().enumerate() {
        cue.serial = n(next, "/lastSeq") as u64 * 1024 + i as u64;
        let snapshot = cue
            .motion
            .as_ref()
            .map(|motion| &motion.snapshot)
            .unwrap_or(&cue.data["snapshot"]);
        let load = snapshot
            .pointer("/mapDecorations/loadSerial")
            .and_then(Value::as_u64);
        let elapsed = if new_game {
            reloads
        } else {
            match (old_load, load) {
                (Some(old), Some(current)) => current.saturating_sub(old).min(reloads),
                _ => 0,
            }
        };
        cue.map_music_generation = Some(old_generation.wrapping_add(elapsed));
    }
    // Retain the legacy sequence-level background for old recordings. New map
    // cues own their snapshot, including every intermediate passing payday.
    let mut snapshot = previous.clone();
    snapshot["stats"] = next["stats"].clone();
    if snapshot["life"].is_object() {
        snapshot["life"]["year"] = next["life"]["year"].clone();
    }
    for effect in effects {
        if s(effect, "/type") == "moved"
            && let Some(tile) = a(effect, "/tiles").last()
        {
            snapshot["tileId"] = tile.clone();
        }
    }
    snapshot["pending"] = Value::Null;
    snapshot["scene"] = Value::Null;
    if let Some(sequence) = &mut ui.runtime.sequence {
        sequence.cues.extend(cues);
    } else {
        ui.runtime.sequence = Some(NativeSequence { snapshot, cues });
    }
    super::native_payroll::prepare(c, ui);
}

pub fn advance_scene(scene: &Value, ui: &mut PresentationState, dt: u32) {
    let key = format!(
        "{}:{}:{}",
        s(scene, "/patternResource"),
        n(scene, "/patternScrollMode"),
        n(scene, "/patternSerial")
    );
    let p = &mut ui.runtime.pattern;
    if !p.key.is_empty() {
        p.elapsed = p.elapsed.saturating_add(u64::from(dt));
    }
    if p.key != key {
        *p = PatternAnimationState {
            key,
            elapsed: p.elapsed,
            direction: p.direction,
            ..Default::default()
        };
    }
    if p.elapsed > 250 {
        p.elapsed = 0;
        let mode = n(scene, "/patternScrollMode");
        if mode == 3 || mode == 4 {
            p.x -= if mode == 4 { p.direction } else { 1 };
        }
        if mode == 1 || mode == 4 {
            p.y += 1
        } else if mode == 2 || mode == 3 {
            p.y -= 1;
        }
        if p.x < 0 {
            p.x = 640;
        } else if p.x > 640 {
            p.x = 0;
        }
        if p.y < 0 {
            p.y = 480;
        } else if p.y > 480 {
            p.y = 0;
        }
        p.counter = (p.counter + 1) % 3;
        if p.counter == 0 && mode == 4 {
            p.direction *= -1;
        }
    }
    let key = format!(
        "{}:{}:{}",
        s(scene, "/backgroundResource"),
        n(scene, "/backgroundMode"),
        n(scene, "/backgroundSerial")
    );
    let bg = &mut ui.runtime.background;
    if bg.key != key {
        *bg = BackgroundAnimationState {
            key,
            started: true,
            ..Default::default()
        };
    } else if bg.started {
        bg.frame = bg.frame.saturating_add(1);
    } else {
        bg.started = true;
    }
}

fn movie_rules(c: &SceneContent<'_>) -> Value {
    let mut rules = c.rules["epilogue"].clone();
    rules["subtitles"] = json!([
        data()["prologue"]["subtitles"],
        data()["prologue"]["subtitles"]
    ]);
    rules["narration"] = json!([
        data()["prologue"]["narration"],
        data()["prologue"]["narration"]
    ]);
    rules
}
pub fn update(c: &SceneContent<'_>, ui: &mut PresentationState, dt: u32) {
    migrate_motion(ui);
    ui.runtime
        .map
        .last_draw_clock
        .get_or_insert(ui.runtime.map.clock);
    ui.runtime.map.clock = ui.runtime.map.clock.saturating_add(u64::from(dt));
    let mut elapsed = dt;
    // Zero-duration markers and completed steps hand off in order, without an
    // extra displayed frame or giving the next step the previous one's time.
    for _ in 0..256 {
        if !update_front(c, ui, elapsed) {
            break;
        }
        elapsed = 0;
    }
}

fn update_front(c: &SceneContent<'_>, ui: &mut PresentationState, dt: u32) -> bool {
    super::final_ending::prepare(c, ui);
    migrate_payroll(c, ui);
    super::native_terrain::prepare(c, &Value::Null, ui);
    super::native_payroll::advance(c, ui, dt);
    // 004159a0 saves the landed map before entering N1; 00410760 expands
    // exactly that buffer again, even after dialogue changed player stats.
    let entering = ui
        .runtime
        .sequence
        .as_ref()
        .and_then(|sequence| sequence.cues.front())
        .filter(|cue| cue.kind == "zoom-enter" && !cue.started)
        .map(|cue| cue.data["snapshot"].clone());
    if let Some(snapshot) = entering {
        let mut frame = SceneFrame::default();
        map::compose(&mut frame, c, &snapshot, ui);
        frame.controls.clear();
        frame.tick = None;
        ui.runtime.event_map_frame = Some(frame);
    }
    let device_audio = ui.runtime.device_audio;
    let audio_disabled = ui.runtime.audio_disabled;
    let camera_anchor =
        (ui.camera != (0, 0) || b(&ui.profile, "/_cameraManual")).then_some(ui.camera);
    let Some(sequence) = &mut ui.runtime.sequence else {
        return false;
    };
    let Some(cue) = sequence.cues.front_mut() else {
        ui.runtime.sequence = None;
        return false;
    };
    // Mapping a saved ordinal is not a new native draw. Normalize before
    // taking previous_frame, without changing either clock or audio owner.
    prepare_submission(cue);
    let first = !cue.started;
    if device_audio && cue.audio.is_none() && audio_identity(cue).is_some() {
        let position_ms = if matches!(cue.kind.as_str(), "light-enter" | "light-leave") {
            super::native_interstitial::light_audio_position(cue)
        } else {
            cue.elapsed_ms
        };
        cue.audio = Some(NativeCueAudio {
            position_ms,
            finished: false,
        });
    }
    let previous_frame = cue.frame;
    cue.started = true;
    if !first {
        cue.elapsed_ms = cue.elapsed_ms.saturating_add(u64::from(dt));
    }
    let mut done = false;
    match cue.kind.as_str() {
        "final-battle-ending" => done = super::final_ending::advance(cue, first),
        super::competition::ARRIVAL_MAP => done = b(&cue.data, "/submitted"),
        // Its render submission releases this cue, including on a frozen test clock.
        super::competition::OPENING_END
        | super::competition::PODIUM_END
        | super::competition::QUIZ_INTRO_END
        | super::competition::QUIZ_ROUND
        | super::competition::QUIZ_EXIT_CURSOR
        | super::competition::RETURN_MAP
        | super::competition::CLEAR_RETURN
        | super::competition::CLEAR_RANK_ENTRY => {}
        "battle-frame"
        | "battle-help-frame"
        | "competition-award-frame"
        | "firebee-gameplay-frame"
        | "minigame-reward-frame"
        | "hammer-loss-frame"
        | "fire-loss-frame"
        | "ending-movie-clear"
        | "allocation-return" => done = !first,
        "motion" => {
            if let Some(motion) = &mut cue.motion {
                if !first {
                    motion.cursor += 1;
                }
                motion.started = true;
                done = motion.cursor >= motion.frames.len();
            } else {
                done = true;
            }
        }
        "low-hp-warning" => done = true,
        "background" | "portraits" => {
            if !first {
                cue.frame += 1;
            }
            done = cue.frame >= n(&cue.data, "/frames") as u32;
        }
        "birthday" | "lifeNotice" => done = cue.elapsed_ms > 3000,
        "health-recovery" => done = cue.elapsed_ms >= 850,
        "travel-flight" => done = cue.elapsed_ms >= 1900,
        "payroll-return" | "skill-award" | "mission-multiplier" => {}
        "payroll" | "mastered" => {
            cue.data["stepMs"] = json!(
                cue.data["stepMs"]
                    .as_u64()
                    .unwrap_or(0)
                    .saturating_add(if first { 0 } else { u64::from(dt) })
            );
            let steps = a(&cue.data, "/steps");
            if cue.data["stepMs"].as_u64().unwrap_or(0)
                >= steps
                    .get(cue.frame as usize)
                    .and_then(|v| v["delayMs"].as_u64())
                    .unwrap_or(0)
                && !first
            {
                cue.frame += 1;
                cue.data["stepMs"] = json!(0);
            }
            if cue.kind == "payroll" && n(&cue.data, "/mode") == 2 {
                let step = &cue.data["steps"][cue.frame as usize];
                if s(step, "/kind") == "bounce"
                    && let Some(frame) = step["sprite"]["frame"].as_u64()
                {
                    let moved = cue.data["bounceSampleMs"]
                        .as_u64()
                        .is_some_and(|last| cue.elapsed_ms > last);
                    // The first sample initializes the timer. Each later millisecond edge decodes once.
                    cue.data["bounceActorFrame"] = json!((frame + u64::from(moved)) % 16);
                    cue.data["bounceSampleMs"] = json!(cue.elapsed_ms);
                }
            }
            done = cue.frame as usize >= a(&cue.data, "/steps").len();
        }
        "opening" => {
            done = cue.elapsed_ms
                >= data()["prologue"]["openingMetadata"]["durationMs"]
                    .as_u64()
                    .unwrap()
        }
        "prologue" => {
            let duration = data()["prologue"]["movieMetadata"]["durationMs"]
                .as_u64()
                .unwrap();
            if cue.elapsed_ms >= duration {
                let rules: virtual_life_core::epilogue::EpilogueRules =
                    serde_json::from_value(movie_rules(c)).unwrap();
                if cue.data["movie"].is_null() {
                    cue.data["movie"] = serde_json::to_value(
                        virtual_life_core::epilogue::EndingMovie::new(false, &rules),
                    )
                    .unwrap();
                } else {
                    let mut movie: virtual_life_core::epilogue::EndingMovie =
                        serde_json::from_value(cue.data["movie"].clone()).unwrap();
                    movie.tick(dt, &rules);
                    // Mode 0 also plays AOPEN03 after the caption loop.
                    done = movie.phase == virtual_life_core::epilogue::MoviePhase::Finished;
                    cue.data["movie"] = serde_json::to_value(movie).unwrap();
                }
            }
        }
        "career-transformation" => done = super::native_transformation::update(cue),
        "level-change" | "spirit-appear" | "spirit-die-help" | "spirit-leave" => {
            let voice_finished = if audio_disabled {
                Some(true)
            } else if device_audio {
                Some(cue.audio.as_ref().is_some_and(|audio| audio.finished))
            } else {
                None
            };
            done = super::native_map_events::update_with_audio(c, cue, dt, voice_finished)
        }
        _ => done = super::native_interstitial::update(cue, dt),
    }
    let final_cleanup = done && cue.kind == "final-battle-ending";
    let event_scene_finished = done && matches!(cue.kind.as_str(), "background" | "portraits");
    let scene = cue.scene.clone();
    let submitted_frame = if first
        && matches!(
            cue.kind.as_str(),
            "battle-frame"
                | "battle-help-frame"
                | "firebee-gameplay-frame"
                | "minigame-reward-frame"
                | "hammer-loss-frame"
                | "fire-loss-frame"
        ) {
        Some(cue.data["snapshot"].clone())
    } else if done && cue.kind == "battle-help-frame" {
        Some(cue.data["afterSnapshot"].clone())
    } else {
        None
    };
    let terrain_route = if done && cue.data["terrainRoute"]["plannedTiles"].is_array() {
        cue.motion
            .as_ref()
            .map(|motion| (motion.snapshot.clone(), cue.data["terrainRoute"].clone()))
    } else {
        None
    };
    let low_hp = (cue.kind == "low-hp-warning").then_some(cue.serial);
    let motion_sound = if !done {
        cue.motion.as_ref().and_then(|motion| {
            motion
                .frames
                .get(motion.cursor)?
                .die
                .as_ref()
                .and_then(|(_, frame)| match frame {
                    30 => Some(("map-dice-launch", "install/wav/play.wav", cue.serial)),
                    46 => Some(("map-dice-hit", "install/wav/hit.wav", cue.serial)),
                    _ => None,
                })
        })
    } else {
        None
    };
    let map_snapshot = (!done)
        .then(|| {
            map_redraw(
                c,
                cue,
                &sequence.snapshot,
                first || cue.frame != previous_frame,
                camera_anchor,
            )
        })
        .flatten();
    if done {
        if let Some(anchor) = camera_anchor
            && let Some(motion) = &cue.motion
            && let Some(pose) = motion.frames.last().filter(|pose| pose.walking)
            && let Some(camera) = map::motion_camera(c, motion, pose, anchor)
        {
            ui.camera = camera;
            ui.profile["_cameraManual"] = json!(true);
        }
        if cue.kind == "spirit-die-help" {
            ui.runtime.spirit_audio = None;
        }
        if cue.kind == "battle-frame" {
            // Native cleanup destroys the combat buffers before entering the
            // following event, including when that event owns another cue.
            ui.runtime
                .one_shots
                .retain(|sound| !sound.id.starts_with("battle-"));
        }
        if cue.kind == "competition-award-frame" && b(&cue.data, "/completed") {
            // Release module-owned tails before any following blocking map
            // cue. Rank-only legacy states can also leave the competition.
            ui.runtime
                .one_shots
                .retain(|sound| !sound.id.starts_with("competition-"));
        }
        if cue.kind == "firebee-gameplay-frame" && b(&cue.data, "/completed") {
            // 00446C4A submits the last gameplay frame before 00446CDB
            // releases the module's buffers, including zero-score boss exits.
            ui.runtime
                .one_shots
                .retain(|sound| !sound.id.starts_with("firebee-"));
        }
        if cue.kind == "minigame-reward-frame" {
            // Match the normal module handoff, after its final submission and
            // before any queued VM transition can start another sound owner.
            ui.runtime
                .one_shots
                .retain(|sound| sound.id == "map-low-hp");
        }
        if cue.kind == "hammer-loss-frame" {
            ui.runtime
                .one_shots
                .retain(|sound| !sound.id.starts_with("hammer-"));
        }
        if cue.kind == "fire-loss-frame" {
            ui.runtime
                .one_shots
                .retain(|sound| !sound.resource_id.starts_with("install/fire/"));
        }
        if cue.kind == "zoom-leave" {
            ui.runtime.event_map_frame = None;
        }
        sequence.cues.pop_front();
        if sequence.cues.is_empty() {
            ui.runtime.sequence = None;
        }
    }
    if let Some(snapshot) = map_snapshot {
        super::clocks::update_map(c, &snapshot, ui, 0);
    }
    if let Some(snapshot) = submitted_frame {
        super::clocks::accept_submitted_frame(c, &snapshot, ui);
    }
    if let Some((snapshot, route)) = terrain_route {
        super::native_terrain::request_route(c, &snapshot, &route, ui);
    }
    if let Some((id, resource, serial)) = motion_sound {
        super::clocks::queue_sound(ui, id, resource, serial);
    }
    if let Some(serial) = low_hp {
        super::clocks::queue_sound(ui, "map-low-hp", "install/wav/life_low.wav", serial);
    }
    if event_scene_finished {
        // Only the next visible cue or dialogue draws the background. Its
        // update runs with zero delta, so keep this refresh's scroll time.
        let pattern = &mut ui.runtime.pattern;
        pattern.elapsed = pattern.elapsed.saturating_add(u64::from(dt));
    } else {
        advance_scene(&scene, ui, dt);
    }
    if final_cleanup {
        super::final_ending::cleanup(ui);
    }
    done
}

fn same_payday_actor(before: &Value, after: &Value) -> bool {
    [
        "/mapId",
        "/tileId",
        "/player/sex",
        "/life/stage",
        "/life/profession",
    ]
    .into_iter()
    .all(|path| before.pointer(path) == after.pointer(path))
}

fn map_redraw(
    c: &SceneContent<'_>,
    cue: &NativeCue,
    legacy_snapshot: &Value,
    new_frame: bool,
    camera_anchor: Option<(i32, i32)>,
) -> Option<Value> {
    if let Some(motion) = &cue.motion {
        let pose = motion.frames.get(motion.cursor)?;
        let mut snapshot = motion.snapshot.clone();
        map::apply_motion_pose(&mut snapshot, motion, pose);
        if let Some(camera) =
            camera_anchor.and_then(|anchor| map::motion_camera(c, motion, pose, anchor))
        {
            snapshot["_motionCamera"] = json!(camera);
        }
        return Some(snapshot);
    }
    let redraw = match cue.kind.as_str() {
        "birthday"
        | "lifeNotice"
        | "mission-paper"
        | super::native_interstitial::NEW_GAME_GUIDE => true,
        super::native_interstitial::NEW_GAME_MAP => new_frame,
        "payroll-return" => new_frame,
        "mission-open" | "mission-close" => new_frame,
        // The opening and postfall panels redraw the map. The counter's two
        // consecutive waits retain one front buffer, as does every bounce.
        "payroll" => {
            new_frame
                && payroll_held_counter(cue).is_none()
                && s(&cue.data["steps"][cue.frame as usize], "/kind") != "bounce"
        }
        "mastered" => new_frame && (cue.frame as usize + 1) < a(&cue.data, "/steps").len(),
        "level-change" => new_frame && cue.frame < 24,
        "spirit-appear" => new_frame && super::native_map_events::redraws_map(cue),
        "spirit-die-help" => new_frame && cue.frame < 11,
        "spirit-leave" => new_frame && cue.frame > 0,
        _ => false,
    };
    redraw.then(|| {
        let mut snapshot = context(
            if cue.data["snapshot"].is_object() {
                &cue.data["snapshot"]
            } else {
                legacy_snapshot
            },
            &Value::Null,
        );
        if matches!(cue.kind.as_str(), "spirit-appear" | "spirit-leave") {
            snapshot["_skipAttachedSpirit"] = json!(true);
        }
        snapshot
    })
}

fn skip(f: &mut SceneFrame, label: &str, all_keys: bool) {
    control(
        f,
        "native-presentation-continue",
        label,
        Rect::new(0, 0, 640, 480),
        Action::Ui(UiAction::AdvancePresentation),
        if all_keys {
            &["Enter", "Space", "Escape"]
        } else {
            &["Escape:up"]
        },
    );
    if !all_keys {
        f.controls.last_mut().unwrap().bounds = Rect::new(0, 0, 0, 0);
    }
}

fn skill_award(effect: &Value) -> Option<(String, String)> {
    let name = effect["name"]
        .as_str()
        .filter(|name| !name.is_empty() && name.chars().count() <= 12)?;
    let level = effect["level"]
        .as_i64()
        .filter(|level| (1..=4).contains(level))?;
    let amount = effect["amount"]
        .as_i64()
        .and_then(|amount| i16::try_from(amount).ok())?;
    let attribute = match effect["address"].as_u64()? {
        0x004b6486 => "生命",
        0x004b6488 => "经验",
        0x004b648a => "金钱",
        0x004b648e => "体力",
        0x004b6490 => "品德",
        0x004b6492 => "智力",
        0x004b6494 => "魅力",
        _ => return None,
    };
    let suffix = if effect["percentage"].as_bool()? {
        "%"
    } else {
        ""
    };
    Some((
        format!("{name} · {level} 级"),
        format!("{attribute} {amount:+}{suffix}"),
    ))
}

fn has_mission_multiplier(effect: &Value) -> bool {
    b(effect, "/success")
        && b(effect, "/effects/amplifiedPositiveReward")
        && n(effect, "/multiplier") > 1
}

fn compose_reward_notice(
    f: &mut SceneFrame,
    ui: &PresentationState,
    heading: &str,
    title: &str,
    award: &str,
) {
    let id = "reward-notice-continue";
    let button = Rect::new(240, 290, 160, 48);
    for (id, bounds, color, z) in [
        (
            "reward-notice-background",
            Rect::new(0, 0, 640, 480),
            [22, 28, 34, 255],
            0,
        ),
        (
            "reward-notice-card",
            Rect::new(132, 108, 376, 256),
            [39, 49, 57, 255],
            1,
        ),
        (
            id,
            button,
            if ui.pressed.as_deref() == Some(id) {
                [96, 135, 120, 255]
            } else if ui.hover.as_deref() == Some(id) {
                [80, 118, 102, 255]
            } else {
                [62, 97, 84, 255]
            },
            2,
        ),
    ] {
        f.fills.push(SceneFill {
            id: id.into(),
            bounds,
            color,
            z,
            ..Default::default()
        });
    }
    f.description = format!("{heading}。{title}。{award}。");
    for (id, value, y, size, color) in [
        (
            "reward-notice-label",
            heading,
            135,
            16,
            [236, 204, 147, 255],
        ),
        ("reward-notice-title", title, 167, 26, [255, 249, 236, 255]),
        ("reward-notice-value", award, 225, 22, [255, 249, 236, 255]),
        ("reward-notice-action", "继续", 304, 18, [255; 4]),
    ] {
        text(f, id, value, Rect::new(138, y, 364, 32), color);
        let label = f.texts.last_mut().unwrap();
        label.centered = true;
        label.font = TextFont::Gdi { size, bold: true };
        label.line_height = 32;
    }
    control(
        f,
        id,
        "继续",
        button,
        Action::Ui(UiAction::AdvancePresentation),
        &["Enter", "Space"],
    );
}

fn positioned_sound(
    f: &mut SceneFrame,
    id: &str,
    path: &str,
    time: u64,
    looped: bool,
    serial: u64,
) {
    sound(f, id, path, looped, serial);
    f.sounds.last_mut().unwrap().position_ms = Some(time);
}
fn original_text(
    f: &mut SceneFrame,
    id: &str,
    value: impl ToString,
    x: i32,
    y: i32,
    palette: &str,
) {
    text(
        f,
        id,
        value.to_string(),
        Rect::new(x, y, 300, 16),
        [0, 0, 0, 255],
    );
    let t = f.texts.last_mut().unwrap();
    t.font = TextFont::Original;
    // 00424210 writes on the panel before 00423B70 draws the overlying art.
    t.z = 221;
    t.palette = Some(palette.into());
    t.palette_index = Some(0);
}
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
        "skill-award" => {
            if let Some((title, award)) = skill_award(&cue.data["effect"]) {
                compose_reward_notice(f, ui, "技能奖励", &title, &award);
            }
        }
        "mission-multiplier" => compose_reward_notice(
            f,
            ui,
            "任务完成",
            &format!("{} 倍任务奖励", n(&cue.data, "/multiplier")),
            "奖励已到账",
        ),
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
                let message = format!("生命恢复，支付 {} 元", n(&cue.data, "/recoveryCost"));
                f.description = message.clone();
                f.fills.push(SceneFill {
                    id: "health-recovery-note".into(),
                    bounds: Rect::new(119, 44, 282, 34),
                    color: [28, 31, 32, 255],
                    z: 207,
                    ..Default::default()
                });
                text(
                    f,
                    "health-recovery-label",
                    message,
                    Rect::new(127, 52, 266, 21),
                    [255, 249, 236, 255],
                );
                f.texts.last_mut().unwrap().centered = true;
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

#[cfg(test)]
mod tests {
    use super::*;
    fn content() -> SceneContent<'static> {
        static C: OnceLock<(Value, Value, Value)> = OnceLock::new();
        let (manifest, maps, rules) = C.get_or_init(|| {
            (
                serde_json::from_str(include_str!("../../../../assets/manifest.json")).unwrap(),
                serde_json::from_str(include_str!("../../../../assets/catalog/maps.json")).unwrap(),
                serde_json::from_str(include_str!("../../../../assets/catalog/rules.json"))
                    .unwrap(),
            )
        });
        SceneContent {
            manifest,
            maps,
            rules,
        }
    }
    fn ui() -> PresentationState {
        PresentationState {
            screen: Screen::Game,
            ..Default::default()
        }
    }
    #[test]
    fn the_recovery_front_precedes_the_birthday_and_uses_the_recovered_values() {
        let c = content();
        let mut ui = ui();
        let before = json!({"mapId":"social", "stats":{"hp":0,"money":2000},"lastSeq":9});
        let recovered = json!({"mapId":"social", "stats":{"hp":100,"money":1000},"lastSeq":10});
        accept(
            &c,
            &before,
            &recovered,
            &[
                json!({"type":"turnCompleted", "outcome":{"recoveredFromZeroHp":true},
                "recoveryContext":recovered,"recoveryCost":1000}),
                json!({"type":"birthday", "context":recovered,"resource":"install/bmp/pm0kc02.bmp"}),
            ],
            &mut ui,
        );
        let cues = &ui.runtime.sequence.as_ref().unwrap().cues;
        assert_eq!(
            [cues[0].kind.as_str(), cues[1].kind.as_str()],
            ["health-recovery", "birthday"]
        );
        assert_eq!(cues[0].data["snapshot"]["stats"], recovered["stats"]);
    }

    #[test]
    fn the_demotion_actor_decodes_once_when_the_bounce_clock_changes() {
        let c = content();
        for (interval, expected) in [(0, [0, 1, 15]), (1, [0, 2, 0])] {
            let mut ui = ui();
            let cue = NativeCue {
                kind: "payroll".into(),
                data: json!({"mode":2,"steps":[
                    {"kind":"bounce","sprite":{"frame":0}},
                    {"kind":"bounce","sprite":{"frame":1}},
                    {"kind":"bounce","sprite":{"frame":15}},
                ]}),
                ..Default::default()
            };
            ui.runtime.sequence = Some(NativeSequence {
                snapshot: Value::Null,
                cues: VecDeque::from([cue]),
            });
            for frame in expected {
                update(&c, &mut ui, interval);
                let cue = &ui.runtime.sequence.as_ref().unwrap().cues[0];
                assert_eq!(cue.data["bounceActorFrame"], frame);
            }
        }
    }

    #[test]
    fn n1_transition_queue_retains_intermediate_frames_and_restores_without_catchup() {
        let c = content();
        let mut ui = ui();
        let snapshot = json!({"lastSeq":5});
        let scene = json!({"patternResource":"install/bmp/bug06.bmp","patternScrollMode":2,"patternSerial":1,"backgroundResource":"install/bmp/bg253.bmp","backgroundMode":8,"backgroundSerial":1});
        accept(
            &c,
            &snapshot,
            &snapshot,
            &[
                json!({"type":"background","scene":scene}),
                json!({"type":"portraits","transition":1,"scene":scene}),
            ],
            &mut ui,
        );
        update(&c, &mut ui, 16);
        update(&c, &mut ui, 50000);
        assert_eq!(ui.runtime.sequence.as_ref().unwrap().cues[0].frame, 1);
        let mut restored: PresentationState =
            serde_json::from_value(serde_json::to_value(&ui).unwrap()).unwrap();
        let mut first_portrait_frame = None;
        for _ in 0..130 {
            if let Some(cue) = ui.runtime.sequence.as_ref().and_then(|s| s.cues.front()) {
                let expected_frame = cue.frame + if cue.kind == "portraits" { 45 } else { 0 };
                assert_eq!(ui.runtime.background.frame, expected_frame);
                if cue.kind == "portraits" {
                    first_portrait_frame.get_or_insert((cue.frame, ui.runtime.background.frame));
                }
            }
            let mut a = SceneFrame::default();
            let mut b = SceneFrame::default();
            assert_eq!(compose(&mut a, &c, &ui), compose(&mut b, &c, &restored));
            assert_eq!(
                serde_json::to_value(a).unwrap(),
                serde_json::to_value(b).unwrap()
            );
            update(&c, &mut ui, 16);
            update(&c, &mut restored, 16);
        }
        assert_eq!(first_portrait_frame, Some((0, 45)));
        assert!(!blocking(&ui));
    }
    #[test]
    fn n1_background_modes_keep_original_flash_palette_and_wave_bounds() {
        let c = content();
        let mut ui = ui();
        assert!(
            data()["background"]["wave"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v.as_i64().unwrap() != 0)
        );
        for mode in 0..=8 {
            let scene = json!({"backgroundResource":"install/bmp/bg253.bmp","backgroundMode":mode});
            for frame in [0, 1, 4, 5, 20, 21, 40, 41, 66, 67, 101] {
                ui.runtime.background.frame = frame;
                let mut f = SceneFrame::default();
                background(&mut f, &c, &scene, &ui);
                if mode == 5 || mode == 6 {
                    assert_eq!(f.sprites.len(), 268);
                    assert_eq!(f.sprites[0].source, Some(Rect::new(0, 0, 500, 1)));
                } else if mode == 2 && frame % 21 < 5 || mode == 3 && (frame % 41 + 1) < 2 {
                    assert_eq!(f.fills[0].bounds, Rect::new(70, 31, 500, 268));
                } else if mode == 7 && frame >= 41 {
                    assert!(f.sprites.is_empty());
                } else {
                    assert_eq!(f.sprites[0].clip, Some(Rect::new(70, 31, 500, 268)));
                    if mode == 8 && frame >= 40 {
                        assert_eq!(f.sprites[0].palette_effect.as_ref().unwrap().ceiling, 240);
                    }
                }
            }
        }
        let scene = json!({"patternResource":"install/bmp/bug06.bmp","patternScrollMode":2,"patternSerial":9});
        advance_scene(&scene, &mut ui, 16);
        advance_scene(&scene, &mut ui, 251);
        assert_eq!(ui.runtime.pattern.y, 480);
        advance_scene(&scene, &mut ui, 240);
        let replacement = json!({"patternResource":"install/bmp/bug02.bmp","patternScrollMode":1,"patternSerial":10});
        advance_scene(&replacement, &mut ui, 10);
        assert_eq!(ui.runtime.pattern.elapsed, 250);
        assert_eq!(ui.runtime.pattern.y, 0);
        advance_scene(&replacement, &mut ui, 1);
        assert_eq!(ui.runtime.pattern.y, 1);
    }
    #[test]
    fn notices_payroll_and_movies_use_original_assets_and_never_expose_map_controls() {
        let c = content();
        let mut ui = ui();
        let snapshot = json!({"lastSeq":4,"player":{"name":"玩家"}});
        accept(
            &c,
            &snapshot,
            &snapshot,
            &[
                json!({"type":"birthday","resource":"install/bmp/jm01.bmp"}),
                json!({"type":"lifeNotice","index":1}),
                json!({"type":"payday","career":0,"outcome":{"previousLevel":4,"level":5,"mastered":true,"salary":8000,"spouseSalary":0,"total":8000}}),
            ],
            &mut ui,
        );
        let kinds: Vec<_> = ui
            .runtime
            .sequence
            .as_ref()
            .unwrap()
            .cues
            .iter()
            .map(|v| v.kind.as_str())
            .collect();
        assert_eq!(
            kinds,
            ["birthday", "lifeNotice", "payroll", "payroll", "mastered"]
        );
        for _ in 0..600 {
            let mut frame = SceneFrame::default();
            if !compose(&mut frame, &c, &ui) {
                break;
            }
            assert!(
                frame
                    .controls
                    .iter()
                    .all(|v| matches!(v.action, Action::Ui(_)))
            );
            for sp in frame.sprites {
                assert!(
                    c.manifest["resources"].get(&sp.resource_id).is_some(),
                    "{}",
                    sp.resource_id
                );
            }
            update(&c, &mut ui, 1000);
        }
        assert!(!blocking(&ui));
        start_movie(&mut ui, "opening", Value::Null);
        let mut f = SceneFrame::default();
        compose(&mut f, &c, &ui);
        assert_eq!(f.video.as_ref().unwrap().fps, 15);
        advance(&mut ui);
        assert!(!blocking(&ui));
        start_movie(&mut ui, "prologue", Value::Null);
        update(&c, &mut ui, 16);
        update(&c, &mut ui, 5375);
        let mut f = SceneFrame::default();
        compose(&mut f, &c, &ui);
        assert_eq!(
            f.video.as_ref().unwrap().resource_id,
            "derived/proepi/aopen02.webm"
        );
        update(&c, &mut ui, 250);
        let mut f = SceneFrame::default();
        compose(&mut f, &c, &ui);
        assert!(
            f.sounds
                .iter()
                .any(|s| s.resource_id == "cd/data/proepi/enter.wav")
        );
        update(&c, &mut ui, 501);
        update(&c, &mut ui, 1);
        let mut f = SceneFrame::default();
        compose(&mut f, &c, &ui);
        assert!(f.texts.iter().any(|text| text.text == "孩子"));
        assert!(
            f.controls
                .iter()
                .all(|control| matches!(control.action, Action::Ui(_)))
        );
        for _ in 0..20 {
            let mut f = SceneFrame::default();
            assert!(compose(&mut f, &c, &ui));
            let video = f.video.unwrap();
            assert_eq!(video.resource_id, "derived/proepi/aopen02.webm");
            let movie = &ui.runtime.sequence.as_ref().unwrap().cues[0].data["movie"];
            if movie["phase"] == "outro" {
                assert_eq!(Some(video.time_ms), movie["outgoingVideoTimeMs"].as_u64());
                assert!(f.texts.is_empty());
                break;
            }
            update(&c, &mut ui, 100000);
        }
        update(&c, &mut ui, 1);
        let mut f = SceneFrame::default();
        assert!(compose(&mut f, &c, &ui));
        let video = f.video.unwrap();
        assert_eq!(video.resource_id, "derived/proepi/aopen03.webm");
        assert_eq!(video.time_ms, 1);
        update(&c, &mut ui, 11_665);
        let mut f = SceneFrame::default();
        assert!(compose(&mut f, &c, &ui));
        assert_eq!(f.video.unwrap().time_ms, 11_666);
        update(&c, &mut ui, 1);
        assert!(!blocking(&ui));
    }

    #[test]
    fn starting_or_skipping_prologue_preserves_new_game_ingress() {
        let mut ui = ui();
        ui.runtime.sequence = Some(NativeSequence {
            snapshot: json!({"mapId":"park"}),
            cues: VecDeque::from([NativeCue {
                kind: "light-enter".into(),
                serial: 17,
                ..Default::default()
            }]),
        });
        start_movie(&mut ui, "prologue", Value::Null);
        let sequence = ui.runtime.sequence.as_ref().unwrap();
        assert_eq!(sequence.snapshot["mapId"], "park");
        assert_eq!(
            sequence
                .cues
                .iter()
                .map(|v| v.kind.as_str())
                .collect::<Vec<_>>(),
            ["prologue", "light-enter"]
        );
        advance(&mut ui);
        assert!(blocking(&ui));
        assert_eq!(ui.runtime.sequence.as_ref().unwrap().cues[0].serial, 17);
    }

    #[test]
    fn imported_sequences_reject_out_of_range_frames_and_malformed_movie_state() {
        let mut ui = ui();
        start_movie(&mut ui, "prologue", Value::Null);
        assert!(valid_sequence(&ui));
        ui.runtime.sequence.as_mut().unwrap().cues[0].data =
            json!({"movie":{"phase":"subtitles","segment":7}});
        assert!(!valid_sequence(&ui));
        start_movie(&mut ui, "payroll", Value::Null);
        assert!(!valid_sequence(&ui));
        let cue = &mut ui.runtime.sequence.as_mut().unwrap().cues[0];
        cue.data = json!({"mode":0,"career":0,"steps":[{"delayMs":25}]});
        cue.frame = 1;
        assert!(!valid_sequence(&ui));
    }
}

fn payroll_hud_money(cue: &NativeCue, snapshot: &Value) -> Option<i64> {
    // 00424ACF writes the new balance, but the caller still draws its old HUD
    // until it rebuilds the surface at 00415A30 or 00415BE7.
    cue.data["hudMoney"]
        .as_i64()
        .or_else(|| {
            cue.data
                .pointer("/beforeContext/stats/money")
                .and_then(Value::as_i64)
        })
        .or_else(|| {
            // Older queues store a postpayday snapshot for ordinary salary,
            // and use the same settled snapshot as fallback for rank changes.
            if cue.kind != "payroll" || cue.data["mode"] != 0 && cue.data["snapshot"].is_object() {
                return None;
            }
            let balance = snapshot.pointer("/stats/money")?.as_i64()?;
            balance.checked_sub(cue.data.pointer("/outcome/total")?.as_i64()?)
        })
}

fn clip_payroll_capture(f: &mut SceneFrame) {
    fn within_viewport(rect: Rect) -> Rect {
        let left = rect.x.clamp(0, 640);
        let top = rect.y.clamp(0, 480);
        let right = (i64::from(rect.x) + i64::from(rect.width)).clamp(0, 640);
        let bottom = (i64::from(rect.y) + i64::from(rect.height)).clamp(0, 480);
        Rect::new(
            left,
            top,
            (right - i64::from(left)).max(0) as u32,
            (bottom - i64::from(top)).max(0) as u32,
        )
    }
    let viewport = Rect::new(0, 0, 640, 480);
    for sprite in &mut f.sprites {
        sprite.clip = Some(within_viewport(sprite.clip.unwrap_or(viewport)));
    }
    for text in &mut f.texts {
        text.clip = Some(within_viewport(text.clip.unwrap_or(text.bounds)));
    }
    for fill in &mut f.fills {
        fill.bounds = within_viewport(fill.bounds);
    }
}

fn payroll(f: &mut SceneFrame, c: &SceneContent<'_>, cue: &NativeCue, snapshot: &Value) {
    let r = &data()["payroll"];
    let mode = n(&cue.data, "/mode") as usize;
    let panel = s(&r["panels"][mode], "");
    let (x, y) = if mode == 0 { (175, 66) } else { (153, 13) };
    // The 25ms counter delay and following 500ms wait have no intervening
    // native submission; retain the visible last counter throughout both.
    let step = payroll_held_counter(cue).unwrap_or(&cue.data["steps"][cue.frame as usize]);
    if s(step, "/kind") == "map" {
        return;
    }
    if s(step, "/kind") == "bounce" {
        f.offset.1 = n(step, "/offsetY");
    }
    // Ordinary salary animation replaces its panel; promotion keeps it.
    if mode != 0 || s(step, "/kind") != "animation" {
        let i = sprite(f, "payroll-panel", panel, x, y, 220);
        f.sprites[i].transparent = Transparency::Index(1);
        if s(step, "/kind") == "open" {
            f.sprites[i].clip = Some(Rect::new(
                x,
                y + n(step, "/top"),
                n(&c.media(panel), "/width").max(0) as u32,
                n(step, "/height").max(0) as u32,
            ));
        }
        let outcome = &cue.data["outcome"];
        if mode == 0 {
            for (i, key) in ["salary", "spouseSalary", "total"].iter().enumerate() {
                let v = n(outcome, &format!("/{key}")).to_string();
                original_text(
                    f,
                    &format!("payroll-value-{i}"),
                    &v,
                    x + 176 - v.len() as i32 * 4,
                    y + 118 + i as i32 * 22,
                    panel,
                );
            }
        } else {
            let career = n(&cue.data, "/career").max(0) as usize;
            let rank = (n(outcome, "/previousLevel") - 1).clamp(0, 4) as usize;
            for (i, row) in a(&r["rankPanels"][career][rank][mode - 1], "")
                .iter()
                .enumerate()
            {
                let mut value = s(row, "/text");
                let mut left = n(row, "/x");
                if value == "__NAME__" {
                    value = s(snapshot, "/player/name");
                    left += 4 * (8 - encoding_rs::GBK.encode(value).0.len() as i32);
                }
                original_text(
                    f,
                    &format!("payroll-rank-{i}"),
                    value,
                    x + left,
                    y + n(row, "/y"),
                    panel,
                );
            }
        }
        // Opening clipping also applies to text written onto the original panel.
        if let Some(clip) = f.sprites[i].clip {
            for t in &mut f.texts {
                if t.id.starts_with("payroll-") {
                    t.clip = Some(clip);
                }
            }
        }
    }
    if ["counter", "animation"].contains(&s(step, "/kind")) {
        let counter = s(step, "/kind") == "counter";
        let resource = if counter {
            s(r, "/counter")
        } else {
            s(&r["animations"][mode], "")
        };
        let position = &r[if counter {
            "counterPositions"
        } else {
            "animationPositions"
        }][mode];
        let i = sprite(
            f,
            "payroll-animation",
            resource,
            n(position, "/0"),
            n(position, "/1"),
            222,
        );
        f.sprites[i].frame = n(step, "/frame").max(0) as u32;
        // Both FLC objects in 00423B70 are assigned source colour key 1.
        f.sprites[i].transparent = Transparency::Index(1);
    }
    if s(step, "/kind") == "fall" {
        sprite(
            f,
            "payroll-demotion",
            s(r, "/demotionImage"),
            235,
            n(step, "/y"),
            223,
        );
    }
    if mode == 2
        && (s(step, "/kind") == "bounce"
            || s(step, "/kind") == "panel"
                && cue.frame.checked_sub(1).is_some_and(|previous| {
                    s(&cue.data["steps"][previous as usize], "/kind") == "fall"
                }))
    {
        // 004103D5 captures only the original 640x480 viewport. Clip before
        // translating so offscreen map pixels cannot enter its exposed band.
        // The independent bounce animation below is outside this capture.
        clip_payroll_capture(f);
    }
    if s(step, "/kind") == "bounce" && step["sprite"].is_object() {
        let resource = s(&r["animations"][mode], "");
        let i = sprite(
            f,
            "payroll-bounce",
            resource,
            n(step, "/sprite/x"),
            n(step, "/sprite/y") - f.offset.1,
            222,
        );
        f.sprites[i].frame = cue.data["bounceActorFrame"].as_u64().map_or_else(
            || n(step, "/sprite/frame").max(0) as u32,
            |frame| (frame % 16) as u32,
        );
        f.sprites[i].transparent = Transparency::Index(1);
    }
}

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
