//! Static original instructions plus explicitly controlled result boundaries.
use super::*;
use crate::runtime::{GameHost, advance_game};
use bevy::prelude::*;
use std::{path::PathBuf, sync::OnceLock};
use virtual_life_core::{
    FrameStep, GameSession,
    hammer::{HammerGame, HammerPhase},
    rng::ReplayRng,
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
fn boundary() -> GameSession {
    let mut state = read("tests/fixtures/browser-hammer-public.json")["state"].clone();
    let mut game: HammerGame = serde_json::from_value(state["pending"]["state"].clone()).unwrap();
    game.phase = HammerPhase::Lost;
    game.loss_frame = 32;
    game.clock_ms = 50_000;
    game.loss_last_tick = 50_000;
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
    host.ui.pointer = (350, 220);
    host.ui.pressed = Some("hammer-field".into());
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
fn snapshot(game: &HammerGame) -> Value {
    json!({"mapId":"park","pending":{"kind":"minigame","game":"hammer","state":game}})
}

#[test]
fn timeout_sound_precedes_both_results_and_is_not_replayed_by_observation() {
    for score in [0, 80] {
        let mut game = HammerGame::new();
        game.start().unwrap();
        game.score = score;
        let mut rng = ReplayRng::new(42);
        let mut ui = PresentationState {
            screen: Screen::Game,
            ..Default::default()
        };
        ui.runtime.device_audio = true;
        update_presentation(&content(), &snapshot(&game), &mut ui, 0);
        game.tick(45_500, &mut rng).unwrap();
        update_presentation(&content(), &snapshot(&game), &mut ui, 45_500);
        assert!(
            !ui.runtime
                .one_shots
                .iter()
                .any(|s| s.id == "hammer-sound-5")
        );
        game.tick(1, &mut rng).unwrap();
        update_presentation(&content(), &snapshot(&game), &mut ui, 1);
        assert_eq!(
            game.phase,
            if score == 0 {
                HammerPhase::Lost
            } else {
                HammerPhase::Won
            }
        );
        let sound = ui
            .runtime
            .one_shots
            .iter()
            .find(|s| s.id == "hammer-sound-5")
            .expect("004569BF plays gbsd05 on either result")
            .clone();
        assert_eq!(sound.resource_id, "install/hammer/sound/gbsd05.wav");
        assert!(!sound.looped);
        let encoded = serde_json::to_string(&ui).unwrap();
        let mut restored: PresentationState = serde_json::from_str(&encoded).unwrap();
        restored.runtime.device_audio = true;
        for _ in 0..3 {
            update_presentation(&content(), &snapshot(&game), &mut restored, 1);
        }
        let again = restored
            .runtime
            .one_shots
            .iter()
            .find(|s| s.id == sound.id)
            .unwrap();
        assert_eq!(again.restart_serial, sound.restart_serial);
        assert_eq!(again.position_ms, sound.position_ms);
    }
}

#[test]
fn loss_frame_33_is_submitted_once_after_settlement_before_vm_presentation() {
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
    assert_eq!(cue.kind, "hammer-loss-frame");
    assert!(valid_sequence(&host.ui));
    assert_eq!(cue.data["snapshot"]["pending"]["state"]["lossFrame"], 33);
    let frame = compose(&content(), &host.snapshot, &host.ui);
    let lost = frame
        .sprites
        .iter()
        .find(|s| s.id == "hammer-lost")
        .unwrap();
    assert_eq!((lost.x, lost.y), (156, 200));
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
            .any(|s| s.id.starts_with("hammer-"))
    );
}

#[test]
fn real_timeout_buffer_survives_the_last_loss_submission_until_module_release() {
    let mut session = session();
    // This authenticated checkpoint predates soundEmissions; the public load
    // path uses the existing legacy adapter rather than the current save parser.
    let restored =
        session.restore_legacy_save(include_str!("../../../fixtures/browser-hammer-public.json"));
    assert!(restored.ok, "{:?}", restored.error);
    let mut app = app(session);
    let game = app.world().resource::<GameHost>().snapshot["pending"]["state"].clone();
    let elapsed = game["clockMs"].as_u64().unwrap() - game["startedAt"].as_u64().unwrap();
    tick(&mut app, 45_501 - elapsed as u32);
    tick(&mut app, 1);
    let serial = app
        .world()
        .resource::<GameHost>()
        .ui
        .runtime
        .one_shots
        .iter()
        .find(|s| s.id == "hammer-sound-5")
        .expect("real deadline sound")
        .restart_serial;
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
        "hammer-loss-frame"
    );
    assert_eq!(
        host.ui
            .runtime
            .one_shots
            .iter()
            .find(|s| s.id == "hammer-sound-5")
            .unwrap()
            .restart_serial,
        serial
    );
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
            .any(|s| s.id.starts_with("hammer-"))
    );
}

#[test]
fn loss_submission_roundtrip_retains_sampled_pointer_and_rejects_invalid_frame() {
    let mut session = boundary();
    let before = json!(session.snapshot());
    let response = session.frame(FrameStep { elapsed_ms: 31 });
    assert!(response.ok);
    let next = json!(response.snapshot);
    let events = response.events.iter().map(|e| json!(e)).collect::<Vec<_>>();
    let mut ui = PresentationState {
        screen: Screen::Game,
        pointer: (350, 220),
        pressed: Some("hammer-field".into()),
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
        "hammer-loss-frame"
    );
    for started in [false, true] {
        let mut sampled = ui.clone();
        if started {
            update_presentation(&content(), &next, &mut sampled, 1);
        }
        let serialized = serde_json::to_string(&sampled).unwrap();
        let mut restored: PresentationState = serde_json::from_str(&serialized).unwrap();
        assert!(valid_sequence(&restored));
        assert_eq!(serde_json::to_string(&restored).unwrap(), serialized);
        restored.pointer = (-1, -1);
        restored.pressed = None;
        let frame = compose(&content(), &next, &restored);
        let pointer = frame
            .sprites
            .iter()
            .find(|s| s.id == "hammer-pointer")
            .unwrap();
        assert_eq!(
            (pointer.x, pointer.y, pointer.source.unwrap().y),
            (350, 220, 68)
        );
        let cue = restored
            .runtime
            .sequence
            .as_mut()
            .unwrap()
            .cues
            .front_mut()
            .unwrap();
        cue.data["snapshot"]["pending"]["state"]["lossFrame"] = json!(32);
        assert!(!valid_sequence(&restored));
    }
}

#[test]
fn original_timeout_and_terminal_submission_match_static_pe_evidence() {
    let native = read("tests/fixtures/original-hammer-lifecycle.json");
    assert_eq!(
        native["source"]["sha256"],
        "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
    );
    assert_eq!(native["resultSound"]["name"], "Hammer\\Sound\\gbsd05.wav");
    for (group, address, instruction) in [
        ("timeout", "004569BF", "call 0045A370"),
        ("update", "00456239", "cmp eax,21h"),
        ("main", "00455E71", "call 004560A0"),
        ("main", "00455E78", "call 00456330"),
        ("draw", "004567E0", "call 00456C20"),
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
