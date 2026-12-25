use virtual_life_core::relationships::*;
use virtual_life_core::rng::ReplayRng;
fn rules() -> RelationshipRules {
    let catalog: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    serde_json::from_value(catalog["relationships"].clone()).unwrap()
}
fn state() -> RelationshipState {
    RelationshipState {
        sex: 0,
        stage: 6,
        money: 30000,
        charm: 9999,
        romance: 90,
        contacts: [-1; 8],
        new_targets: [-1; 8],
        dating_target: -1,
        spouse: -1,
        gift_level: 1,
    }
}
#[test]
fn relationship_candidate_rejection_sampling_matches_original_x86() {
    let vectors: serde_json::Value = serde_json::from_str(include_str!(
        "../../../fixtures/original-relationships.json"
    ))
    .unwrap();
    for case in vectors["candidates"].as_array().unwrap() {
        let mut state = state();
        for (index, id) in case["contacts"].as_array().unwrap().iter().enumerate() {
            state.contacts[index] = id.as_i64().unwrap() as i8;
        }
        let mut rng = ReplayRng::new(case["seed"].as_u64().unwrap());
        assert_eq!(
            serde_json::to_value(draw_offers(&state, &mut rng).unwrap()).unwrap(),
            case["offers"]
        );
        assert_eq!(u64::from(rng.state), case["rngState"].as_u64().unwrap());
        assert_eq!(rng.draws, case["rngDraws"].as_u64().unwrap());
    }
}
#[test]
fn relationship_settlement_matches_original_x86_and_retains_old_new_targets() {
    let vectors: serde_json::Value = serde_json::from_str(include_str!(
        "../../../fixtures/original-relationships.json"
    ))
    .unwrap();
    for case in vectors["settlements"].as_array().unwrap() {
        let mut state = state();
        state.sex = case["sex"].as_u64().unwrap() as u8;
        state.gift_level = case["giftLevel"].as_u64().unwrap() as u8;
        state.new_targets = [7, 6, -1, -1, -1, -1, -1, -1];
        for (index, id) in case["contacts"].as_array().unwrap().iter().enumerate() {
            state.contacts[index] = id.as_i64().unwrap() as i8;
        }
        let mut house =
            RelationshipHouse::new(&rules(), state, false, &mut ReplayRng::new(0)).unwrap();
        house.offers = [0, 1, 2, 3];
        house.phase = RelationshipPhase::Question;
        house.selected_person = Some(case["candidate"].as_u64().unwrap() as u8);
        house.attempts = case["attempt"].as_u64().unwrap() as u8;
        house.question_index = 1;
        house.correct = u8::from(case["firstCorrect"].as_bool().unwrap());
        house.answer_positions = [2, 1];
        let mut rng = ReplayRng::new(42);
        house
            .answer(
                usize::from(case["secondCorrect"].as_bool().unwrap()),
                &mut rng,
            )
            .unwrap();
        assert_eq!(house.state.money, case["money"].as_i64().unwrap() as i32);
        assert_eq!(
            serde_json::to_value(house.state.contacts).unwrap(),
            case["afterContacts"]
        );
        assert_eq!(
            serde_json::to_value(house.state.new_targets).unwrap(),
            case["newTargets"]
        );
        assert_eq!(house.attempts, case["attempts"].as_u64().unwrap() as u8);
        assert_eq!(
            house.notice_kind,
            case["noticeKind"].as_u64().unwrap() as u8
        );
        assert_eq!(
            house.return_kind,
            case["returnKind"].as_u64().unwrap() as u8
        );
        assert_eq!(serde_json::to_value(house.offers).unwrap(), case["offers"]);
        assert_eq!(u64::from(rng.state), case["rngState"].as_u64().unwrap());
        assert_eq!(rng.draws, case["rngDraws"].as_u64().unwrap());
    }
}
#[test]
fn relationship_hover_save_and_married_branch_preserve_original_rng_boundaries() {
    let mut rng = ReplayRng::new(42);
    let mut house = RelationshipHouse::new(&rules(), state(), false, &mut rng).unwrap();
    house.meet().unwrap();
    let draws = rng.draws;
    house.tick(16, Some(0), &mut rng).unwrap();
    house.tick(16, Some(0), &mut rng).unwrap();
    assert_eq!(rng.draws, draws + 4);
    house.select_offer(0).unwrap();
    let mut restored: RelationshipHouse =
        serde_json::from_str(&serde_json::to_string(&house).unwrap()).unwrap();
    let mut restored_rng = rng.clone();
    for _ in 0..2 {
        let answer = house.answer_positions[house.question_index];
        house.answer(answer, &mut rng).unwrap();
        restored.answer(answer, &mut restored_rng).unwrap();
    }
    assert_eq!(house, restored);
    assert_eq!(rng, restored_rng);
    house.advance_notice().unwrap();
    assert_eq!(house.event_nodes().unwrap().len(), 1);
    let mut married = state();
    married.spouse = 5;
    let before = rng.clone();
    let house = RelationshipHouse::new(&rules(), married, false, &mut rng).unwrap();
    assert_eq!(rng, before);
    assert_eq!(house.event_nodes().unwrap(), [4055]);
}
#[test]
fn relationship_selection_exit_and_explicit_no_preserve_native_spouse_behavior() {
    let mut state = state();
    state.contacts[0] = 3;
    let mut house = RelationshipHouse::new(&rules(), state, false, &mut ReplayRng::new(1)).unwrap();
    house.marriages().unwrap();
    house.select_marriage(0).unwrap();
    house.reject_selection().unwrap();
    assert_eq!(house.state.spouse, -1);
    house.select_marriage(0).unwrap();
    house.close();
    assert_eq!(house.state.spouse, 3);
    assert!(house.event_nodes().unwrap().is_empty());
}
