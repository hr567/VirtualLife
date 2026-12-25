//! Restore/validation boundaries for a retained Firebee gameplay submission.
//! Boss cases use the old original vector's explicitly controlled initial
//! fields and seed; synthetic malformed/legacy states are labelled below.
use super::*;
use crate::runtime::{GameHost, advance_game};
use bevy::prelude::*;
use std::{path::PathBuf, sync::OnceLock};
use virtual_life_core::{
    FrameStep, GameSession,
    firebee::{FirebeeGame, FirebeePhase},
    rng::ReplayRng,
};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn read(path: &str) -> Value {
    serde_json::from_slice(&virtual_life_integration::read(root().join(path)).unwrap()).unwrap()
}
fn catalogs() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| json!({"manifest":read("assets/manifest.json"),
        "maps":read("assets/catalog/maps.json"), "rules":read("assets/catalog/rules.json"),
        "events":read("assets/catalog/events.json"), "questionnaires":read("assets/catalog/questionnaires.json")}))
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
    let mut rules = data["maps"].clone();
    for key in ["rules", "events", "questionnaires"] {
        rules[key] = data[key].clone();
    }
    GameSession::from_content(rules).unwrap()
}
fn public_session() -> GameSession {
    let payload = virtual_life_integration::read_to_string(
        root().join("tests/fixtures/public-captures/minigame-firebee-playing.state.json"),
    )
    .unwrap();
    let envelope: Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(
        envelope["checksum"],
        "0bea8f08b6d76143ae8ebe24d18f97252675a8e715a1bb075fdecbea5a5e28d0"
    );
    assert!(
        envelope["state"]["hostActivity"]["game"]
            .get("drawnScore")
            .is_none()
    );
    let mut game = session();
    let restored = game.restore(&payload);
    assert!(restored.ok, "{:?}", restored.error);
    assert_eq!(
        game.save(),
        payload,
        "the genuine old save stays byte-identical before a gameplay tick"
    );
    game
}
fn original_game(case_index: usize, money: i32) -> (FirebeeGame, ReplayRng) {
    let evidence = read("tests/fixtures/original-firebee.json");
    let case = &evidence["cases"][case_index];
    let mut state = json!(FirebeeGame::new(money));
    for (key, value) in case["initial"].as_object().unwrap() {
        assert!(state.get(key).is_some());
        state[key] = value.clone();
    }
    (
        serde_json::from_value(state).unwrap(),
        ReplayRng::new(case["seed"].as_u64().unwrap()),
    )
}
fn boundary(completed: bool) -> (GameSession, PresentationState) {
    let mut game = public_session();
    let mut state = serde_json::from_str::<Value>(&game.save()).unwrap()["state"].clone();
    let (mut controlled, rng) = original_game(
        if completed { 204 } else { 203 },
        state["stats"]["money"].as_i64().unwrap() as i32,
    );
    assert!(controlled.start());
    state["hostActivity"]["game"] = json!(controlled);
    state["pending"]["state"] = json!(controlled);
    state["rng"] = json!(rng);
    game.save_test_state(state).unwrap();
    let previous = json!(game.snapshot());
    let mut ui = PresentationState {
        screen: Screen::Game,
        pointer: (-1, -1),
        ..Default::default()
    };
    ui.runtime.device_audio = true;
    update_presentation(&content(), &previous, &mut ui, 0);
    let response = game.frame(FrameStep { elapsed_ms: 16 });
    assert!(response.ok, "{:?}", response.error);
    let effects: Vec<_> = response.events.iter().map(|event| json!(event)).collect();
    accept_response(
        &content(),
        &previous,
        &json!(response.snapshot),
        &effects,
        &mut ui,
    );
    assert_eq!(front(&ui).kind, "firebee-gameplay-frame");
    assert_eq!(front(&ui).data["completed"], completed);
    assert!(!front(&ui).started);
    assert!(valid_sequence(&ui));
    (game, ui)
}
fn front(ui: &PresentationState) -> &NativeCue {
    ui.runtime.sequence.as_ref().unwrap().cues.front().unwrap()
}
fn draw(game: &GameSession, ui: &PresentationState) -> SceneFrame {
    let before = serde_json::to_string(ui).unwrap();
    let frame = compose(&content(), &json!(game.snapshot()), ui);
    assert_eq!(
        serde_json::to_string(ui).unwrap(),
        before,
        "reading a saved submit cannot consume it"
    );
    frame
}
fn terminal(frame: &SceneFrame) {
    assert!(
        frame
            .sprites
            .iter()
            .any(|sprite| sprite.id == "firebee-board")
    );
    assert!(
        frame
            .sprites
            .iter()
            .any(|sprite| sprite.resource_id == "install/firebee/xma01.flc"
                && (sprite.x, sprite.y, sprite.frame) == (252, 120, 0))
    );
    assert_eq!(
        frame
            .texts
            .iter()
            .find(|text| text.id == "firebee-score")
            .unwrap()
            .text,
        "0"
    );
    assert!(frame.controls.is_empty() && frame.tick.is_none());
}
fn victory(frame: &SceneFrame) -> Option<&SceneSound> {
    let found: Vec<_> = frame
        .sounds
        .iter()
        .filter(|sound| sound.resource_id == "install/sound/gb/gbsg05.wav")
        .collect();
    assert!(
        found.len() <= 1,
        "a fixed native buffer cannot be duplicated"
    );
    found.into_iter().next()
}
fn restored_app(game: &GameSession, ui: &PresentationState) -> App {
    let domain = game.save();
    let presentation = serde_json::to_string(ui).unwrap();
    let mut restored = session();
    assert!(restored.restore(&domain).ok);
    assert_eq!(restored.save(), domain);
    let restored_ui: PresentationState = serde_json::from_str(&presentation).unwrap();
    assert_eq!(serde_json::to_string(&restored_ui).unwrap(), presentation);
    assert!(valid_sequence(&restored_ui));
    let mut host = GameHost::default();
    host.snapshot = json!(restored.snapshot());
    host.session = Some(restored);
    host.ui = restored_ui;
    host.catalogs = catalogs().clone();
    host.loading = false;
    host.test_clock = true;
    let mut app = App::new();
    app.insert_resource(host)
        .insert_resource(Time::<bevy::time::Real>::default())
        .add_systems(Update, advance_game);
    app
}
fn display(app: &mut App, expected_domain: &str) {
    app.world_mut().resource_mut::<GameHost>().manual_frame = Some(1);
    app.update();
    let host = app.world().resource::<GameHost>();
    assert!(host.error.is_none(), "{:?}", host.error);
    assert!(host.ui.profile["_nativeError"].is_null());
    assert_eq!(
        host.session.as_ref().unwrap().save(),
        expected_domain,
        "restoring/consuming a display submit cannot repeat settlement, VM, clock or RNG"
    );
}

#[test]
fn firebee_saved_terminal_before_and_after_first_submit_resumes_once_without_domain_or_audio_replay()
 {
    for completed in [false, true] {
        let (game, pending) = boundary(completed);
        let domain = game.save();
        terminal(&draw(&game, &pending));
        assert!(
            victory(&draw(&game, &pending)).is_none(),
            "the unstarted cue has not consumed the last Play yet"
        );
        for started in [false, true] {
            let mut ui = pending.clone();
            if started {
                update_presentation(&content(), &json!(game.snapshot()), &mut ui, 1);
            }
            assert_eq!(front(&ui).started, started);
            let previously_started = victory(&draw(&game, &ui)).cloned();
            assert_eq!(previously_started.is_some(), started);
            let mut app = restored_app(&game, &ui);
            {
                let host = app.world().resource::<GameHost>();
                terminal(&draw(host.session.as_ref().unwrap(), &host.ui));
            }
            if !started {
                display(&mut app, &domain);
            }
            let fixed = {
                let host = app.world().resource::<GameHost>();
                assert!(front(&host.ui).started);
                let frame = draw(host.session.as_ref().unwrap(), &host.ui);
                terminal(&frame);
                let sound = victory(&frame).unwrap().clone();
                assert!(sound.preserve_cursor && !sound.paused && !sound.looped);
                assert_eq!(sound.position_ms, Some(0));
                if let Some(old) = previously_started {
                    assert_eq!(
                        (&sound.id, sound.restart_serial, sound.position_ms),
                        (&old.id, old.restart_serial, old.position_ms)
                    );
                }
                sound
            };
            display(&mut app, &domain);
            let host = app.world().resource::<GameHost>();
            assert!(host.ui.runtime.sequence.as_ref().is_none_or(|queue| {
                queue
                    .cues
                    .iter()
                    .all(|cue| cue.kind != "firebee-gameplay-frame")
            }));
            let frame = draw(host.session.as_ref().unwrap(), &host.ui);
            assert!(
                !frame
                    .sprites
                    .iter()
                    .any(|sprite| sprite.id == "firebee-board")
            );
            if completed {
                assert_eq!(front(&host.ui).kind, "zoom-leave");
                assert!(victory(&frame).is_none());
                assert!(
                    !frame
                        .sounds
                        .iter()
                        .any(|sound| sound.id.starts_with("firebee-"))
                );
                assert!(
                    !host
                        .ui
                        .runtime
                        .one_shots
                        .iter()
                        .any(|sound| sound.id.starts_with("firebee-"))
                );
            } else {
                assert!(
                    frame
                        .controls
                        .iter()
                        .any(|control| control.id == "minigame-finish-reward")
                );
                let sound = victory(&frame).unwrap();
                assert_eq!(
                    (&sound.id, sound.restart_serial, sound.position_ms),
                    (&fixed.id, fixed.restart_serial, fixed.position_ms)
                );
            }
        }
    }
}

#[test]
fn firebee_saved_terminal_rejects_invalid_projections_but_keeps_legal_boss_and_death_overlap() {
    for completed in [false, true] {
        let (_, ui) = boundary(completed);
        let state = "/snapshot/pending/state";
        let invalid = vec![
            ("/snapshot/pending/kind".to_owned(), json!("battle")),
            ("/snapshot/pending/game".to_owned(), json!("hammer")),
            (format!("{state}/phase"), json!("reward")),
            ("/completed".to_owned(), json!(!completed)),
            ("/completed".to_owned(), Value::Null),
            (format!("{state}/clockMs"), json!(u64::from(u32::MAX) + 1)),
            (format!("{state}/score"), json!(32768)),
            (format!("{state}/drawnScore"), json!(-32769)),
            (format!("{state}/drawnScore"), Value::Null),
            (format!("{state}/playerState"), json!(3)),
            (format!("{state}/death/frame"), json!(20)),
            (format!("{state}/drawnEnemies/0/row"), json!(16)),
            (format!("{state}/drawnEnemies/0/frame"), json!(24)),
            (
                format!("{state}/drawnEnemies"),
                json!(vec![
                        front(&ui).data["snapshot"]["pending"]["state"]["drawnEnemies"][0].clone();
                        113
                    ]),
            ),
            (format!("{state}/drawnEnemyShots"), json!(vec![[0, 0]; 105])),
            (
                format!("{state}/drawnPlayerShots"),
                json!(vec![[0, 0]; 101]),
            ),
            (
                format!("{state}/drawnExplosions"),
                json!(vec![
                        front(&ui).data["snapshot"]["pending"]["state"]["drawnExplosions"][0]
                            .clone();
                        101
                    ]),
            ),
            (format!("{state}/drawnExplosions/0/frame"), json!(10)),
            (format!("{state}/sounds"), json!([8])),
            (format!("{state}/sounds"), json!(vec![5; 513])),
            (format!("{state}/sounds"), json!([4])),
            (format!("{state}/drawnEnemies"), json!([])),
        ];
        for (pointer, value) in invalid {
            let mut broken = ui.clone();
            *broken
                .runtime
                .sequence
                .as_mut()
                .unwrap()
                .cues
                .front_mut()
                .unwrap()
                .data
                .pointer_mut(&pointer)
                .unwrap() = value;
            assert!(
                !valid_sequence(&broken),
                "accepted invalid {pointer}, completed={completed}"
            );
        }
        for field in ["frame", "audio", "motion"] {
            let mut broken = ui.clone();
            let cue = broken
                .runtime
                .sequence
                .as_mut()
                .unwrap()
                .cues
                .front_mut()
                .unwrap();
            match field {
                "frame" => cue.frame = 1,
                "audio" => cue.audio = Some(NativeCueAudio::default()),
                _ => cue.motion = Some(MotionSequence::default()),
            }
            assert!(!valid_sequence(&broken), "accepted invalid cue {field}");
        }
        // Synthetic validator witness, not a captured original vector: an
        // enemy hit and boss hit can occur in one loop before death reaches19.
        let mut overlap = ui.clone();
        let data = &mut overlap
            .runtime
            .sequence
            .as_mut()
            .unwrap()
            .cues
            .front_mut()
            .unwrap()
            .data;
        let st = &mut data["snapshot"]["pending"]["state"];
        st["failed"] = json!(true);
        st["death"]["x"] = st["playerX"].clone();
        st["death"]["y"] = json!(350);
        st["death"]["frame"] = json!(0);
        assert!(
            valid_sequence(&overlap),
            "a true boss-hit exit does not require death19"
        );
        for (key, value) in [("x", json!(-123)), ("y", json!(349))] {
            let mut broken = overlap.clone();
            broken
                .runtime
                .sequence
                .as_mut()
                .unwrap()
                .cues
                .front_mut()
                .unwrap()
                .data["snapshot"]["pending"]["state"]["death"][key] = value;
            assert!(!valid_sequence(&broken));
        }
        assert!(valid_sequence(&ui));
    }
}

#[test]
fn firebee_old_save_without_drawn_score_preserves_first_picture_then_records_the_real_tick() {
    let mut game = public_session();
    // Controlled compatibility case using the genuine old schema; changing
    // only score checks a nonzero fallback without inventing a historical save.
    let mut legacy = serde_json::from_str::<Value>(&game.save()).unwrap()["state"].clone();
    legacy["hostActivity"]["game"]["score"] = json!(23);
    legacy["pending"]["state"]["score"] = json!(23);
    let old = game.save_test_state(legacy.clone()).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&old).unwrap()["state"],
        legacy
    );
    let mut restored = session();
    assert!(restored.restore(&old).ok);
    assert_eq!(restored.save(), old);
    let mut ui = PresentationState {
        screen: Screen::Game,
        pointer: (-1, -1),
        ..Default::default()
    };
    update_presentation(&content(), &json!(restored.snapshot()), &mut ui, 0);
    let first = draw(&restored, &ui);
    assert_eq!(
        first
            .texts
            .iter()
            .find(|text| text.id == "firebee-score")
            .unwrap()
            .text,
        "23"
    );
    assert_eq!(
        restored.save(),
        old,
        "composing an old save cannot synthesize a new domain field"
    );
    let response = restored.frame(FrameStep { elapsed_ms: 16 });
    assert!(response.ok);
    let after = serde_json::from_str::<Value>(&restored.save()).unwrap();
    assert_eq!(after["state"]["hostActivity"]["game"]["drawnScore"], 23);
    assert_eq!(after["state"]["pending"]["state"]["drawnScore"], 23);
    let fresh = restored.save();
    let mut again = session();
    assert!(again.restore(&fresh).ok);
    assert_eq!(again.save(), fresh);
}

#[test]
fn firebee_ready_and_help_timeout_submit_the_gameplay_that_really_ran_on_auto_start() {
    for help in [false, true] {
        let (mut paused, mut paused_rng) = original_game(203, 1000);
        if help {
            assert!(paused.start());
            assert!(paused.show_help());
        }
        let (mut reference, mut reference_rng) = original_game(203, 1000);
        assert!(reference.start());
        let old_rng = paused_rng.clone();
        assert!(paused.tick_with_frame(19_999, &mut paused_rng).is_none());
        assert_eq!(
            paused.phase,
            if help {
                FirebeePhase::Help
            } else {
                FirebeePhase::Ready
            }
        );
        assert_eq!(paused_rng, old_rng);
        assert_eq!(paused.drawn_score, None);
        let frame = paused
            .tick_with_frame(1, &mut paused_rng)
            .expect("the timeout really ran the final gameplay loop");
        let expected = reference
            .tick_with_frame(20_000, &mut reference_rng)
            .unwrap();
        assert_eq!(frame, expected);
        assert_eq!(paused, reference);
        assert_eq!(paused_rng, reference_rng);
        assert_eq!(
            (paused.phase, frame.drawn_score, frame.score),
            (FirebeePhase::Reward, 0, 160)
        );
        // Bonus processing is not a second gameplay submission.
        assert!(paused.tick_with_frame(16, &mut paused_rng).is_none());
    }
}
