//! Static original instructions plus explicitly controlled result boundaries.
use super::*;
use crate::runtime::{GameHost, advance_game};
use bevy::prelude::*;
use std::{path::PathBuf, sync::OnceLock};
use virtual_life_core::{
    FrameStep, GameSession,
    fire::{FireGame, FirePhase},
};

fn read(path: &str) -> Value {
    serde_json::from_slice(
        &virtual_life_integration::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(path),
        )
        .unwrap(),
    )
    .unwrap()
}
fn catalogs() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        json!({"manifest":read("assets/manifest.json"), "maps":read("assets/catalog/maps.json"),
        "rules":read("assets/catalog/rules.json"), "events":read("assets/catalog/events.json"),
        "questionnaires":read("assets/catalog/questionnaires.json")})
    })
}
fn content() -> SceneContent<'static> {
    let data = catalogs();
    SceneContent {
        manifest: &data["manifest"],
        maps: &data["maps"],
        rules: &data["rules"],
    }
}
fn session() -> GameSession {
    let data = catalogs();
    let mut maps = data["maps"].clone();
    for key in ["rules", "events", "questionnaires"] {
        maps[key] = data[key].clone();
    }
    GameSession::from_content(maps).unwrap()
}
fn public_session() -> GameSession {
    let mut session = session();
    let encoded = session
        .save_test_state(read("tests/fixtures/browser-fire.json")["state"].clone())
        .unwrap();
    assert!(session.restore_legacy_save(&encoded).ok);
    session
}
fn boundary() -> GameSession {
    let mut state =
        serde_json::from_str::<Value>(&public_session().save()).unwrap()["state"].clone();
    let mut game: FireGame = serde_json::from_value(state["pending"]["state"].clone()).unwrap();
    game.phase = FirePhase::Playing;
    game.failed = true;
    game.loss_banner = true;
    game.loss_animation = false;
    game.loss_frame = 32;
    game.clock_ms = 50_000;
    game.loss_at = 50_000;
    game.finished = false;
    game.reward_started = false;
    game.reward = None;
    game.intro = false;
    game.random_overlay = false;
    state["pending"]["state"] = json!(game);
    state["hostActivity"]["game"] = json!(game);
    let mut session = session();
    session.save_test_state(state).unwrap();
    session
}
fn app(session: GameSession) -> App {
    let mut host = GameHost::default();
    host.snapshot = json!(session.snapshot());
    host.session = Some(session);
    host.catalogs = catalogs().clone();
    host.loading = false;
    host.test_clock = true;
    host.ui.screen = Screen::Game;
    host.ui.runtime.device_audio = true;
    update_presentation(&content(), &host.snapshot, &mut host.ui, 0);
    let mut app = App::new();
    app.insert_resource(host)
        .insert_resource(Time::<bevy::time::Real>::default())
        .add_systems(Update, advance_game);
    app
}
fn tick(app: &mut App, dt: u32) {
    app.world_mut().resource_mut::<GameHost>().manual_frame = Some(dt);
    app.update();
    assert!(app.world().resource::<GameHost>().error.is_none());
}
fn saved(app: &App) -> String {
    app.world()
        .resource::<GameHost>()
        .session
        .as_ref()
        .unwrap()
        .save()
}

#[test]
fn fire_loss_terminal_is_submitted_after_settlement_and_released_on_the_next_step() {
    let mut app = app(boundary());
    tick(&mut app, 30);
    assert_eq!(
        app.world().resource::<GameHost>().snapshot["pending"]["state"]["lossFrame"],
        32
    );
    let mut reference = session();
    assert!(reference.restore(&saved(&app)).ok);
    assert!(reference.frame(FrameStep { elapsed_ms: 1 }).ok);
    tick(&mut app, 1);
    assert_eq!(saved(&app), reference.save());
    let settled = saved(&app);
    let host = app.world().resource::<GameHost>();
    let cue = host
        .ui
        .runtime
        .sequence
        .as_ref()
        .unwrap()
        .cues
        .front()
        .unwrap();
    assert_eq!(cue.kind, "fire-loss-frame");
    assert!(valid_sequence(&host.ui));
    assert_eq!(cue.data["snapshot"]["pending"]["state"]["lossFrame"], 33);
    let frame = compose(&content(), &host.snapshot, &host.ui);
    let banner = frame.sprites.iter().find(|s| s.id == "fire-loss").unwrap();
    assert_eq!((banner.x, banner.y), (156, 200));
    assert_eq!(banner.resource_id, "install/fire/yao13.bmp");
    assert!(frame.controls.is_empty() && frame.tick.is_none());
    tick(&mut app, 0);
    assert_eq!(saved(&app), settled);
    tick(&mut app, 1);
    assert_eq!(saved(&app), settled);
    assert!(
        !app.world()
            .resource::<GameHost>()
            .ui
            .runtime
            .one_shots
            .iter()
            .any(|s| s.id.starts_with("fire-"))
    );
}
#[test]
fn fire_loss_terminal_restores_before_and_after_submission_and_rejects_other_frames() {
    let mut session = boundary();
    let before = json!(session.snapshot());
    let response = session.frame(FrameStep { elapsed_ms: 31 });
    assert!(response.ok);
    let next = json!(response.snapshot);
    let events = response.events.iter().map(|e| json!(e)).collect::<Vec<_>>();
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    accept_response(&content(), &before, &next, &events, &mut ui);
    assert_eq!(
        ui.runtime
            .sequence
            .as_ref()
            .unwrap()
            .cues
            .front()
            .unwrap()
            .kind,
        "fire-loss-frame"
    );
    for started in [false, true] {
        let mut sampled = ui.clone();
        if started {
            update_presentation(&content(), &next, &mut sampled, 1);
        }
        let encoded = serde_json::to_string(&sampled).unwrap();
        let mut restored: PresentationState = serde_json::from_str(&encoded).unwrap();
        assert!(valid_sequence(&restored));
        assert_eq!(serde_json::to_string(&restored).unwrap(), encoded);
        assert!(
            compose(&content(), &next, &restored)
                .sprites
                .iter()
                .any(|s| s.id == "fire-loss")
        );
        restored
            .runtime
            .sequence
            .as_mut()
            .unwrap()
            .cues
            .front_mut()
            .unwrap()
            .data["snapshot"]["pending"]["state"]["lossFrame"] = json!(32);
        assert!(!valid_sequence(&restored));
    }
}
#[test]
fn original_fire_loss_exit_flag_is_followed_by_draw_and_submit() {
    let native = read("tests/fixtures/original-fire-terminal.json");
    assert_eq!(
        native["source"]["sha256"],
        "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
    );
    for (group, address, instruction) in [
        ("lossUpdate", "004506AD", "mov byte ptr [esi+5],1"),
        ("loop", "0044FBF3", "call 0044FDC0"),
        ("loop", "0044FBFA", "call 00450780"),
        ("loop", "0044FBFF", "mov al,byte ptr [esi+5]"),
        ("overlaysAndSubmit", "004513C7", "call 00456C20"),
    ] {
        assert_eq!(
            native[group]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["address"] == address)
                .unwrap()["instruction"],
            instruction
        );
    }
    assert_eq!(native["lossPositions"][33], json!([156, 200]));
}

#[test]
fn public_fire_failure_keeps_the_real_loss_buffer_through_its_last_submission() {
    let mut session = public_session();
    assert!(
        session
            .send(
                serde_json::from_value(json!({"seq":0,"type":"minigameAction","action":"start"}))
                    .unwrap()
            )
            .ok
    );
    let mut app = app(session);
    let state = app.world().resource::<GameHost>().snapshot["pending"]["state"].clone();
    tick(
        &mut app,
        20_501 - (state["clockMs"].as_u64().unwrap() - state["startedAt"].as_u64().unwrap()) as u32,
    );
    tick(&mut app, 1001);
    tick(&mut app, 500);
    let sound = app
        .world()
        .resource::<GameHost>()
        .ui
        .runtime
        .one_shots
        .iter()
        .find(|s| s.resource_id == "install/fire/sound/gbse08.wav")
        .expect("real loss Play")
        .clone();
    for _ in 0..12 {
        tick(&mut app, 41);
    }
    tick(&mut app, 1);
    for _ in 0..33 {
        tick(&mut app, 31);
    }
    let host = app.world().resource::<GameHost>();
    assert_eq!(
        host.ui
            .runtime
            .sequence
            .as_ref()
            .unwrap()
            .cues
            .front()
            .unwrap()
            .kind,
        "fire-loss-frame"
    );
    let tail = host
        .ui
        .runtime
        .one_shots
        .iter()
        .find(|s| s.resource_id == sound.resource_id)
        .unwrap();
    assert_eq!(tail.restart_serial, sound.restart_serial);
    assert_eq!(tail.position_ms, sound.position_ms);
    let settled = saved(&app);
    tick(&mut app, 1);
    assert_eq!(saved(&app), settled);
    assert!(
        !app.world()
            .resource::<GameHost>()
            .ui
            .runtime
            .one_shots
            .iter()
            .any(|s| s.resource_id.starts_with("install/fire/"))
    );
}
