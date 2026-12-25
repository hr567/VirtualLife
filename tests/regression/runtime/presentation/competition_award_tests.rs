//! Saved terminal submissions use the unchanged competition fixture and public
//! quiz commands. Nonpositive rank prizes below are explicit compatibility
//! cases, not newly discovered natural routes or original-game observations.
use super::*;
use crate::runtime::{GameHost, advance_game};
use bevy::prelude::*;
use std::{path::PathBuf, sync::OnceLock};
use virtual_life_core::{FrameStep, GameCommand, GameEffectKind, GameSession};

fn read(path: &str) -> Value {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    serde_json::from_slice(&virtual_life_integration::read(root.join(path)).unwrap()).unwrap()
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
fn snapshot(game: &GameSession) -> Value {
    json!(game.snapshot())
}
fn command(game: &mut GameSession, action: &str, index: Option<usize>) {
    let command: GameCommand = serde_json::from_value(json!({
        "seq":0,"type":"competitionAction","action":action,"index":index,
    }))
    .unwrap();
    let response = game.send(command);
    assert!(response.ok, "{:?}", response.error);
}
fn tick(game: &mut GameSession, elapsed_ms: u32) {
    let response = game.frame(FrameStep { elapsed_ms });
    assert!(response.ok, "{:?}", response.error);
}
fn rank_session() -> GameSession {
    let evidence = read("tests/fixtures/browser-competition.json");
    let mut game = session();
    let encoded = game.save_test_state(evidence["state"].clone()).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&encoded).unwrap()["state"],
        evidence["state"]
    );
    assert!(game.restore_legacy_save(&encoded).ok);
    let mut expected = evidence["state"].clone();
    assert_eq!(
        expected["blockers"],
        json!([
            "fortune_records_32_33_37_uninitialized_original_memory",
            "final_bonus_cards_37_and_above_overwrite_original_heap_pointers",
            "original_event_nonadvancing_opcode_zero",
        ])
    );
    expected["blockers"] = json!([]);
    assert_eq!(
        serde_json::from_str::<Value>(&game.save()).unwrap()["state"],
        expected
    );
    command(&mut game, "choose", Some(2));
    command(&mut game, "continue", None);
    for _ in 0..10 {
        let state = snapshot(&game);
        assert_eq!(state["pending"]["state"]["phase"], "quizQuestion");
        let correct = state["pending"]["state"]["exam"]["correct"]
            .as_u64()
            .unwrap() as usize;
        command(&mut game, "answer", Some(correct));
        for _ in 0..12 {
            if snapshot(&game)["pending"]["state"]["phase"] != "quizFeedback" {
                break;
            }
            tick(&mut game, 143);
        }
    }
    assert_eq!(snapshot(&game)["pending"]["state"]["phase"], "quizResult");
    command(&mut game, "continue", None);
    assert_eq!(snapshot(&game)["pending"]["state"]["phase"], "rankPrize");
    game
}
fn boundary(money: bool, compatible_prize: Option<i16>) -> (GameSession, PresentationState) {
    let mut game = rank_session();
    if let Some(prize) = compatible_prize {
        // A controlled historical-state contract: change only the domain's
        // duplicated prize field; every animation step still runs normally.
        let mut state = serde_json::from_str::<Value>(&game.save()).unwrap()["state"].clone();
        state["hostActivity"]["game"]["prize"] = json!(prize);
        state["pending"]["state"]["prize"] = json!(prize);
        let encoded = game.save_test_state(state.clone()).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&encoded).unwrap()["state"],
            state
        );
    }
    let phase = if money { "moneyPrize" } else { "rankPrize" };
    let penultimate = if money { 67 } else { 43 };
    for _ in 0..160 {
        let current = snapshot(&game);
        if current["pending"]["state"]["phase"] == phase
            && current["pending"]["state"]["animation"]["frame"] == penultimate
        {
            break;
        }
        tick(&mut game, 72);
    }
    let before = snapshot(&game);
    let before_rng = serde_json::from_str::<Value>(&game.save()).unwrap()["state"]["rng"].clone();
    assert_eq!(before["pending"]["state"]["phase"], phase);
    assert_eq!(
        before["pending"]["state"]["animation"]["frame"],
        penultimate
    );
    let mut ui = PresentationState {
        screen: Screen::Game,
        pointer: (-1, -1),
        ..Default::default()
    };
    update_presentation(&content(), &before, &mut ui, 0);
    let response = game.frame(FrameStep { elapsed_ms: 72 });
    assert!(response.ok, "{:?}", response.error);
    let kinds: Vec<_> = response
        .events
        .iter()
        .map(|event| event.kind.clone())
        .collect();
    assert_eq!(kinds[0], GameEffectKind::CompetitionAwardFrame);
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| **kind == GameEffectKind::CompetitionAwardFrame)
            .count(),
        1
    );
    let completed = money;
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| **kind == GameEffectKind::CompetitionCompleted)
            .count(),
        usize::from(completed)
    );
    assert!(!kinds.contains(&GameEffectKind::CompetitionPrize));
    let after = json!(response.snapshot);
    assert_eq!(
        serde_json::from_str::<Value>(&game.save()).unwrap()["state"]["rng"],
        before_rng
    );
    assert_eq!(after["stats"]["money"], before["stats"]["money"]);
    let effects: Vec<_> = response.events.iter().map(|event| json!(event)).collect();
    accept_response(&content(), &before, &after, &effects, &mut ui);
    assert_eq!(front(&ui).kind, "competition-award-frame");
    assert!(!front(&ui).started);
    assert_eq!(front(&ui).data["completed"], completed);
    assert!(valid_sequence(&ui));
    (game, ui)
}
fn front(ui: &PresentationState) -> &NativeCue {
    ui.runtime.sequence.as_ref().unwrap().cues.front().unwrap()
}
fn draw(game: &GameSession, ui: &PresentationState) -> SceneFrame {
    let saved = serde_json::to_string(ui).unwrap();
    let frame = compose(&content(), &snapshot(game), ui);
    assert_eq!(
        serde_json::to_string(ui).unwrap(),
        saved,
        "composing a saved endpoint does not consume it"
    );
    frame
}
fn terminal(frame: &SceneFrame, money: bool) -> Value {
    let main: Vec<_> = frame
        .sprites
        .iter()
        .filter(|sprite| sprite.id == "competition-main")
        .collect();
    assert_eq!(main.len(), 1);
    assert_eq!(
        (&*main[0].resource_id, main[0].frame, main[0].x, main[0].y),
        if money {
            ("install/harvest/feng_mon.flc", 68, 136, 0)
        } else {
            ("install/harvest/no_1.flc", 44, 183, 87)
        }
    );
    assert!(frame.controls.is_empty() && frame.tick.is_none());
    let sounds: Vec<_> = frame
        .sounds
        .iter()
        .filter(|sound| sound.id == "competition-phase-sound")
        .collect();
    assert_eq!(
        sounds.len(),
        1,
        "retaining the final submit must not duplicate its native buffer"
    );
    json!({"main":main,"sounds":sounds})
}
fn restored_app(game: &GameSession, ui: &PresentationState) -> App {
    let domain = game.save();
    let presentation = serde_json::to_string(ui).unwrap();
    let mut restored = session();
    assert!(restored.restore(&domain).ok);
    assert_eq!(restored.save(), domain);
    let restored_ui: PresentationState = serde_json::from_str(&presentation).unwrap();
    assert_eq!(
        serde_json::to_string(&restored_ui).unwrap(),
        presentation,
        "all serialized presentation state survives both cue-start states"
    );
    assert!(valid_sequence(&restored_ui));
    let mut host = GameHost::default();
    host.snapshot = snapshot(&restored);
    host.session = Some(restored);
    host.catalogs = catalogs().clone();
    host.ui = restored_ui;
    host.loading = false;
    host.test_clock = true;
    let mut app = App::new();
    app.insert_resource(host)
        .insert_resource(Time::<bevy::time::Real>::default())
        .add_systems(Update, advance_game);
    app
}
fn display_step(app: &mut App, expected_domain: &str) {
    app.world_mut().resource_mut::<GameHost>().manual_frame = Some(1);
    app.update();
    let host = app.world().resource::<GameHost>();
    assert!(host.error.is_none(), "{:?}", host.error);
    assert_eq!(
        host.session.as_ref().unwrap().save(),
        expected_domain,
        "a held submit cannot repeat settlement, completion, commands or RNG"
    );
}

fn submit_pending_frame(app: &mut App) -> SceneFrame {
    let mut host = app.world_mut().resource_mut::<GameHost>();
    let frame = draw(host.session.as_ref().unwrap(), &host.ui);
    host.mark_frame_submitted(&frame);
    frame
}

#[test]
fn competition_award_saved_before_and_after_first_submit_resumes_once_without_domain_or_audio_replay()
 {
    for money in [false, true] {
        let (game, pending) = boundary(money, None);
        let domain = game.save();
        let original = terminal(&draw(&game, &pending), money);
        let after_rank = if !money {
            let mut reference = session();
            assert!(reference.restore(&domain).ok);
            tick(&mut reference, 0);
            reference.save()
        } else {
            domain.clone()
        };
        for started in [false, true] {
            let mut ui = pending.clone();
            if started {
                update_presentation(&content(), &snapshot(&game), &mut ui, 1);
            }
            assert_eq!(front(&ui).started, started);
            assert_eq!(terminal(&draw(&game, &ui), money), original);
            let mut app = restored_app(&game, &ui);
            {
                let host = app.world().resource::<GameHost>();
                assert_eq!(
                    terminal(&draw(host.session.as_ref().unwrap(), &host.ui), money),
                    original
                );
            }
            if !started {
                display_step(&mut app, &domain);
                let host = app.world().resource::<GameHost>();
                assert!(front(&host.ui).started);
                assert_eq!(
                    terminal(&draw(host.session.as_ref().unwrap(), &host.ui), money),
                    original
                );
            }
            if !money {
                let rank = submit_pending_frame(&mut app);
                assert_eq!(
                    rank.submission,
                    Some(super::competition::RANK_END_SUBMISSION)
                );
                assert_eq!(
                    app.world()
                        .resource::<GameHost>()
                        .session
                        .as_ref()
                        .unwrap()
                        .save(),
                    domain
                );
            }
            display_step(&mut app, &after_rank);
            let host = app.world().resource::<GameHost>();
            assert!(host.ui.runtime.sequence.as_ref().is_none_or(|queue| {
                queue
                    .cues
                    .iter()
                    .all(|cue| cue.kind != "competition-award-frame")
            }));
            let frame = draw(host.session.as_ref().unwrap(), &host.ui);
            if money {
                assert!(
                    !frame
                        .sprites
                        .iter()
                        .any(|sprite| sprite.id.starts_with("competition-"))
                );
                assert!(
                    !frame
                        .sounds
                        .iter()
                        .any(|sound| sound.id.starts_with("competition-"))
                );
            } else {
                assert!(
                    frame
                        .sprites
                        .iter()
                        .any(|sprite| sprite.id == "competition-main"
                            && sprite.resource_id == "install/harvest/feng_mon.flc"
                            && sprite.frame == 0)
                );
                assert!(
                    frame.hold_while_loading,
                    "the first award frame requires its background"
                );
                assert_eq!(
                    frame
                        .sounds
                        .iter()
                        .filter(|sound| sound.id == "competition-phase-sound")
                        .count(),
                    1
                );
            }
        }
    }
}

#[test]
fn competition_award_saved_cue_rejects_every_nonterminal_phase_resource_geometry_or_completion() {
    for money in [false, true] {
        let (_, ui) = boundary(money, None);
        let state = "/snapshot/pending/state";
        let mut invalid = vec![
            (format!("{state}/phase"), json!("quizResult")),
            (
                format!("{state}/animation/resource"),
                json!("install/harvest/no_2.flc"),
            ),
            (format!("{state}/animation/frameCount"), json!(70)),
            (
                format!("{state}/animation/frame"),
                json!(if money { 67 } else { 43 }),
            ),
            (format!("{state}/animation/frame"), json!(-1)),
            (format!("{state}/animation/x"), json!(0)),
            (format!("{state}/animation/y"), json!(1)),
            (format!("{state}/animation/interval"), json!(72)),
            (format!("{state}/animation/initialFrame"), json!(true)),
            (format!("{state}/clockMs"), json!(u64::from(u32::MAX) + 1)),
            (format!("{state}/prize"), json!(32768)),
            ("/snapshot/pending/kind".into(), json!("battle")),
            ("/completed".into(), json!(!money)),
            ("/completed".into(), Value::Null),
        ];
        if !money {
            invalid.push((format!("{state}/place"), json!(0)));
        }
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
                "accepted invalid {pointer}, money={money}"
            );
        }
        let mut broken = ui.clone();
        broken
            .runtime
            .sequence
            .as_mut()
            .unwrap()
            .cues
            .front_mut()
            .unwrap()
            .frame = 1;
        assert!(!valid_sequence(&broken));
        let mut broken = ui.clone();
        broken
            .runtime
            .sequence
            .as_mut()
            .unwrap()
            .cues
            .front_mut()
            .unwrap()
            .audio = Some(NativeCueAudio::default());
        assert!(!valid_sequence(&broken));
        let mut broken = ui.clone();
        broken
            .runtime
            .sequence
            .as_mut()
            .unwrap()
            .cues
            .front_mut()
            .unwrap()
            .motion = Some(MotionSequence::default());
        assert!(!valid_sequence(&broken));
        assert!(
            valid_sequence(&ui),
            "rejections must not mutate the valid source"
        );
    }
}

#[test]
fn competition_nonpositive_rank_prize_releases_only_module_tails_before_the_following_blocking_cue()
{
    for prize in [0, -1] {
        let (game, mut ui) = boundary(false, Some(prize));
        let before = game.save();
        let mut reference = session();
        assert!(reference.restore(&before).ok);
        tick(&mut reference, 0);
        let domain = reference.save();
        assert!(snapshot(&reference)["pending"].is_null());
        for (index, id) in [
            "competition-running-launch",
            "competition-button",
            "ui-test",
            "map-low-hp",
            "unrelated-tail",
        ]
        .into_iter()
        .enumerate()
        {
            ui.runtime.one_shots.push(SceneSound {
                id: id.into(),
                resource_id: "install/sound/wav/botten.wav".into(),
                restart_serial: index as u64 + 70,
                position_ms: Some(23),
                ..Default::default()
            });
        }
        let retained: Vec<_> = ui
            .runtime
            .one_shots
            .iter()
            .filter(|sound| !sound.id.starts_with("competition-"))
            .cloned()
            .collect();
        let mut app = restored_app(&game, &ui);
        display_step(&mut app, &before);
        {
            let host = app.world().resource::<GameHost>();
            assert_eq!(front(&host.ui).kind, "competition-award-frame");
            terminal(&draw(host.session.as_ref().unwrap(), &host.ui), false);
            assert_eq!(
                host.ui.runtime.one_shots.len(),
                5,
                "native buffers survive through the terminal submit"
            );
        }
        assert_eq!(
            submit_pending_frame(&mut app).submission,
            Some(super::competition::RANK_END_SUBMISSION)
        );
        display_step(&mut app, &domain);
        // An unrelated successor must retain only its own buffers.
        app.world_mut()
            .resource_mut::<GameHost>()
            .ui
            .runtime
            .sequence
            .as_mut()
            .unwrap()
            .cues
            .push_back(NativeCue {
                kind: "background".into(),
                data: json!({"frames":4}),
                ..Default::default()
            });
        let clear = submit_pending_frame(&mut app);
        assert_eq!(
            clear.submission,
            Some(super::competition::CLEAR_RETURN_SUBMISSION)
        );
        assert!(clear.sprites.is_empty());
        {
            let mut host = app.world_mut().resource_mut::<GameHost>();
            let map = draw(host.session.as_ref().unwrap(), &host.ui);
            assert_eq!(
                map.submission,
                Some(super::competition::RETURN_MAP_SUBMISSION)
            );
            assert!(map.controls.iter().all(|control| !control.enabled));
            host.mark_frame_submitted(&map);
        }
        for _ in 0..3 {
            display_step(&mut app, &domain);
            let host = app.world().resource::<GameHost>();
            assert_eq!(front(&host.ui).kind, "background");
            assert_eq!(
                serde_json::to_value(&host.ui.runtime.one_shots).unwrap(),
                serde_json::to_value(&retained).unwrap(),
                "only competition-owned tails are released; unrelated/UI identities and positions survive"
            );
            assert!(
                !draw(host.session.as_ref().unwrap(), &host.ui)
                    .sounds
                    .iter()
                    .any(|sound| sound.id.starts_with("competition-"))
            );
        }
    }
}
