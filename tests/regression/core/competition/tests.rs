use virtual_life_core::competition::*;
use virtual_life_core::original_rules::ExamQuestion;
use virtual_life_core::rng::ReplayRng;
fn rules() -> CompetitionRules {
    let catalog: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    serde_json::from_value(catalog["competition"].clone()).unwrap()
}
#[test]
fn both_running_intro_exits_draw_the_first_warmup_at_the_transition_clock() {
    for sex in 0..2 {
        for timeout in [false, true] {
            let mut game = StudentCompetition::new(2, sex, "测试".into(), 100, 225, rules());
            let mut rng = ReplayRng::new(42);
            game.phase = CompetitionPhase::Intro;
            game.selected = Some(1);
            game.intro_page = 5;
            game.phase_since = 45_000;
            game.clock_ms = 52_999;
            if timeout {
                game.tick(1, &mut rng).unwrap();
            } else {
                game.continue_action(&mut rng).unwrap();
            }
            assert_eq!(game.phase, CompetitionPhase::Running);
            let running = game.running.as_ref().unwrap();
            assert_eq!(
                running.layers,
                [
                    running.host.clone(),
                    running.track.clone(),
                    running.actors[0][0].clone()
                ]
            );
            assert!(
                running
                    .layers
                    .iter()
                    .all(|layer| layer.frame == 0 && layer.last_tick == game.clock_ms)
            );
            assert!(running.sounds.is_empty());
            assert_eq!(rng.draws, 3);
        }
    }
}

#[test]
fn quiz_commentary_keeps_native_timed_and_milestone_assignments() {
    let evidence: serde_json::Value = serde_json::from_str(include_str!(
        "../../../fixtures/original-competition-lifecycle.json"
    ))
    .unwrap();
    let delayed = evidence["delayedCommentary"].as_array().unwrap();
    assert!(
        delayed
            .iter()
            .any(|row| row["address"] == "0044B771" && row["bytes"] == "8d85d0070000")
    );
    assert!(
        delayed
            .iter()
            .any(|row| row["address"] == "0044B77B" && row["bytes"] == "8d8db80b0000")
    );
    let questions: Vec<ExamQuestion> = (0..30)
        .map(|id| ExamQuestion {
            id,
            question: format!("{id}"),
            options: vec!["a".into(), "b".into(), "c".into(), "d".into()],
        })
        .collect();
    for correct_count in [0, 3, 10] {
        let mut rng = ReplayRng::new(42);
        let mut game = StudentCompetition::new(2, 0, "测试".into(), 100, 100, rules());
        for _ in 0..18 {
            game.tick(100, &mut rng).unwrap();
        }
        while game.phase == CompetitionPhase::Opening {
            game.tick(100, &mut rng).unwrap();
        }
        game.select(2, &questions, &mut rng).unwrap();
        game.continue_action(&mut rng).unwrap();
        let text = game.rules.quiz_text.clone();
        assert_eq!(game.text(), text[1]);
        game.tick(1999, &mut rng).unwrap();
        assert_eq!(game.text(), text[1]);
        game.tick(1, &mut rng).unwrap();
        assert_eq!(game.text(), text[2]);
        game.tick(1000, &mut rng).unwrap();
        assert_eq!(game.text(), text[2]);
        for answered in 1..=9 {
            let correct = game.exam.as_ref().unwrap().correct;
            game.answer(
                if answered <= correct_count {
                    correct
                } else {
                    (correct + 1) % 4
                },
                &questions,
                &mut rng,
            )
            .unwrap();
            let wanted = if answered >= 8 {
                if correct_count == 10 { 5 } else { 6 }
            } else if answered >= 5 {
                match correct_count {
                    0 => 4,
                    3 => 2,
                    _ => 3,
                }
            } else {
                2
            };
            assert_eq!(
                game.text(),
                text[wanted],
                "after answer {answered}, correct {correct_count}"
            );
            while game.phase == CompetitionPhase::QuizFeedback {
                game.tick(100, &mut rng).unwrap();
            }
            assert_eq!(
                game.text(),
                text[wanted],
                "next question keeps the assigned line"
            );
            let copy: StudentCompetition =
                serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
            assert_eq!(copy.text(), game.text());
            if answered == 6 {
                let mut old = serde_json::to_value(&game).unwrap();
                old.as_object_mut().unwrap().remove("quizCommentary");
                let mut old: StudentCompetition = serde_json::from_value(old).unwrap();
                assert_eq!(
                    old.text(),
                    text[1],
                    "old saves retain their previously displayed line, without inventing prior scores"
                );
                old.tick(1, &mut rng).unwrap();
                assert_eq!(old.text(), text[1]);
            }
        }
    }
}
#[test]
fn beauty_scores_prizes_and_rng_match_original_x86() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-competition.json")).unwrap();
    let rules = rules();
    for row in fixture["beauty"].as_array().unwrap() {
        let mut rng = ReplayRng::new(row["seed"].as_u64().unwrap());
        let game = BeautyContest::new(
            row["stage"].as_i64().unwrap() as i16,
            0,
            row["charm"].as_i64().unwrap() as i16,
            &rules,
            &mut rng,
        );
        let actual = serde_json::to_value(game).unwrap();
        for key in ["scores", "totals", "winners", "place", "prize"] {
            assert_eq!(
                actual[key], row[key],
                "stage {} charm {} {key}",
                row["stage"], row["charm"]
            );
        }
        assert_eq!(u64::from(rng.state), row["rngState"].as_u64().unwrap());
        assert_eq!(rng.draws, 12);
    }
}
#[test]
fn beauty_frames_match_original_x86() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../fixtures/original-beauty-frames.json"
    ))
    .unwrap();
    let rules = rules();
    for sequence in fixture["sequences"].as_array().unwrap() {
        let mut rng = ReplayRng::new(42);
        let mut game = BeautyContest::new(
            2,
            sequence["sex"].as_u64().unwrap() as usize,
            100,
            &rules,
            &mut rng,
        );
        let mut now = 0;
        for (index, row) in sequence["frames"].as_array().unwrap().iter().enumerate() {
            now += row["elapsedMs"].as_u64().unwrap() as u32;
            game.tick(now);
            let value = serde_json::to_value(&game).unwrap();
            let expected = &row["after"];
            for key in ["contestant", "podiumPlace"] {
                assert_eq!(
                    value[key], expected[key],
                    "sex {} step {} frame {index} {key}",
                    sequence["sex"], sequence["step"]
                );
            }
            for key in ["stage", "judges", "podium"] {
                for (field, wanted) in expected[key].as_object().unwrap() {
                    assert_eq!(
                        &value[key][field], wanted,
                        "sex {} step {} frame {index} {key}.{field}",
                        sequence["sex"], sequence["step"]
                    );
                }
            }
            for key in ["podiumPlaces"] {
                for (actual, expected) in value[key]
                    .as_array()
                    .unwrap()
                    .iter()
                    .zip(expected[key].as_array().unwrap())
                {
                    for (field, wanted) in expected.as_object().unwrap() {
                        assert_eq!(
                            &actual[field], wanted,
                            "sex {} step {} frame {index} {key}.{field}",
                            sequence["sex"], sequence["step"]
                        );
                    }
                }
            }
            for (actor, expected) in value["actors"]
                .as_array()
                .unwrap()
                .iter()
                .zip(expected["actors"].as_array().unwrap())
            {
                for (actual, expected) in actor
                    .as_array()
                    .unwrap()
                    .iter()
                    .zip(expected.as_array().unwrap())
                {
                    for (field, wanted) in expected.as_object().unwrap() {
                        assert_eq!(
                            &actual[field], wanted,
                            "sex {} step {} frame {index} actor.{field}",
                            sequence["sex"], sequence["step"]
                        );
                    }
                }
            }
        }
        assert_eq!(game.phase, BeautyPhase::Finished);
        assert_eq!(rng.draws, 12);
    }
}
#[test]
fn quiz_prefetches_after_tenth_answer_and_waits_before_paying() {
    let questions: Vec<ExamQuestion> = (0..30)
        .map(|id| ExamQuestion {
            id,
            question: format!("{id}"),
            options: vec!["a".into(), "b".into(), "c".into(), "d".into()],
        })
        .collect();
    let mut rng = ReplayRng::new(42);
    let mut game = StudentCompetition::new(2, 0, "测试".into(), 100, 100, rules());
    for _ in 0..18 {
        game.tick(100, &mut rng).unwrap();
    }
    while game.phase == CompetitionPhase::Opening {
        game.tick(100, &mut rng).unwrap();
    }
    assert_eq!(game.phase, CompetitionPhase::Menu);
    assert_eq!(rng.draws, 0);
    game.select(2, &questions, &mut rng).unwrap();
    game.continue_action(&mut rng).unwrap();
    for answered in 1..=10 {
        let question = game.exam.as_ref().unwrap().current.clone();
        let answer = game.exam.as_ref().unwrap().correct;
        game.answer(answer, &questions, &mut rng).unwrap();
        assert_eq!(game.exam.as_ref().unwrap().answered, answered);
        assert_eq!(game.answered_question, Some(question.clone()));
        assert_ne!(game.exam.as_ref().unwrap().current.id, question.id);
        assert!(game.take_prize().is_none());
        for _ in 0..100 {
            if game.phase != CompetitionPhase::QuizFeedback {
                break;
            }
            game.tick(100, &mut rng).unwrap();
        }
    }
    assert_eq!(game.exam.as_ref().unwrap().used.len(), 11);
    assert_eq!(game.phase, CompetitionPhase::QuizResult);
    assert_eq!(game.place, 3);
    assert_eq!(game.prize, 10000);
    game.continue_action(&mut rng).unwrap();
    assert!(game.take_prize().is_none());
    while game.phase == CompetitionPhase::RankPrize {
        game.tick(100, &mut rng).unwrap();
    }
    assert_eq!(game.take_prize(), Some(10000));
    assert_eq!(game.take_prize(), None);
    let copy: StudentCompetition =
        serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(game, copy);
    while game.phase != CompetitionPhase::Finished {
        game.tick(100, &mut rng).unwrap();
    }
    assert_eq!(game.take_prize(), None);
}
