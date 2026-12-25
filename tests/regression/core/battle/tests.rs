use virtual_life_core::battle::*;
use virtual_life_core::rng::ReplayRng;
fn rules() -> BattleRules {
    serde_json::from_value(
        serde_json::from_str::<serde_json::Value>(include_str!(
            "../../../../framework/data/catalog/rules.json"
        ))
        .unwrap()["battle"]
            .clone(),
    )
    .unwrap()
}
fn compare(game: &BattleGame, rng: &ReplayRng, expected: &serde_json::Value, fields: &[&str]) {
    let value = serde_json::to_value(game).unwrap();
    for &field in fields {
        assert_eq!(
            value[field], expected[field],
            "{field}; enemy {}",
            game.enemy
        );
    }
    assert_eq!(u64::from(rng.state), expected["rngState"].as_u64().unwrap());
    assert_eq!(rng.draws, expected["rngDraws"].as_u64().unwrap());
}
#[test]
fn numeric_battle_matches_original_x86() {
    let rules = rules();
    let all: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-battle.json")).unwrap();
    for case in all["initial"].as_array().unwrap() {
        let mut rng = ReplayRng::new(case["seed"].as_u64().unwrap());
        let mut game = BattleGame::new(
            serde_json::from_value(case["input"].clone()).unwrap(),
            serde_json::from_value(case["persistent"].clone()).unwrap(),
            &rules,
            &mut rng,
        )
        .unwrap();
        compare(
            &game,
            &rng,
            &case["initial"],
            &[
                "enemy",
                "background",
                "playerClass",
                "hp",
                "maxHp",
                "enemyHp",
                "enemyMaxHp",
                "experience",
                "cardCapacity",
                "cardCount",
                "playerCooldown",
                "enemyCooldown",
                "playerTenths",
                "enemyTenths",
                "playerSeconds",
                "enemySeconds",
                "remaining",
                "attackRepeats",
            ],
        );
        game.refill(&mut rng);
        assert_eq!(
            serde_json::to_value(&game.cards[..game.card_count]).unwrap(),
            case["cards"]
        );
        assert_eq!(u64::from(rng.state), case["rngState"].as_u64().unwrap());
        assert_eq!(rng.draws, case["rngDraws"].as_u64().unwrap());
    }
    for case in all["combos"].as_array().unwrap() {
        let mut rng = ReplayRng::new(case["seed"].as_u64().unwrap());
        let mut game = BattleGame::new(
            serde_json::from_value(case["input"].clone()).unwrap(),
            BattlePersistent::new(&rules),
            &rules,
            &mut rng,
        )
        .unwrap();
        game.cards = serde_json::from_value(case["cards"].clone()).unwrap();
        game.selected = serde_json::from_value(case["selected"].clone()).unwrap();
        for (name, commit) in [("preview", false), ("committed", true)] {
            game.calculate_player(commit);
            compare(
                &game,
                &rng,
                &case[name],
                &[
                    "attackPower",
                    "defensePower",
                    "bankPlayerAttack",
                    "bankPlayerDefense",
                    "reflection",
                ],
            );
        }
        game.calculate_enemy(&mut rng);
        compare(
            &game,
            &rng,
            &case["enemy"],
            &[
                "enemyAttack",
                "enemyDefense",
                "bankEnemyAttack",
                "bankEnemyDefense",
            ],
        );
    }
    for case in all["damage"].as_array().unwrap() {
        let inp: BattleInput = serde_json::from_value(all["initial"][0]["input"].clone()).unwrap();
        let mut rng = ReplayRng::new(42);
        let mut game =
            BattleGame::new(inp, BattlePersistent::new(&rules), &rules, &mut rng).unwrap();
        game.hp = case["hp"].as_i64().unwrap() as i16;
        game.enemy_hp = case["enemyHp"].as_i64().unwrap() as i16;
        game.input.invulnerable = case["invulnerable"].as_bool().unwrap();
        let bank: Vec<i16> = serde_json::from_value(case["bank"].clone()).unwrap();
        game.bank_player_attack = bank[0];
        game.bank_player_defense = bank[1];
        game.bank_enemy_attack = bank[2];
        game.bank_enemy_defense = bank[3];
        game.damage_player();
        game.damage_enemy();
        let value = serde_json::to_value(&game).unwrap();
        for field in [
            "hp",
            "enemyHp",
            "playerDamage",
            "enemyDamage",
            "bankPlayerAttack",
            "bankPlayerDefense",
            "bankEnemyAttack",
            "bankEnemyDefense",
        ] {
            assert_eq!(value[field], case["after"][field], "damage {field}");
        }
        assert_eq!(game.won, case["won"].as_bool().unwrap());
        assert_eq!(game.lost, case["lost"].as_bool().unwrap());
    }
}
#[test]
fn battle_loop_matches_original_x86_frames() {
    let rules = rules();
    let all: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-battle.json")).unwrap();
    for (case_index, case) in all["sequences"].as_array().unwrap().iter().enumerate() {
        let mut rng = ReplayRng::new(case["seed"].as_u64().unwrap());
        let mut game = BattleGame::new(
            serde_json::from_value(case["input"].clone()).unwrap(),
            serde_json::from_value(case["persistent"].clone()).unwrap(),
            &rules,
            &mut rng,
        )
        .unwrap();
        game.help = false;
        game.phase = BattlePhase::Intro;
        game.start().unwrap();
        game.rules.rendering = serde_json::Value::Null;
        let mut expected_tracks = serde_json::Map::new();
        for frame in case["frames"].as_array().unwrap() {
            let time = frame["time"].as_u64().unwrap() as u32;
            game.pending_select = frame["select"].as_u64().map(|v| v as usize);
            game.pending_attack = frame["attack"].as_bool().unwrap();
            game.tick(time - game.clock_ms, &mut rng);
            let actual = serde_json::to_value(&game).unwrap();
            let mut expected = if frame["after"].is_array() {
                serde_json::Value::Object(
                    all["frameFields"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .zip(frame["after"].as_array().unwrap())
                        .map(|(name, value)| (name.as_str().unwrap().to_string(), value.clone()))
                        .collect(),
                )
            } else {
                frame["after"].clone()
            };
            if expected["tracks"].is_array() {
                for change in expected["tracks"].as_array().unwrap() {
                    expected_tracks.insert(
                        all["trackNames"][change[0].as_u64().unwrap() as usize]
                            .as_str()
                            .unwrap()
                            .into(),
                        change[1].clone(),
                    );
                }
                expected["tracks"] = serde_json::Value::Object(expected_tracks.clone());
                for layer in expected["layers"].as_array_mut().unwrap() {
                    layer[0] = all["trackNames"][layer[0].as_u64().unwrap() as usize].clone();
                }
            }
            for (name, value) in expected.as_object().unwrap() {
                if ["cards", "tracks", "layers", "rngState", "rngDraws"].contains(&name.as_str()) {
                    continue;
                }
                let expected = if actual[name].is_boolean() && value.is_number() {
                    serde_json::json!(value.as_i64().unwrap() != 0)
                } else {
                    value.clone()
                };
                assert_eq!(
                    actual[name], expected,
                    "case {case_index}, time {time}, {name}"
                );
            }
            assert_eq!(
                serde_json::to_value(&game.cards[..game.card_count]).unwrap(),
                expected["cards"],
                "case {case_index}, time {time}, cards"
            );
            assert_eq!(
                u64::from(rng.state),
                expected["rngState"].as_u64().unwrap(),
                "case {case_index}, time {time}, RNG state"
            );
            assert_eq!(
                rng.draws,
                expected["rngDraws"].as_u64().unwrap(),
                "case {case_index}, time {time}, RNG draws"
            );
            for (name, track) in expected["tracks"].as_object().unwrap() {
                let t = &game.tracks[name];
                assert_eq!(
                    serde_json::json!([t.frame, t.last_tick, i32::from(t.initial_frame), t.x, t.y]),
                    *track,
                    "case {case_index}, time {time}, track {name}"
                );
            }
            let names: Vec<serde_json::Value> = game
                .layers
                .iter()
                .map(|layer| {
                    let name = game
                        .tracks
                        .iter()
                        .find(|(_, track)| {
                            track.resource == layer.resource
                                && track.x == layer.x
                                && track.y == layer.y
                        })
                        .map(|(name, _)| name.clone())
                        .unwrap_or_else(|| "moved".into());
                    serde_json::json!([name, layer.frame, layer.x, layer.y])
                })
                .collect();
            // Two native tracks can share an identical resource; compare
            // actual resource/frame/position instead of arbitrary map keys.
            let wanted: Vec<serde_json::Value> = expected["layers"]
                .as_array()
                .unwrap()
                .iter()
                .map(|entry| {
                    serde_json::json!([
                        game.tracks[entry[0].as_str().unwrap()].resource,
                        entry[1],
                        entry[2],
                        entry[3]
                    ])
                })
                .collect();
            let got: Vec<serde_json::Value> = game
                .layers
                .iter()
                .map(|layer| serde_json::json!([layer.resource, layer.frame, layer.x, layer.y]))
                .collect();
            assert_eq!(
                got, wanted,
                "case {case_index}, time {time}, layers {names:?}"
            );
        }
        if case["finished"].as_bool().unwrap() {
            assert!(
                matches!(game.phase, BattlePhase::Reward | BattlePhase::Finished),
                "case {case_index} did not end"
            );
            assert_eq!(
                i64::from(game.money),
                case["settled"]["money"].as_i64().unwrap()
            );
            assert_eq!(
                i64::from(game.experience),
                case["settled"]["experience"].as_i64().unwrap()
            );
        }
    }
}
#[test]
fn battle_entry_and_restore_preserve_native_boundaries() {
    let rules = rules();
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-battle.json")).unwrap();
    let input: BattleInput =
        serde_json::from_value(fixture["initial"][0]["input"].clone()).unwrap();
    let mut empty = input.clone();
    empty.hp = 0;
    empty.mission_kind = 2;
    empty.mission_target = 3;
    let persistent = BattlePersistent::new(&rules);
    let mut rng = ReplayRng::new(42);
    let before = rng.clone();
    let game = BattleGame::new(empty, persistent.clone(), &rules, &mut rng).unwrap();
    assert_eq!(game.return_code, Some(2));
    assert_eq!(game.persistent, persistent);
    assert_eq!(rng, before);
    assert!(!game.mission_started);
    assert_eq!(game.money, input.money);
    let mut game = BattleGame::new(input, persistent, &rules, &mut rng).unwrap();
    for i in 0..26 {
        game.tick(16, &mut rng);
        assert!(game.show_opening);
        assert_eq!(game.opening_left_x, (-412 + (i + 1) * 16).min(0));
    }
    assert_eq!(game.phase, BattlePhase::Intro);
    assert!(game.help);
    for _ in 0..9 {
        game.start().unwrap();
    }
    assert!(!game.help);
    game.start().unwrap();
    assert_eq!(game.phase, BattlePhase::Playing);
    for _ in 0..200 {
        if !game.dealing && !game.player_attacking && game.card_count > 0 && !game.selected[0] {
            game.pending_select = Some(0);
        }
        game.pending_attack = true;
        game.tick(100, &mut rng);
        if game.player_attacking && game.attack_phase == 2 {
            break;
        }
    }
    assert!(game.player_attacking);
    let mut restored: BattleGame =
        serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    let mut restored_rng = rng.clone();
    for _ in 0..300 {
        game.tick(71, &mut rng);
        restored.tick(71, &mut restored_rng);
        assert_eq!(game, restored);
        assert_eq!(rng, restored_rng);
    }
}
