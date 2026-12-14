//! Original recorded inputs plus one extra, legal loop at 6900ms. The second
//! hit then precedes the target timer: its FLC object still owns decoded frame 3.
use super::*;
use virtual_life_core::{fist::FistGame, rng::ReplayRng};

fn draw(game: &FistGame) -> SceneFrame {
    let c = SceneContent {
        manifest: &Value::Null,
        maps: &Value::Null,
        rules: &Value::Null,
    };
    let ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    compose(
        &c,
        &json!({"pending":{"kind":"minigame","game":"fist","state":game}}),
        &ui,
    )
}
fn frame(game: &FistGame) -> u32 {
    draw(game)
        .sprites
        .iter()
        .find(|s| s.id == "fist-target")
        .unwrap()
        .frame
}
fn advance(game: &mut FistGame, now: u32) {
    let mut rng = ReplayRng::new(42);
    game.tick(now.wrapping_sub(game.clock_ms), &mut rng)
        .unwrap();
    assert_eq!(rng.draws, 0);
}
fn second_hit() -> FistGame {
    let original: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/original-fist.json"
    ))
    .unwrap();
    let mut game = FistGame::new(1000);
    game.start().unwrap();
    for row in original["sequences"][0]["frames"].as_array().unwrap() {
        let now = row["time"].as_u64().unwrap() as u32;
        if now > 6896 {
            break;
        }
        game.input(
            row["left"].as_bool().unwrap(),
            row["right"].as_bool().unwrap(),
            row["fire"].as_bool().unwrap(),
        );
        advance(&mut game, now);
        let actual = json!(&game);
        for (key, expected) in row["after"].as_object().unwrap() {
            assert_eq!(&actual[key], expected, "original state at {now}: {key}");
        }
    }
    assert_eq!(
        (game.combo, game.target_state, game.strike_frame),
        (1, 1, 6)
    );
    advance(&mut game, 6900);
    assert_eq!(
        (game.target_state, game.target_frame, game.target_last_tick),
        (1, 3, 6900)
    );
    advance(&mut game, 6912);
    assert_eq!(
        (game.combo, game.target_state, game.target_frame),
        (2, 6, -1)
    );
    game
}

#[test]
fn repeated_hit_keeps_the_last_decoded_target_until_the_strict_timer_expires() {
    let mut game = second_hit();
    assert_eq!(
        frame(&game),
        3,
        "0040D924 bypasses SetFrame; 0040DB9E draws the retained boss04 surface"
    );
    assert!(!draw(&game).sprites.iter().any(|s| s.id == "fist-hit"));
    advance(&mut game, 6950);
    assert_eq!(frame(&game), 3, "exactly 50ms does not decode");
    advance(&mut game, 6951);
    assert_eq!(frame(&game), 0);
    assert!(draw(&game).sprites.iter().any(|s| s.id == "fist-hit"));
}

#[test]
fn retained_target_survives_round_trip_help_and_result_capture() {
    let mut game = second_hit();
    game = serde_json::from_value(json!(&game)).unwrap();
    assert_eq!(frame(&game), 3);
    game.show_help().unwrap();
    assert_eq!(frame(&game), 3);
    advance(&mut game, 6913);
    game.start().unwrap();
    game.remaining_seconds = 1;
    game.second_last_tick = 5914;
    advance(&mut game, 6914);
    assert_eq!(game.phase, virtual_life_core::fist::FistPhase::ResultPause);
    assert_eq!(frame(&game), 3);
    advance(&mut game, 7914);
    assert_eq!(
        frame(&game),
        3,
        "result draws the captured last gameplay surface"
    );
    let fresh = FistGame::new(1000);
    assert_eq!(fresh.target_frame, -1);
    let mut legacy = json!(&game);
    legacy.as_object_mut().unwrap().remove("targetFrames");
    assert!(serde_json::from_value::<FistGame>(legacy).is_ok());
}

#[test]
fn original_fist_keeps_four_decoded_objects_and_only_updates_one_after_the_timer() {
    let source: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/original-fist-draws.json"
    ))
    .unwrap();
    for (group, address, instruction) in [
        ("targetConstruction", "0040D148", "call 004585A0"),
        ("targetConstruction", "0040D15D", "cmp ebx,10h"),
        ("hitResetAndTimer", "0040D884", "mov word ptr [esp+42h],ax"),
        ("hitResetAndTimer", "0040D924", "jle 0040DB37"),
        ("targetDecodeAndDraw", "0040DB2A", "call 004585A0"),
        ("targetDecodeAndDraw", "0040DB9E", "call 00458570"),
        (
            "targetDecodeAndDraw",
            "0040DBA8",
            "cmp word ptr [esp+42h],0",
        ),
        ("setFrame", "004585AE", "mov dword ptr [ecx+1Ch],edx"),
    ] {
        let row = source[group]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["address"] == address)
            .unwrap();
        assert_eq!(row["instruction"], instruction);
    }
}
