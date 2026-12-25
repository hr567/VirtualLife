use virtual_life_core::equipment::*;
use virtual_life_core::original_rules::EquipmentKnowledge;
use virtual_life_core::original_rules::EquipmentSlot;
use virtual_life_core::rng::ReplayRng;
fn inventory() -> (Vec<EquipmentKnowledge>, Vec<EquipmentSlot>) {
    (
        vec![
            EquipmentKnowledge {
                learned: false,
                level: 0
            };
            18
        ],
        vec![EquipmentSlot { id: -1, level: 0 }; 8],
    )
}
fn definition(id: usize) -> EquipmentDefinition {
    EquipmentDefinition {
        id,
        name: "Test".into(),
        price: 2000,
        icon: String::new(),
        description: String::new(),
    }
}

#[test]
fn purchase_has_distinct_ownership_and_carried_state() {
    let (mut known, carried) = inventory();
    let mut visit = EquipmentWorkshop::new(&known, &carried, true, &mut ReplayRng::new(1)).unwrap();
    let mut first = true;
    let mut money = 2000;
    let definition = definition(visit.offered_id);
    assert_eq!(
        visit
            .purchase(&definition, &mut known, &carried, &mut first, &mut money)
            .unwrap(),
        EquipmentOutcome::Purchased
    );
    assert_eq!(money, 0);
    assert!(!first);
    assert!(known[definition.id].learned);
    assert!(carried.iter().all(|slot| slot.id == -1));
}

#[test]
fn affordable_capacity_rejection_still_clears_first_visit() {
    let (mut known, carried) = inventory();
    for item in &mut known[..8] {
        item.learned = true;
    }
    let mut visit = EquipmentWorkshop::new(&known, &carried, true, &mut ReplayRng::new(1)).unwrap();
    let mut first = true;
    let mut money = 2000;
    let definition = definition(visit.offered_id);
    assert_eq!(
        visit
            .purchase(&definition, &mut known, &carried, &mut first, &mut money)
            .unwrap(),
        EquipmentOutcome::CapacityReached
    );
    assert!(!first);
    assert_eq!(money, 2000);
}

#[test]
fn research_updates_full_inventory_and_equipment_zero() {
    let (mut known, mut carried) = inventory();
    for (index, slot) in carried.iter_mut().enumerate() {
        *slot = EquipmentSlot {
            id: (index + 1) as i16,
            level: 0,
        };
        known[index + 1].learned = true;
    }
    let mut visit =
        EquipmentWorkshop::new(&known, &carried, false, &mut ReplayRng::new(1)).unwrap();
    visit.set_mode("research").unwrap();
    let mut money = 2000;
    assert_eq!(
        visit
            .research(&definition(1), &mut known, &mut carried, &mut money)
            .unwrap(),
        EquipmentOutcome::Upgraded
    );
    assert_eq!(known[1].level, 1);
    assert_eq!(carried[0].level, 1);
    carried[7].id = 0;
    let mut visit =
        EquipmentWorkshop::new(&known, &carried, false, &mut ReplayRng::new(1)).unwrap();
    visit.set_mode("research").unwrap();
    assert_eq!(
        visit
            .research(&definition(1), &mut known, &mut carried, &mut money)
            .unwrap(),
        EquipmentOutcome::Upgraded
    );
    assert_eq!(carried[0].level, 2);
    assert_eq!(money, 0);
    known[0].learned = true;
    let mut visit =
        EquipmentWorkshop::new(&known, &carried, false, &mut ReplayRng::new(1)).unwrap();
    visit.set_mode("research").unwrap();
    money = 1000;
    visit
        .research(&definition(0), &mut known, &mut carried, &mut money)
        .unwrap();
    assert_eq!(carried[7].level, 1);
}

#[test]
fn equipment_matches_original_x86_purchase_and_research_vectors() {
    let catalog: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    let definitions: Vec<EquipmentDefinition> =
        serde_json::from_value(catalog["equipment"].clone()).unwrap();
    let vectors: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-equipment.json")).unwrap();
    for case in vectors["cases"].as_array().unwrap() {
        let id = case["id"].as_u64().unwrap() as usize;
        let mode = case["mode"].as_str().unwrap();
        let mut known: Vec<EquipmentKnowledge> =
            serde_json::from_value(case["before"]["known"].clone()).unwrap();
        let mut carried: Vec<EquipmentSlot> =
            serde_json::from_value(case["before"]["carried"].clone()).unwrap();
        let mut first = case["before"]["first"].as_bool().unwrap();
        let mut money = case["before"]["money"].as_i64().unwrap() as i32;
        let mut visit = EquipmentWorkshop {
            offered_id: id,
            force_purchase: false,
            mode: Some(mode.into()),
            outcome: None,
        };
        if mode == "purchase" {
            visit
                .purchase(
                    &definitions[id],
                    &mut known,
                    &carried,
                    &mut first,
                    &mut money,
                )
                .unwrap();
        } else {
            visit
                .research(&definitions[id], &mut known, &mut carried, &mut money)
                .unwrap();
        }
        let mut expected = case["after"].clone();
        if mode == "research"
            && known[id].level > case["before"]["known"][id]["level"].as_u64().unwrap() as u8
        {
            for slot in expected["carried"].as_array_mut().unwrap() {
                if slot["id"].as_i64() == Some(id as i64) {
                    slot["level"] = serde_json::json!(known[id].level);
                    break;
                }
            }
        }
        assert_eq!(
            serde_json::json!({"money": money, "known": known, "carried": carried, "first": first}),
            expected,
            "equipment {id} {mode}"
        );
    }
}
