use serde_json::Value;
use virtual_life_core::final_battle::*;
use virtual_life_core::rng::ReplayRng;
fn rules() -> FinalBattleRules {
    let value: Value = serde_json::from_str(include_str!(
        "../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    serde_json::from_value(value["finalBattle"].clone()).unwrap()
}
fn vectors() -> Value {
    serde_json::from_str(include_str!("../../../fixtures/original-final-battle.json")).unwrap()
}
fn basic(rules: &FinalBattleRules) -> FinalBattleGame {
    FinalBattleGame::new(
        FinalBattleInput {
            sex: 0,
            career: -1,
            life_level: 1,
            equipped_count: 0,
            valuation: [0; 14],
        },
        rules,
    )
    .unwrap()
}
fn cards(value: &Value) -> Vec<FinalCard> {
    value
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(index, card)| FinalCard {
            kind: card["kind"].as_u64().unwrap() as u8,
            attack: card["attack"].as_i64().unwrap() as i32,
            defense: card["defense"].as_i64().unwrap() as i32,
            selected: card["selected"].as_bool().unwrap(),
            x: card["x"].as_i64().unwrap_or(29 + 65 * index as i64) as i16,
        })
        .collect()
}
#[test]
fn initialization_combinations_and_ten_items_match_original_x86() {
    let rules = rules();
    let vectors = vectors();
    for row in vectors["initialization"].as_array().unwrap() {
        let game = FinalBattleGame::new(
            FinalBattleInput {
                sex: 0,
                career: row["career"].as_i64().unwrap() as i16,
                life_level: row["lifeLevel"].as_i64().unwrap() as i16,
                equipped_count: row["equippedCount"].as_i64().unwrap() as i16,
                valuation: [0; 14],
            },
            &rules,
        )
        .unwrap();
        assert_eq!(i64::from(game.hp), row["hp"].as_i64().unwrap());
        assert_eq!(i64::from(game.power), row["power"].as_i64().unwrap());
    }
    for row in vectors["combinations"].as_array().unwrap() {
        let mut game = basic(&rules);
        game.cards = cards(&row["cards"]);
        game.power = row["power"].as_i64().unwrap() as i16;
        game.shield = row["shield"].as_u64().unwrap() as u8;
        game.recompute_power(&rules);
        assert_eq!(i64::from(game.attack), row["attack"].as_i64().unwrap());
        assert_eq!(i64::from(game.defense), row["defense"].as_i64().unwrap());
        assert_eq!(u64::from(game.shield), row["afterShield"].as_u64().unwrap());
    }
    for row in vectors["items"].as_array().unwrap() {
        let mut game = basic(&rules);
        game.cards = cards(&row["cards"]);
        let used = game.apply_item(row["item"].as_u64().unwrap() as u8);
        assert_eq!(used, row["used"].as_bool().unwrap());
        assert_eq!(
            game.selection_changed,
            row["selectionChanged"].as_bool().unwrap()
        );
        assert_eq!(serde_json::to_value(&game.cards).unwrap(), row["after"]);
    }
}
#[test]
fn final_item_scroll_preserves_the_slot_and_the_stored_effect() {
    let rules = rules();
    let mut game = basic(&rules);
    game.phase = FinalBattlePhase::Playing;
    game.items = [vec![0, 1], vec![9; 15]].concat();
    game.hp = 1_000;
    game.displayed_hp = 1_000;
    game.clock_ms = 9_301;
    let mut rng = ReplayRng::new(42);
    let item_hud = |game: &FinalBattleGame| {
        game.drawn_combat
            .as_ref()
            .unwrap()
            .item_hud
            .clone()
            .unwrap()
    };

    game.action("selectItem", Some(0), &rules).unwrap();
    game.tick(1, &rules, &mut rng).unwrap();
    assert_eq!(
        item_hud(&game),
        FinalItemDraws {
            arrows: [None, Some(0)],
            preview: None
        }
    );
    assert_eq!((game.selected_item, game.active_item), (Some(0), 0));

    game.action("scrollRight", None, &rules).unwrap();
    assert_eq!(game.item_scroll, 0);
    game.tick(115, &rules, &mut rng).unwrap();
    assert_eq!(
        item_hud(&game),
        FinalItemDraws {
            arrows: [None, Some(1)],
            preview: Some(1)
        }
    );
    assert_eq!(
        (game.item_scroll, game.selected_item, game.active_item),
        (1, Some(1), 0)
    );

    game.action("useItem", None, &rules).unwrap();
    game.tick(1, &rules, &mut rng).unwrap();
    assert_eq!(
        item_hud(&game),
        FinalItemDraws {
            arrows: [Some(0), None],
            preview: Some(1)
        }
    );
    assert_eq!(
        (game.item_scroll, game.selected_item, game.active_item),
        (0, None, 0)
    );
    assert_eq!(game.items, [vec![0], vec![9; 15]].concat());

    game.tick(1, &rules, &mut rng).unwrap();
    assert_eq!(
        item_hud(&game),
        FinalItemDraws {
            arrows: [None, None],
            preview: None
        }
    );
    assert_eq!(game.combat_state, 1);
}

#[test]
fn combat_loop_matches_original_x86_frames_and_rng() {
    let rules = rules();
    let vectors = vectors();
    for (case, row) in vectors["sequences"].as_array().unwrap().iter().enumerate() {
        // Native samples above 32 items record the aliasing defect.
        if row["initial"]["items"]
            .as_array()
            .is_some_and(|items| items.len() > 32)
        {
            continue;
        }
        let mut game = basic(&rules);
        game.phase = FinalBattlePhase::Playing;
        game.hp = 30000;
        game.displayed_hp = 30000;
        game.power = 20;
        let mut value = serde_json::to_value(&game).unwrap();
        for (key, initial) in row["initial"].as_object().unwrap() {
            value[key] = initial.clone();
        }
        game = serde_json::from_value(value).unwrap();
        let mut rng = ReplayRng::new(row["seed"].as_u64().unwrap());
        let frames = row["frames"].as_array().unwrap();
        for (frame, input) in frames.iter().enumerate() {
            if let Some(action) = input["action"].as_str() {
                game.action(action, input["index"].as_u64().map(|n| n as usize), &rules)
                    .unwrap_or_else(|error| panic!("case {case} frame {frame}: {error}"));
            }
            game.tick(
                input["elapsedMs"].as_u64().unwrap() as u32,
                &rules,
                &mut rng,
            )
            .unwrap();
            let actual = serde_json::to_value(&game).unwrap();
            for (key, expected) in input["after"].as_object().unwrap() {
                if key == "rngState" {
                    assert_eq!(
                        u64::from(rng.state),
                        expected.as_u64().unwrap(),
                        "case {case} frame {frame} rng"
                    );
                } else if key == "rngDraws" {
                    assert_eq!(
                        rng.draws,
                        expected.as_u64().unwrap(),
                        "case {case} frame {frame} draws"
                    );
                } else {
                    assert_eq!(
                        &actual[key], expected,
                        "case {case} frame {frame} field {key}"
                    );
                }
            }
            if let Some(previous) = frame.checked_sub(1).map(|index| &frames[index]["after"]) {
                let read = |key: &str| previous[key].as_i64().unwrap();
                let delta = read("hpDelta");
                let expected = serde_json::json!({
                    "playerHp": read("displayedHp"),
                    "enemyHp": read("displayedEnemyHp"),
                    "playerDelta": (read("hpTextY") > 300 && delta != 0).then_some(delta),
                    "enemyDamage": (read("enemyTextY") > 0).then(|| read("enemyHpDelta")),
                });
                assert_eq!(
                    actual["drawnCombat"]["health"], expected,
                    "case {case} frame {frame} health draw"
                );
            }
        }
    }
}
