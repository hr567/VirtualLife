use serde_json::Value;
use virtual_life_core::{
    final_battle::{FinalBattleGame, FinalBattleInput, FinalBattlePhase, FinalBattleRules},
    rng::ReplayRng,
};

// docs/reference/web-experience.md: the web shop shows the current inventory and keeps
// the last page full after a sale. Use the recorded inventory, never the
// implementation under test, to derive the three affected display fields.
fn web_shop_frame(input: &Value, previous: &Value, offset: &mut usize) -> Value {
    const SLOTS: usize = 10;
    let mut expected = input["after"].clone();
    let items = expected["items"].as_array().unwrap();
    let count = items.len();
    // The original draws its count before applying the transaction.
    assert_eq!(
        expected["shopDisplayedItemCount"],
        previous["items"].as_array().unwrap().len()
    );
    let original = expected["itemScroll"].as_u64().unwrap() as usize;
    let last = count.saturating_sub(SLOTS);
    // Subsequent inputs start on the adjusted page. A purchase animation
    // can also move to a new page without a scroll command.
    *offset = match input["action"].as_str() {
        Some("scrollLeft") => offset.saturating_sub(1),
        Some("scrollRight") => *offset + 1,
        _ if previous["itemScroll"] == expected["itemScroll"] => *offset,
        _ => original,
    }
    .min(last);
    let visible = &items[*offset..(*offset + SLOTS).min(count)];
    let visible = serde_json::to_value(visible).unwrap();
    if *offset == original {
        assert_eq!(expected["shopVisibleItems"], visible);
    }
    expected["shopVisibleItems"] = visible;
    expected["shopDisplayedItemCount"] = count.into();
    expected["itemScroll"] = (*offset).into();
    expected
}

#[test]
fn final_intro_and_shop_frames_match_original_x86_with_web_inventory_display() {
    let catalog: Value =
        serde_json::from_str(include_str!("../../../framework/data/catalog/rules.json")).unwrap();
    let rules: FinalBattleRules = serde_json::from_value(catalog["finalBattle"].clone()).unwrap();
    let fixture: Value = serde_json::from_str(include_str!(
        "../../fixtures/original-final-intro-shop.json"
    ))
    .unwrap();
    for kind in ["intro", "shop"] {
        for (case, row) in fixture[kind].as_array().unwrap().iter().enumerate() {
            let input: FinalBattleInput = if kind == "intro" {
                serde_json::from_value(row["input"].clone()).unwrap()
            } else {
                FinalBattleInput {
                    sex: 0,
                    career: -1,
                    life_level: 1,
                    equipped_count: 0,
                    valuation: [0; 14],
                }
            };
            let mut game = FinalBattleGame::new(input, &rules).unwrap();
            game.clock_ms = row["initialClock"].as_u64().unwrap_or(0) as u32;
            game.intro_started_ms = game.clock_ms;
            if kind == "shop" {
                game.phase = FinalBattlePhase::Shop;
                game.money = row["money"].as_i64().unwrap() as i32;
                game.items = serde_json::from_value(row["items"].clone()).unwrap();
                game.item_scroll = row["itemScroll"].as_u64().unwrap_or(0) as usize;
                if let Some(track) = row.get("introTrack") {
                    game.intro_tracks[1] = serde_json::from_value(track.clone()).unwrap();
                }
            }
            let mut rng = ReplayRng::new(42);
            let mut previous = row;
            let mut offset = game.item_scroll;
            for (frame, input) in row["frames"].as_array().unwrap().iter().enumerate() {
                if let Some(action) = input["action"].as_str() {
                    game.action(
                        action,
                        input["index"].as_u64().map(|id| id as usize),
                        &rules,
                    )
                    .unwrap_or_else(|error| panic!("{kind} case {case} frame {frame}: {error}"));
                }
                let restored = if frame % 17 == 1 {
                    Some(
                        serde_json::from_str::<FinalBattleGame>(
                            &serde_json::to_string(&game).unwrap(),
                        )
                        .unwrap(),
                    )
                } else {
                    None
                };
                game.tick(
                    input["elapsedMs"].as_u64().unwrap() as u32,
                    &rules,
                    &mut rng,
                )
                .unwrap();
                if let Some(mut restored) = restored {
                    restored
                        .tick(
                            input["elapsedMs"].as_u64().unwrap() as u32,
                            &rules,
                            &mut ReplayRng::new(42),
                        )
                        .unwrap();
                    assert_eq!(
                        game, restored,
                        "{kind} case {case} frame {frame} save/resume"
                    );
                }
                let actual = serde_json::to_value(&game).unwrap();
                let expected_frame = if kind == "shop" {
                    web_shop_frame(input, previous, &mut offset)
                } else {
                    input["after"].clone()
                };
                previous = &input["after"];
                for (key, expected) in expected_frame.as_object().unwrap() {
                    assert_eq!(
                        &actual[key], expected,
                        "{kind} case {case} frame {frame} field {key}"
                    );
                }
                assert_eq!(
                    rng.draws, 0,
                    "The original introduction/shop does not draw random numbers"
                );
            }
        }
    }
}
