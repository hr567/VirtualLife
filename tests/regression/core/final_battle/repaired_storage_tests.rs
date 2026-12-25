use super::*;
fn rules() -> FinalBattleRules {
    let catalog: Value = serde_json::from_str(include_str!(
        "../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    serde_json::from_value(catalog["finalBattle"].clone()).unwrap()
}
#[test]
fn every_reward_card_survives_flags_use_sale_and_scrolling() {
    let rules = rules();
    for count in [32, 33, 36, 37, 64] {
        let mut valuation = [0; 14];
        valuation[12] = count;
        let mut game = FinalBattleGame::new(
            FinalBattleInput {
                sex: 0,
                career: -1,
                life_level: 1,
                equipped_count: 0,
                valuation,
            },
            &rules,
        )
        .unwrap();
        game.intro_step = 5;
        game.intro_duration_ms = 0;
        let mut rng = ReplayRng::new(42);
        game.tick(0, &rules, &mut rng).unwrap();
        assert_eq!(game.phase, FinalBattlePhase::Shop);
        assert_eq!(game.items, vec![9; count as usize]);
        game.money = 100_000;
        game.item_scroll = count as usize - 10;
        game.action("inspectSell", Some(count as usize - 1), &rules)
            .unwrap();
        game.tick(1, &rules, &mut rng).unwrap();
        game.action("sell", Some(count as usize - 1), &rules)
            .unwrap();
        game.tick(1, &rules, &mut rng).unwrap();
        assert_eq!(game.items, vec![9; count as usize - 1]);
        assert!(game.valid_saved_state(&rules));
        game.action("continue", None, &rules).unwrap();
        game.tick(1, &rules, &mut rng).unwrap();
        game.action("continue", None, &rules).unwrap();
        game.tick(1, &rules, &mut rng).unwrap();
        assert_eq!(game.phase, FinalBattlePhase::Playing);
        assert_eq!(game.items, vec![9; count as usize - 1]);
        game.cards = vec![FinalCard {
            kind: 2,
            attack: 10,
            defense: 5,
            selected: true,
            x: 29,
        }];
        assert!(game.apply_item(9));
        game.consume_item(game.items.len() - 1);
        assert!(game.item_used);
        assert_eq!(game.items, vec![9; count as usize - 2]);
        game.set_item_used(false);
        assert_eq!(game.items, vec![9; count as usize - 2]);
        assert!(game.valid_saved_state(&rules));
        assert_eq!(rng.draws, 0);
    }
}
