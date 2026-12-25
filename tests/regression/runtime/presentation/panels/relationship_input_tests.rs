use super::*;
use crate::runtime::{
    GameHost,
    relationship_input_tests::{app, dispatch},
};
use bevy::prelude::App;

fn frame(c: &SceneContent<'_>, app: &App) -> SceneFrame {
    let host = app.world().resource::<GameHost>();
    let mut frame = SceneFrame::default();
    relationship(&mut frame, c, &host.snapshot, &host.ui);
    frame
}
fn domain(app: &App) -> String {
    app.world()
        .resource::<GameHost>()
        .session
        .as_ref()
        .unwrap()
        .save()
}

#[test]
fn relationship_click_selects_before_submitting_and_abc_answers_real_questions() {
    let rules: Value = serde_json::from_str(include_str!(
        "../../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    let c = SceneContent {
        manifest: &Value::Null,
        maps: &Value::Null,
        rules: &rules,
    };
    let mut app = app();
    let before = domain(&app);
    let initial = app.world().resource::<GameHost>().snapshot.clone();
    // Use an incorrect row in both questions so this real public session
    // reaches the rejection notice regardless of the native gift level.
    let selected_index = (initial["pending"]["state"]["answerPositions"][0]
        .as_u64()
        .unwrap() as usize
        + 1)
        % 3;
    // The first click must select a currently unselected row. Navigation
    // is local UI input and also passes through the production scheduler.
    let initial_selection = (selected_index + 1) % 3;
    dispatch(
        &mut app,
        [Action::Ui(UiAction::SetField {
            field: "_relationshipAnswer".into(),
            value: json!(initial_selection),
        })],
    );
    let first = frame(&c, &app);
    let choice = first
        .controls
        .iter()
        .find(|control| control.id == format!("relationship-answer-{selected_index}"))
        .unwrap();
    assert!(
        choice.on_hover.is_none(),
        "Moving over an answer must not select or submit it"
    );
    assert_eq!(choice.double_click_bounds, Some(choice.bounds));
    assert_eq!(
        choice.on_double_click,
        Some(Action::Ui(UiAction::RelationshipAnswerClick {
            index: selected_index,
            double: true
        }))
    );
    assert_eq!(
        choice.action,
        Action::Ui(UiAction::RelationshipAnswerClick {
            index: selected_index,
            double: false
        })
    );
    dispatch(&mut app, [choice.action.clone()]);
    assert_eq!(
        domain(&app),
        before,
        "First click must only select, preserving the domain and RNG"
    );
    assert_eq!(
        app.world().resource::<GameHost>().ui.profile["_relationshipAnswer"],
        selected_index
    );
    let restored_ui: PresentationState = serde_json::from_value(
        serde_json::to_value(&app.world().resource::<GameHost>().ui).unwrap(),
    )
    .unwrap();
    app.world_mut().resource_mut::<GameHost>().ui = restored_ui;
    let selected = frame(&c, &app);
    let choice = selected
        .controls
        .iter()
        .find(|control| control.id == format!("relationship-answer-{selected_index}"))
        .unwrap();
    dispatch(&mut app, [choice.action.clone()]);
    assert_eq!(
        app.world().resource::<GameHost>().snapshot["pending"]["state"]["questionIndex"],
        1
    );
    let second = frame(&c, &app);
    for (index, key) in ["KeyA", "KeyB", "KeyC"].iter().enumerate() {
        let control = second
            .controls
            .iter()
            .find(|control| control.keys.iter().any(|candidate| candidate == key))
            .unwrap();
        let Action::Game(value) = &control.action else {
            panic!("ABC must submit directly");
        };
        assert_eq!(value["type"], "relationshipAction");
        assert_eq!(value["action"], "answer");
        assert_eq!(value["index"], index);
    }
    let second_wrong = (initial["pending"]["state"]["answerPositions"][1]
        .as_u64()
        .unwrap() as usize
        + 1)
        % 3;
    let key = second
        .controls
        .iter()
        .find(|control| {
            control
                .keys
                .contains(&["KeyA", "KeyB", "KeyC"][second_wrong].into())
        })
        .unwrap();
    dispatch(&mut app, [key.action.clone()]);
    let after = &app.world().resource::<GameHost>().snapshot;
    assert_eq!(
        after["pending"]["state"]["questionIndex"], 0,
        "The second real answer settles and resets the questionnaire"
    );
    assert_eq!(after["pending"]["state"]["phase"], "notice");
    assert_eq!(
        after["lastSeq"].as_u64().unwrap(),
        initial["lastSeq"].as_u64().unwrap() + 2
    );
}
