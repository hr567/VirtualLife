//! A real zero-millisecond visible iteration consumes a newly clicked card.
//! Manual test-clock zero remains a freeze; it is deliberately not used here.
use super::*;
use bevy::ecs::system::RunSystemOnce;
use virtual_life_app::{
    presentation,
    scene::{SceneContent, SceneFrame},
};
use virtual_life_core::{FrameStep, GameSession};

fn composed(app: &App) -> SceneFrame {
    let host = app.world().resource::<GameHost>();
    presentation::compose(
        &SceneContent {
            manifest: &host.catalogs["manifest"],
            maps: &host.catalogs["maps"],
            rules: &host.catalogs["rules"],
        },
        &host.snapshot,
        &host.ui,
    )
}

fn actual_control(app: &mut App, id: &str) {
    let scene = composed(app);
    let control = scene
        .controls
        .iter()
        .find(|control| control.id == id && control.enabled)
        .unwrap_or_else(|| panic!("Missing actual control {id}"));
    app.world_mut()
        .resource_mut::<Actions>()
        .0
        .push_back(control.action.clone());
}

#[test]
fn real_zero_ms_card_input_dispatches_the_new_native_audio_batch() {
    let route: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/browser-battle-damage-text-route.json"
    )))
    .unwrap();
    assert_eq!(
        route["checkpoint"]["sha256"],
        "801cb771e1b8661decee2584995ec70e82cde5756e6026241f56d06a9be95159"
    );
    let raw = route["checkpoint"]["payload"].as_str().unwrap();
    let original: Value = serde_json::from_str(raw).unwrap();
    let mut app = app();
    event(
        &mut app,
        "loadLegacy",
        json!({"payload":raw,"slot":"slot-1","sourceToken":"natural-zero-ms-audio"}),
    );
    frame(&mut app, 0);
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        assert_eq!(host.ui.screen, Screen::Game, "{}", host.notice);
        assert!(host.error.is_none());
        host.loading = false;
    }
    assert_eq!(
        serde_json::from_str::<Value>(&saved_state(&app)).unwrap()["state"],
        original["state"]
    );
    for _ in 0..27 {
        frame(&mut app, 1);
    }
    actual_control(&mut app, "battle-start");
    frame(&mut app, 1);
    // The accepted start still presents the final Intro. Enter a real Playing
    // iteration before asking whether its native card deal has completed.
    frame(&mut app, 1);
    for _ in 0..64 {
        if app.world().resource::<GameHost>().snapshot["pending"]["state"]["dealing"] == false {
            break;
        }
        frame(&mut app, 1);
    }
    let before = app.world().resource::<GameHost>().snapshot.clone();
    assert_eq!(before["pending"]["state"]["phase"], "playing");
    assert_eq!(before["pending"]["state"]["dealing"], false);
    assert_eq!(before["pending"]["state"]["playerAttacking"], false);
    assert!(
        !app.world()
            .resource::<GameHost>()
            .ui
            .runtime
            .one_shots
            .iter()
            .any(|sound| sound.id == "battle-cue-card")
    );
    actual_control(&mut app, "battle-card-0");
    app.world_mut().run_system_once(apply_actions).unwrap();
    let requested = app.world().resource::<GameHost>().snapshot.clone();
    assert_eq!(requested["pending"]["state"]["pendingSelect"], 0);
    assert_eq!(
        requested["pending"]["state"]["clockMs"],
        before["pending"]["state"]["clockMs"]
    );
    assert_eq!(
        requested["pending"]["state"]["sounds"],
        before["pending"]["state"]["sounds"]
    );

    let catalogs = catalog();
    let mut content = catalogs["maps"].clone();
    for key in ["events", "rules", "questionnaires"] {
        content[key] = catalogs[key].clone();
    }
    let mut reference = GameSession::from_content(content).unwrap();
    let restored = reference.restore(&saved_state(&app));
    assert!(restored.ok, "{:?}", restored.error);
    let expected = reference.frame(FrameStep { elapsed_ms: 0 });
    assert!(expected.ok, "{:?}", expected.error);
    let expected_state: Value = serde_json::from_str(&reference.save()).unwrap();

    app.world_mut().resource_mut::<GameHost>().test_clock = false;
    app.world_mut()
        .resource_mut::<Time<bevy::time::Real>>()
        .advance_by(std::time::Duration::ZERO);
    app.world_mut().run_system_once(advance_game).unwrap();
    let host = app.world().resource::<GameHost>();
    assert_eq!(
        host.frame_ms, 0,
        "normal-clock equal endpoint, not a manual freeze"
    );
    assert_eq!(
        host.snapshot["pending"]["state"]["clockMs"],
        before["pending"]["state"]["clockMs"]
    );
    assert_eq!(
        host.snapshot["pending"]["state"]["pendingSelect"],
        Value::Null
    );
    assert_eq!(host.snapshot["pending"]["state"]["selected"][0], true);
    assert!(
        host.snapshot["pending"]["state"]["sounds"]
            .as_array()
            .unwrap()
            .iter()
            .any(|sound| sound == "card")
    );
    assert_eq!(
        serde_json::from_str::<Value>(&saved_state(&app)).unwrap()["state"],
        expected_state["state"],
        "real application scheduling retains the whole VM, business and RNG state"
    );
    let card = host
        .ui
        .runtime
        .one_shots
        .iter()
        .find(|sound| sound.id == "battle-cue-card")
        .expect("the original new same-clock Play must reach the presentation audio queue");
    assert_eq!(card.resource_id, "install/sound/wav/card01.wav");
    assert_eq!(card.position_ms, Some(0));
    assert!(!card.paused);
    assert!(
        composed(&app)
            .sounds
            .iter()
            .any(|sound| sound.id == card.id && sound.restart_serial == card.restart_serial)
    );
}
