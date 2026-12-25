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

#[cfg(feature = "device-input")]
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

#[cfg(all(test, not(framework_regression)))]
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

#[cfg(all(test, not(framework_regression)))]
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

mod rounds;
use rounds::*;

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

mod contests;
use contests::*;

mod quiz;
pub(crate) use quiz::*;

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

#[cfg(all(test, framework_regression))]
crate::regression!("presentation/competition");
