use super::*;
use std::sync::OnceLock;
fn content() -> SceneContent<'static> {
    static DATA: OnceLock<(Value, Value, Value)> = OnceLock::new();
    let(manifest,maps,rules)=DATA.get_or_init(||(json!({"_nativeFortune":serde_json::from_str::<Value>(include_str!("../../../../../framework/data/catalog/native-fortune.json")).unwrap()}),Value::Null,Value::Null));
    SceneContent {
        manifest,
        maps,
        rules,
    }
}
fn snapshot() -> Value {
    json!({"turn":10,"fortuneVisits":0,"stats":{"intelligence":100,"morality":100,"charm":100,"stamina":100},"nativeView":{"kind":"fortune","recordId":5,"format":1,"phase":"question","questionIndex":0,"questionCount":2,"answers":[],"exitIndex":6}})
}
fn ui() -> PresentationState {
    let mut ui = PresentationState::default();
    ui.screen = Screen::Game;
    ui
}
fn apply(ui: &mut PresentationState, action: &Action) {
    let Action::Ui(UiAction::SetField { field, value }) = action else {
        panic!("Expected presentation-only input")
    };
    ui.profile[field] = value.clone();
}
#[test]
fn original_intro_clock_pauses_on_save_screen_and_question_uses_real_choice_indices() {
    let c = content();
    let snap = snapshot();
    let mut ui = ui();
    update(&c, &snap, &mut ui, 9999);
    assert_eq!(s(&ui.profile[FIELD], "/phase"), "intro");
    let saved = ui.profile[FIELD].clone();
    ui.screen = Screen::Saves;
    update(&c, &snap, &mut ui, 20000);
    assert_eq!(ui.profile[FIELD], saved);
    ui.screen = Screen::Game;
    update(&c, &snap, &mut ui, 1);
    let mut f = SceneFrame::default();
    assert!(compose(&mut f, &c, &snap, &ui));
    assert!(f.tick.is_none());
    assert_eq!(
        f.controls
            .iter()
            .filter(|control| control.id.starts_with("fortune-option-"))
            .count(),
        6
    );
    let first = f
        .controls
        .iter()
        .find(|control| control.id == "fortune-option-1")
        .unwrap()
        .action
        .clone();
    apply(&mut ui, &first);
    let mut f = SceneFrame::default();
    compose(&mut f, &c, &snap, &ui);
    assert_eq!(
        f.controls
            .iter()
            .find(|control| control.id == "fortune-option-1")
            .unwrap()
            .action,
        choose(1)
    );
    assert!(matches!(
        f.controls
            .iter()
            .find(|control| control.id == "fortune-key-1")
            .unwrap()
            .action,
        Action::Ui(_)
    ));
    let text = f
        .texts
        .iter()
        .find(|text| text.id == "fortune-question-text")
        .unwrap();
    assert_eq!(text.clip, Some(Rect::new(117, 71, 260, 238)));
    assert_eq!(text.line_height, 16);
}
#[test]
fn long_question_selection_scrolls_the_original_surface_and_preserves_visible_hitboxes() {
    let c = content();
    let records = c.native_fortune()["records"].as_object().unwrap();
    let (id, record) = records
        .iter()
        .find(|(_, record)| {
            a(record, "/questions")
                .iter()
                .any(|question| n(question, "/height") > 238)
        })
        .unwrap();
    let (question_index, layout) = a(record, "/questions")
        .iter()
        .enumerate()
        .find(|(_, layout)| n(layout, "/height") > 238)
        .unwrap();
    let mut snap = snapshot();
    snap["nativeView"]["recordId"] = json!(id.parse::<i32>().unwrap());
    snap["nativeView"]["questionIndex"] = json!(question_index);
    let mut ui = ui();
    let mut current = state(&snap, &ui);
    current["phase"] = json!("question");
    ui.profile[FIELD] = current.clone();
    apply(
        &mut ui,
        &selection(
            &current,
            a(layout, "/options").len() as i32 - 1,
            layout,
            238,
        ),
    );
    assert!(n(&ui.profile[FIELD], "/scroll") > 0);
    let mut f = SceneFrame::default();
    compose(&mut f, &c, &snap, &ui);
    for control in f
        .controls
        .iter()
        .filter(|control| control.id.starts_with("fortune-option-"))
    {
        assert!(control.bounds.y >= 71);
        assert!(control.bounds.y + control.bounds.height as i32 <= 309);
    }
    assert!(
        f.controls
            .iter()
            .any(|control| control.id == "fortune-scroll-down")
    );
}
#[test]
fn scrollbar_retains_both_arrow_states_while_pressed_or_dragged() {
    let c = content();
    let mut snap = snapshot();
    snap["nativeView"]["recordId"] = json!(48);
    let mut ui = ui();
    ui.profile[FIELD] = state(&snap, &ui);
    ui.profile[FIELD]["phase"] = json!("question");
    let parts = a(c.native_fortune(), "/scroll/parts");
    for pressed in [
        None,
        Some("fortune-scroll-up"),
        Some("fortune-scroll-down"),
        Some("fortune-track-20"),
    ] {
        ui.pressed = pressed.map(str::to_owned);
        let mut frame = SceneFrame::default();
        compose(&mut frame, &c, &snap, &ui);
        for part in parts {
            assert_eq!(
                frame
                    .required_resources
                    .iter()
                    .filter(|id| id.as_str() == s(part, "/resource"))
                    .count(),
                1
            );
        }
        for (id, base) in [("fortune-scroll-up", 0), ("fortune-scroll-down", 2)] {
            let sprite = frame.sprites.iter().find(|sprite| sprite.id == id).unwrap();
            assert_eq!(
                sprite.resource_id,
                s(&parts[base + usize::from(pressed == Some(id))], "/resource")
            );
        }
    }
}
#[test]
fn final_explanation_settles_once_then_keeps_a_restorable_result_overlay() {
    let c = content();
    let mut snap = snapshot();
    snap["nativeView"]["phase"] = json!("explanation");
    snap["nativeView"]["answers"] = json!([0, 1]);
    snap["nativeView"]["continueIndex"] = json!(0);
    let mut ui = ui();
    let current = state(&snap, &ui);
    apply(&mut ui, &continue_action(&snap, &current));
    let mut f = SceneFrame::default();
    compose(&mut f, &c, &snap, &ui);
    assert!(
        f.requests.iter().any(
            |request| matches!(request,SceneRequest::AfterDelay{action,..}if action==&choose(0))
        )
    );
    snap["nativeView"] = Value::Null;
    snap["pending"] = json!({"kind":"minigame","game":"fist"});
    update(&c, &snap, &mut ui, 1000);
    let saved = serde_json::to_string(&ui).unwrap();
    let restored: PresentationState = serde_json::from_str(&saved).unwrap();
    let mut f = SceneFrame::default();
    assert!(compose(&mut f, &c, &snap, &restored));
    assert!(f.tick.is_none());
    assert!(f.texts.iter().any(|text| text.id == "fortune-result-text"));
    assert!(
        f.controls
            .iter()
            .any(|control| control.id == "fortune-result-continue")
    );
    assert!(!f.requests.iter().any(|request| matches!(
        request,
        SceneRequest::AfterDelay {
            action: Action::Game(_),
            ..
        }
    )));
    let mut queued = restored;
    super::super::events::accept(
        &c,
        &snap,
        &snap,
        &[json!({"type":"birthday","resource":"install/bmp/jm01.bmp"})],
        &mut queued,
    );
    super::super::update_presentation(&c, &snap, &mut queued, 1000);
    let queued: PresentationState =
        serde_json::from_str(&serde_json::to_string(&queued).unwrap()).unwrap();
    assert_eq!(
        queued.runtime.sequence.as_ref().unwrap().cues[0].elapsed_ms,
        0
    );
    let f = super::super::compose(&c, &snap, &queued);
    let done = f
        .controls
        .iter()
        .find(|control| control.id == "fortune-result-continue")
        .unwrap()
        .action
        .clone();
    assert!(!f.sprites.iter().any(|sprite| sprite.id == "map-notice"));
    let mut queued = queued;
    apply(&mut queued, &done);
    super::super::update_presentation(&c, &snap, &mut queued, 1);
    let f = super::super::compose(&c, &snap, &queued);
    assert!(f.sprites.iter().any(|sprite| sprite.id == "map-notice"));
}
