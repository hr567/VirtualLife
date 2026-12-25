use serde_json::{Value, json};
use virtual_life_core::inventory::*;
use virtual_life_core::original_rules::EquipmentKnowledge;
use virtual_life_core::original_rules::EquipmentSlot;

#[test]
fn daily_inventory_actions_match_original_x86() {
    let rules: InventoryRules = serde_json::from_value(
        serde_json::from_str::<Value>(include_str!(
            "../../../../framework/data/catalog/rules.json"
        ))
        .unwrap()["inventory"]
            .clone(),
    )
    .unwrap();
    let fixture: Value =
        serde_json::from_str(include_str!("../../../fixtures/original-inventory.json")).unwrap();
    for (index, case) in fixture["items"].as_array().unwrap().iter().enumerate() {
        let id = case["id"].as_u64().unwrap() as usize;
        let mut counts: Vec<i16> =
            serde_json::from_value(case["before"]["counts"].clone()).unwrap();
        let mut hp = case["before"]["hp"].as_i64().unwrap() as i16;
        let max_hp = case["before"]["maxHp"].as_i64().unwrap() as i16;
        match case["action"].as_str().unwrap() {
            "use" => use_ordinary(id, &mut counts, &mut hp, max_hp, &rules).unwrap(),
            "dropOrdinary" => drop_ordinary(id, &mut counts).unwrap(),
            "dropSpecial" => drop_special(id, &mut counts).unwrap(),
            _ => panic!(),
        }
        assert_eq!(
            json!({"counts": counts, "hp": hp, "maxHp": max_hp}),
            case["after"],
            "item vector {index}"
        );
    }
    for (index, case) in fixture["equipment"].as_array().unwrap().iter().enumerate() {
        let id = case["id"].as_u64().unwrap() as usize;
        let mut carried: Vec<EquipmentSlot> =
            serde_json::from_value(case["before"]["carried"].clone()).unwrap();
        let mut known: Vec<EquipmentKnowledge> =
            serde_json::from_value(case["before"]["known"].clone()).unwrap();
        let mut equipped: Vec<i16> =
            serde_json::from_value(case["before"]["equipped"].clone()).unwrap();
        match case["action"].as_str().unwrap() {
            "wear" => wear_equipment(id, &carried, &mut equipped).unwrap(),
            "unequip" => unequip_equipment(id, &carried, &mut equipped).unwrap(),
            "drop" => drop_equipment(id, &mut known, &mut carried, &mut equipped).unwrap(),
            _ => panic!(),
        }
        assert_eq!(
            json!({"carried": carried, "known": known, "equipped": equipped}),
            case["after"],
            "equipment vector {index}"
        );
    }
}

#[test]
fn invalid_inventory_actions_have_no_partial_effects() {
    let mut carried = vec![EquipmentSlot { id: -1, level: 0 }; 8];
    let mut known = vec![
        EquipmentKnowledge {
            learned: false,
            level: 0
        };
        18
    ];
    let mut equipped = vec![-1; 6];
    let before = (carried.clone(), known.clone(), equipped.clone());
    assert!(wear_equipment(0, &carried, &mut equipped).is_err());
    assert!(drop_equipment(18, &mut known, &mut carried, &mut equipped).is_err());
    assert_eq!((carried, known, equipped), before);
    let mut counts = vec![0; 13];
    assert!(drop_ordinary(0, &mut counts).is_err());
    assert!(drop_ordinary(13, &mut counts).is_err());
    assert!(counts.iter().all(|&count| count == 0));
}
