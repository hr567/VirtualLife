use super::*;
fn rules() -> Value {
    serde_json::from_str(include_str!(
        "../../../../../framework/data/catalog/rules.json"
    ))
    .unwrap()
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
        "../../../../../framework/data/catalog/native-school.json"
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
    snapshot["pending"]["state"]["beauty"]["stage"] = rules["competition"]["beautyStage"].clone();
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
    assert!(
        !f.sprites
            .iter()
            .any(|v| v.id == "competition-background" || v.id.starts_with("competition-panel-"))
    );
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
