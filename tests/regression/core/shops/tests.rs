use virtual_life_core::character::LegacyPlayer;
use virtual_life_core::equipment::EquipmentDefinition;
use virtual_life_core::original_rules::EquipmentKnowledge;
use virtual_life_core::original_rules::EquipmentSlot;
use virtual_life_core::rng::ReplayRng;
use virtual_life_core::shops::*;
fn rules() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../../../framework/data/catalog/rules.json"
    ))
    .unwrap()
}
#[test]
fn equipment_retrieval_exposes_only_three_original_slots_and_leaves_the_rest_for_next_visit() {
    let rules = rules();
    let catalog: ItemShopCatalog = serde_json::from_value(rules["itemShop"].clone()).unwrap();
    let definitions: Vec<EquipmentDefinition> =
        serde_json::from_value(rules["equipment"].clone()).unwrap();
    let mut known = vec![
        EquipmentKnowledge {
            learned: false,
            level: 0
        };
        18
    ];
    for item in &mut known[..8] {
        item.learned = true;
    }
    known[2].level = 1;
    let mut carried = vec![EquipmentSlot { id: -1, level: 0 }; 8];
    carried[0] = EquipmentSlot { id: 1, level: 0 };
    let mut player = LegacyPlayer::initialize();
    let mut housing = HousingState::default();
    let mut rng = ReplayRng::new(1);
    let mut shop = NativeShop::generate(
        &catalog,
        &player,
        &housing,
        &known,
        &carried,
        &definitions,
        &mut rng,
    )
    .unwrap();
    let initial_rng = rng.clone();
    assert_eq!(
        shop.offers
            .iter()
            .filter(|offer| offer.category == 1)
            .map(|offer| offer.inventory_id)
            .collect::<Vec<_>>(),
        vec![0, 3, 4]
    );
    let indices = shop
        .offers
        .iter()
        .enumerate()
        .filter(|(_, offer)| offer.category == 1)
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    let mut ordinary = vec![0; 13];
    let mut special = vec![0; 27];
    for index in indices {
        assert!(
            shop.purchase(
                index,
                &mut player,
                &mut housing,
                &mut ordinary,
                &mut special,
                &known,
                &mut carried
            )
            .unwrap()
            .received
        );
    }
    assert_eq!(rng, initial_rng);
    assert_eq!(
        shop.offers
            .iter()
            .filter(|offer| offer.category == 1)
            .count(),
        3
    );
    let next = NativeShop::generate(
        &catalog,
        &player,
        &housing,
        &known,
        &carried,
        &definitions,
        &mut rng,
    )
    .unwrap();
    assert_eq!(
        next.offers
            .iter()
            .filter(|offer| offer.category == 1)
            .map(|offer| offer.inventory_id)
            .collect::<Vec<_>>(),
        vec![5, 6, 7]
    );
}
#[test]
fn item_shop_and_property_income_match_original_machine_code() {
    let rules = rules();
    let catalog: ItemShopCatalog = serde_json::from_value(rules["itemShop"].clone()).unwrap();
    let definitions: Vec<EquipmentDefinition> =
        serde_json::from_value(rules["equipment"].clone()).unwrap();
    let vectors: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-native-shops.json")).unwrap();
    for case in vectors["stock"].as_array().unwrap() {
        let mut player = LegacyPlayer::initialize();
        player
            .set_i16(0x4b649e, case["stage"].as_i64().unwrap() as i16)
            .unwrap();
        player
            .set_i16(0x4b64a2, case["career"].as_i64().unwrap() as i16)
            .unwrap();
        player
            .set_i16(0x4b6498, case["sex"].as_i64().unwrap() as i16)
            .unwrap();
        let mut rng = ReplayRng::new(case["seed"].as_u64().unwrap());
        let shop = NativeShop::generate(
            &catalog,
            &player,
            &HousingState::default(),
            &vec![
                EquipmentKnowledge {
                    learned: false,
                    level: 0
                };
                18
            ],
            &vec![EquipmentSlot { id: -1, level: 0 }; 8],
            &definitions,
            &mut rng,
        )
        .unwrap();
        assert_eq!(
            shop.offers
                .iter()
                .filter(|offer| offer.category == 2)
                .map(|offer| offer.catalog_index)
                .collect::<Vec<_>>(),
            serde_json::from_value::<Vec<usize>>(case["ordinary"].clone()).unwrap(),
            "{case}"
        );
        assert_eq!(
            shop.offers
                .iter()
                .filter(|offer| offer.category == 3)
                .map(|offer| offer.catalog_index)
                .collect::<Vec<_>>(),
            serde_json::from_value::<Vec<usize>>(case["special"].clone()).unwrap(),
            "{case}"
        );
        assert_eq!(rng.draws, case["draws"].as_u64().unwrap());
    }
    let catalog: HousingCatalog = serde_json::from_value(rules["housing"].clone()).unwrap();
    for case in vectors["income"].as_array().unwrap() {
        let mut player = LegacyPlayer::initialize();
        player
            .set_i32(0x4b648a, case["initialMoney"].as_i64().unwrap() as i32)
            .unwrap();
        let housing = HousingState {
            style: 0,
            furniture: 0,
            investment_stage: case["stage"].as_u64().unwrap() as u8,
            purchase_years: vec![],
        };
        housing.collect_income(&catalog, &mut player).unwrap();
        assert_eq!(
            i64::from(player.i32(0x4b648a).unwrap()),
            case["expectedMoney"].as_i64().unwrap(),
            "{case}"
        );
    }
}
#[test]
fn housing_preserves_exact_price_rejection_and_repeated_rental_income() {
    let catalog: HousingCatalog = serde_json::from_value(rules()["housing"].clone()).unwrap();
    let mut housing = HousingState::default();
    let mut player = LegacyPlayer::initialize();
    player.set_i32(0x4b648a, catalog.styles[0].price).unwrap();
    assert!(housing.buy(&catalog.styles[0], &mut player).is_err());
    player.add_i32(0x4b648a, 1).unwrap();
    housing.buy(&catalog.styles[0], &mut player).unwrap();
    assert_eq!(player.stats().money, Some(1));
    let price = housing.next_investment(&catalog).unwrap();
    player.set_i32(0x4b648a, price + 1).unwrap();
    housing.invest(&catalog, &mut player).unwrap();
    assert_eq!(housing.investment_stage, 2);
    let income = housing.collect_income(&catalog, &mut player).unwrap();
    housing.collect_income(&catalog, &mut player).unwrap();
    assert_eq!(player.stats().money, Some(1 + i64::from(income) * 2));
}
#[test]
fn item_purchase_rejects_capacity_and_equipment_retrieval_uses_free_fixed_slot() {
    let rules = rules();
    let catalog: ItemShopCatalog = serde_json::from_value(rules["itemShop"].clone()).unwrap();
    let definitions: Vec<EquipmentDefinition> =
        serde_json::from_value(rules["equipment"].clone()).unwrap();
    let mut known = vec![
        EquipmentKnowledge {
            learned: false,
            level: 0
        };
        18
    ];
    known[0].learned = true;
    let mut carried = vec![EquipmentSlot { id: -1, level: 0 }; 8];
    let mut player = LegacyPlayer::initialize();
    player.set_i32(0x4b648a, 1_000_000).unwrap();
    let mut housing = HousingState::default();
    let mut ordinary = vec![0; 13];
    ordinary[0] = 8;
    let mut special = vec![0; 27];
    let mut shop = NativeShop::generate(
        &catalog,
        &player,
        &housing,
        &known,
        &carried,
        &definitions,
        &mut ReplayRng::new(1),
    )
    .unwrap();
    let equipment = shop
        .offers
        .iter()
        .position(|offer| offer.category == 1)
        .unwrap();
    let item = shop
        .offers
        .iter()
        .position(|offer| offer.category == 2)
        .unwrap();
    let initial = player.clone();
    assert!(
        shop.purchase(
            item,
            &mut player,
            &mut housing,
            &mut ordinary,
            &mut special,
            &known,
            &mut carried
        )
        .is_err()
    );
    assert_eq!(player, initial);
    assert!(
        shop.purchase(
            equipment,
            &mut player,
            &mut housing,
            &mut ordinary,
            &mut special,
            &known,
            &mut carried
        )
        .unwrap()
        .received
    );
    assert_eq!(carried[0], EquipmentSlot { id: 0, level: 0 });
    assert_eq!(player, initial);
    player.set_i32(0x4b648a, 0).unwrap();
    special[0] = 8;
    for category in [2, 3] {
        let item = shop
            .offers
            .iter()
            .position(|offer| offer.category == category)
            .unwrap();
        assert_eq!(
            shop.purchase(
                item,
                &mut player,
                &mut housing,
                &mut ordinary,
                &mut special,
                &known,
                &mut carried
            ),
            Err("这类道具的携带数量已达八件。".into())
        );
        assert!(!shop.offers[item].purchased);
    }
    assert_eq!(player.stats().money, Some(0));
    assert_eq!(ordinary.iter().sum::<i16>(), 8);
    assert_eq!(special.iter().sum::<i16>(), 8);
}
