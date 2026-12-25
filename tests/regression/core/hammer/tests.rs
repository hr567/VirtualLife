use super::*;

#[test]
fn hammer_target_frames_and_rng_match_original_x86() {
    let vectors: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-hammer.json")).unwrap();
    for case in vectors["sequences"].as_array().unwrap() {
        let mut target = HammerTarget::new(0, 0);
        let mut rng = ReplayRng::new(case["seed"].as_u64().unwrap());
        for tick in case["ticks"].as_array().unwrap() {
            target.tick(tick["time"].as_u64().unwrap() as u32, &mut rng);
            let observed = serde_json::to_value(&target).unwrap();
            for field in ["kind", "phase", "hits", "frame", "lastTick", "spriteY"] {
                assert_eq!(
                    observed[field], tick[field],
                    "seed {} time {} field {field}",
                    case["seed"], tick["time"]
                );
            }
            assert_eq!(u64::from(rng.state), tick["rngState"].as_u64().unwrap());
        }
    }
}

#[test]
fn hammer_hits_match_original_x86_for_all_target_types() {
    let vectors: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-hammer.json")).unwrap();
    for case in vectors["hits"].as_array().unwrap() {
        let mut target = HammerTarget::new(100, 100);
        target.kind = case["kind"].as_i64().unwrap() as i32;
        target.phase = case["phase"].as_i64().unwrap() as i32;
        target.hits = case["hits"].as_i64().unwrap() as i32;
        let x = case["x"].as_i64().unwrap() as i32;
        let y = case["y"].as_i64().unwrap() as i32;
        assert_eq!(
            target.hit([x, y, x + 35, y + 17], 100),
            case["score"].as_i64().unwrap() as i32
        );
        let observed = serde_json::to_value(target).unwrap();
        for field in ["kind", "phase", "hits", "frame", "lastTick", "spriteY"] {
            assert_eq!(
                observed[field], case["after"][field],
                "case {case} field {field}"
            );
        }
    }
}

#[test]
fn hammer_deadline_save_resume_failure_and_reward_thresholds() {
    let mut game = HammerGame::new();
    let mut rng = ReplayRng::new(42);
    game.tick(1200, &mut rng).unwrap();
    assert_eq!(rng.draws, 0);
    game.start().unwrap();
    game.tick(45_500, &mut rng).unwrap();
    assert_eq!(game.phase, HammerPhase::Playing);
    let mut restored: HammerGame =
        serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    let mut restored_rng = rng.clone();
    for _ in 0..35 {
        game.tick(31, &mut rng).unwrap_or(());
        restored.tick(31, &mut restored_rng).unwrap_or(());
    }
    assert_eq!(game, restored);
    assert_eq!(rng, restored_rng);
    assert_eq!(game.phase, HammerPhase::Finished);
    assert_eq!(game.final_morality(1000).unwrap(), 1000);
    for (score, expected) in [
        (79, 1000),
        (80, 1030),
        (119, 1030),
        (120, 1050),
        (149, 1050),
        (150, 1100),
    ] {
        game.score = score;
        assert_eq!(game.final_morality(1000).unwrap(), expected);
    }
}

#[test]
fn hammer_rewards_match_original_x86() {
    let vectors: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-hammer.json")).unwrap();
    for case in vectors["rewards"].as_array().unwrap() {
        let mut game = HammerGame::new();
        game.phase = HammerPhase::Reward;
        game.score = case["score"].as_i64().unwrap() as i32;
        assert_eq!(
            game.final_morality(case["before"].as_i64().unwrap() as i16)
                .unwrap(),
            case["after"].as_i64().unwrap() as i16,
            "{case}"
        );
    }
}

#[test]
fn hammer_sound_calls_include_each_exposed_miss_armour_hit_and_spawn() {
    let mut game = HammerGame::new();
    game.start().unwrap();
    game.targets[0].phase = 2;
    game.targets[0].kind = 1;
    game.targets[1].phase = 2;
    game.targets[1].kind = 0;
    for hit in 1..=3 {
        let score = game.strike_index(0).unwrap();
        assert_eq!(score, if hit == 3 { 5 } else { 0 });
        assert_eq!(
            game.sound_events,
            [(0, if hit == 3 { 2 } else { 3 }), (1, 3)]
        );
        assert_eq!(game.sound_sequence, hit);
    }
    game.targets[1].kind = 2;
    game.strike_index(1).unwrap();
    assert_eq!(game.sound_events, [(1, 6)]);
    let seed = (0..10000)
        .find(|seed| {
            let mut rng = ReplayRng::new(*seed);
            rng.next_rand().is_multiple_of(100) && (1..=6).contains(&(rng.next_rand() % 10))
        })
        .unwrap();
    let mut spawned = HammerGame::new();
    spawned.start().unwrap();
    spawned.tick(1000, &mut ReplayRng::new(seed)).unwrap();
    assert_eq!(spawned.sound_events.first(), Some(&(0, 1)));
}
