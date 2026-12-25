use super::*;
#[test]
fn initialization_matches_executed_original_machine_code() {
    let vectors: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-core.json")).unwrap();
    let player = LegacyPlayer::initialize();
    for (address, expected) in vectors["initialPlayer"]["words"].as_object().unwrap() {
        let address = u32::from_str_radix(address.trim_start_matches("0x"), 16).unwrap();
        assert_eq!(
            i64::from(player.i16(address).unwrap()),
            expected.as_i64().unwrap(),
            "{address:x}"
        );
    }
}
#[test]
fn numeric_turn_progression_levels_and_recovery() {
    let mut player = LegacyPlayer::initialize();
    player.set_i16(0x4b6488, 450).unwrap();
    player.set_i16(0x4b6486, 0).unwrap();
    let outcome = player.settle_turn_numbers().unwrap();
    assert_eq!(outcome.levels_gained, 2);
    assert_eq!(player.stats().max_hp, Some(136));
    assert_eq!(player.stats().hp, Some(136));
    assert_eq!(player.stats().money, Some(5000));
    for _ in 0..4 {
        player.settle_turn_numbers().unwrap();
    }
    assert_eq!(player.stats().age, Some(13));
    assert_eq!(player.life().year, 2017);
}
#[test]
fn reincarnation_preserves_only_mastered_skills_and_scales_previous_life() {
    let mut player = LegacyPlayer::initialize();
    player.set_i16(0x4b6488, 1000).unwrap();
    player.set_i16(0x4b6492, 6000).unwrap();
    player.set_i16(0x4b6508, 3).unwrap();
    player.set_i16(0x4b650a, 2).unwrap();
    player.set_i16(0x4b64a2, 8).unwrap();
    player.reincarnate().unwrap();
    assert_eq!(player.stats().money, Some(50_000));
    assert_eq!(player.stats().experience, Some(300));
    assert_eq!(player.stats().intelligence, Some(800));
    assert_eq!(player.stats().max_hp, Some(118));
    assert_eq!(player.life().incarnation, 2);
    assert_eq!(player.life().skills[0], 3);
    assert_eq!(player.life().skills[1], 0);
    assert_eq!(player.life().profession, -1);
    assert_eq!(player.life().stage, 2);
}
#[test]
fn reincarnation_matches_original_machine_code_for_every_packed_byte() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../fixtures/original-reincarnation.json"
    ))
    .unwrap();
    for case in fixture["cases"].as_array().unwrap() {
        let mut player = LegacyPlayer {
            memory: case["initialPlayer"]
                .as_array()
                .unwrap()
                .iter()
                .map(|byte| byte.as_u64().unwrap() as u8)
                .collect(),
        };
        player.reincarnate().unwrap();
        let expected = case["expectedPlayer"]
            .as_array()
            .unwrap()
            .iter()
            .map(|byte| byte.as_u64().unwrap() as u8)
            .collect::<Vec<_>>();
        let mismatches = player
            .bytes()
            .iter()
            .zip(expected.iter())
            .enumerate()
            .filter(|(_, (actual, expected))| actual != expected)
            .map(|(index, (actual, expected))| {
                format!("{:x}: {actual} != {expected}", BASE + index as u32)
            })
            .collect::<Vec<_>>();
        assert!(
            mismatches.is_empty(),
            "generation={} {}",
            case["generation"],
            mismatches.join(", ")
        );
    }
}
