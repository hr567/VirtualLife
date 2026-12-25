use super::*;

fn started() -> GameSession {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |name: &str| -> Value {
        serde_json::from_slice(
            &virtual_life_integration::read(root.join(format!("assets/catalog/{name}.json")))
                .unwrap(),
        )
        .unwrap()
    };
    let mut content = read("maps");
    for name in ["events", "rules", "questionnaires"] {
        content[name] = read(name);
    }
    let mut session = GameSession::from_content(content).unwrap();
    let result = session.send(GameCommand::NewGame {
        seq: 0,
        seed: 1,
        length_preset: None,
        profile: Profile {
            name: "底板".into(),
            sex: "male".into(),
            birth_month: 1,
            birth_day: 1,
            blood_type: "A".into(),
        },
    });
    assert!(result.ok, "{:?}", result.error);
    session
}

fn snapshot(session: &GameSession) -> Value {
    serde_json::to_value(session.snapshot()).unwrap()
}

fn cheat(session: &mut GameSession, code: &str) {
    let result = session.send(GameCommand::Cheat {
        seq: 0,
        code: code.into(),
    });
    assert!(result.ok, "{:?}", result.error);
}

#[test]
fn longlife_selector_view_follows_replacement_native_load_and_new_life() {
    let mut session = started();
    let native = session.export_native_save().unwrap();
    cheat(&mut session, "longlife");
    assert_eq!(snapshot(&session)["cheatMode"], 2);
    assert_eq!(session.presentation_context()["cheatMode"], 2);
    assert_eq!(
        session.export_native_save().unwrap(),
        native,
        "selector is process state, not native save data"
    );
    assert!(session.restore_native_save(&native).ok);
    assert_eq!(
        snapshot(&session)["cheatMode"],
        2,
        "native load retains the live process selector"
    );

    cheat(&mut session, "workstar");
    assert_eq!(snapshot(&session)["cheatMode"], 0);
    assert!(session.can_choose_die());
    cheat(&mut session, "longlife");
    cheat(&mut session, "hpisok");
    assert_eq!(
        snapshot(&session)["cheatMode"],
        Value::Null,
        "a one-shot code also replaces longlife"
    );
    assert!(session.restore_native_save(&native).ok);
    assert_eq!(
        snapshot(&session)["cheatMode"],
        Value::Null,
        "native bytes must not resurrect an old selector"
    );

    cheat(&mut session, "longlife");
    let result = session.send(GameCommand::NewGame {
        seq: 0,
        seed: 2,
        length_preset: None,
        profile: session.state.player.clone().unwrap(),
    });
    assert!(result.ok, "{:?}", result.error);
    assert_eq!(snapshot(&session)["cheatMode"], Value::Null);
    assert_eq!(session.presentation_context()["cheatMode"], Value::Null);
}

#[test]
fn longlife_context_captures_null_and_active_selectors_without_serializing_state() {
    let mut session = started();
    let before = session.presentation_context();
    assert!(
        before.as_object().unwrap().contains_key("cheatMode"),
        "explicit null prevents a later snapshot leaking into an earlier effect"
    );
    cheat(&mut session, "longlife");
    let during = session.presentation_context();
    cheat(&mut session, "workstar");
    assert_eq!(before["cheatMode"], Value::Null);
    assert_eq!(during["cheatMode"], 2);
    assert_eq!(session.presentation_context()["cheatMode"], 0);
    assert!(
        !session.save().contains("cheatMode"),
        "the view must not add a second saved selector"
    );
}
