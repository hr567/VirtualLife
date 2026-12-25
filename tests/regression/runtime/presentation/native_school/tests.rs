use super::*;
use std::{path::PathBuf, sync::OnceLock};
fn catalogs() -> &'static (Value, Value) {
    static DATA: OnceLock<(Value, Value)> = OnceLock::new();
    DATA.get_or_init(|| {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |p: &str| {
            serde_json::from_slice::<Value>(&virtual_life_integration::read(root.join(p)).unwrap())
                .unwrap()
        };
        let mut manifest = read("assets/manifest.json");
        manifest["_nativeSchool"] = read("assets/catalog/native-school.json");
        (manifest, read("assets/catalog/questionnaires.json"))
    })
}
fn snapshot(question: &Value) -> Value {
    json!({"revision":1,"player":{"name":"测试"},"nativeView":{"kind":"schoolExam","started":true,"answered":0,"score":0,"currentQuestion":{"id":question["id"],"prompt":question["question"],"options":question["options"].as_array().unwrap().iter().enumerate().map(|(i,t)|json!({"index":i,"text":t})).collect::<Vec<_>>()}}})
}
fn game(snapshot: &Value, phase: &str) -> PresentationState {
    let mut ui = PresentationState::default();
    ui.screen = Screen::Game;
    ui.profile["_nativeSchool"] = state(snapshot, &ui);
    ui.profile["_nativeSchool"]["phase"] = json!(phase);
    ui
}
fn clock(ui: &mut PresentationState, id: &str, last: u32) {
    ui.runtime.animations.insert(
        id.into(),
        AnimationClock {
            frame: last,
            ..Default::default()
        },
    );
}
#[test]
fn school_invitation_remembers_completed_visits_without_changing_intro() {
    let (manifest, q) = catalogs();
    let none = Value::Null;
    let c = SceneContent {
        manifest,
        maps: &none,
        rules: &none,
    };
    for visited in [false, true] {
        let mut snapshot = snapshot(&q["highTest"]["records"][0]);
        snapshot["nativeView"]["visited"] = json!(visited);
        for (phase, message) in [
            ("intro", "intro"),
            ("invite", if visited { "repeat" } else { "invite" }),
        ] {
            let mut ui = game(&snapshot, phase);
            for old_capture in [false, true] {
                if old_capture {
                    ui.profile["_nativeSchool"]["view"]
                        .as_object_mut()
                        .unwrap()
                        .remove("visited");
                }
                let before = serde_json::to_string(&ui).unwrap();
                let mut frame = SceneFrame::default();
                assert!(compose(&mut frame, &c, &snapshot, &ui));
                let text = frame
                    .texts
                    .iter()
                    .find(|text| text.id == "school-introduction")
                    .unwrap();
                assert_eq!(
                    text.text,
                    manifest["_nativeSchool"]["messages"][message]
                        .as_str()
                        .unwrap()
                );
                assert_eq!(serde_json::to_string(&ui).unwrap(), before);
            }
        }
    }
}
#[test]
fn every_original_exam_prompt_and_four_answers_fit_the_native_question_window() {
    let (manifest, q) = catalogs();
    let none = Value::Null;
    let c = SceneContent {
        manifest,
        maps: &none,
        rules: &none,
    };
    for question in a(q, "/highTest/records") {
        let snapshot = snapshot(question);
        let ui = game(&snapshot, "question");
        let mut f = SceneFrame::default();
        assert!(compose(&mut f, &c, &snapshot, &ui));
        for text in f
            .texts
            .iter()
            .filter(|v| v.id == "school-question" || v.id.starts_with("school-answer-text-"))
        {
            assert!(
                text.bounds.x == 300
                    && text.bounds.y >= 146
                    && text.bounds.y + text.bounds.height as i32 <= 378,
                "Question {} clipped: {} {:?}",
                question["id"],
                text.id,
                text.bounds
            );
        }
        for control in &f.controls {
            assert!(
                control.bounds.x >= 0
                    && control.bounds.y >= 0
                    && control.bounds.x + control.bounds.width as i32 <= 640
                    && control.bounds.y + control.bounds.height as i32 <= 480
            );
        }
        assert_eq!(
            f.controls
                .iter()
                .filter(|v| v.id.starts_with("school-answer-"))
                .count(),
            4
        );
        assert!(
            f.controls
                .iter()
                .any(|v| v.id == "school-submit" && v.action == choose(0))
        );
    }
}
#[test]
fn native_question_panel_moves_one_pixel_per_frame_even_after_a_long_frame() {
    let (manifest, q) = catalogs();
    let none = Value::Null;
    let c = SceneContent {
        manifest,
        maps: &none,
        rules: &none,
    };
    let snapshot = snapshot(&q["highTest"]["records"][0]);
    let mut ui = game(&snapshot, "slide");
    update(&c, &snapshot, &mut ui, 60000);
    assert_eq!(n(&ui.profile, "/_nativeSchool/panelX"), 399);
    for _ in 0..110 {
        update(&c, &snapshot, &mut ui, 16);
    }
    assert_eq!(s(&ui.profile, "/_nativeSchool/phase"), "question");
    assert_eq!(n(&ui.profile, "/_nativeSchool/panelX"), 289);
}
#[test]
fn school_intro_ends_on_mouse_or_enter_press_and_preserves_its_timeout() {
    let (manifest, q) = catalogs();
    let none = Value::Null;
    let c = SceneContent {
        manifest,
        maps: &none,
        rules: &none,
    };
    let mut snapshot = snapshot(&q["highTest"]["records"][0]);
    snapshot["nativeView"]["started"] = json!(false);
    let mut ui = game(&snapshot, "entrance");
    for (x, y) in (0..9).map(|step| (step * 8, 3 + step * 4)) {
        let mut frame = SceneFrame::default();
        assert!(compose(&mut frame, &c, &snapshot, &ui));
        assert!(frame.texts.is_empty());
        let actor = frame
            .sprites
            .iter()
            .find(|sprite| sprite.id == "school-presenter")
            .unwrap();
        assert_eq!((actor.x, actor.y), (x, y));
        update(&c, &snapshot, &mut ui, 1);
    }
    assert_eq!(s(&ui.profile, "/_nativeSchool/phase"), "intro");
    let mut frame = SceneFrame::default();
    assert!(compose(&mut frame, &c, &snapshot, &ui));
    assert!(
        frame
            .texts
            .iter()
            .any(|text| text.id == "school-introduction")
    );
    let actor = frame
        .sprites
        .iter()
        .find(|sprite| sprite.id == "school-presenter")
        .unwrap();
    assert_eq!((actor.x, actor.y), (64, 35));
    let ctl = frame
        .controls
        .iter()
        .find(|control| control.id == "school-intro-next")
        .unwrap();
    assert_eq!(ctl.bounds, Rect::new(0, 0, 640, 480));
    assert_eq!(ctl.keys, ["Enter"]);
    assert_eq!(ctl.on_press, Some(ctl.action.clone()));
    assert!(ctl.native_held);
    assert!(ctl.on_release.is_none());
    update(&c, &snapshot, &mut ui, 9999);
    assert_eq!(s(&ui.profile, "/_nativeSchool/phase"), "intro");
    let mut restored: PresentationState =
        serde_json::from_value(serde_json::to_value(ui).unwrap()).unwrap();
    update(&c, &snapshot, &mut restored, 1);
    assert_eq!(s(&restored.profile, "/_nativeSchool/phase"), "invite");
}
#[test]
fn school_answers_select_on_release_and_submit_on_repeat_or_double_click() {
    let (manifest, q) = catalogs();
    let none = Value::Null;
    let c = SceneContent {
        manifest,
        maps: &none,
        rules: &none,
    };
    let snapshot = snapshot(&q["highTest"]["records"][0]);
    let mut ui = game(&snapshot, "question");
    let mut f = SceneFrame::default();
    assert!(compose(&mut f, &c, &snapshot, &ui));
    let answer = f
        .controls
        .iter()
        .find(|control| control.id == "school-answer-1")
        .unwrap();
    assert!(answer.on_hover.is_none() && answer.on_leave.is_none());
    assert_eq!(answer.double_click_bounds, Some(answer.bounds));
    assert_eq!(answer.on_double_click, Some(choose(1)));
    match &answer.action {
        Action::Ui(UiAction::SetField { field, value }) => ui.profile[field] = value.clone(),
        _ => panic!("First release must select without submitting"),
    }
    assert_eq!(n(&ui.profile, "/_nativeSchool/selection"), 1);
    // Preserve the click selection across an old presentation save/restore.
    let restored: PresentationState =
        serde_json::from_value(serde_json::to_value(ui).unwrap()).unwrap();
    let mut next = SceneFrame::default();
    assert!(compose(&mut next, &c, &snapshot, &restored));
    let selected = next
        .controls
        .iter()
        .find(|control| control.id == "school-answer-1")
        .unwrap();
    assert_eq!(selected.action, choose(1));
    for (id, key) in [
        ("school-key-1", "KeyB:up"),
        ("school-up", "ArrowUp:up"),
        ("school-down", "ArrowDown:up"),
        ("school-submit", "Enter:up"),
    ] {
        assert_eq!(
            next.controls
                .iter()
                .find(|control| control.id == id)
                .unwrap()
                .keys,
            [key]
        );
    }
    for (id, key, kind) in [
        ("up", "ArrowUp", "select"),
        ("down", "ArrowDown", "select"),
        ("confirm", "Enter", "confirm"),
    ] {
        let sound = next
            .controls
            .iter()
            .find(|control| control.id == format!("school-key-sound-{id}"))
            .unwrap();
        assert_eq!(sound.keys, [key]);
        assert_eq!(sound.bounds, Rect::new(0, 0, 0, 0));
        assert_eq!(
            sound.action,
            Action::Ui(UiAction::SetField {
                field: "_nativeQuizKeySound".into(),
                value: json!({"frame":restored.runtime.frame_number,"kind":kind,"screen":"school"}),
            })
        );
    }
}
#[test]
fn final_answer_feedback_and_result_cover_the_following_core_scene_until_the_last_frame() {
    let (manifest, q) = catalogs();
    let none = Value::Null;
    let c = SceneContent {
        manifest,
        maps: &none,
        rules: &none,
    };
    let mut before = snapshot(&q["highTest"]["records"][0]);
    before["nativeView"]["answered"] = json!(9);
    let mut ui = game(&before, "question");
    ui.profile["_schoolAnswerEvent"] = json!({"revision":2,"previousView":before["nativeView"],"answer":{"answered":10,"score":50,"correct":false}});
    let after = json!({"revision":2,"pending":null});
    super::super::events::accept(
        &c,
        &before,
        &after,
        &[json!({"type":"birthday","resource":"install/bmp/jm01.bmp"})],
        &mut ui,
    );
    super::super::update_presentation(&c, &after, &mut ui, 16);
    assert_eq!(s(&ui.profile, "/_nativeSchool/phase"), "feedback");
    let mut f = SceneFrame::default();
    assert!(compose(&mut f, &c, &after, &ui));
    assert!(f.tick.is_none());
    assert!(
        f.sprites
            .iter()
            .any(|v| v.id == "school-feedback" && v.resource_id == "install/w/w01.flc")
    );
    assert!(f.sprites.iter().all(|v| v.id != "school-selector"));
    assert!(f.fills.iter().all(|v| v.id != "school-selected-answer"));
    assert_eq!(
        f.texts
            .iter()
            .filter(|text| text.id.starts_with("school-answer-text-"))
            .count(),
        4
    );
    let saved = serde_json::to_value(&ui).unwrap();
    let mut ui: PresentationState = serde_json::from_value(saved).unwrap();
    clock(&mut ui, "school-feedback", 7);
    super::super::update_presentation(&c, &after, &mut ui, 16);
    assert_eq!(s(&ui.profile, "/_nativeSchool/phase"), "resultOpening");
    let mut opening = SceneFrame::default();
    assert!(compose(&mut opening, &c, &after, &ui));
    assert!(
        opening
            .sprites
            .iter()
            .any(|sprite| sprite.id == "school-result-door")
    );
    assert!(opening.controls.is_empty());
    assert!(
        opening
            .requests
            .iter()
            .any(|request| matches!(request, SceneRequest::CursorHidden(true)))
    );
    assert!(
        ui.runtime
            .one_shots
            .iter()
            .any(|sound| sound.id.starts_with("school-result"))
    );
    clock(&mut ui, "school-result-door", 14);
    super::super::update_presentation(&c, &after, &mut ui, 16);
    assert_eq!(s(&ui.profile, "/_nativeSchool/phase"), "resultBand");
    let mut banner = SceneFrame::default();
    assert!(compose(&mut banner, &c, &after, &ui));
    assert!(
        banner
            .sprites
            .iter()
            .any(|sprite| sprite.id == "school-result-band")
    );
    clock(&mut ui, "school-result-band", 4);
    super::super::update_presentation(&c, &after, &mut ui, 1);
    assert_eq!(s(&ui.profile, "/_nativeSchool/phase"), "result");
    for phase in ["result", "resultShake", "resultPalette"] {
        let mut restored = ui.clone();
        restored.profile["_nativeSchool"]["phase"] = json!(phase);
        let mut frame = SceneFrame::default();
        assert!(compose(&mut frame, &c, &after, &restored));
        assert!(
            frame
                .sprites
                .iter()
                .any(|sprite| sprite.id == "school-result-final"
                    && sprite.resource_id == "install/public/lost.flc")
        );
        assert_eq!(frame.offset, (0, 0));
    }
    let last = n(&manifest["_nativeSchool"]["lost"], "/frameCount") as u32 - 1;
    clock(&mut ui, "school-result-final", last);
    super::super::update_presentation(&c, &after, &mut ui, 16);
    assert!(!compose(&mut SceneFrame::default(), &c, &after, &ui));
    assert_eq!(ui.runtime.sequence.as_ref().unwrap().cues[0].elapsed_ms, 0);
    let f = super::super::compose(&c, &after, &ui);
    assert!(f.sprites.iter().any(|sprite| sprite.id == "map-notice"));
}
