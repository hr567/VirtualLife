use super::*;

fn action(app: &mut App, action: UiAction) {
    app.world_mut()
        .resource_mut::<Actions>()
        .0
        .push_back(Action::Ui(action));
    app.update();
}

#[test]
fn save_slot_confirmation_keeps_the_list_selection_until_it_closes() {
    let mut host = GameHost::default();
    let mut requests = PlatformRequests::default();
    host.ui.screen = Screen::Saves;
    host.ui.saves.list = crate::scene::SaveListState::Ready;
    host.ui.saves.slots = json!([{"valid":false},{"valid":true}]);

    host.activate_slot(&mut requests, 1, NativeSaveMode::Load);
    assert!(host.ui.saves.confirm);
    assert_eq!(host.ui.saves.selected, 0);
    assert!(requests.0.is_empty());
    host.cancel_slot();
    assert!(!host.ui.saves.confirm);
    assert_eq!(host.ui.saves.selected, 1);
    assert!(requests.0.is_empty());

    host.ui.saves.selected = 0;
    host.activate_slot(&mut requests, 1, NativeSaveMode::Load);
    host.commit_slot(&mut requests);
    assert!(!host.ui.saves.confirm);
    assert_eq!(host.ui.saves.selected, 1);
    assert!(host.native_load_front == Some(NativeLoadFront::Reading));
    assert!(host.ui.saves.busy);
    host.commit_slot(&mut requests);
    assert_eq!(requests.0.len(), 1);
    let request = requests.0.pop_front().unwrap();
    assert_eq!(request.operation, "load");
    assert_eq!(request.payload["slot"], "native-1");
    assert_eq!(host.storage_request, Some((request.id, 1)));
}

#[test]
fn continuing_after_leaving_a_game_uses_the_main_menu_save_layout() {
    let mut app = App::new();
    app.init_resource::<GameHost>()
        .init_resource::<Actions>()
        .init_resource::<PlatformRequests>()
        .init_resource::<AssetStore>()
        .add_message::<AppExit>()
        .add_systems(Update, apply_actions);
    app.world_mut().resource_mut::<GameHost>().ui.screen = Screen::Game;

    action(&mut app, UiAction::Options);
    action(&mut app, UiAction::Load);
    {
        let host = app.world().resource::<GameHost>();
        assert_eq!(host.ui.screen, Screen::Saves);
        assert_eq!(host.ui.saves.parent_return, Screen::Game);
        assert_eq!(host.return_screen, Screen::Options);
    }
    action(&mut app, UiAction::Back);
    assert_eq!(
        app.world().resource::<GameHost>().ui.screen,
        Screen::Options
    );
    action(&mut app, UiAction::RequestExit { application: false });
    action(&mut app, UiAction::ConfirmExit);
    assert_eq!(app.world().resource::<GameHost>().ui.screen, Screen::Menu);
    action(&mut app, UiAction::Load);

    let rules: Value = serde_json::from_str(include_str!(
        "../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    let content = SceneContent {
        manifest: &Value::Null,
        maps: &Value::Null,
        rules: &rules,
    };
    {
        let host = app.world().resource::<GameHost>();
        let frame = presentation::compose(&content, &Value::Null, &host.ui);
        assert_eq!(
            frame
                .sprites
                .iter()
                .find(|sprite| sprite.id == "save-background")
                .unwrap()
                .resource_id,
            "install/bmp/pm0801.bmp"
        );
        for slot in 0..8 {
            let control = frame
                .controls
                .iter()
                .find(|control| control.id == format!("save-slot-{slot}"))
                .unwrap();
            assert_eq!(control.bounds, Rect::new(134, 117 + slot * 36, 273, 21));
        }
        assert_eq!(host.ui.saves.parent_return, Screen::Menu);
        assert_eq!(host.return_screen, Screen::Menu);
    }
    action(&mut app, UiAction::Back);
    assert_eq!(app.world().resource::<GameHost>().ui.screen, Screen::Menu);
}
