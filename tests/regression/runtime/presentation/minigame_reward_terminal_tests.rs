//! Controlled reward boundaries through the real domain/Bevy continuation.
//! Initial conditions below are explicit test states, not natural play routes.
use super::*;
use crate::runtime::{GameHost, advance_game};
use bevy::prelude::*;
use std::{path::PathBuf, sync::OnceLock};
use virtual_life_core::{FrameStep, GameSession, bonus::BonusAnimation, rng::ReplayRng};

const GAMES: [&str; 6] = ["fist", "gas", "tracking", "firebee", "hammer", "fire"];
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
fn new_session() -> GameSession {
    let data = catalogs();
    let mut rules = data["maps"].clone();
    for key in ["rules", "events", "questionnaires"] {
        rules[key] = data[key].clone();
    }
    GameSession::from_content(rules).unwrap()
}
fn reward_boundary(name: &str) -> GameSession {
    let mut rng = ReplayRng::new(42);
    let mut reward = BonusAnimation::new(1000, 50);
    let mut now = 0;
    while reward.value_phase != 3 {
        now += 17;
        assert!(reward.tick(now, &mut rng, false));
    }
    // Keep the exact strict native 1500ms boundary for the next two updates.
    let mut game = match name {
        "fist" => json!(virtual_life_core::fist::FistGame::new(1000)),
        "gas" => json!(virtual_life_core::gas::GasGame::new(1000)),
        "tracking" => {
            json!(virtual_life_core::minigames::TrackingGame::with_intelligence(&mut rng, 1000))
        }
        "firebee" => json!(virtual_life_core::firebee::FirebeeGame::new(1000)),
        "hammer" => json!(virtual_life_core::hammer::HammerGame::with_morality(1000)),
        "fire" => json!(virtual_life_core::fire::FireGame::new(1000)),
        _ => unreachable!(),
    };
    game["phase"] = json!(if name == "fire" { "playing" } else { "reward" });
    game["clockMs"] = json!(now);
    game["reward"] = json!(reward);
    match name {
        "fist" => game["score"] = json!(30),
        "gas" => game["successes"] = json!(2),
        "tracking" => game["correct"] = json!(2),
        "firebee" => game["score"] = json!(5),
        "hammer" => game["score"] = json!(120),
        "fire" => {
            game["rewardStarted"] = json!(true);
            game["rewardPercent"] = json!(5);
            game["winStage"] = json!(2);
            game["charm"] = json!(1050);
            game["winBanner"] = json!(true);
            game["bannerAt"] = json!(now);
        }
        _ => unreachable!(),
    }
    // Use one real VM continuation as the owner, replacing only the explicit
    // minigame/RNG fields. The normal save validator checks the constructed state.
    let original =
        read("output/life-probes/activities/minigame-firebee-playing.state.json")["state"].clone();
    let mut state = original.clone();
    state["hostActivity"] = json!({"kind":name,"game":game});
    state["pending"] = json!({"kind":"minigame","game":name,"state":game});
    state["rng"] = json!(rng);
    let mut untouched = state.clone();
    for key in ["hostActivity", "pending", "rng"] {
        untouched[key] = original[key].clone();
    }
    assert_eq!(untouched, original);
    let mut session = new_session();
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
    host.ui.pointer = (-1, -1);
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
    let host = app.world().resource::<GameHost>();
    assert!(host.error.is_none(), "{:?}", host.error);
    assert!(host.ui.profile["_nativeError"].is_null());
}
fn draw(app: &App) -> SceneFrame {
    let host = app.world().resource::<GameHost>();
    compose(&content(), &host.snapshot, &host.ui)
}
fn saved(app: &App) -> String {
    app.world()
        .resource::<GameHost>()
        .session
        .as_ref()
        .unwrap()
        .save()
}
fn terminal(app: &App, name: &str) {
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
    assert_eq!(
        cue.kind, "minigame-reward-frame",
        "{name}: final caller submission precedes VM continuation"
    );
    assert!(valid_sequence(&host.ui));
    let frame = draw(app);
    assert!(frame.controls.is_empty() && frame.tick.is_none());
    assert!(
        !frame
            .sprites
            .iter()
            .any(|sprite| sprite.id.starts_with("bonus-")),
        "{name}: 00453C65 returns before bonus drawing"
    );
    assert!(
        frame
            .sprites
            .iter()
            .any(|sprite| sprite.id == format!("{name}-background"))
    );
    if ["gas", "tracking", "firebee"].contains(&name) {
        assert_eq!(
            frame.sprites.len(),
            1,
            "{name}: standalone counter caller blits only the full background"
        );
        assert!(frame.texts.is_empty());
    }
    if name == "hammer" {
        assert!(
            frame
                .sprites
                .iter()
                .any(|sprite| sprite.id == "hammer-pointer")
        );
        assert!(
            !frame
                .sprites
                .iter()
                .any(|sprite| sprite.id == "hammer-time")
        );
    }
}

#[test]
fn six_reward_returns_submit_once_before_the_already_settled_continuation() {
    for name in GAMES {
        let mut app = app(reward_boundary(name));
        tick(&mut app, 1500);
        assert_eq!(
            app.world().resource::<GameHost>().snapshot["pending"]["game"],
            name
        );
        assert!(
            draw(&app)
                .sprites
                .iter()
                .any(|sprite| sprite.id == "bonus-description")
        );
        let mut reference = new_session();
        assert!(reference.restore(&saved(&app)).ok);
        assert!(reference.frame(FrameStep { elapsed_ms: 1 }).ok);
        tick(&mut app, 1);
        assert_eq!(
            saved(&app),
            reference.save(),
            "{name}: final presentation must not postpone or duplicate settlement"
        );
        terminal(&app, name);
        let settled = saved(&app);
        let again = draw(&app);
        assert_eq!(json!(draw(&app).sprites), json!(again.sprites));
        tick(&mut app, 0);
        terminal(&app, name);
        assert_eq!(
            saved(&app),
            settled,
            "zero-time observations do not run the successor"
        );
        tick(&mut app, 1);
        assert_eq!(
            saved(&app),
            settled,
            "one final submission consumes no additional domain tick"
        );
        assert_ne!(
            app.world()
                .resource::<GameHost>()
                .ui
                .runtime
                .sequence
                .as_ref()
                .and_then(|s| s.cues.front())
                .map(|c| c.kind.as_str()),
            Some("minigame-reward-frame")
        );
    }
}

#[test]
fn fist_reward_retains_the_captured_playfield_beneath_the_bonus() {
    let session = reward_boundary("fist");
    let ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    let frame = compose(&content(), &json!(session.snapshot()), &ui);
    assert!(
        frame
            .sprites
            .iter()
            .any(|sprite| sprite.id == "bonus-description")
    );
    let mut captured = json!(session.snapshot());
    captured["pending"]["state"]["phase"] = json!("resultPause");
    let expected = compose(&content(), &captured, &ui);
    let underlying: Vec<_> = frame
        .sprites
        .iter()
        .filter(|sprite| !sprite.id.starts_with("bonus-"))
        .collect();
    assert_eq!(
        json!(underlying),
        json!(expected.sprites),
        "0040DD55..0040DD64 captures the front surface; 0040DEAF..0040DEE3 copies that capture, not fistbg.bmp alone"
    );
    assert_eq!(json!(frame.texts), json!(expected.texts));
}

#[test]
fn original_counter_returns_before_draw_but_all_six_callers_submit() {
    let native = read("tests/fixtures/original-minigame-input.json");
    assert_eq!(
        native["source"]["sha256"],
        "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
    );
    let groups = &native["rewardSubmission"];
    let rows = groups["counterReturn"].as_array().unwrap();
    assert_eq!(
        rows.iter()
            .find(|row| row["address"] == "00453C5B")
            .unwrap()["bytes"],
        "3ddc050000"
    );
    assert_eq!(
        rows.iter()
            .find(|row| row["address"] == "00453C60")
            .unwrap()["instruction"],
        "jbe 00453C0A"
    );
    assert_eq!(rows.last().unwrap()["instruction"], "ret");
    for (name, call, submit) in [
        ("fist", "0040DECD", "0040DEDA"),
        ("gas", "0042553B", "0042554F"),
        ("tracking", "004291EB", "004291FF"),
        ("firebee", "00445D9A", "00445DAE"),
        ("fire", "00450EF7", "004513C7"),
        ("hammer", "004566B2", "004567E0"),
    ] {
        let rows = groups[name].as_array().unwrap();
        let counter = rows.iter().position(|row| row["address"] == call).unwrap();
        let flip = rows
            .iter()
            .position(|row| row["address"] == submit)
            .unwrap();
        assert_eq!(rows[counter]["instruction"], "call 00453B00");
        assert_eq!(rows[flip]["instruction"], "call 00456C20");
        assert!(counter < flip, "{name}");
    }
}

#[test]
fn reward_submission_roundtrips_before_and_after_first_display_without_replay() {
    for name in GAMES {
        let mut session = reward_boundary(name);
        let before = json!(session.snapshot());
        let response = session.frame(FrameStep { elapsed_ms: 1501 });
        assert!(response.ok);
        let next = json!(response.snapshot);
        let domain = session.save();
        let events = response
            .events
            .iter()
            .map(|event| json!(event))
            .collect::<Vec<_>>();
        let mut initial = PresentationState {
            screen: Screen::Game,
            pointer: (350, 220),
            pressed: Some("hammer-help".into()),
            ..Default::default()
        };
        initial.runtime.device_audio = true;
        update_presentation(&content(), &before, &mut initial, 0);
        accept_response(&content(), &before, &next, &events, &mut initial);
        assert!(
            !initial
                .runtime
                .sequence
                .as_ref()
                .unwrap()
                .cues
                .front()
                .unwrap()
                .started
        );
        for started in [false, true] {
            let mut ui = initial.clone();
            if started {
                update_presentation(&content(), &next, &mut ui, 1);
            }
            let serialized = serde_json::to_string(&ui).unwrap();
            let mut restored: PresentationState = serde_json::from_str(&serialized).unwrap();
            assert!(valid_sequence(&restored));
            assert_eq!(serde_json::to_string(&restored).unwrap(), serialized);
            // New physical input after the original sampled draw must not move
            // the retained hammer, including when the saved frame was unstarted.
            restored.pointer = (-1, -1);
            restored.pressed = None;
            let frame = compose(&content(), &next, &restored);
            if name == "hammer" {
                let hammer = frame
                    .sprites
                    .iter()
                    .find(|sprite| sprite.id == "hammer-pointer")
                    .unwrap();
                assert_eq!(
                    (hammer.x, hammer.y, hammer.source.unwrap().y),
                    (350, 220, 68)
                );
            }
            let mut restored_session = new_session();
            assert!(restored_session.restore(&domain).ok);
            let mut resumed = app(restored_session);
            resumed.world_mut().resource_mut::<GameHost>().ui = restored;
            if !started {
                tick(&mut resumed, 1);
                terminal(&resumed, name);
            }
            tick(&mut resumed, 1);
            assert_eq!(saved(&resumed), domain);
            assert_ne!(
                resumed
                    .world()
                    .resource::<GameHost>()
                    .ui
                    .runtime
                    .sequence
                    .as_ref()
                    .and_then(|seq| seq.cues.front())
                    .map(|cue| cue.kind.as_str()),
                Some("minigame-reward-frame")
            );
        }
        for (path, bad) in [
            ("/pending/game", json!("unknown")),
            ("/pending/state/phase", json!("playing")),
            ("/pending/state/reward/finished", json!(false)),
            ("/pending/state/reward/valuePhase", json!(2)),
            ("/pending/state/reward/digitCount", json!(0)),
        ] {
            let mut bad_ui = initial.clone();
            let cue = bad_ui
                .runtime
                .sequence
                .as_mut()
                .unwrap()
                .cues
                .front_mut()
                .unwrap();
            *cue.data["snapshot"].pointer_mut(path).unwrap() = bad;
            assert!(
                !valid_sequence(&bad_ui),
                "{name} must reject malformed retained reward {path}"
            );
        }
    }
}
