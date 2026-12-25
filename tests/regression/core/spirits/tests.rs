use super::*;
#[test]
fn spirits_match_original_x86_placement_digit_frames_and_numeric_results() {
    let vectors: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-spirits.json")).unwrap();
    let maps: serde_json::Value =
        serde_json::from_str(include_str!("../../../../framework/data/catalog/maps.json")).unwrap();
    for case in vectors["placement"].as_array().unwrap() {
        let map = maps["maps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|map| map["id"] == case["map"])
            .unwrap();
        let pool: Vec<Coordinate> = serde_json::from_value(map["coordinateIndex"].clone()).unwrap();
        let player: Coordinate = serde_json::from_value(map["start"].clone()).unwrap();
        let mut rng = ReplayRng::new(case["seed"].as_u64().unwrap());
        let mut spirits = Spirits::initialize(&pool, &player, &mut rng).unwrap();
        assert_eq!(
            serde_json::to_value(&spirits.positions).unwrap(),
            case["initial"]
        );
        assert_eq!(rng.draws, case["draws"].as_u64().unwrap());
        assert_eq!(u64::from(rng.state), case["rngState"].as_u64().unwrap());
        for respawn in case["respawns"].as_array().unwrap() {
            spirits
                .reposition(
                    respawn["index"].as_u64().unwrap() as usize,
                    &pool,
                    &player,
                    &mut rng,
                )
                .unwrap();
            assert_eq!(
                serde_json::to_value(&spirits.positions).unwrap(),
                respawn["positions"]
            );
            assert_eq!(rng.draws, respawn["draws"].as_u64().unwrap());
            assert_eq!(u64::from(rng.state), respawn["rngState"].as_u64().unwrap());
        }
    }
    for case in vectors["digits"].as_array().unwrap() {
        let mut digit = SpiritDigit::new(
            3,
            case["interval"].as_u64().unwrap() as u32,
            case["count"].as_i64().unwrap() as i32,
        );
        for frame in case["frames"].as_array().unwrap() {
            digit.tick(frame["time"].as_u64().unwrap() as u32);
            assert_eq!(i64::from(digit.value), frame["value"].as_i64().unwrap());
            assert_eq!(
                u64::from(digit.last_tick),
                frame["lastTick"].as_u64().unwrap()
            );
            assert_eq!(
                digit.initial_frame,
                frame["initialFrame"].as_bool().unwrap()
            );
        }
    }
    for case in vectors["rewards"].as_array().unwrap() {
        let spirit = case["spirit"].as_u64().unwrap() as usize;
        let attribute = case["attribute"].as_u64().unwrap() as usize;
        let mut game = SpiritLottery::new(
            spirit,
            case["positive"].as_bool().unwrap(),
            &mut ReplayRng::new(1),
        )
        .unwrap();
        game.phase = SpiritLotteryPhase::Finished;
        game.attribute.value = attribute as i32;
        for (digit, value) in game
            .digits
            .iter_mut()
            .zip(case["digits"].as_array().unwrap())
        {
            digit.value = value.as_i64().unwrap() as i32;
        }
        let address = if spirit == 2 {
            0x4b648a
        } else {
            [0x4b6492, 0x4b6490, 0x4b6494, 0x4b648e][attribute]
        };
        let mut player = LegacyPlayer::initialize();
        let before = case["before"].as_i64().unwrap();
        if spirit == 2 {
            player.set_i32(address, before as i32).unwrap();
        } else {
            player.set_i16(address, before as i16).unwrap();
        }
        game.apply(&mut player).unwrap();
        let actual = if spirit == 2 {
            i64::from(player.i32(address).unwrap())
        } else {
            i64::from(player.i16(address).unwrap())
        };
        assert_eq!(actual, case["after"].as_i64().unwrap(), "{case}");
    }
}
#[test]
fn spirit_placement_and_expiry_reject_occupied_tiles_and_preserve_draws() {
    let pool = (0..8)
        .map(|column| Coordinate { row: 1, column })
        .collect::<Vec<_>>();
    let player = pool[0].clone();
    let mut rng = ReplayRng::new(42);
    let mut spirits = Spirits::initialize(&pool, &player, &mut rng).unwrap();
    assert_eq!(
        spirits
            .positions
            .iter()
            .map(|point| point.column)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        5
    );
    assert!(spirits.positions.iter().all(|point| point != &player));
    let encounter = spirits.positions[2].clone();
    spirits.attach(2, 10, &pool, &encounter, &mut rng).unwrap();
    assert_eq!(spirits.expires_turn, 20);
    let draws = rng.draws;
    assert_eq!(
        spirits.expire(19, &pool, &encounter, &mut rng).unwrap(),
        None
    );
    assert_eq!(rng.draws, draws);
    assert_eq!(
        spirits.expire(20, &pool, &encounter, &mut rng).unwrap(),
        Some(2)
    );
    assert_ne!(spirits.positions[2], encounter);
}
#[test]
fn spirit_slots_save_and_resume_keep_the_next_gameplay_random_value() {
    for spirit in 2..=4 {
        let mut rng = ReplayRng::new(7);
        let mut game = SpiritLottery::new(spirit, true, &mut rng).unwrap();
        assert_eq!(rng.draws, 4);
        for _ in 0..20 {
            game.tick(17, &mut rng).unwrap();
        }
        game.request_stop().unwrap();
        assert_eq!(rng.draws, 4);
        let mut restored: SpiritLottery =
            serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        let mut restored_rng = rng.clone();
        for _ in 0..5000 {
            if game.phase == SpiritLotteryPhase::Finished {
                break;
            }
            game.tick(17, &mut rng).unwrap();
            restored.tick(17, &mut restored_rng).unwrap();
        }
        assert_eq!(game, restored);
        assert_eq!(game.phase, SpiritLotteryPhase::Finished);
        assert_eq!(rng.draws, 5);
        assert_eq!(rng.next_rand(), restored_rng.next_rand());
        if spirit != 2 {
            assert!(
                (game.leading_range[0]..=game.leading_range[1]).contains(&game.digits[1].value)
            );
        }
    }
}
