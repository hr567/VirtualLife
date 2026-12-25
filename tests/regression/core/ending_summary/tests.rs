use serde_json::Value;
use virtual_life_core::ending_summary::*;
fn rules() -> EndingSummaryRules {
    let raw: Value = serde_json::from_str(include_str!(
        "../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    serde_json::from_value(raw["endingSummary"].clone()).unwrap()
}
fn history() -> [Vec<i32>; 16] {
    let mut h = std::array::from_fn(|_| Vec::new());
    h[1] = vec![2016];
    h[2] = vec![2019];
    h[7] = vec![2030, 2034];
    h[14] = vec![15];
    h[15] = vec![2060];
    h
}
#[test]
fn original_history_layout_gender_and_first_promotion() {
    let rules = rules();
    let mut h = history();
    h[11] = vec![2023];
    let state = EndingSummary::new(true, 1, 5, -1, &h, &rules).unwrap();
    assert_eq!(state.career, 25);
    assert_eq!(
        state.paragraphs.len(),
        h.iter().map(Vec::len).sum::<usize>() + 1
    );
    assert!(state.paragraphs.iter().any(|p| p.text.contains("男孩")));
    assert!(!state.paragraphs.iter().any(|p| p.text.contains("2034")));
    for p in &state.paragraphs {
        assert_eq!(
            p.bytes.split(|&b| b == 10).next().unwrap().len().min(32),
            p.bytes.len().min(32)
        );
    }
    h[7].clear();
    let empty = EndingSummary::new(false, 0, 6, 3, &h, &rules).unwrap();
    assert_eq!(empty.allocated_paragraphs, empty.paragraphs.len());
    assert_eq!(
        empty.end_bottom,
        empty.paragraphs.last().unwrap().y + empty.paragraphs.last().unwrap().height
    );
}
#[test]
fn saved_skip_fade_and_acceleration_keep_original_clocks() {
    let rules = rules();
    let mut game = EndingSummary::new(false, 0, 6, 2, &history(), &rules).unwrap();
    game.input(false, true, false);
    game.tick(40);
    assert_eq!(game.scroll_y, 463);
    game.tick(1);
    assert_eq!(game.scroll_y, 423);
    game.input(false, false, true);
    game.tick(41);
    assert_eq!(game.scroll_y, 422);
    game.input(true, false, false);
    let json = serde_json::to_string(&game).unwrap();
    let mut restored: EndingSummary = serde_json::from_str(&json).unwrap();
    for elapsed in [1, 1799, 1200, 1, 1500, 1] {
        game.tick(elapsed);
        restored.tick(elapsed);
        assert_eq!(restored, game);
    }
    assert!(game.finished);
    assert!(game.palette.iter().all(|c| c[0] == c[1] && c[1] == c[2]));
}
#[test]
fn rapid_s_release_press_release_does_not_leave_acceleration_queued() {
    let rules = rules();
    let mut game = EndingSummary::new(false, 0, 6, 2, &history(), &rules).unwrap();
    game.input(false, true, false);
    game.tick(41);
    assert_eq!(game.speed, -40);
    game.input(false, false, true);
    game.input(false, true, false);
    game.input(false, false, true);
    let save = serde_json::to_string(&game).unwrap();
    game = serde_json::from_str(&save).unwrap();
    for _ in 0..3 {
        game.tick(41);
        assert_eq!(game.speed, -1);
        assert!(!game.s_down && !game.s_up);
    }
    game.input(false, true, false);
    game.tick(41);
    game.input(false, true, false);
    game.tick(41);
    assert!(!game.s_down);
    game.input(false, false, true);
    game.tick(41);
    game.tick(41);
    assert_eq!(game.speed, -1);
    game.input_escape();
    game.input(false, true, false);
    game.tick(41);
    assert!(!game.graying);
    assert_eq!(game.speed, -40);
    game.input(true, false, false);
    game.input(false, false, true);
    game.tick(41);
    assert!(game.graying);
    assert_eq!(game.speed, -1);
}
fn palette_hash(palette: &[[u8; 4]]) -> u32 {
    palette.iter().flatten().fold(2166136261u32, |hash, &byte| {
        (hash ^ u32::from(byte)).wrapping_mul(16777619)
    })
}
fn check_layout(case: &Value, rules: &EndingSummaryRules) -> EndingSummary {
    let history: [Vec<i32>; 16] = serde_json::from_value(case["history"].clone()).unwrap();
    let game = EndingSummary::new(
        case["victory"].as_bool().unwrap(),
        case["sex"].as_u64().unwrap() as usize,
        6,
        case["career"].as_i64().unwrap() as i16,
        &history,
        rules,
    )
    .unwrap();
    let expected = case["paragraphs"].as_array().unwrap();
    assert_eq!(game.allocated_paragraphs, game.paragraphs.len());
    for (index, paragraph) in game.paragraphs.iter().enumerate() {
        assert_eq!(
            serde_json::json!({"bytes":paragraph.bytes,"x":paragraph.x,"y":paragraph.y,"height":paragraph.height}),
            expected[index],
            "summary paragraph {index}, sex {}, career {}, victory {}",
            game.sex,
            game.career,
            game.victory
        );
    }
    if game.paragraphs.len() < expected.len() {
        assert!(history[7].is_empty());
        assert_eq!(
            expected.last().unwrap(),
            &serde_json::json!({"bytes":[],"x":0,"y":0,"height":0})
        );
    }
    game
}
#[test]
fn history_and_frames_match_original_x86() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../fixtures/original-ending-summary.json"
    ))
    .unwrap();
    let rules = rules();
    for case in fixture["layouts"].as_array().unwrap() {
        check_layout(case, &rules);
    }
    for (case_index, case) in fixture["cases"].as_array().unwrap().iter().enumerate() {
        let mut game = check_layout(case, &rules);
        // Empty promotion history used an uninitialized trailing paragraph
        // in the native frames; repaired termination has its own regression.
        if case["history"][7].as_array().is_some_and(Vec::is_empty) {
            continue;
        }
        for (frame_index, frame) in case["frames"].as_array().unwrap().iter().enumerate() {
            game.input(
                frame["skip"].as_bool().unwrap(),
                frame["sDown"].as_bool().unwrap(),
                frame["sUp"].as_bool().unwrap(),
            );
            game.tick(case["step"].as_u64().unwrap() as u32);
            let actual = serde_json::json!({"scrollY":game.scroll_y,"actorY":game.actor_y,"lastScrollMs":game.last_scroll_ms,"speed":game.speed,"lastFlashMs":game.last_flash_ms,"fadeStartedMs":game.fade_started_ms,
                "scrolling":game.scrolling,"showText":game.show_text,"actorEntering":game.actor_entering,"flashing":game.flashing,"flashDirty":game.flash_dirty,"flashAlternate":game.flash_alternate,
                "waiting":game.waiting,"graying":game.graying,"grayPause":game.gray_pause,"finished":game.finished,"fadingIn":game.fading_in,
                "actor":[game.actor.frame,i64::from(game.actor.last_tick),i64::from(game.actor.initial_frame)],"paletteHash":palette_hash(&game.palette),
                "basePaletteHash":palette_hash(&game.base_palette),"alternatePaletteHash":palette_hash(&game.alternate_palette)});
            for (field_index, field) in fixture["fields"].as_array().unwrap().iter().enumerate() {
                let field = field.as_str().unwrap();
                assert_eq!(
                    actual[field], frame["after"][field_index],
                    "original summary case {case_index} frame {frame_index} {field}"
                );
            }
        }
    }
}
