use virtual_life_core::gas::*;
use virtual_life_core::rng::ReplayRng;
#[test]
fn gas_game_frames_match_original_x86() {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-gas.json")).unwrap();
    for sequence in data["sequences"].as_array().unwrap() {
        let mut game = GasGame::new(1000);
        game.start().unwrap();
        let mut rng = ReplayRng::new(sequence["seed"].as_u64().unwrap());
        for (index, row) in sequence["frames"].as_array().unwrap().iter().enumerate() {
            if row["fire"] == true {
                game.throw().unwrap();
            }
            game.tick(row["elapsedMs"].as_u64().unwrap() as u32, &mut rng)
                .unwrap();
            let value = serde_json::to_value(&game).unwrap();
            let expected = &row["after"];
            for key in [
                "attempts",
                "successes",
                "results",
                "targetState",
                "targetSpeed",
                "playerState",
                "countdown",
                "statePending",
            ] {
                assert_eq!(
                    value[key], expected[key],
                    "{} frame {index} {key}",
                    sequence["name"]
                );
            }
            for key in ["targets", "animations"] {
                for (actual, expected) in value[key]
                    .as_array()
                    .unwrap()
                    .iter()
                    .zip(expected[key].as_array().unwrap())
                {
                    for (field, expected) in expected.as_object().unwrap() {
                        assert_eq!(
                            &actual[field], expected,
                            "{} frame {index} {} {field}",
                            sequence["name"], actual["resource"]
                        );
                    }
                }
            }
            assert_eq!(
                rng.draws,
                expected["draws"].as_u64().unwrap(),
                "{} frame {index} rng draws",
                sequence["name"]
            );
            assert_eq!(u64::from(rng.state), expected["rngState"].as_u64().unwrap());
        }
    }
    for case in data["rewards"].as_array().unwrap() {
        let mut game = GasGame::new(case["before"].as_i64().unwrap() as i16);
        game.successes = case["successes"].as_u64().unwrap() as usize;
        game.phase = GasPhase::Finished;
        assert_eq!(
            i64::from(game.final_stamina(game.starting_stamina).unwrap()),
            case["after"].as_i64().unwrap()
        );
    }
}

#[test]
fn gas_game_result_animations_and_reward_resume_without_extra_game_rng() {
    for successes in [0, 1, 2, 3] {
        let mut game = GasGame::new(9900);
        game.successes = successes;
        game.results = std::array::from_fn(|index| index < successes);
        game.attempts = 3;
        game.phase = GasPhase::Playing;
        game.ending_pending = true;
        let mut rng = ReplayRng::new(42);
        game.tick(16, &mut rng).unwrap();
        let mut copy: GasGame =
            serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        let mut copy_rng = rng.clone();
        for _ in 0..2000 {
            if game.phase == GasPhase::Finished {
                break;
            }
            game.tick(17, &mut rng).unwrap();
            copy.tick(17, &mut copy_rng).unwrap();
            assert_eq!(game, copy);
            assert_eq!(rng, copy_rng);
        }
        assert_eq!(game.phase, GasPhase::Finished);
        assert_eq!(
            game.final_stamina(9900).unwrap(),
            if successes == 0 { 9900 } else { 9999 }
        );
        if successes == 0 {
            assert_eq!(rng.draws, 0);
        } else {
            assert!(rng.draws > 0);
        }
    }
}
