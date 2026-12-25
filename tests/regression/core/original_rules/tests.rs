use virtual_life_core::character::LegacyPlayer;
use virtual_life_core::engine::Map;
use virtual_life_core::original_rules::*;
use virtual_life_core::rng::ReplayRng;
#[test]
fn shop_stock_matches_original_x86_draw_order_and_gift_restrictions() {
    let rules: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    let vectors: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-shops.json")).unwrap();
    for case in vectors["cases"].as_array().unwrap() {
        let young = case["stage"].as_i64().unwrap() <= 3;
        let groups: Vec<Vec<StatShopItem>> = serde_json::from_value(
            rules["statShops"][if young { "young" } else { "adult" }].clone(),
        )
        .unwrap();
        let mut rng = ReplayRng::new(case["seed"].as_u64().unwrap());
        let shop = StatShop::generate_for_visit(
            &groups,
            !young && case["previousVisits"].as_i64() == Some(2),
            case["hasCandidate"].as_bool().unwrap(),
            &mut rng,
        )
        .unwrap();
        for (offer, expected) in shop.offers.iter().zip(case["offers"].as_array().unwrap()) {
            let group = expected["group"].as_u64().unwrap() as usize;
            let index = expected["index"].as_u64().unwrap() as usize;
            assert_eq!(offer.group, group, "{case}");
            assert_eq!(offer.item, groups[group][index], "{case}");
        }
        assert_eq!(rng.draws, case["draws"].as_u64().unwrap(), "{case}");
    }
}
#[test]
fn shop_flowers_replace_gift_level_and_love_products_cap_at_99() {
    let mut player = LegacyPlayer::initialize();
    player.set_i32(0x4b648a, 100000).unwrap();
    player.set_i16(0x4b6496, 98).unwrap();
    let flower = StatShopItem {
        resource: "q/aa35.bmp".into(),
        price: 9000,
        amount: -4,
        name: "玫瑰".into(),
    };
    let card = StatShopItem {
        resource: "q/aa38.bmp".into(),
        price: 4000,
        amount: 5,
        name: "生日贺卡".into(),
    };
    let mut shop = StatShop {
        offers: vec![
            StatShopOffer {
                item: flower,
                group: 4,
                bought: false,
            },
            StatShopOffer {
                item: card,
                group: 4,
                bought: false,
            },
        ],
        purchases: 0,
    };
    assert_eq!(shop.purchase(0, &mut player).unwrap(), Some(4));
    assert_eq!(player.life().affection, 98);
    assert_eq!(shop.purchase(1, &mut player).unwrap(), None);
    assert_eq!(player.life().affection, 99);
    assert_eq!(player.stats().money, Some(87000));
    assert_eq!(shop.purchase(0, &mut player).unwrap(), Some(4));
    assert_eq!(shop.purchases, 3);
    assert_eq!(player.stats().money, Some(78000));
    assert!(shop.purchase(0, &mut player).is_err());
}
#[test]
fn payday_promotion_and_salary_match_original_machine_code() {
    let rules: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    let careers: Vec<CareerRule> = serde_json::from_value(rules["careers"].clone()).unwrap();
    let vectors: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-payday.json")).unwrap();
    for case in vectors["promotion"].as_array().unwrap() {
        let mut player = LegacyPlayer::initialize();
        let career = case["career"].as_i64().unwrap() as i16;
        player.set_i16(0x4b64a2, career).unwrap();
        player
            .set_i16(0x4b64a6, case["rank"].as_i64().unwrap() as i16)
            .unwrap();
        player
            .set_i16(0x4b6498, case["sex"].as_i64().unwrap() as i16)
            .unwrap();
        player
            .set_i16(0x4b64e4, case["override"].as_i64().unwrap() as i16)
            .unwrap();
        for (address, value) in [0x4b6490, 0x4b6492, 0x4b648e, 0x4b6494]
            .into_iter()
            .zip(case["stats"].as_array().unwrap())
        {
            player
                .set_i16(address, value.as_i64().unwrap() as i16)
                .unwrap();
        }
        let special: Vec<i16> = serde_json::from_value(case["special"].clone()).unwrap();
        let actual = payday_rank(
            &player,
            careers.iter().find(|rule| rule.id as i16 == career),
            &special,
        )
        .unwrap();
        assert_eq!(
            i64::from(actual),
            case["expectedRank"].as_i64().unwrap(),
            "{}",
            case["name"]
        );
    }
    let multipliers: Vec<i32> = serde_json::from_value(rules["salaryMultipliers"].clone()).unwrap();
    for case in vectors["salary"].as_array().unwrap() {
        let mut player = LegacyPlayer::initialize();
        let career = case["career"].as_i64().unwrap() as i16;
        let rank = case["rank"].as_i64().unwrap() as i16;
        player.set_i16(0x4b64a2, career).unwrap();
        player.set_i16(0x4b64a6, rank).unwrap();
        player
            .set_i32(0x4b648a, case["initialMoney"].as_i64().unwrap() as i32)
            .unwrap();
        let base = if career == -1 {
            vectors["unemployedBaseSalary"].as_i64().unwrap()
        } else {
            rules["baseSalaries"][career as usize].as_i64().unwrap()
        } as i16;
        let spouse = case["spouse"].as_i64().unwrap();
        let sex = case["sex"].as_i64().unwrap();
        let spouse_salary = if spouse == -1 {
            0
        } else {
            rules["spouseSalary"][(spouse % 8 + sex * 8) as usize]
                .as_i64()
                .unwrap() as i16
        };
        collect_payday(
            &mut player,
            rank,
            base,
            &multipliers,
            spouse_salary,
            case["landed"].as_bool().unwrap(),
        )
        .unwrap();
        assert_eq!(
            i64::from(player.i32(0x4b648a).unwrap()),
            case["expectedMoney"].as_i64().unwrap(),
            "{case}"
        );
    }
}
fn map() -> Map {
    serde_json::from_str(r#"{"id":"fixture","start":{"row":0,"column":0},"chips":[{"row":0,"column":0,"eventId":0,"next":[{"row":1,"column":1}]},{"row":1,"column":1,"eventId":1,"next":[{"row":2,"column":0},{"row":2,"column":2}]},{"row":2,"column":0,"eventId":2,"next":[]},{"row":2,"column":2,"eventId":3,"next":[]}]}"#).unwrap()
}
#[test]
fn dice_and_branch_draw_order_matches_original() {
    let mut rng = ReplayRng::new(1);
    let steps = roll_dice(&mut rng, None).unwrap();
    assert_eq!(steps, 2);
    let movement = plan_movement(&map(), 0, steps, true, &mut rng).unwrap();
    assert_eq!(movement.path, [1, 3]);
    assert!(movement.reached_end);
    assert_eq!(rng.draws, 2);
}
#[test]
fn forced_die_bypasses_rng_and_single_link_still_draws() {
    let mut rng = ReplayRng::new(1);
    assert_eq!(roll_dice(&mut rng, Some(1)).unwrap(), 1);
    assert_eq!(rng.draws, 0);
    let movement = plan_movement(&map(), 0, 1, false, &mut rng).unwrap();
    assert_eq!(movement.path, [1]);
    assert_eq!(rng.draws, 1);
}
#[test]
fn original_start_reward_requires_allocation_and_resets_battle_counts() {
    let mut player = LegacyPlayer::initialize();
    let reward = StudentReward::calculate(&player, true).unwrap();
    assert_eq!(
        reward,
        StudentReward {
            points: 1000,
            money: 28000
        }
    );
    let before = player.clone();
    assert!(
        reward
            .apply(
                &mut player,
                &Allocation {
                    intelligence: 0,
                    morality: 0,
                    charm: 0,
                    stamina: 0
                }
            )
            .is_err()
    );
    assert_eq!(before, player);
    reward
        .apply(&mut player, &reward.default_allocation())
        .unwrap();
    assert_eq!(player.stats().intelligence, Some(350));
    assert_eq!(player.stats().money, Some(38000));
    player.set_i16(0x4b64bc, 26).unwrap();
    player.set_i16(0x4b64be, 26).unwrap();
    assert_eq!(
        StudentReward::calculate(&player, false).unwrap(),
        StudentReward {
            points: 1000,
            money: 45000
        }
    );
}
