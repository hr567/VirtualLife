use virtual_life_core::minigames::*;
use virtual_life_core::rng::ReplayRng;

fn reach_memorize(game: &mut TrackingGame, rng: &mut ReplayRng) {
    if game.phase == TrackingPhase::Ready {
        game.start(rng).unwrap();
    }
    for _ in 0..320 {
        game.tick(16, rng).unwrap();
    }
    assert_eq!(game.phase, TrackingPhase::Memorize);
}

fn reach_choose(game: &mut TrackingGame, rng: &mut ReplayRng) {
    game.start_shuffle(rng).unwrap();
    for _ in 0..400 {
        if game.phase == TrackingPhase::Choose {
            break;
        }
        game.tick(16, rng).unwrap();
    }
    assert_eq!(game.phase, TrackingPhase::Choose);
}

#[test]
fn tracking_three_rounds_and_saved_mid_shuffle_resume() {
    let mut rng = ReplayRng::new(1999);
    let mut game = TrackingGame::new(&mut rng);
    reach_memorize(&mut game, &mut rng);
    game.start_shuffle(&mut rng).unwrap();
    for _ in 0..20 {
        game.tick(16, &mut rng).unwrap();
    }
    let mut restored: TrackingGame =
        serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    let mut restored_rng = rng.clone();
    for _ in 0..430 {
        game.tick(16, &mut rng).unwrap();
        restored.tick(16, &mut restored_rng).unwrap();
    }
    assert_eq!(game, restored);
    assert_eq!(rng, restored_rng);
    for round in 1..=3 {
        if round > 1 {
            reach_memorize(&mut game, &mut rng);
            reach_choose(&mut game, &mut rng);
        }
        assert_eq!(game.phase, TrackingPhase::Choose);
        assert!(game.choose(game.target).unwrap());
        game.next_round(&mut rng).unwrap();
    }
    assert_eq!(game.phase, TrackingPhase::Summary);
    game.tick(2000, &mut rng).unwrap();
    assert_eq!(game.phase, TrackingPhase::Summary);
    assert!(game.summary_finished);
    game.tick(1, &mut rng).unwrap();
    assert_eq!(game.final_intelligence(9990).unwrap(), 9999);
    assert_eq!(game.final_intelligence(1000).unwrap(), 1100);
    assert_eq!(game.outcomes, [true, true, true]);
    assert_eq!(rng.draws, 42);
}

#[test]
fn tracking_idle_click_cancels_animation_without_scoring() {
    let mut rng = ReplayRng::new(1);
    let mut game = TrackingGame::new(&mut rng);
    reach_memorize(&mut game, &mut rng);
    reach_choose(&mut game, &mut rng);
    game.tick(6000, &mut rng).unwrap();
    assert!(game.idle_animation.is_some());
    assert!(!game.choose(game.target).unwrap());
    assert!(game.outcomes.is_empty());
    assert!(game.choose(game.target).unwrap());
    assert_eq!(game.correct, 0);
    game.next_round(&mut rng).unwrap();
    assert_eq!(game.correct, 1);
}

#[test]
fn tracking_help_timeout_is_sampled_at_caller_boundaries() {
    let mut rng = ReplayRng::new(42);
    let mut game = TrackingGame::new(&mut rng);
    reach_memorize(&mut game, &mut rng);
    game.show_help().unwrap();
    game.tick(12_000, &mut rng).unwrap();
    assert!(game.help_timed_out);
    game.start(&mut rng).unwrap();
    reach_choose(&mut game, &mut rng);
    assert!(
        !game.help_timed_out,
        "00428819 and 004282A0 clear the prior flag"
    );
    game.show_help().unwrap();
    game.tick(11_999, &mut rng).unwrap();
    assert!(!game.help_timed_out);
    game.tick(1, &mut rng).unwrap();
    assert!(game.help_timed_out);
    assert_eq!(game.phase, TrackingPhase::Help);
    game.start(&mut rng).unwrap();
    assert!(game.choose(game.target).unwrap());
    for _ in 0..500 {
        if game.phase != TrackingPhase::RoundResult {
            break;
        }
        game.tick(17, &mut rng).unwrap();
    }
    assert_eq!(game.phase, TrackingPhase::Summary);
    assert!(
        game.outcomes.is_empty(),
        "0042944F precedes the outcome store"
    );
    assert_eq!(game.correct, 0);
}

#[test]
fn tracking_matches_original_x86_shuffle_and_reward_vectors() {
    let vectors: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-minigames.json")).unwrap();
    for case in vectors["shuffles"].as_array().unwrap() {
        let mut rng = ReplayRng::new(case["seed"].as_u64().unwrap());
        let mut game = TrackingGame::new(&mut ReplayRng::new(0));
        game.phase = TrackingPhase::Memorize;
        game.revealed_target = case["revealed"].as_u64().unwrap() as usize;
        game.start_shuffle(&mut rng).unwrap();
        assert_eq!(game.target, case["target"].as_u64().unwrap() as usize);
        assert_eq!(rng.state, case["rngState"].as_u64().unwrap() as u32);
        assert_eq!(rng.draws, 11);
        for (index, object) in game.objects.iter().enumerate() {
            assert_eq!(
                object.destination,
                case["destinations"][index].as_u64().unwrap() as usize
            );
            assert_eq!(
                object.sprite,
                case["sprites"][index].as_u64().unwrap() as u8
            );
            assert_eq!(
                object.vertical_direction,
                case["verticalDirections"][index].as_i64().unwrap() as i32
            );
        }
    }
    for case in vectors["rewards"].as_array().unwrap() {
        let mut game = TrackingGame::new(&mut ReplayRng::new(0));
        game.phase = TrackingPhase::Finished;
        game.correct = case["correct"].as_u64().unwrap() as u8;
        assert_eq!(
            game.final_intelligence(case["before"].as_i64().unwrap() as i16)
                .unwrap(),
            case["after"].as_i64().unwrap() as i16
        );
    }
}

#[test]
fn tracking_original_help_wait_feedback_and_summary_complete_without_extra_clicks() {
    for correct in [false, true] {
        let mut rng = ReplayRng::new(42);
        let mut game = TrackingGame::with_intelligence(&mut rng, 1000);
        let unchanged = game.objects.clone();
        game.tick(13000, &mut rng).unwrap();
        assert_eq!(game.phase, TrackingPhase::Ready);
        assert_eq!(game.objects, unchanged);
        assert_eq!(
            rng.draws, 0,
            "the original first target is drawn after dismissing instructions"
        );
        for round in 1..=3 {
            reach_memorize(&mut game, &mut rng);
            game.start_shuffle(&mut rng).unwrap();
            let stationary = game.objects.clone();
            game.tick(999, &mut rng).unwrap();
            assert_eq!(game.phase, TrackingPhase::ShuffleWait);
            assert_eq!(game.objects, stationary);
            game.tick(1, &mut rng).unwrap();
            assert_eq!(game.phase, TrackingPhase::Shuffle);
            let after_sleep = game.objects.clone();
            game.show_help().unwrap();
            game.tick(4500, &mut rng).unwrap();
            assert_eq!(game.objects, after_sleep);
            game.start(&mut rng).unwrap();
            game.tick(16, &mut rng).unwrap();
            assert_eq!(
                game.phase,
                TrackingPhase::Settle,
                "native wall-clock shuffle expires while help is open"
            );
            for _ in 0..200 {
                if game.phase == TrackingPhase::Choose {
                    break;
                }
                game.tick(16, &mut rng).unwrap();
            }
            assert_eq!(game.phase, TrackingPhase::Choose);
            game.choose(if correct {
                game.target
            } else {
                (game.target + 1) % 5
            })
            .unwrap();
            let saved = serde_json::to_string(&game).unwrap();
            let mut restored: TrackingGame = serde_json::from_str(&saved).unwrap();
            let mut copy_rng = rng.clone();
            for _ in 0..500 {
                if game.phase != TrackingPhase::RoundResult {
                    break;
                }
                game.tick(17, &mut rng).unwrap();
                restored.tick(17, &mut copy_rng).unwrap();
                assert_eq!(game, restored);
                assert_eq!(rng, copy_rng);
            }
            assert_eq!(
                game.phase,
                if round == 3 {
                    TrackingPhase::Summary
                } else {
                    TrackingPhase::Reveal
                }
            );
        }
        if correct {
            game.tick(1999, &mut rng).unwrap();
            assert_eq!(game.phase, TrackingPhase::Summary);
            game.tick(1, &mut rng).unwrap();
            assert_eq!(game.phase, TrackingPhase::Summary);
            assert!(game.summary_finished);
            game.tick(1, &mut rng).unwrap();
            assert_eq!(game.phase, TrackingPhase::Reward);
            assert_eq!(game.final_intelligence(1000).unwrap(), 1100);
        } else {
            for _ in 0..20 {
                game.tick(16, &mut rng).unwrap();
            }
            assert_eq!(game.summary_y, 200);
            game.tick(16, &mut rng).unwrap();
            assert_eq!(game.phase, TrackingPhase::SummaryShake);
            for _ in 0..16 {
                game.tick(100, &mut rng).unwrap();
            }
            assert_eq!(game.shake_frame, 16);
            game.tick(16, &mut rng).unwrap();
            assert_eq!(game.phase, TrackingPhase::Finished);
            assert_eq!(game.final_intelligence(1000).unwrap(), 1000);
        }
    }
}

#[test]
fn tracking_enter_preserves_the_final_summary_frame_and_cannot_cancel_the_blocking_shake() {
    for correct in [0, 1, 3] {
        let mut rng = ReplayRng::new(42);
        let mut game = TrackingGame::with_intelligence(&mut rng, 1000);
        game.phase = TrackingPhase::Summary;
        game.correct = correct;
        game.summary_y = 190;
        let before_rng = rng.clone();
        game.finish_summary().unwrap();
        assert!(game.summary_exit_requested);
        assert!(!game.summary_finished);
        assert_eq!(game.phase, TrackingPhase::Summary);
        game.tick(71, &mut rng).unwrap();
        assert_eq!(game.phase, TrackingPhase::Summary);
        assert!(
            game.summary_finished,
            "Enter exits only after the original final summary flip"
        );
        assert_eq!(rng, before_rng);
        if correct == 0 {
            assert_eq!(game.summary_y, 200);
        }
        let mut restored: TrackingGame =
            serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        let mut restored_rng = rng.clone();
        game.tick(1, &mut rng).unwrap();
        restored.tick(1, &mut restored_rng).unwrap();
        assert_eq!(game, restored);
        assert_eq!(rng, restored_rng);
        assert_eq!(
            game.phase,
            if correct == 0 {
                TrackingPhase::Finished
            } else {
                TrackingPhase::Reward
            }
        );
    }
    let mut rng = ReplayRng::new(42);
    let mut game = TrackingGame::new(&mut rng);
    game.phase = TrackingPhase::Summary;
    game.summary_y = 200;
    game.finish_summary().unwrap();
    game.tick(1, &mut rng).unwrap();
    assert_eq!(
        game.phase,
        TrackingPhase::SummaryShake,
        "00429590 enters the blocking shake before polling Enter"
    );
    assert!(game.shake_entry);
    game.tick(1, &mut rng).unwrap();
    assert!(!game.shake_entry);
    assert!(game.finish_summary().is_err());
    for frame in 1..16 {
        game.tick(100, &mut rng).unwrap();
        assert_eq!(game.phase, TrackingPhase::SummaryShake);
        assert_eq!(game.shake_frame, frame);
    }
    game.tick(99, &mut rng).unwrap();
    assert_eq!(
        game.phase,
        TrackingPhase::SummaryShake,
        "the final shake frame also sleeps for 100ms"
    );
    game.tick(1, &mut rng).unwrap();
    assert_eq!(
        game.shake_frame, 16,
        "004295C5 submits once after the last shake wait"
    );
    game.tick(0, &mut rng).unwrap();
    assert_eq!(game.phase, TrackingPhase::Finished);
}

#[test]
fn legacy_tracking_feedback_saves_supply_default_clocks_and_resume_at_the_selected_object() {
    let mut rng = ReplayRng::new(42);
    let mut game = TrackingGame::new(&mut rng);
    reach_memorize(&mut game, &mut rng);
    reach_choose(&mut game, &mut rng);
    game.choose(game.target).unwrap();
    let expected_position = [game.objects[game.target].x, game.objects[game.target].y];
    let mut save = serde_json::to_value(game).unwrap();
    for field in [
        "helpResume",
        "feedbackLoops",
        "feedbackExit",
        "feedbackFinished",
        "feedbackVisible",
        "feedbackFrame",
        "exitPosition",
        "exitDrawPosition",
        "summaryY",
        "summaryExitRequested",
        "summaryFinished",
        "shakeFrame",
        "shuffleWaitObjects",
        "animations",
    ] {
        save.as_object_mut().unwrap().remove(field);
    }
    let mut restored: TrackingGame = serde_json::from_value(save).unwrap();
    restored.tick(16, &mut rng).unwrap();
    assert_eq!(restored.exit_position, expected_position);
    for _ in 0..300 {
        if restored.phase != TrackingPhase::RoundResult {
            break;
        }
        restored.tick(17, &mut rng).unwrap();
    }
    assert_eq!(restored.phase, TrackingPhase::Reveal);
    assert_eq!(restored.round, 2);
}
