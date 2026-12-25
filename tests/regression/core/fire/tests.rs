use virtual_life_core::fire::*;
use virtual_life_core::rng::ReplayRng;
#[test]
fn fire_frames_match_original_x86_including_decorative_rng() {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-fire.json")).unwrap();
    for (case_index, case) in data["cases"].as_array().unwrap().iter().enumerate() {
        let mut value = serde_json::to_value(FireGame::new(1000)).unwrap();
        for (key, item) in case["initial"].as_object().unwrap() {
            value[key] = item.clone();
        }
        let mut game: FireGame = serde_json::from_value(value).unwrap();
        game.clock_ms = case["start"].as_u64().unwrap() as u32;
        game.start().unwrap();
        let mut rng = ReplayRng::new(case["seed"].as_u64().unwrap());
        for row in case["frames"].as_array().unwrap() {
            if let Some(action) = row["action"].as_str() {
                game.input(
                    serde_json::from_value(serde_json::Value::String(action.into())).unwrap(),
                )
                .unwrap();
            }
            let now = row["time"].as_u64().unwrap() as u32;
            game.tick(now.wrapping_sub(game.clock_ms), &mut rng)
                .unwrap();
            let actual = serde_json::to_value(&game).unwrap();
            for (name, expected) in data["fields"]
                .as_array()
                .unwrap()
                .iter()
                .zip(row["after"].as_array().unwrap())
            {
                let key = name.as_str().unwrap();
                if key == "rngState" {
                    assert_eq!(
                        u64::from(rng.state),
                        expected.as_u64().unwrap(),
                        "case {case_index} at {now}"
                    );
                    continue;
                }
                if key == "rngDraws" {
                    assert_eq!(
                        rng.draws,
                        expected.as_u64().unwrap(),
                        "case {case_index} at {now}"
                    );
                    continue;
                }
                if key == "bonus" {
                    if let Some(bonus) = &game.reward {
                        let fields = [
                            bonus.value,
                            bonus.remaining_delta,
                            bonus.value_last_tick as i32,
                            i32::from(bonus.value_phase),
                            bonus.increment,
                            bonus.increment_last_tick as i32,
                            i32::from(bonus.increment_phase),
                            bonus.step_interval as i32,
                            i32::from(bonus.digit_count),
                        ];
                        assert_eq!(
                            serde_json::to_value(fields).unwrap(),
                            *expected,
                            "case {case_index} at {now} bonus"
                        );
                    } else {
                        assert!(expected.is_null());
                    }
                    continue;
                }
                if key == "tracks" {
                    for (track, expected) in game.tracks.iter().zip(expected.as_array().unwrap()) {
                        assert_eq!(
                            u64::from(track.frame),
                            expected["frame"].as_u64().unwrap(),
                            "case {case_index} at {now} track frame"
                        );
                        assert_eq!(
                            u64::from(track.last_tick),
                            expected["lastTick"].as_u64().unwrap()
                        );
                        assert_eq!(i64::from(track.first), expected["first"].as_i64().unwrap());
                    }
                    continue;
                }
                if let Some(boolean) = actual[key].as_bool() {
                    assert_eq!(
                        i64::from(boolean),
                        expected.as_i64().unwrap(),
                        "case {case_index} at {now}: {key}"
                    );
                } else {
                    assert_eq!(&actual[key], expected, "case {case_index} at {now}: {key}");
                }
            }
        }
    }
}

#[test]
fn alternate_inputs_and_save_resume_keep_result_and_rng() {
    let mut game = FireGame::new(9900);
    game.start().unwrap();
    let mut rng = ReplayRng::new(42);
    game.input(FireInput::Right).unwrap();
    assert_eq!(game.gauge, 0);
    game.input(FireInput::Left).unwrap();
    game.input(FireInput::Left).unwrap();
    assert_eq!(game.gauge, 10);
    game.input(FireInput::Right).unwrap();
    assert_eq!(game.gauge, 20);
    for index in 0..120 {
        game.input(if index % 2 == 0 {
            FireInput::Left
        } else {
            FireInput::Right
        })
        .unwrap();
        game.tick(16, &mut rng).unwrap();
    }
    assert_ne!(game.win_stage, 0);
    let mut copy: FireGame = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    let mut copy_rng = rng.clone();
    for _ in 0..1200 {
        game.tick(16, &mut rng).unwrap();
        copy.tick(16, &mut copy_rng).unwrap();
        if game.phase == FirePhase::Finished {
            break;
        }
    }
    assert_eq!(game, copy);
    assert_eq!(rng, copy_rng);
    assert_eq!(game.final_charm().unwrap(), 9999);
}
