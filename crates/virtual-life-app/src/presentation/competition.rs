//! Original student competition scenes, driven by the rules' explicit frame lists.
use super::*;

pub(super) const ARRIVAL_MAP: &str = "competition-arrival-map";
pub(super) const OPENING_END: &str = "competition-opening-end";
pub(super) const PODIUM_END: &str = "competition-podium-end";
pub(super) const QUIZ_INTRO_END: &str = "competition-quiz-intro-end";
pub(super) const QUIZ_ROUND: &str = "competition-quiz-round";
pub(super) const QUIZ_EXIT_CURSOR: &str = "competition-quiz-exit-cursor";
pub(super) const QUIZ_SELECTION: &str = "competition-selection";
pub(super) const RETURN_MAP: &str = "competition-return-map";
pub(super) const CLEAR_RETURN: &str = "competition-clear-return";
pub(super) const CLEAR_RANK_ENTRY: &str = "competition-clear-rank-entry";
pub(crate) const OPENING_END_SUBMISSION: u32 = 0x00447084;
pub(crate) const BEAUTY_PODIUM_END_SUBMISSION: u32 = 0x0044ae87;
pub(crate) const RUNNING_PODIUM_END_SUBMISSION: u32 = 0x0044a0c7;
pub(crate) const QUIZ_SUBMISSION: u32 = 0x0044b9dd;
pub(crate) const QUIZ_EXIT_SUBMISSION: u32 = 0x0044c439;
pub(crate) const MONEY_END_SUBMISSION: u32 = 0x0044c7b9;
pub(crate) const RANK_END_SUBMISSION: u32 = 0x0044c5bd;
pub(crate) const CLEAR_RETURN_SUBMISSION: u32 = 0x0044c800;
pub(crate) const CLEAR_RANK_ENTRY_SUBMISSION: u32 = 0x0044c46c;
pub(crate) const RETURN_MAP_SUBMISSION: u32 = 0x0041031c;
const RECOVERY_FRONT: u32 = 0x00415f0d;
const ARRIVAL_FRONT: u32 = 0x00415ff2;

pub(super) fn is_arrival(snapshot: &Value) -> bool {
    s(snapshot, "/pending/kind") == "competition"
        && s(snapshot, "/pending/state/phase") == "arrival"
}

pub(super) fn valid_arrival_map(cue: &NativeCue) -> bool {
    let snapshot = &cue.data["snapshot"];
    is_arrival(snapshot)
        && snapshot["pending"]["state"]["clockMs"] == 0
        && snapshot["mapId"].is_string()
        && snapshot["tileId"].is_u64()
        && cue.data["recovery"].is_boolean()
        && cue.frame == 0
        && cue.motion.is_none()
        && cue.audio.is_none()
}

pub(super) fn valid_return_map(cue: &NativeCue) -> bool {
    let snapshot = &cue.data["snapshot"];
    snapshot["pending"].is_null()
        && snapshot["phase"] == "playing"
        && snapshot["mapId"].is_string()
        && snapshot["tileId"].is_u64()
        && cue.frame == 0
        && cue.motion.is_none()
        && cue.audio.is_none()
}

pub(super) fn valid_clear_return(cue: &NativeCue) -> bool {
    cue.data["snapshot"]["pending"]["kind"] == "competition"
        && cue.frame == 0
        && cue.motion.is_none()
        && cue.audio.is_none()
}

#[cfg(feature = "web-client")]
pub(crate) fn polls_return_mouse(ui: &PresentationState, frame: &SceneFrame) -> bool {
    ui.runtime
        .sequence
        .as_ref()
        .and_then(|queue| queue.cues.front())
        .is_some_and(|cue| {
            matches!(cue.kind.as_str(), CLEAR_RETURN | RETURN_MAP)
                || cue.kind == "competition-award-frame"
                    && frame.submission == Some(MONEY_END_SUBMISSION)
        })
}

fn map_submission(cue: &NativeCue) -> u32 {
    if b(&cue.data, "/recovery") {
        RECOVERY_FRONT
    } else {
        ARRIVAL_FRONT
    }
}

pub(crate) fn prepare_arrival_pointer(snapshot: &Value, ui: &mut PresentationState) {
    if ui.screen != Screen::Game || !is_arrival(snapshot) {
        ui.runtime.competition_arrival_pointer = None;
        ui.runtime.competition_map_draw = None;
        return;
    }
    let sample = CompetitionPointerSample {
        point: ui.pointer,
        held: ui.runtime.mouse_left_down,
    };
    match ui
        .runtime
        .sequence
        .as_mut()
        .and_then(|q| q.cues.front_mut())
    {
        Some(cue) if cue.kind == ARRIVAL_MAP && !b(&cue.data, "/sampled") => {
            ui.runtime.competition_arrival_pointer = Some(sample);
            cue.data["sampled"] = json!(true);
        }
        Some(_) => {}
        None => {
            ui.runtime.competition_arrival_pointer.get_or_insert(sample);
        }
    }
}

pub(crate) fn poll_arrival_map(
    frame: &SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &mut PresentationState,
) -> bool {
    if ui.screen != Screen::Game || !is_arrival(snapshot) {
        return false;
    }
    let (draw, map) = match ui.runtime.sequence.as_ref().and_then(|q| q.cues.front()) {
        Some(cue) if cue.kind == ARRIVAL_MAP && frame.submission == Some(map_submission(cue)) => (
            CompetitionMapDraw::Entry(cue.serial),
            Some(&cue.data["snapshot"]),
        ),
        None if frame
            .tick
            .as_ref()
            .is_some_and(|tick| tick["type"] == "competitionTick") =>
        {
            let Some(index) = snapshot
                .pointer("/pending/state/animation/frame")
                .and_then(Value::as_u64)
            else {
                return false;
            };
            (CompetitionMapDraw::Balloon(index), None)
        }
        _ => return false,
    };
    if ui.runtime.competition_map_draw == Some(draw) {
        return false;
    }
    // Both the entry map and each iteration of 004194F5 redraw the same map
    // objects once. A browser tick within Sleep(100) only advances uptime.
    let entry_map = map.cloned();
    clocks::redraw_arrival_map(c, entry_map.as_ref().unwrap_or(snapshot), ui);
    ui.runtime.competition_map_draw = Some(draw);
    true
}

pub(crate) fn mark_competition_frame_submitted(frame: &SceneFrame, ui: &mut PresentationState) {
    if frame.submission == Some(RANK_END_SUBMISSION) {
        ui.runtime.competition_rank_submitted = true;
    }
    if let Some(selection) = frame
        .sprites
        .iter()
        .find(|sprite| sprite.id == QUIZ_SELECTION)
    {
        let clock = ui
            .runtime
            .animations
            .entry(QUIZ_SELECTION.into())
            .or_default();
        if clock.resource != selection.resource_id
            || clock.initial
            || clock.frame != selection.frame
        {
            *clock = AnimationClock {
                resource: selection.resource_id.clone(),
                frame: selection.frame,
                ..Default::default()
            };
        }
    }
    let Some(queue) = ui.runtime.sequence.as_mut() else {
        return;
    };
    let Some(cue) = queue.cues.front_mut() else {
        return;
    };
    if cue.kind == ARRIVAL_MAP && frame.submission == Some(map_submission(cue)) {
        cue.data["submitted"] = json!(true);
    } else if terminal_submission(cue)
        .is_some_and(|submission| frame.submission == Some(submission))
    {
        if cue.kind == RETURN_MAP {
            ui.runtime.competition_return_release = false;
        }
        if cue.kind == CLEAR_RETURN
            || cue.kind == "competition-award-frame" && b(&cue.data, "/completed")
        {
            ui.runtime
                .one_shots
                .retain(|sound| !sound.id.starts_with("competition-"));
        }
        queue.cues.pop_front();
        if queue.cues.is_empty() {
            ui.runtime.sequence = None;
        }
    }
}

pub(super) fn frame_boundary_cue(previous: &Value, next: &Value) -> Option<NativeCue> {
    if s(previous, "/pending/kind") != "competition" || s(next, "/pending/kind") != "competition" {
        return None;
    }
    let old_phase = s(previous, "/pending/state/phase");
    let new_phase = s(next, "/pending/state/phase");
    let confirmed = old_phase == "quizQuestion" && new_phase == "quizFeedback";
    let old_text = &previous["pending"]["text"];
    let (kind, snapshot) = match (old_phase, new_phase) {
        ("opening", "menu") => {
            let mut snapshot = next.clone();
            snapshot["pending"]["state"]["phase"] = json!("opening");
            snapshot["pending"]["text"] = previous["pending"]["text"].clone();
            (OPENING_END, snapshot)
        }
        ("quizResult" | "beauty" | "running", "rankPrize") => {
            // 0044C45E/6C erase the back and front before constructing the rank surfaces.
            (CLEAR_RANK_ENTRY, next.clone())
        }
        ("quizIntro", "quizQuestion") => {
            // 0044B671 paints the old commentary before 0044B6D5 enables questions.
            let mut snapshot = previous.clone();
            snapshot["pending"]["state"]["clockMs"] = next["pending"]["state"]["clockMs"].clone();
            (QUIZ_INTRO_END, snapshot)
        }
        ("quizQuestion", "quizFeedback") => {
            // 0044B671 and 0044B765 have already drawn the old commentary and score.
            let mut snapshot = next.clone();
            snapshot["pending"]["text"] = old_text.clone();
            snapshot["pending"]["state"]["exam"]["score"] =
                previous["pending"]["state"]["exam"]["score"].clone();
            (QUIZ_ROUND, snapshot)
        }
        ("quizFeedback", "quizQuestion" | "quizResult") => {
            // The phase changes only after drawing the final animation frame.
            // The incorrect branch then resets its saved index to zero.
            let mut snapshot = previous.clone();
            let state = &mut snapshot["pending"]["state"];
            state["clockMs"] = next["pending"]["state"]["clockMs"].clone();
            let chosen = usize::from(b(state, "/lastCorrect"));
            let feedback = state["feedback"].as_array_mut()?.get_mut(chosen)?;
            feedback["frame"] = json!(n(feedback, "/frameCount") - 1);
            (QUIZ_ROUND, snapshot)
        }
        ("quizQuestion", "quizQuestion") | ("quizFeedback", "quizFeedback")
            if *old_text != next["pending"]["text"] =>
        {
            let mut snapshot = next.clone();
            snapshot["pending"]["text"] = old_text.clone();
            (QUIZ_ROUND, snapshot)
        }
        _ => return None,
    };
    let mut data = json!({ "snapshot": snapshot });
    if confirmed {
        data["confirmed"] = json!(true);
    }
    let cue = NativeCue {
        kind: kind.into(),
        data,
        ..Default::default()
    };
    let valid = match kind {
        OPENING_END => valid_opening_end(&cue),
        CLEAR_RANK_ENTRY => valid_clear_rank_entry(&cue),
        QUIZ_INTRO_END => valid_quiz_intro_end(&cue),
        _ => valid_quiz_round(&cue),
    };
    valid.then_some(cue)
}

pub(super) fn valid_clear_rank_entry(cue: &NativeCue) -> bool {
    let pending = &cue.data["snapshot"]["pending"];
    pending["kind"] == "competition"
        && pending["state"]["phase"] == "rankPrize"
        && n(&pending["state"], "/place") > 0
        && cue.frame == 0
        && cue.motion.is_none()
        && cue.audio.is_none()
}

pub(super) fn valid_opening_end(cue: &NativeCue) -> bool {
    use virtual_life_core::competition::CompetitionAnimation;
    let snapshot = &cue.data["snapshot"];
    let state = &snapshot["pending"]["state"];
    let Ok(animation) = serde_json::from_value::<CompetitionAnimation>(state["animation"].clone())
    else {
        return false;
    };
    cue.frame == 0
        && cue.motion.is_none()
        && cue.audio.is_none()
        && s(snapshot, "/pending/kind") == "competition"
        && s(state, "/phase") == "opening"
        && state["clockMs"]
            .as_u64()
            .is_some_and(|clock| clock <= u64::from(u32::MAX))
        && animation.resource == "install/harvest/feng_ani.flc"
        && animation.frame_count == 43
        && animation.frame == 42
        && (animation.x, animation.y) == (120, 62)
        && animation.interval == 100
        && !animation.initial_frame
}

pub(super) fn valid_quiz_intro_end(cue: &NativeCue) -> bool {
    let snapshot = &cue.data["snapshot"];
    let state = &snapshot["pending"]["state"];
    cue.frame == 0
        && cue.motion.is_none()
        && cue.audio.is_none()
        && s(snapshot, "/pending/kind") == "competition"
        && s(state, "/phase") == "quizIntro"
        && state["clockMs"]
            .as_u64()
            .is_some_and(|clock| u32::try_from(clock).is_ok())
        && state["exam"]["started"] == false
        && snapshot["pending"]["text"].is_string()
}

pub(super) fn valid_quiz_round(cue: &NativeCue) -> bool {
    use virtual_life_core::competition::CompetitionAnimation;
    let snapshot = &cue.data["snapshot"];
    let state = &snapshot["pending"]["state"];
    if cue.frame != 0
        || cue.motion.is_some()
        || cue.audio.is_some()
        || s(snapshot, "/pending/kind") != "competition"
        || !state["clockMs"]
            .as_u64()
            .is_some_and(|clock| u32::try_from(clock).is_ok())
        || !state["exam"]["answered"]
            .as_u64()
            .is_some_and(|answered| answered <= 10)
        || !state["exam"]["score"]
            .as_u64()
            .is_some_and(|score| score <= 100)
        || !snapshot["pending"]["text"].is_string()
    {
        return false;
    }
    match s(state, "/phase") {
        "quizQuestion" => !b(&cue.data, "/confirmed"),
        "quizResult" => state["exam"]["answered"] == 10 && !b(&cue.data, "/confirmed"),
        "quizFeedback" => {
            let correct = b(state, "/lastCorrect");
            let Ok(animation) = serde_json::from_value::<CompetitionAnimation>(
                state["feedback"][usize::from(correct)].clone(),
            ) else {
                return false;
            };
            let (name, count) = if correct {
                ("install/harvest/r01.flc", 6)
            } else {
                ("install/harvest/w01.flc", 8)
            };
            animation.resource == name
                && animation.frame_count == count
                && (0..count).contains(&animation.frame)
                && (animation.x, animation.y, animation.interval) == (364, 217, 142)
        }
        _ => false,
    }
}

pub(super) fn valid_quiz_exit_cursor(cue: &NativeCue) -> bool {
    s(&cue.data["snapshot"], "/pending/state/phase") == "quizResult" && valid_quiz_round(cue)
}

pub(super) fn quiz_exit_cues(
    previous: &Value,
    next: &Value,
    effects: &[Value],
    ui: &PresentationState,
) -> Option<[NativeCue; 2]> {
    if s(previous, "/pending/state/phase") != "quizResult"
        || !(s(next, "/pending/kind") == "competition"
            && s(next, "/pending/state/phase") == "rankPrize"
            || effects
                .iter()
                .any(|effect| effect["type"] == "competitionCompleted" && effect["selected"] == 2))
    {
        return None;
    }
    // 0044B9DD flips the result, and 0044C439 flips the cleared surface
    // with the menu cursor before the caller tests the prize or returns.
    let sample = CompetitionPointerSample {
        point: ui.pointer,
        held: ui.runtime.mouse_left_down,
    };
    let data = json!({"snapshot":previous,"pointer":sample});
    let result = NativeCue {
        kind: QUIZ_ROUND.into(),
        data: data.clone(),
        ..Default::default()
    };
    let cursor = NativeCue {
        kind: QUIZ_EXIT_CURSOR.into(),
        data,
        ..Default::default()
    };
    valid_quiz_exit_cursor(&cursor).then_some([result, cursor])
}

fn terminal_submission(cue: &NativeCue) -> Option<u32> {
    match cue.kind.as_str() {
        OPENING_END => Some(OPENING_END_SUBMISSION),
        QUIZ_INTRO_END | QUIZ_ROUND => Some(QUIZ_SUBMISSION),
        QUIZ_EXIT_CURSOR => Some(QUIZ_EXIT_SUBMISSION),
        RETURN_MAP => Some(RETURN_MAP_SUBMISSION),
        CLEAR_RETURN => Some(CLEAR_RETURN_SUBMISSION),
        CLEAR_RANK_ENTRY => Some(CLEAR_RANK_ENTRY_SUBMISSION),
        "competition-award-frame"
            if cue.data["snapshot"]["pending"]["state"]["phase"] == "rankPrize" =>
        {
            Some(RANK_END_SUBMISSION)
        }
        PODIUM_END => podium_submission(&cue.data["snapshot"]),
        _ => None,
    }
}

pub(super) fn compose_terminal_frame(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    ui: &PresentationState,
    cue: &NativeCue,
) {
    if cue.kind != QUIZ_EXIT_CURSOR {
        compose_round(f, c, &cue.data["snapshot"], ui, b(&cue.data, "/confirmed"));
    }
    finish_terminal_frame(f, terminal_submission(cue));
}

pub(crate) fn finish_terminal_frame(f: &mut SceneFrame, submission: Option<u32>) {
    f.controls.clear();
    f.tick = None;
    f.blank_while_loading = false;
    f.hold_while_loading = true;
    f.submission = submission;
}

fn podium_submission(snapshot: &Value) -> Option<u32> {
    match s(snapshot, "/pending/state/phase") {
        "beauty" => Some(BEAUTY_PODIUM_END_SUBMISSION),
        "running" => Some(RUNNING_PODIUM_END_SUBMISSION),
        _ => None,
    }
}

pub(super) fn podium_end_cue(previous: &Value, effect: &Value) -> Option<NativeCue> {
    let phase = s(effect, "/phase");
    if !matches!(phase, "beauty" | "running")
        || s(previous, "/pending/state/phase") != phase
        || s(&effect["state"], "/phase") != "finished"
    {
        return None;
    }
    let mut snapshot = previous.clone();
    let state = &mut snapshot["pending"]["state"];
    state[phase] = effect["state"].clone();
    state[phase]["phase"] = json!("podium");
    state["clockMs"] = effect["clockMs"].clone();
    let cue = NativeCue {
        kind: PODIUM_END.into(),
        data: json!({"snapshot":snapshot}),
        ..Default::default()
    };
    valid_podium_end(&cue).then_some(cue)
}

pub(super) fn valid_podium_end(cue: &NativeCue) -> bool {
    use virtual_life_core::competition::CompetitionAnimation;
    let snapshot = &cue.data["snapshot"];
    let state = &snapshot["pending"]["state"];
    let mode = s(state, "/phase");
    let contest = &state[mode];
    let Some(layers) = contest["layers"].as_array() else {
        return false;
    };
    cue.frame == 0
        && cue.motion.is_none()
        && cue.audio.is_none()
        && s(snapshot, "/pending/kind") == "competition"
        && podium_submission(snapshot).is_some()
        && state["clockMs"]
            .as_u64()
            .is_some_and(|clock| u32::try_from(clock).is_ok())
        && s(contest, "/phase") == "podium"
        && (1..=5).contains(&layers.len())
        && layers.iter().all(|layer| {
            let Ok(animation) = serde_json::from_value::<CompetitionAnimation>(layer.clone())
            else {
                return false;
            };
            let expected = match animation.resource.as_str() {
                "install/harvest/bg01a1.flc" if mode == "beauty" => (12, 138, 74),
                "install/harvest/bg01a2.flc" if mode == "running" => (12, 138, 74),
                "install/harvest/bg01b1.flc" => (18, 202, 161),
                "install/harvest/bg01b2.flc" => (18, 202, 210),
                "install/harvest/bg01b3.flc" => (18, 202, 259),
                "install/harvest/bv201a.flc" if mode == "running" => (31, 0, 366),
                _ => return false,
            };
            (animation.frame_count, animation.x, animation.y) == expected
                && animation.frame < animation.frame_count
        })
}

pub(super) fn compose_arrival_map(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    ui: &PresentationState,
    cue: &NativeCue,
) {
    let snapshot = &cue.data["snapshot"];
    map::compose(f, c, snapshot, ui);
    // 00410030(1, 1) shows the sampled map cursor before the entrance hides it.
    if let Some(pointer) = ui.runtime.competition_arrival_pointer
        && (0..640).contains(&pointer.point.0)
        && (0..480).contains(&pointer.point.1)
        && let Some(index) = image(
            f,
            "competition-map-pointer",
            &native_shell::data()["cursors"]["map"],
            12000,
        )
    {
        let sp = &mut f.sprites[index];
        (sp.x, sp.y) = pointer.point;
        sp.height = Some(24);
        sp.frame_count = Some(2);
    }
    f.controls.clear();
    f.requests.push(SceneRequest::CursorHidden(true));
    f.submission = Some(map_submission(cue));
    f.hold_while_loading = true;
}

#[cfg(test)]
#[test]
fn recovery_map_precedes_the_birthday_and_the_arrival_map_follows_it() {
    let content = SceneContent {
        manifest: &Value::Null,
        maps: &Value::Null,
        rules: &Value::Null,
    };
    let previous = json!({"stats":{"age":16},"life":{"year":2020},"pending":{"kind":"battle"}});
    let next = json!({
        "mapId":"school","tileId":17,"lastSeq":12,"stats":{"age":17},"life":{"year":2021},
        "pending":{"kind":"competition","state":{"phase":"arrival","clockMs":0}}
    });
    let effects = [
        json!({"type":"eventSceneLeft"}),
        json!({"type":"turnCompleted","outcome":{"recoveredFromZeroHp":true}}),
        json!({"type":"birthday","age":17}),
    ];
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    events::accept(&content, &previous, &next, &effects, &mut ui);
    let cues = &ui.runtime.sequence.unwrap().cues;
    assert_eq!(
        cues.iter().map(|cue| cue.kind.as_str()).collect::<Vec<_>>(),
        ["zoom-leave", ARRIVAL_MAP, "birthday", ARRIVAL_MAP]
    );
    assert!(valid_arrival_map(&cues[1]) && valid_arrival_map(&cues[3]));
    assert_eq!(
        (map_submission(&cues[1]), map_submission(&cues[3])),
        (RECOVERY_FRONT, ARRIVAL_FRONT)
    );
    assert_eq!(cues[1].data["snapshot"]["stats"]["age"], 16);
    assert_eq!(cues[3].data["snapshot"]["stats"]["age"], 17);
}

#[cfg(test)]
#[test]
fn arrival_polls_map_decorations_once_per_balloon_frame_and_keeps_the_cannon() {
    let manifest = json!({
        "resources":{"cd/data/map/test/bike.flc":{"sha256":"bike"}},
        "objects":[{"sha256":"bike","media":{"frames":21,"width":262,"height":290,"speedRaw":71}}]
    });
    let maps = json!({"maps":[{
        "id":"test","sourceResource":"cd/data/map/test/test.mmi","chips":[{"row":0,"column":0}],
        "chipOrigin":{"x":320,"y":245},"chipSize":{"width":0,"height":0},
        "legacySections":{"Spirit_0":{"File":"bike.flc","Pos":{"signed":[256,223]},
            "Speed":{"signed":[10]},"Repeat":{"signed":[1]}}}
    }]});
    let content = SceneContent {
        manifest: &manifest,
        maps: &maps,
        rules: &Value::Null,
    };
    let mut snapshot = json!({
        "mapId":"test","tileId":0,
        "pending":{"kind":"competition","state":{"phase":"arrival","animation":{"frame":0}}}
    });
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    clocks::initialize_map(&content, &snapshot, &mut ui);
    ui.runtime.map.cannon_frame = 5;
    ui.runtime.map.cannon_animating = true;
    let frame = SceneFrame {
        tick: Some(json!({"type":"competitionTick"})),
        ..Default::default()
    };

    for (elapsed, balloon, redraw, bike, last_tick) in [
        (0, 0, true, 0, 0),
        (72, 0, false, 0, 0),
        (27, 0, false, 0, 0),
        (1, 1, true, 0, 0),
        (71, 1, false, 0, 0),
        (29, 2, true, 1, 200),
        (400, 3, true, 2, 600),
    ] {
        snapshot["pending"]["state"]["animation"]["frame"] = json!(balloon);
        clocks::update_map(&content, &snapshot, &mut ui, elapsed);
        assert_eq!(
            poll_arrival_map(&frame, &content, &snapshot, &mut ui),
            redraw
        );
        let map = &ui.runtime.map;
        assert_eq!(
            (
                map.decorations[0].displayed_frame,
                map.decorations[0].last_tick
            ),
            (bike, Some(last_tick))
        );
        assert_eq!((map.cannon_frame, map.cannon_elapsed), (5, 0));
    }
}

/// Only the four original award FLC endpoints may be restored as a retained
/// submission. This cue never accepts an arbitrary resource or animation step.
pub(super) fn valid_award_frame(cue: &NativeCue) -> bool {
    use virtual_life_core::competition::CompetitionAnimation;
    let snapshot = &cue.data["snapshot"];
    let state = &snapshot["pending"]["state"];
    let Some(completed) = cue.data["completed"].as_bool() else {
        return false;
    };
    let Some(prize) = state["prize"]
        .as_i64()
        .filter(|value| i16::try_from(*value).is_ok())
    else {
        return false;
    };
    // Old saves marked a rank with no money completed on its terminal draw.
    if s(state, "/phase") == "rankPrize" && completed && prize > 0 {
        return false;
    }
    let expected = match s(state, "/phase") {
        "rankPrize" => match state["place"].as_u64() {
            Some(1) => ("install/harvest/no_3.flc", 46, 183, 87),
            Some(2) => ("install/harvest/no_2.flc", 46, 183, 87),
            Some(3) => ("install/harvest/no_1.flc", 45, 183, 87),
            _ => return false,
        },
        "moneyPrize" if completed => ("install/harvest/feng_mon.flc", 69, 136, 0),
        _ => return false,
    };
    let Ok(animation) = serde_json::from_value::<CompetitionAnimation>(state["animation"].clone())
    else {
        return false;
    };
    cue.frame == 0
        && cue.motion.is_none()
        && cue.audio.is_none()
        && s(snapshot, "/pending/kind") == "competition"
        && state["clockMs"]
            .as_u64()
            .is_some_and(|clock| clock <= u64::from(u32::MAX))
        && animation.resource == expected.0
        && animation.frame_count == expected.1
        && animation.frame == expected.1 - 1
        && (animation.x, animation.y) == (expected.2, expected.3)
        && animation.interval == 71
        && !animation.initial_frame
}

pub(super) fn update(snapshot: &Value, ui: &mut PresentationState) {
    if s(snapshot, "/pending/kind") != "competition" {
        return;
    }
    // 0044B18C resets selection while committing an answer, before feedback.
    // Also discard a selection left by an earlier competition.
    if s(&ui.runtime.previous_snapshot, "/pending/kind") != "competition"
        || snapshot["pending"]["state"]["exam"]["answered"]
            != ui.runtime.previous_snapshot["pending"]["state"]["exam"]["answered"]
    {
        ui.profile["_competitionAnswer"] = json!(0);
    }
}

pub(super) fn compose(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
) {
    compose_round(f, c, snapshot, ui, false);
}

fn compose_round(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
    confirmed: bool,
) {
    let state = &snapshot["pending"]["state"];
    let phase = s(state, "/phase");
    let rules = &c.rules["competition"];
    let rendering = &rules["rendering"];
    let black = phase == "rankPrize" || phase == "running" && b(state, "/running/clearedFrame");
    f.blank_while_loading = matches!(phase, "opening" | "quizIntro");
    f.hold_while_loading = matches!(
        phase,
        "arrival"
            | "menu"
            | "intro"
            | "beauty"
            | "running"
            | "quizQuestion"
            | "quizFeedback"
            | "quizResult"
            | "moneyPrize"
            | "rankPrize"
    );
    if matches!(
        phase,
        "menu" | "quizIntro" | "quizQuestion" | "quizFeedback" | "quizResult"
    ) {
        // 004470B0 loads both samples before the competition menu. A key press
        // must not start a resource load that can swallow its release.
        f.required_resources.extend(
            ["/sounds/select", "/sounds/confirm"]
                .into_iter()
                .map(|path| s(c.native_school(), path))
                .filter(|resource| !resource.is_empty())
                .map(str::to_owned),
        );
    }
    if phase == "quizIntro" {
        // Prepare the score display before the welcome screen can accept input.
        f.required_resources.extend(
            [
                s(rendering, "/quizScoreBackground/resource"),
                s(rendering, "/quizScoreResources/0"),
            ]
            .into_iter()
            .filter(|resource| !resource.is_empty())
            .map(str::to_owned),
        );
    }
    if matches!(
        phase,
        "arrival" | "opening" | "running" | "rankPrize" | "moneyPrize"
    ) {
        f.requests.push(SceneRequest::CursorHidden(true));
    }
    if phase == "arrival" {
        super::map::compose(f, c, snapshot, ui);
        // Arrival overlays the currently displayed map. Its old controls cannot remain active.
        f.controls.clear();
    } else if !black {
        let background = if phase == "intro" {
            rules["rendering"]["introBackgrounds"][n(state, "/sex").clamp(0, 1) as usize]
                [(n(state, "/introPage") - 1).clamp(0, 3) as usize]
                .as_str()
                .unwrap_or("")
        } else {
            s(rendering, "/background/resource")
        };
        let index = sprite(f, "competition-background", background, 0, 0, 0);
        let backdrop = &mut f.sprites[index];
        backdrop.transparent = Transparency::Opaque;
        match phase {
            "beauty" => {
                // 0044845B constructs the surface with MOA01's palette. The stage
                // palette installed at 0044A5DA recolours the resulting indices.
                backdrop.index_map = vec![[227, 16], [255, 64]];
                use_contest_palette(backdrop, rendering, s(rules, "/beautyStage/resource"));
            }
            "running" => {
                // 00448FB1 constructs the backdrop with RUA01's palette.
                backdrop.index_map = vec![
                    [226, 53],
                    [227, 53],
                    [228, 58],
                    [229, 94],
                    [230, 2],
                    [231, 161],
                ];
                use_contest_palette(backdrop, rendering, running_palette(rules, state));
            }
            "opening" | "menu" | "quizIntro" | "quizQuestion" | "quizFeedback" | "quizResult"
            | "moneyPrize" => {
                // 00446E97 constructs with BV201A.BMP. The resulting indices
                // survive the later palette writes and never use entries 2..=201.
                backdrop.palette = Some(background.into());
                backdrop.index_map = vec![
                    [226, 204],
                    [227, 204],
                    [228, 204],
                    [229, 217],
                    [230, 217],
                    [231, 232],
                ];
                if phase != "moneyPrize" {
                    let host = if phase == "opening" {
                        "install/harvest/bv201a.bmp"
                    } else {
                        s(rendering, "/hostAnimation/resource")
                    };
                    backdrop.palette_sections.push((host.into(), 202, 231));
                }
            }
            _ => {}
        }
    }
    f.tick = Some(json!({"type":"competitionTick"}));
    if phase == "rankPrize"
        && state["animation"]["frame"]
            .as_i64()
            .zip(state["animation"]["frameCount"].as_i64())
            .is_some_and(|(frame, count)| frame + 1 == count)
    {
        f.submission = Some(RANK_END_SUBMISSION);
        if n(state, "/prize") > 0 {
            f.hold_on_exit = true;
        }
    }
    if phase == "menu" {
        menu(f, rules, state, snapshot, ui);
    } else if [
        "intro",
        "beauty",
        "running",
        "quizIntro",
        "quizQuestion",
        "quizFeedback",
        "quizResult",
    ]
    .contains(&phase)
        && !black
    {
        bitmap(f, "competition-talk", &rendering["talkBackground"], 1);
        if phase != "running" {
            let host = &rendering["hostAnimation"];
            if let Some(index) = animation(f, "competition-host", host, 2) {
                use_display_white(&mut f.sprites[index], rendering);
                f.sprites[index].playback = Some(Playback {
                    interval_ms: n(host, "/interval").max(1) as u32,
                    max_advances: 1,
                    ..Default::default()
                });
            }
        }
        let commentary = if phase == "beauty" && beauty_score_handoff(&state["beauty"]) {
            // 0044A99E draws the existing buffer before 0044AC89/0044ACB9 replace it.
            s(rules, "/beautyText/4")
        } else {
            s(snapshot, "/pending/text")
        };
        textbox(
            f,
            "competition-commentary",
            commentary,
            &rendering["talkText"],
        );
    }
    if phase == "moneyPrize" {
        if n(state, "/prize") > 0 {
            f.hold_on_exit = true;
        }
        let mut opening = rules["openingAnimation"].clone();
        opening["frame"] = json!((n(&opening, "/frameCount") - 1).max(0));
        animation(f, "competition-opening", &opening, 19);
    }
    let animation_layer = match phase {
        // 00419511 draws the balloon over the completed map and HUD.
        "arrival" => 901,
        // 0044C2A1 draws the retained FLC before the title and menu.
        "menu" => 9,
        _ => 20,
    };
    animation(f, "competition-main", &state["animation"], animation_layer);
    match phase {
        "beauty" => beauty(f, rules, state),
        "running" => running(f, rules, state),
        "quizQuestion" | "quizFeedback" | "quizResult" => quiz(f, rules, state, ui, confirmed),
        _ => {}
    }
    if ["intro", "quizIntro", "quizResult"].contains(&phase) {
        control(
            f,
            "competition-continue",
            "继续比赛",
            Rect::new(0, 0, 640, 480),
            game("competitionAction", "continue", None),
            &["Enter"],
        );
    }
    audio(f, rules, state);
}

fn bitmap(f: &mut SceneFrame, id: &str, meta: &Value, z: i32) {
    if let Some(index) = image(f, id, meta, z) {
        f.sprites[index].transparent = Transparency::Index(1);
    }
}

fn use_display_white(sprite: &mut SceneSprite, rendering: &Value) {
    // The competition writes the animation colour ranges into BG01's palette,
    // leaving index 255 at the original display white.
    sprite
        .palette_sections
        .push((s(rendering, "/background/resource").into(), 255, 255));
}

fn running_palette<'a>(rules: &'a Value, state: &Value) -> &'a str {
    let running = &rules["running"];
    // The first contestant supplies the race palette for every runner.
    // 00449AFF restores the podium palette after the final result pause.
    if matches!(s(state, "/running/phase"), "podium" | "finished") {
        s(running, "/podium/resource")
    } else {
        let sex = n(state, "/sex").clamp(0, 1) as usize;
        s(&running["actors"][sex][0][0], "/resource")
    }
}

fn use_contest_palette(sprite: &mut SceneSprite, rendering: &Value, palette: &str) {
    sprite.palette = Some(s(rendering, "/background/resource").into());
    sprite.palette_sections.extend([
        (palette.into(), 2, 201),
        (s(rendering, "/hostAnimation/resource").into(), 202, 231),
    ]);
}

fn positioned_bitmap(
    f: &mut SceneFrame,
    id: &str,
    resource: &str,
    x: i32,
    y: i32,
    z: i32,
) -> usize {
    let index = sprite(f, id, resource, x, y, z);
    f.sprites[index].transparent = Transparency::Index(1);
    index
}
fn pair(value: &Value) -> (i32, i32) {
    (n(value, "/0"), n(value, "/1"))
}
fn color(value: &str) -> [u8; 4] {
    if value.len() == 7 && value.starts_with('#') {
        let mut rgba = [0, 0, 0, 255];
        for (i, start) in [1, 3, 5].into_iter().enumerate() {
            rgba[i] = u8::from_str_radix(&value[start..start + 2], 16).unwrap_or(0);
        }
        rgba
    } else {
        [10, 10, 10, 255]
    }
}
fn textbox(f: &mut SceneFrame, id: &str, value: &str, area: &Value) {
    text(
        f,
        id,
        value,
        Rect::new(
            n(area, "/x"),
            n(area, "/y"),
            n(area, "/width").max(0) as u32,
            n(area, "/height").max(0) as u32,
        ),
        color(s(area, "/color")),
    );
    let item = f.texts.last_mut().unwrap();
    item.line_height = n(area, "/fontSize").max(1) as u32;
    item.font = TextFont::Gdi {
        size: item.line_height,
        bold: true,
    };
    item.clip = Some(item.bounds);
}
fn label(
    f: &mut SceneFrame,
    id: &str,
    value: impl Into<String>,
    x: i32,
    y: i32,
    size: u32,
    white: bool,
) {
    text(
        f,
        id,
        value,
        Rect::new(x, y, 150, size),
        if white { [255; 4] } else { [10, 10, 10, 255] },
    );
    let item = f.texts.last_mut().unwrap();
    item.line_height = size;
    item.font = TextFont::Gdi { size, bold: true };
}

fn menu(
    f: &mut SceneFrame,
    rules: &Value,
    state: &Value,
    snapshot: &Value,
    ui: &PresentationState,
) {
    let r = &rules["rendering"];
    bitmap(f, "competition-menu-title", &r["menuTitle"], 10);
    bitmap(f, "competition-menu-host", &r["menuHost"], 11);
    let mut commentary = s(snapshot, "/pending/text");
    for (index, meta) in a(r, "/menuButtons").iter().enumerate() {
        let id = format!("competition-menu-{index}");
        let width = n(meta, "/width").max(0) as u32;
        let height = n(meta, "/height").max(0) as u32;
        let frame = if ui.pressed.as_deref() == Some(&id) {
            2
        } else if ui.hover.as_deref() == Some(&id) {
            1
        } else {
            0
        };
        let k = sprite(
            f,
            &id,
            s(meta, "/resource"),
            n(meta, "/x"),
            n(meta, "/y"),
            12,
        );
        f.sprites[k].source = Some(Rect::new(0, frame * height as i32, width, height));
        f.sprites[k].width = Some(width);
        f.sprites[k].height = Some(height);
        control(
            f,
            &id,
            ["造型大赛", "飞人大赛", "智力大赛"][index.min(2)],
            Rect::new(n(meta, "/x"), n(meta, "/y"), width, height),
            game("competitionAction", "choose", Some(index)),
            &[],
        );
        if ui.hover.as_deref() == Some(&id) {
            commentary = rules["menu"][(n(state, "/stage") - 2).clamp(0, 2) as usize][index + 1]
                .as_str()
                .unwrap_or(commentary);
        }
    }
    textbox(f, "competition-commentary", commentary, &r["menuText"]);
}

fn beauty_score_handoff(contest: &Value) -> bool {
    a(contest, "/layers").is_empty()
        && (s(contest, "/phase") == "walkIn" && n(contest, "/contestant") > 0
            || s(contest, "/phase") == "podium")
}

fn portrait_panels(f: &mut SceneFrame, rules: &Value, state: &Value, running: bool) {
    let r = &rules["rendering"];
    let palette = if running {
        running_palette(rules, state)
    } else {
        s(rules, "/beautyStage/resource")
    };
    let resources = if running {
        &rules["running"]["rendering"]
    } else {
        r
    };
    let sex = n(state, "/sex").clamp(0, 1) as usize;
    let stage = (n(state, "/stage") - 2).clamp(0, 2) as usize;
    let contest = if running {
        &state["running"]
    } else {
        &state["beauty"]
    };
    let contestant = n(contest, "/contestant");
    let walking = match s(contest, "/phase") {
        // After a score timeout the outer loop draws its last frame before
        // entering the next walk. The walk has no layers on that frame.
        "walkIn" => !beauty_score_handoff(contest),
        "pose" | "walkOut" | "afterWalk" => true,
        _ => false,
    };
    for index in 0..4 {
        let active = if running {
            n(contest, "/displayedContestant") == index as i32
        } else {
            // 0044AD70 uses the first portrait for every contestant outside the walk loop.
            !walking || contestant == index as i32
        };
        let variants = if index == 0 {
            &resources[if running {
                "playerPortraits"
            } else {
                "beautyPlayerPortraits"
            }][sex][stage]
        } else {
            &resources[if running {
                "otherPortraits"
            } else {
                "beautyOtherPortraits"
            }][index - 1]
        };
        let resource = variants[usize::from(!active)].as_str().unwrap_or("");
        let (x, y) = pair(&r["portraitPositions"][index]);
        let portrait = positioned_bitmap(
            f,
            &format!("competition-portrait-{index}"),
            resource,
            x,
            y,
            21,
        );
        let (x, y) = pair(&r["scorePanelPositions"][index]);
        let panel = positioned_bitmap(
            f,
            &format!("competition-panel-{index}"),
            s(r, "/scorePanelResource"),
            x,
            y,
            22,
        );
        use_contest_palette(&mut f.sprites[portrait], r, palette);
        // 00447162 constructs FE_NA_B before either contest changes the display palette.
        f.sprites[panel].index_map = vec![[222, 192], [223, 249], [228, 24]];
        use_contest_palette(&mut f.sprites[panel], r, palette);
        let (x, y) = pair(&r["scoreNamePositions"][index]);
        let (sx, sy) = pair(&r["scoreValuePositions"][index]);
        label(
            f,
            &format!("competition-name-label-{index}"),
            resources["scoreLabels"][0].as_str().unwrap_or(""),
            x - 40,
            y,
            12,
            false,
        );
        label(
            f,
            &format!("competition-score-label-{index}"),
            resources["scoreLabels"][1].as_str().unwrap_or(""),
            sx - 40,
            sy,
            12,
            false,
        );
        let name = if index == 0 {
            s(state, "/name")
        } else {
            rules[if running {
                "runningOpponents"
            } else {
                "beautyOpponents"
            }][sex][index - 1]
                .as_str()
                .unwrap_or("")
        };
        label(
            f,
            &format!("competition-name-{index}"),
            name,
            x,
            y,
            12,
            false,
        );
        let scored = if running {
            (index as i32) < n(contest, "/displayedContestant")
        } else {
            // 0044ADC8 reads the count advanced after the 2-second score display.
            (index as i32) < contestant
        };
        if scored {
            let score = if running {
                let value = n(contest, &format!("/displayedTimes/{index}"));
                format!("{:02}'{}", value / 10, value % 10)
            } else {
                n(contest, &format!("/totals/{index}")).to_string()
            };
            label(
                f,
                &format!("competition-score-{index}"),
                score,
                sx,
                sy,
                12,
                false,
            );
        }
    }
}
fn podium(f: &mut SceneFrame, rules: &Value, state: &Value, running: bool) {
    let contest = if running {
        &state["running"]
    } else {
        &state["beauty"]
    };
    if s(contest, "/phase") != "podium" {
        return;
    }
    let sex = n(state, "/sex").clamp(0, 1) as usize;
    let first = (if running { 4 } else { 3 } - n(contest, "/podiumPlace")).clamp(0, 3) as usize;
    for place in first..3 {
        let winner = n(contest, &format!("/winners/{place}")).clamp(0, 3) as usize;
        let name = if winner == 0 {
            s(state, "/name")
        } else {
            rules[if running {
                "runningOpponents"
            } else {
                "beautyOpponents"
            }][sex][winner - 1]
                .as_str()
                .unwrap_or("")
        };
        let (x, y) = pair(&rules["rendering"]["podiumNamePositions"][place]);
        label(
            f,
            &format!("competition-podium-name-{place}"),
            name,
            x,
            y,
            16,
            true,
        );
    }
}
fn beauty(f: &mut SceneFrame, rules: &Value, state: &Value) {
    portrait_panels(f, rules, state, false);
    let contest = &state["beauty"];
    let layers = a(contest, "/layers");
    let arrival = (layers.is_empty() && s(contest, "/phase") == "walkIn").then(|| {
        // Draw the walk-in before the next competition tick moves the contestant.
        let index = n(contest, "/contestant").clamp(0, 3) as usize;
        let mut actor = contest["actors"][index][0].clone();
        actor["x"] = json!(contest["walkX"].as_f64().unwrap_or(435.0) as i32);
        actor["y"] = contest["walkY"].clone();
        [contest["stage"].clone(), actor]
    });
    let layers = arrival
        .as_ref()
        .map(|layers| layers.as_slice())
        .unwrap_or(layers);
    for (index, layer) in layers.iter().enumerate() {
        animation(
            f,
            &format!("competition-beauty-{index}"),
            layer,
            30 + index as i32,
        );
    }
    if s(contest, "/phase") == "scores" {
        let contestant = n(contest, "/contestant").clamp(0, 3) as usize;
        for judge in 0..3 {
            let (x, y) = pair(&rules["rendering"]["judgeScorePositions"][judge]);
            label(
                f,
                &format!("competition-judge-score-{judge}"),
                contest["scores"][contestant][judge].to_string(),
                x,
                y,
                16,
                false,
            );
        }
    }
    podium(f, rules, state, false);
}
fn running(f: &mut SceneFrame, rules: &Value, state: &Value) {
    let contest = &state["running"];
    let rendering = &rules["rendering"];
    let host = s(rendering, "/hostAnimation/resource");
    let cleared = b(contest, "/clearedFrame");
    let panels = b(contest, "/showScorePanels");
    if panels && !cleared {
        portrait_panels(f, rules, state, true);
    }
    for (index, layer) in a(contest, "/layers").iter().enumerate() {
        let early = if cleared {
            0
        } else if panels {
            2
        } else {
            1
        };
        let z = if index < early {
            index as i32 + 2
        } else {
            index as i32 + 30
        };
        if let Some(sprite) = animation(f, &format!("competition-running-{index}"), layer, z)
            && f.sprites[sprite].resource_id == host
        {
            use_display_white(&mut f.sprites[sprite], rendering);
        }
    }
    podium(f, rules, state, true);
    if n(contest, "/contestant") == 0 && ["preparing", "running"].contains(&s(contest, "/phase")) {
        for (index, (step, key, label)) in [
            ("left", "ArrowLeft", "左步加速"),
            ("right", "ArrowRight", "右步加速"),
        ]
        .into_iter()
        .enumerate()
        {
            let action = game("competitionAction", step, None);
            control(
                f,
                &format!("competition-run-{step}"),
                label,
                Rect::new(index as i32 * 320, 0, 320, 480),
                action.clone(),
                &[key],
            );
            let control = f.controls.last_mut().unwrap();
            control.on_press = Some(action);
            control.touch_only = true;
        }
    }
}

fn original_width(value: &str) -> u32 {
    value
        .chars()
        .map(|ch| if ch.is_ascii() { 8 } else { 16 })
        .sum()
}
fn wrapped_height(value: &str, width: u32) -> u32 {
    let mut lines = 1;
    let mut x = 0;
    for ch in value.chars() {
        if ch == '\n' {
            lines += 1;
            x = 0;
            continue;
        }
        let cw = if ch.is_ascii() { 8 } else { 16 };
        if x + cw > width && x > 0 {
            lines += 1;
            x = 0;
        }
        x += cw;
    }
    lines * 16
}
pub(crate) fn choose_answer(index: usize) -> Action {
    Action::Ui(UiAction::SetField {
        field: "_competitionAnswer".into(),
        value: json!(index),
    })
}
pub(crate) fn submit_answer(index: usize) -> Action {
    game("competitionAction", "answer", Some(index))
}

pub(crate) fn selected_answer(ui: &PresentationState) -> usize {
    ui.profile["_competitionAnswer"]
        .as_u64()
        .unwrap_or(0)
        .min(3) as usize
}

fn quiz(f: &mut SceneFrame, rules: &Value, state: &Value, ui: &PresentationState, confirmed: bool) {
    let r = &rules["rendering"];
    let phase = s(state, "/phase");
    let score_marker = s(r, "/quizScoreResources/0");
    bitmap(f, "competition-scorebar", &r["quizScoreBackground"], 25);
    positioned_bitmap(
        f,
        "competition-scoreicon",
        score_marker,
        n(r, "/quizScorePosition/x"),
        n(r, "/quizScorePosition/baseY")
            + n(state, "/exam/score") / 10 * n(r, "/quizScorePosition/stepY"),
        26,
    );
    if phase == "quizFeedback"
        && let Some(index) = animation(
            f,
            "competition-feedback",
            &state["feedback"][usize::from(b(state, "/lastCorrect"))],
            901,
        )
    {
        // 0044B7CC draws the retained text before the feedback FLC. Both
        // feedback clips use only BG01's retained entries 248, 250, 253, 255.
        f.sprites[index].palette = Some(s(r, "/background/resource").into());
    }
    if !["quizQuestion", "quizFeedback"].contains(&phase) {
        return;
    }
    let question = if phase == "quizFeedback" && !state["answeredQuestion"].is_null() {
        &state["answeredQuestion"]
    } else {
        &state["exam"]["current"]
    };
    let area = &r["quizText"];
    let x = n(area, "/x");
    let top = n(area, "/y");
    let width = n(area, "/width").max(1) as u32;
    let mut y = top;
    let prompt = s(question, "/question");
    let prompt_height = wrapped_height(prompt, width);
    text(
        f,
        "competition-question",
        prompt,
        Rect::new(x, y, width, prompt_height),
        [255; 4],
    );
    y += prompt_height as i32 + 16;
    let selected = selected_answer(ui);
    let highlight = if confirmed && n(state, "/exam/answered") < 10 {
        Some(0)
    } else if phase == "quizQuestion" {
        Some(selected)
    } else {
        None
    };
    for (index, answer) in a(question, "/options").iter().enumerate() {
        let answer = answer.as_str().unwrap_or("");
        let value = format!("   {}:{answer}", (b'A' + index as u8) as char);
        let height = wrapped_height(&value, width);
        let id = format!("competition-answer-{index}");
        if highlight == Some(index) {
            // 0044B20C uses the old A-row coordinates and the newly loaded answer width.
            let highlight_answer = if confirmed {
                s(state, "/exam/current/options/0")
            } else {
                answer
            };
            f.fills.push(SceneFill {
                id: "competition-answer-selection".into(),
                bounds: Rect::new(
                    x + 26,
                    y,
                    (original_width(highlight_answer) + 38).min(274),
                    16,
                ),
                // 0044B20C fills with index 10 after FENG_BA1.BMP installs entries 2..=141.
                palette: Some(score_marker.into()),
                palette_index: Some(10),
                z: 800,
                ..Default::default()
            });
            let mut selection = r["quizSelection"].clone();
            selection["x"] = json!(x);
            selection["y"] = json!(y);
            if let Some(index) = animation(f, QUIZ_SELECTION, &selection, 28) {
                let sprite = &mut f.sprites[index];
                use_display_white(sprite, r);
                // 0044B237 draws the same object after the feedback loop. Its
                // next index is committed only when this drawing is submitted.
                if let Some(clock) = ui
                    .runtime
                    .animations
                    .get(QUIZ_SELECTION)
                    .filter(|clock| clock.resource == sprite.resource_id)
                {
                    let interval = n(&selection, "/interval").max(1) as u64;
                    let count = n(&selection, "/frameCount").max(1) as u32;
                    let advance = !clock.initial && clock.elapsed_ms > interval;
                    sprite.frame = (clock.frame % count + u32::from(advance)) % count;
                }
            }
        }
        text(
            f,
            &format!("competition-answer-text-{index}"),
            value,
            Rect::new(x, y, width, height),
            [255; 4],
        );
        if phase == "quizQuestion" {
            control(
                f,
                &id,
                &format!("{}: {answer}", (b'A' + index as u8) as char),
                // Native answers use only their first 16-pixel line as a hit
                // target, even when their rendered text wraps to more lines.
                Rect::new(x, y, width, 16),
                if index == selected {
                    submit_answer(index)
                } else {
                    choose_answer(index)
                },
                &[],
            );
            let answer = f.controls.last_mut().unwrap();
            answer.double_click_bounds = Some(answer.bounds);
            answer.on_double_click = Some(submit_answer(index));
            control(
                f,
                &format!("competition-select-key-{index}"),
                "选择答案",
                Rect::default(),
                choose_answer(index),
                &[&format!("Key{}:up", (b'A' + index as u8) as char)],
            );
        }
        y += height as i32;
    }
    if phase == "quizQuestion" {
        f.sampled_mouse_double_click = true;
        control(
            f,
            "competition-answer-enter",
            "提交答案",
            Rect::default(),
            submit_answer(selected),
            &["Enter:up"],
        );
        control(
            f,
            "competition-answer-up",
            "上一答案",
            Rect::default(),
            choose_answer(selected.saturating_sub(1)),
            &["ArrowUp:up"],
        );
        control(
            f,
            "competition-answer-down",
            "下一答案",
            Rect::default(),
            choose_answer((selected + 1).min(3)),
            &["ArrowDown:up"],
        );
        // 0044B02E..0044B0DE: these key-down edges play sound only. Letter
        // releases and mouse selection do not play the keyboard selection cue.
        for (key, kind) in [
            ("Enter", "confirm"),
            ("ArrowUp", "select"),
            ("ArrowDown", "select"),
        ] {
            control(
                f,
                &format!("competition-key-sound-{key}"),
                "答题按键声音",
                Rect::default(),
                Action::Ui(UiAction::SetField {
                    field: "_nativeQuizKeySound".into(),
                    value: json!({"frame":ui.runtime.frame_number,"kind":kind,"screen":"competition"}),
                }),
                &[key],
            );
        }
    }
}

fn audio(f: &mut SceneFrame, rules: &Value, state: &Value) {
    let r = &rules["rendering"];
    let phase = s(state, "/phase");
    let mut loops = Vec::new();
    match phase {
        "opening" | "menu" => loops.push(0),
        "arrival" => loops.push(2),
        "beauty" => {
            loops.push(3);
            if ["walkIn", "pose", "walkOut"].contains(&s(state, "/beauty/phase")) {
                loops.push(4);
            }
        }
        "running" => {
            loops.push(7);
            if ["resultPause", "podium"].contains(&s(state, "/running/phase")) {
                loops.push(10);
            }
        }
        p if p.starts_with("quiz") => {
            loops.push(11);
            if p == "quizResult" {
                loops.push(13);
            }
        }
        _ => {}
    }
    for index in loops {
        sound(
            f,
            &format!("competition-music-{index}"),
            r["sounds"][index].as_str().unwrap_or(""),
            true,
            0,
        );
    }
    if let Some(index) = match phase {
        "opening" => Some(15),
        "rankPrize" => Some(13),
        "moneyPrize" => Some(14),
        _ => None,
    } {
        sound(
            f,
            "competition-phase-sound",
            r["sounds"][index].as_str().unwrap_or(""),
            false,
            n(state, "/phaseSince") as u64 + index as u64,
        );
    }
    if phase == "beauty" && s(state, "/beauty/phase") == "judges" {
        sound(
            f,
            "competition-judges",
            r["sounds"][5].as_str().unwrap_or(""),
            false,
            n(state, "/beauty/contestant") as u64,
        );
    }
    if phase == "quizFeedback" {
        sound(
            f,
            "competition-answer-feedback",
            r["quizSounds"][usize::from(!b(state, "/lastCorrect"))]
                .as_str()
                .unwrap_or(""),
            false,
            n(state, "/exam/answered") as u64,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rules() -> Value {
        serde_json::from_str(include_str!("../../../../assets/catalog/rules.json")).unwrap()
    }
    fn snapshot(phase: &str) -> Value {
        json!({"pending":{"kind":"competition","text":"原版比赛解说","state":{"phase":phase,"name":"小明","sex":0,"stage":3,"clockMs":1234,"phaseSince":100}}})
    }
    fn frame(rules: &Value, snapshot: &Value, ui: &PresentationState) -> SceneFrame {
        let c = SceneContent {
            rules,
            maps: &Value::Null,
            manifest: &Value::Null,
        };
        let mut f = SceneFrame::default();
        compose(&mut f, &c, snapshot, ui);
        f
    }

    #[test]
    fn opening_submission_precedes_the_menu_and_its_title_overlays_the_animation() {
        let rules = rules();
        let content = SceneContent {
            rules: &rules,
            maps: &Value::Null,
            manifest: &Value::Null,
        };
        let mut previous = snapshot("opening");
        let mut opening = rules["competition"]["openingAnimation"].clone();
        opening["initialFrame"] = json!(false);
        opening["frame"] = json!(41);
        previous["pending"]["state"]["animation"] = opening.clone();
        let mut next = snapshot("menu");
        opening["frame"] = json!(42);
        next["pending"]["state"]["animation"] = opening;
        let mut ui = PresentationState {
            screen: Screen::Game,
            ..Default::default()
        };
        events::accept(&content, &previous, &next, &[], &mut ui);
        assert!(events::valid_sequence(&ui));
        events::update(&content, &mut ui, 101);
        events::update(&content, &mut ui, 101);

        let mut last = SceneFrame::default();
        assert!(events::compose(&mut last, &content, &ui));
        assert_eq!(last.submission, Some(OPENING_END_SUBMISSION));
        assert_eq!(
            last.sprites
                .iter()
                .find(|sprite| sprite.id == "competition-main")
                .unwrap()
                .frame,
            42
        );
        assert!(last.controls.is_empty() && last.tick.is_none() && last.hold_while_loading);

        mark_competition_frame_submitted(&last, &mut ui);
        assert!(!events::blocking(&ui));
        let menu = frame(&rules, &next, &ui);
        let z = |id| {
            menu.sprites
                .iter()
                .find(|sprite| sprite.id == id)
                .unwrap()
                .z
        };
        assert!(z("competition-main") < z("competition-menu-title"));
        assert_eq!(menu.controls.len(), 3);
    }

    #[test]
    fn quiz_welcome_submits_before_the_question_controls_are_active() {
        let rules = rules();
        let content = SceneContent {
            rules: &rules,
            maps: &Value::Null,
            manifest: &Value::Null,
        };
        let mut welcome = snapshot("quizIntro");
        welcome["pending"]["state"]["exam"] = json!({"started":false});
        let mut question = snapshot("quizQuestion");
        question["pending"]["state"]["exam"] = json!({"started":true,"current":{
            "question":"第一题","options":["甲","乙","丙","丁"]
        }});
        question["pending"]["text"] = json!("请作答");
        let mut ui = PresentationState {
            screen: Screen::Game,
            ..Default::default()
        };
        events::accept(&content, &welcome, &question, &[], &mut ui);
        assert!(events::valid_sequence(&ui));
        events::update(&content, &mut ui, 1);
        events::update(&content, &mut ui, 101);

        let mut last = SceneFrame::default();
        assert!(events::compose(&mut last, &content, &ui));
        assert_eq!(last.submission, Some(QUIZ_SUBMISSION));
        assert!(
            last.texts
                .iter()
                .any(|text| text.id == "competition-commentary" && text.text == "原版比赛解说")
        );
        assert!(last.controls.is_empty() && last.tick.is_none() && last.hold_while_loading);
        assert!(!last.blank_while_loading);

        mark_competition_frame_submitted(&last, &mut ui);
        assert!(!events::blocking(&ui));
        assert!(
            frame(&rules, &question, &ui)
                .controls
                .iter()
                .any(|control| control.id == "competition-answer-0")
        );
    }

    #[test]
    fn quiz_confirmation_draw_uses_the_old_marker_and_next_answer_width() {
        let rules = rules();
        let content = SceneContent {
            rules: &rules,
            maps: &Value::Null,
            manifest: &Value::Null,
        };
        let ui = PresentationState {
            screen: Screen::Game,
            ..Default::default()
        };
        for answered in [1, 10] {
            let mut previous = snapshot("quizQuestion");
            previous["pending"]["state"]["exam"] = json!({"answered":answered-1,"score":30,
                "current":{"question":"本题","options":["原来的第一个答案","乙","丙","丁"]}});
            let mut next = previous.clone();
            let state = &mut next["pending"]["state"];
            state["phase"] = json!("quizFeedback");
            state["lastCorrect"] = json!(true);
            state["feedback"] = rules["competition"]["quizFeedback"].clone();
            state["answeredQuestion"] = state["exam"]["current"].clone();
            state["exam"]["answered"] = json!(answered);
            state["exam"]["score"] = json!(40);
            state["exam"]["current"]["options"][0] = json!("孙权");
            next["pending"]["text"] = json!("新解说");

            let cue = frame_boundary_cue(&previous, &next).unwrap();
            assert!(valid_quiz_round(&cue));
            let mut first = SceneFrame::default();
            compose_terminal_frame(&mut first, &content, &ui, &cue);
            assert_eq!(first.submission, Some(QUIZ_SUBMISSION));
            assert!(first.controls.is_empty() && first.tick.is_none());
            assert_eq!(
                first
                    .sprites
                    .iter()
                    .find(|sprite| sprite.id == "competition-scoreicon")
                    .unwrap()
                    .y,
                243
            );
            assert!(
                first
                    .texts
                    .iter()
                    .any(|text| text.id == "competition-commentary" && text.text == "原版比赛解说")
            );
            let highlight = first
                .fills
                .iter()
                .find(|fill| fill.id == "competition-answer-selection");
            assert_eq!(
                highlight.map(|fill| fill.bounds),
                (answered < 10).then_some(Rect::new(194, 198, 70, 16))
            );
            assert_eq!(
                first
                    .sprites
                    .iter()
                    .any(|sprite| sprite.id == "competition-selection"),
                answered < 10
            );
            let next_frame = frame(&rules, &next, &ui);
            assert_eq!(
                next_frame
                    .sprites
                    .iter()
                    .find(|sprite| sprite.id == "competition-scoreicon")
                    .unwrap()
                    .y,
                213
            );
            assert!(
                !next_frame
                    .fills
                    .iter()
                    .any(|fill| fill.id == "competition-answer-selection")
            );
        }
    }

    #[test]
    fn terminal_podium_uses_the_updated_layers_and_waits_for_its_submission() {
        let rules = rules();
        let content = SceneContent {
            rules: &rules,
            maps: &Value::Null,
            manifest: &Value::Null,
        };
        for (mode, resource, submission) in [
            ("beauty", "bg01a1.flc", BEAUTY_PODIUM_END_SUBMISSION),
            ("running", "bg01a2.flc", RUNNING_PODIUM_END_SUBMISSION),
        ] {
            let previous = snapshot(mode);
            let next = if mode == "beauty" {
                snapshot("rankPrize")
            } else {
                json!({"pending":null})
            };
            let mut terminal = if mode == "beauty" {
                rules["competition"]["beautyPodium"].clone()
            } else {
                rules["competition"]["running"]["podium"].clone()
            };
            terminal["frame"] = json!(11);
            let effects = [
                json!({"type":"competitionPodiumFrame","phase":mode,"clockMs":11234,
                "state":{"phase":"finished","contestant":4,"layers":[terminal]}}),
            ];
            let mut ui = PresentationState {
                screen: Screen::Game,
                ..Default::default()
            };
            events::accept(&content, &previous, &next, &effects, &mut ui);
            assert!(events::valid_sequence(&ui));
            events::update(&content, &mut ui, 1);
            events::update(&content, &mut ui, 1000);

            let mut last = SceneFrame::default();
            assert!(events::compose(&mut last, &content, &ui));
            assert_eq!(last.submission, Some(submission));
            assert!(
                last.sprites
                    .iter()
                    .any(|sprite| sprite.resource_id.ends_with(resource) && sprite.frame == 11)
            );
            assert!(last.controls.is_empty() && last.tick.is_none() && last.hold_while_loading);
            mark_competition_frame_submitted(&SceneFrame::default(), &mut ui);
            assert!(events::blocking(&ui));
            mark_competition_frame_submitted(&last, &mut ui);
            assert!(!events::blocking(&ui));
        }
    }

    #[test]
    fn quiz_feedback_keeps_answered_text_and_native_selection_resets_after_submission() {
        let rules = rules();
        let mut snapshot = snapshot("quizQuestion");
        snapshot["pending"]["state"]["exam"] = json!({"score":40,"answered":3,"current":{"question":"现在的问题","options":["甲","乙","丙","丁"]}});
        let mut ui = PresentationState::default();
        ui.profile["_competitionAnswer"] = json!(2);
        let f = frame(&rules, &snapshot, &ui);
        let answer = f
            .controls
            .iter()
            .find(|v| v.id == "competition-answer-enter")
            .unwrap();
        assert_eq!(answer.action, game("competitionAction", "answer", Some(2)));
        let key = f
            .controls
            .iter()
            .find(|v| v.id == "competition-select-key-1")
            .unwrap();
        assert_eq!(key.action, choose_answer(1));
        assert_eq!(key.keys, ["KeyB:up"]);
        let mouse = f
            .controls
            .iter()
            .find(|v| v.id == "competition-answer-1")
            .unwrap();
        assert!(mouse.on_hover.is_none());
        assert_eq!(mouse.action, choose_answer(1));
        assert_eq!(
            mouse.on_double_click,
            Some(game("competitionAction", "answer", Some(1)))
        );
        assert_eq!(answer.keys, ["Enter:up"]);
        let bar = f
            .sprites
            .iter()
            .find(|v| v.id == "competition-scoreicon")
            .unwrap();
        assert_eq!((bar.x, bar.y), (544, 213));
        snapshot["pending"]["state"]["phase"] = json!("quizFeedback");
        snapshot["pending"]["state"]["answeredQuestion"] =
            json!({"question":"已经回答的原问题","options":["原甲","原乙","原丙","原丁"]});
        snapshot["pending"]["state"]["feedback"] = rules["competition"]["quizFeedback"].clone();
        snapshot["pending"]["state"]["lastCorrect"] = json!(true);
        let f = frame(&rules, &snapshot, &ui);
        assert!(
            f.texts
                .iter()
                .any(|v| v.id == "competition-question" && v.text == "已经回答的原问题")
        );
        assert!(f.controls.is_empty());
        assert!(f.sprites.iter().any(|v| v.id == "competition-feedback"));
        assert!(
            !f.fills
                .iter()
                .any(|v| v.id == "competition-answer-selection")
        );
        ui.runtime.previous_snapshot = snapshot.clone();
        snapshot["pending"]["state"]["exam"]["answered"] = json!(4);
        update(&snapshot, &mut ui);
        assert_eq!(ui.profile["_competitionAnswer"], 0);
    }

    #[test]
    fn competition_keyboard_sounds_follow_keydown_even_without_selection_change() {
        let rules = rules();
        let school: Value = serde_json::from_str(include_str!(
            "../../../../assets/catalog/native-school.json"
        ))
        .unwrap();
        let manifest = json!({"_nativeSchool":school});
        let c = SceneContent {
            rules: &rules,
            maps: &Value::Null,
            manifest: &manifest,
        };
        let mut snapshot = snapshot("quizQuestion");
        snapshot["pending"]["state"]["exam"] = json!({"score":0,"answered":0,"current":{"question":"问题","options":["甲","乙","丙","丁"]}});
        let mut ui = PresentationState::default();
        ui.screen = Screen::Game;
        super::super::update_presentation(&c, &snapshot, &mut ui, 16);
        ui.profile["_competitionAnswer"] = json!(2);
        super::super::update_presentation(&c, &snapshot, &mut ui, 16);
        assert!(
            !ui.runtime
                .one_shots
                .iter()
                .any(|s| s.id.starts_with("competition-answer-")),
            "mouse/letter selection is silent"
        );
        for (key, wanted) in [
            ("ArrowUp", "select"),
            ("ArrowDown", "select"),
            ("Enter", "confirm"),
        ] {
            let f = frame(&rules, &snapshot, &ui);
            let action = &f
                .controls
                .iter()
                .find(|c| c.id == format!("competition-key-sound-{key}"))
                .unwrap()
                .action;
            let Action::Ui(UiAction::SetField { field, value }) = action else {
                panic!("expected key-down sound marker")
            };
            ui.profile[field] = value.clone();
            super::super::update_presentation(&c, &snapshot, &mut ui, 16);
            let cue = ui
                .runtime
                .one_shots
                .iter()
                .find(|s| s.id == format!("competition-answer-{wanted}"))
                .unwrap()
                .clone();
            assert_eq!(
                cue.resource_id,
                if wanted == "confirm" {
                    "install/sound/a0/a0s04.wav"
                } else {
                    "install/sound/a0/a0s03.wav"
                }
            );
            super::super::update_presentation(&c, &snapshot, &mut ui, 16);
            assert_eq!(
                ui.runtime
                    .one_shots
                    .iter()
                    .find(|s| s.id == cue.id)
                    .unwrap()
                    .restart_serial,
                cue.restart_serial
            );
        }
    }
    #[test]
    fn beauty_preserves_explicit_layers_and_judge_scores() {
        let rules = rules();
        let mut snapshot = snapshot("beauty");
        snapshot["pending"]["state"]["beauty"] = json!({"phase":"scores","contestant":1,"scores":[[60,61,62],[70,71,72],[80,81,82],[90,91,92]],"totals":[183,213,243,273],"layers":[{"resource":"install/harvest/judges.flc","x":107,"y":99,"frame":7}]});
        let f = frame(&rules, &snapshot, &PresentationState::default());
        let layer = f
            .sprites
            .iter()
            .find(|v| v.id == "competition-beauty-0")
            .unwrap();
        assert_eq!((layer.frame, layer.x, layer.y, layer.z), (7, 107, 99, 30));
        assert_eq!(
            f.sprites
                .iter()
                .filter(|v| v.id.starts_with("competition-portrait-"))
                .count(),
            4
        );
        assert!(
            f.texts
                .iter()
                .any(|v| v.id == "competition-judge-score-2" && v.text == "72")
        );
        assert!(
            f.texts
                .iter()
                .any(|v| v.id == "competition-score-0" && v.text == "183")
        );
        assert!(!f.texts.iter().any(|v| v.id == "competition-score-1"));
        assert!(
            f.sprites
                .iter()
                .any(|v| v.id == "competition-portrait-1" && v.resource_id.ends_with("/moa01.bmp"))
        );
        snapshot["pending"]["state"]["beauty"]["phase"] = json!("walkIn");
        snapshot["pending"]["state"]["beauty"]["contestant"] = json!(2);
        snapshot["pending"]["state"]["beauty"]["layers"] = json!([]);
        snapshot["pending"]["state"]["beauty"]["stage"] =
            rules["competition"]["beautyStage"].clone();
        snapshot["pending"]["state"]["beauty"]["actors"] =
            rules["competition"]["beautyActors"][0].clone();
        snapshot["pending"]["state"]["beauty"]["walkX"] = json!(435.0);
        snapshot["pending"]["state"]["beauty"]["walkY"] = json!(0);
        let next = frame(&rules, &snapshot, &PresentationState::default());
        let actor = next
            .sprites
            .iter()
            .find(|sprite| sprite.id == "competition-beauty-1")
            .unwrap();
        assert_eq!((actor.x, actor.y, actor.frame), (435, 0, 0));
        assert!(
            next.sprites
                .iter()
                .any(|sprite| sprite.id == "competition-beauty-0" && sprite.frame == 0)
        );
        let commentary = |frame: &SceneFrame| {
            frame
                .texts
                .iter()
                .find(|text| text.id == "competition-commentary")
                .unwrap()
                .text
                .clone()
        };
        assert_eq!(commentary(&next), s(&rules, "/competition/beautyText/4"));
        assert!(
            next.texts
                .iter()
                .any(|v| v.id == "competition-score-1" && v.text == "213")
        );
        assert!(
            next.sprites
                .iter()
                .any(|v| v.id == "competition-portrait-1" && v.resource_id.ends_with("/moa01.bmp"))
        );
        snapshot["pending"]["state"]["beauty"]["layers"] =
            json!([rules["competition"]["beautyStage"].clone()]);
        let walking = frame(&rules, &snapshot, &PresentationState::default());
        assert!(
            walking
                .sprites
                .iter()
                .any(|v| v.id == "competition-portrait-1" && v.resource_id.ends_with("/mob01.bmp"))
        );
        assert_eq!(commentary(&walking), "原版比赛解说");
    }
    #[test]
    fn running_cleared_podium_removes_old_score_panels_and_keeps_native_layer_order() {
        let rules = rules();
        let mut snapshot = snapshot("running");
        snapshot["pending"]["state"]["running"] = json!({"phase":"podium","clearedFrame":true,"showScorePanels":false,"contestant":4,"podiumPlace":4,"winners":[0,2,1],"layers":[{"resource":"podium.flc","x":90,"y":40,"frame":4},{"resource":"first.flc","x":300,"y":100,"frame":9}]});
        let f = frame(&rules, &snapshot, &PresentationState::default());
        assert!(!f.sprites.iter().any(|v|v.id=="competition-background"||v.id.starts_with("competition-panel-")));
        assert_eq!(
            f.sprites
                .iter()
                .filter(|v| v.id.starts_with("competition-running-"))
                .map(|v| (v.frame, v.z))
                .collect::<Vec<_>>(),
            [(4, 30), (9, 31)]
        );
        assert_eq!(
            f.texts
                .iter()
                .filter(|v| v.id.starts_with("competition-podium-name-"))
                .count(),
            3
        );
        assert!(
            f.texts
                .iter()
                .any(|v| v.id == "competition-podium-name-0" && v.text == "小明")
        );
    }
    #[test]
    fn presenter_animations_advance_once_per_visible_frame_without_catch_up() {
        let rules = rules();
        let mut snapshot = snapshot("quizQuestion");
        snapshot["pending"]["state"]["exam"] = json!({"score":0,"answered":0,"current":{"question":"问题","options":["甲","乙","丙","丁"]}});
        let host = s(&rules, "/competition/rendering/hostAnimation/resource");
        let select = s(&rules, "/competition/rendering/quizSelection/resource");
        let mut manifest = json!({"resources":{},"objects":[{"sha256":"host","media":{"frameCount":31}},{"sha256":"select","media":{"frameCount":2}}]});
        manifest["resources"][host] = json!({"sha256":"host"});
        manifest["resources"][select] = json!({"sha256":"select"});
        let c = SceneContent {
            rules: &rules,
            maps: &Value::Null,
            manifest: &manifest,
        };
        let mut ui = PresentationState::default();
        ui.screen = Screen::Game;
        super::super::update_presentation(&c, &snapshot, &mut ui, 1000);
        let f = super::super::compose(&c, &snapshot, &ui);
        assert_eq!(
            f.sprites
                .iter()
                .find(|v| v.id == "competition-host")
                .unwrap()
                .frame,
            1
        );
        assert_eq!(
            f.sprites
                .iter()
                .find(|v| v.id == "competition-selection")
                .unwrap()
                .frame,
            0
        );
        mark_competition_frame_submitted(&f, &mut ui);
        let mut feedback = snapshot.clone();
        feedback["pending"]["state"]["phase"] = json!("quizFeedback");
        super::super::update_presentation(&c, &feedback, &mut ui, 1000);
        let next = super::super::compose(&c, &snapshot, &ui);
        assert_eq!(
            next.sprites
                .iter()
                .find(|sprite| sprite.id == QUIZ_SELECTION)
                .unwrap()
                .frame,
            1
        );
        mark_competition_frame_submitted(&next, &mut ui);
        // Reading a frame while paused performs no clock update.
        let again = super::super::compose(&c, &snapshot, &ui);
        assert_eq!(
            again
                .sprites
                .iter()
                .find(|sprite| sprite.id == QUIZ_SELECTION)
                .unwrap()
                .frame,
            1
        );
        assert_eq!(ui.runtime.animations[QUIZ_SELECTION].elapsed_ms, 0);
    }
}
