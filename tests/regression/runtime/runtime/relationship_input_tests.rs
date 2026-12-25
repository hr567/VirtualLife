//! The production action scheduler receives one sampled relationship input
//! group. Keyboard device sampling is covered separately in input.rs and by
//! the browser DOM tests; these tests do not claim to run InputPlugin.
use super::*;

pub(crate) fn app() -> App {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |name: &str| {
        serde_json::from_slice::<Value>(&virtual_life_integration::read(root.join(name)).unwrap())
            .unwrap()
    };
    let mut content = read("assets/catalog/maps.json");
    for name in ["rules", "events", "questionnaires"] {
        content[name] = read(&format!("assets/catalog/{name}.json"));
    }
    let mut session = GameSession::from_content(content).unwrap();
    let fixture = read("tests/fixtures/bevy-relationship-input.json");
    let restored = session.restore(fixture["save"].as_str().unwrap());
    assert!(restored.ok, "{:?}", restored.error);
    for action in ["meet", "selectOffer"] {
        let response = session.send(
            serde_json::from_value(json!({
                "seq":0,"type":"relationshipAction","action":action,"index":0,
            }))
            .unwrap(),
        );
        assert!(response.ok, "{:?}", response.error);
    }
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<GameHost>()
        .init_resource::<Actions>()
        .init_resource::<PlatformRequests>()
        .init_resource::<AssetStore>()
        .add_systems(Update, apply_actions);
    let mut host = app.world_mut().resource_mut::<GameHost>();
    host.snapshot = serde_json::to_value(session.snapshot()).unwrap();
    host.session = Some(session);
    host.ui.screen = Screen::Game;
    host.ui.profile["_relationshipAnswer"] = json!(0);
    host.loading = false;
    assert_eq!(host.snapshot["pending"]["state"]["phase"], "question");
    assert_eq!(host.snapshot["pending"]["state"]["questionIndex"], 0);
    app
}
fn snapshot(app: &App) -> Value {
    app.world().resource::<GameHost>().snapshot.clone()
}
fn answer(index: usize) -> Action {
    Action::Game(json!({"type":"relationshipAction","action":"answer","index":index}))
}
fn selection(index: usize) -> Action {
    Action::Ui(UiAction::SetField {
        field: "_relationshipAnswer".into(),
        value: json!(index),
    })
}
fn click(index: usize, double: bool) -> Action {
    Action::Ui(UiAction::RelationshipAnswerClick { index, double })
}
pub(crate) fn dispatch(app: &mut App, actions: impl IntoIterator<Item = Action>) {
    app.world_mut().resource_mut::<Actions>().0.extend(actions);
    app.update();
}
fn assert_first_answer(app: &App, before: &Value, index: usize) {
    let after = snapshot(app);
    assert_eq!(
        after["lastSeq"].as_u64(),
        before["lastSeq"].as_u64().map(|seq| seq + 1)
    );
    assert_eq!(after["pending"]["state"]["phase"], "question");
    assert_eq!(after["pending"]["state"]["questionIndex"], 1);
    let correct = usize::from(before["pending"]["state"]["answerPositions"][0] == index);
    assert_eq!(after["pending"]["state"]["correct"], correct);
    assert_eq!(after["stats"]["money"], before["stats"]["money"]);
    assert_eq!(after["rng"], before["rng"]);
    assert_eq!(
        after["pending"]["state"]["state"]["contacts"],
        before["pending"]["state"]["state"]["contacts"]
    );
    assert_eq!(
        app.world().resource::<GameHost>().ui.profile["_relationshipAnswer"],
        0
    );
    assert!(app.world().resource::<Actions>().0.is_empty());
}

#[test]
fn relationship_input_groups_settle_only_the_last_answer_for_the_visible_question() {
    let cases = [
        (vec![answer(0), answer(1)], 1), // Existing serialized Game controls.
        (vec![selection(1), click(1, false)], 1), // Down, then the same row.
        (vec![selection(1), answer(0), click(1, false)], 1), // Mouse wins.
        (vec![answer(0), click(1, false)], 0), // An unselected row only selects.
        (vec![selection(1), click(1, false), click(1, true)], 1),
        (vec![click(1, false), click(1, true)], 1), // Rapid unselected double click.
        (vec![click(2, true)], 2),
    ];
    for (actions, expected) in cases {
        let mut app = app();
        let before = snapshot(&app);
        dispatch(&mut app, actions);
        assert_first_answer(&app, &before, expected);
    }
}

#[test]
fn relationship_selection_remains_local_until_a_later_submission() {
    let mut app = app();
    let before = snapshot(&app);
    dispatch(&mut app, [click(2, false)]);
    assert_eq!(snapshot(&app), before);
    assert_eq!(
        app.world().resource::<GameHost>().ui.profile["_relationshipAnswer"],
        2
    );
    dispatch(&mut app, [click(2, false)]);
    assert_first_answer(&app, &before, 2);
}

#[test]
fn relationship_answer_priority_stops_at_unrelated_actions_and_cannot_reach_question_two() {
    let mut app = app();
    let before = snapshot(&app);
    dispatch(
        &mut app,
        [
            answer(0),
            Action::Ui(UiAction::SetField {
                field: "unrelated".into(),
                value: json!("kept"),
            }),
            answer(1),
            selection(2),
        ],
    );
    assert_first_answer(&app, &before, 0);
    assert_eq!(
        app.world().resource::<GameHost>().ui.profile["unrelated"],
        "kept"
    );
    // A new Update is a new poll and may answer the now-visible second question.
    dispatch(&mut app, [answer(2)]);
    assert_eq!(
        snapshot(&app)["lastSeq"].as_u64(),
        before["lastSeq"].as_u64().map(|seq| seq + 2)
    );
    assert_ne!(snapshot(&app)["pending"]["state"]["phase"], "question");
}

#[test]
fn relationship_answer_and_exit_settle_in_one_input_poll() {
    let mut app = app();
    let before = snapshot(&app);
    let exit = Action::Game(json!({"type":"relationshipAction","action":"close"}));
    dispatch(&mut app, [answer(0), exit]);
    let after = snapshot(&app);
    assert_ne!(after["pending"]["kind"], "relationship");
    assert_eq!(
        after["lastSeq"].as_u64(),
        before["lastSeq"].as_u64().map(|seq| seq + 2)
    );
}

#[test]
fn relationship_stale_rows_do_not_act_after_a_screen_boundary_or_while_blocked() {
    for blocked in [false, true] {
        let mut app = app();
        let before = snapshot(&app);
        if blocked {
            app.world_mut().resource_mut::<GameHost>().loading = true;
        }
        let mut actions = vec![selection(1), click(1, false)];
        if !blocked {
            actions.insert(0, Action::Ui(UiAction::MainMenu));
        }
        dispatch(&mut app, actions);
        assert_eq!(snapshot(&app), before);
        assert_eq!(
            app.world().resource::<GameHost>().ui.profile["_relationshipAnswer"],
            0
        );
    }
}
