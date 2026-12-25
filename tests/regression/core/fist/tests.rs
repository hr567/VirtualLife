use super::*;
#[test]
fn fist_frames_match_original_x86() {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-fist.json")).unwrap();
    for (index, sequence) in data["sequences"].as_array().unwrap().iter().enumerate() {
        let mut value = serde_json::to_value(FistGame::new(1000)).unwrap();
        for (key, item) in sequence["initial"].as_object().unwrap() {
            value[key] = item.clone();
        }
        let mut game: FistGame = serde_json::from_value(value).unwrap();
        game.start().unwrap();
        let mut rng = ReplayRng::new(42);
        for row in sequence["frames"].as_array().unwrap() {
            game.input(
                row["left"]
                    .as_bool()
                    .unwrap_or_else(|| row["left"].as_i64().unwrap_or(0) != 0),
                row["right"]
                    .as_bool()
                    .unwrap_or_else(|| row["right"].as_i64().unwrap_or(0) != 0),
                row["fire"]
                    .as_bool()
                    .unwrap_or_else(|| row["fire"].as_i64().unwrap_or(0) != 0),
            );
            let now = row["time"].as_u64().unwrap() as u32;
            game.tick(now.wrapping_sub(game.clock_ms), &mut rng)
                .unwrap();
            let actual = serde_json::to_value(&game).unwrap();
            for (key, expected) in row["after"].as_object().unwrap() {
                assert_eq!(
                    &actual[key], expected,
                    "sequence {index}, time {now}, {key}"
                );
            }
            assert_eq!(rng.draws, 0);
        }
    }
}

#[test]
fn save_resume_preserves_inputs_and_reward_rng() {
    let mut game = FistGame::new(9876);
    game.phase = FistPhase::Won;
    game.score = 40;
    game.win_frame = 9;
    let mut rng = ReplayRng::new(1999);
    game.tick(101, &mut rng).unwrap();
    assert_eq!(game.phase, FistPhase::Reward);
    let mut copy: FistGame = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    let mut copy_rng = rng.clone();
    for _ in 0..1000 {
        game.tick(16, &mut rng).unwrap();
        copy.tick(16, &mut copy_rng).unwrap();
        if game.phase == FistPhase::Finished {
            break;
        }
    }
    assert_eq!(game, copy);
    assert_eq!(rng, copy_rng);
    assert_eq!(game.final_morality(9876).unwrap(), 9999);
}

#[test]
fn loss_waits_through_original_drop_shake_and_final_pause() {
    let mut game = FistGame::new(1000);
    game.start().unwrap();
    game.remaining_seconds = 1;
    let mut rng = ReplayRng::new(1);
    game.tick(1000, &mut rng).unwrap();
    assert_eq!(game.phase, FistPhase::ResultPause);
    game.tick(1000, &mut rng).unwrap();
    assert_eq!(game.phase, FistPhase::Lost);
    for _ in 0..16 {
        game.tick(10, &mut rng).unwrap();
    }
    assert_eq!(game.phase, FistPhase::LostShake);
    assert_eq!(game.loss_y, 201);
    for _ in loss_shake_frames() {
        game.tick(16, &mut rng).unwrap();
    }
    assert_eq!(game.phase, FistPhase::LostWait);
    game.tick(1000, &mut rng).unwrap();
    assert_eq!(game.phase, FistPhase::Finished);
    assert_eq!(game.final_morality(1000).unwrap(), 1000);
}

#[test]
fn reward_percentages_and_clamps_match_original_x86() {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-fist.json")).unwrap();
    for row in data["rewards"].as_array().unwrap() {
        let before = row["before"].as_i64().unwrap() as i16;
        let mut game = FistGame::new(before);
        game.phase = FistPhase::Finished;
        game.score = row["score"].as_i64().unwrap() as i32;
        assert_eq!(
            i64::from(game.reward_delta(before)),
            row["delta"].as_i64().unwrap()
        );
        assert_eq!(
            i64::from(game.final_morality(before).unwrap()),
            row["after"].as_i64().unwrap()
        );
    }
}
