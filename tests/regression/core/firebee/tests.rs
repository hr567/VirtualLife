use virtual_life_core::firebee::*;
use virtual_life_core::rng::ReplayRng;
fn track(t: &FirebeeTrack) -> serde_json::Value {
    serde_json::json!([t.x, t.y, t.frame, t.last_tick, u8::from(t.first)])
}
#[test]
fn original_x86_complete_frame_parity() {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-firebee.json")).unwrap();
    for (case_index, case) in data["cases"].as_array().unwrap().iter().enumerate() {
        let mut game = FirebeeGame::new(1000);
        let mut rng = ReplayRng::new(case["seed"].as_u64().unwrap());
        for (key, value) in case["initial"].as_object().unwrap() {
            match key.as_str() {
                "wave" => game.wave = value.as_u64().unwrap() as u8,
                "playerX" => game.player_x = value.as_i64().unwrap() as i32,
                "rowY" => game.row_y = serde_json::from_value(value.clone()).unwrap(),
                "health" => game.health = serde_json::from_value(value.clone()).unwrap(),
                "playerShots" => game.player_shots = serde_json::from_value(value.clone()).unwrap(),
                "enemyShots" => game.enemy_shots = serde_json::from_value(value.clone()).unwrap(),
                "score" => game.score = value.as_i64().unwrap() as i16,
                _ => panic!("Unknown initial {key}"),
            }
        }
        game.start();
        for (frame_index, frame) in case["frames"].as_array().unwrap().iter().enumerate() {
            game.input(
                frame["left"]
                    .as_bool()
                    .unwrap_or_else(|| frame["left"].as_i64() == Some(1)),
                frame["right"]
                    .as_bool()
                    .unwrap_or_else(|| frame["right"].as_i64() == Some(1)),
                frame["fire"].as_bool().unwrap_or(false),
            );
            game.tick(
                frame["time"].as_u64().unwrap() as u32 - game.clock_ms,
                &mut rng,
            );
            let values = serde_json::json!({"wave":game.wave,"direction":game.direction,"playerState":game.player_state,"playerX":game.player_x,
                "failed":u8::from(game.failed),"finished":u8::from(game.finished),"shotAt":game.shot_at,"descentAt":game.descent_at,"score":game.score,
                "rowY":game.row_y,"health":game.health,"enemyShots":game.enemy_shots,"playerShots":game.player_shots,
                "enemies":game.enemies.iter().map(track).collect::<Vec<_>>(),"explosions":game.explosions.iter().map(track).collect::<Vec<_>>(),"death":track(&game.death),"rngState":rng.state,"rngDraws":rng.draws,
                "drawnEnemies":game.drawn_enemies.iter().map(|enemy|serde_json::json!([enemy.row,enemy.x,enemy.y,enemy.frame])).collect::<Vec<_>>(),
                "drawnEnemyShots":game.drawn_enemy_shots,"drawnPlayerShots":game.drawn_player_shots,"drawnExplosions":game.drawn_explosions.iter().map(track).collect::<Vec<_>>(),"sounds":game.sounds});
            for (field_index, field) in data["fields"].as_array().unwrap().iter().enumerate() {
                let key = field.as_str().unwrap();
                assert_eq!(
                    values[key], frame["after"][field_index],
                    "case {case_index} frame {frame_index} {key}"
                );
            }
        }
    }
    for case in data["rewards"].as_array().unwrap() {
        let mut game = FirebeeGame::new(case["before"].as_i64().unwrap() as i32);
        game.score = case["score"].as_i64().unwrap() as i16;
        game.phase = FirebeePhase::Finished;
        assert_eq!(
            game.final_money(),
            Some(case["after"].as_i64().unwrap() as i32)
        );
        assert_eq!(
            i32::from(game.score.wrapping_mul(11)),
            case["animationDelta"].as_i64().unwrap() as i32
        );
    }
}
#[test]
fn save_resume_help_and_money_settlement() {
    let mut game = FirebeeGame::new(99_999_950);
    assert_eq!(game.final_money(), None);
    game.start();
    let mut rng = ReplayRng::new(1999);
    game.input(false, true, true);
    game.tick(16, &mut rng);
    let mut restored: FirebeeGame =
        serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    let mut rng2 = rng.clone();
    for _ in 0..30 {
        game.tick(16, &mut rng);
        restored.tick(16, &mut rng2);
        assert_eq!(game, restored);
        assert_eq!(rng, rng2);
    }
    assert!(game.show_help());
    let before = game.row_y;
    game.tick(1000, &mut rng);
    assert_eq!(game.row_y, before);
    assert!(game.start());
    game.score = 10;
    game.phase = FirebeePhase::Finished;
    assert_eq!(game.final_money(), Some(99_999_999));
}
