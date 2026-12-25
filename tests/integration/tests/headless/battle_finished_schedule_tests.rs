//! Explicit controlled x86 battle replay attached to a real VM continuation.
//! This is not a naturally reached browser route or a forced Finished state.
use super::*;
use virtual_life_app::{
    presentation,
    scene::{PresentationState, Rect, SceneContent, SceneFrame, TextFont},
};
use virtual_life_core::{
    FrameStep, GameEffectKind, GameSession,
    battle::{BattleGame, BattlePhase, BattleRules},
    rng::ReplayRng,
};

fn fixture(path: &str) -> Value {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    serde_json::from_slice(&virtual_life_integration::read(root.join(path)).unwrap()).unwrap()
}

fn composed(app: &App) -> SceneFrame {
    let host = app.world().resource::<GameHost>();
    presentation::compose(
        &SceneContent {
            manifest: &host.catalogs["manifest"],
            maps: &host.catalogs["maps"],
            rules: &host.catalogs["rules"],
        },
        &host.snapshot,
        &host.ui,
    )
}

fn compare_native(game: &BattleGame, rng: &ReplayRng, frame: &Value) {
    let actual = serde_json::to_value(game).unwrap();
    for (field, expected) in frame["after"].as_object().unwrap() {
        match field.as_str() {
            "rngState" => assert_eq!(u64::from(rng.state), expected.as_u64().unwrap()),
            "rngDraws" => assert_eq!(rng.draws, expected.as_u64().unwrap()),
            "tracks" => {
                for (name, values) in expected.as_object().unwrap() {
                    let track = &game.tracks[name];
                    assert_eq!(
                        json!([
                            track.frame,
                            track.last_tick,
                            i32::from(track.initial_frame),
                            track.x,
                            track.y
                        ]),
                        *values,
                        "native frame {} track {name}",
                        frame["index"]
                    );
                }
            }
            "layers" => {
                let wanted = expected
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|layer| {
                        let track = &game.tracks[layer[0].as_str().unwrap()];
                        json!([track.resource, layer[1], layer[2], layer[3]])
                    })
                    .collect::<Vec<_>>();
                let observed = game
                    .layers
                    .iter()
                    .map(|layer| json!([layer.resource, layer.frame, layer.x, layer.y]))
                    .collect::<Vec<_>>();
                assert_eq!(observed, wanted, "native frame {} layers", frame["index"]);
            }
            "cards" => assert_eq!(
                serde_json::to_value(&game.cards[..game.card_count]).unwrap(),
                *expected
            ),
            _ => {
                let expected = if actual[field].is_boolean() && expected.is_number() {
                    json!(expected.as_i64().unwrap() != 0)
                } else {
                    expected.clone()
                };
                assert_eq!(
                    actual[field], expected,
                    "native frame {} field {field}",
                    frame["index"]
                );
            }
        }
    }
    assert_eq!(u64::from(game.clock_ms), frame["time"].as_u64().unwrap());
}

#[test]
fn zero_money_loss_submits_its_last_result_after_the_domain_returns_to_the_vm() {
    let native = fixture("tests/fixtures/original-battle-phase-draws.json");
    let controlled = native["controlledCases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == "zero-money-loss")
        .unwrap();
    assert_eq!(controlled["basedOnSequenceIndex"], 4);
    assert_eq!(controlled["input"]["money"], 0);
    assert_eq!(controlled["executedPrefixLength"], 91);
    assert_eq!(controlled["finished"], true);
    assert!(controlled["firstReward"].is_null());
    assert!(controlled["bonusCalls"].as_array().unwrap().is_empty());
    let previous = &controlled["frames"][0];
    let final_native = &controlled["frames"][1];
    assert_eq!(
        (previous["index"].as_u64(), previous["time"].as_u64()),
        (Some(89), Some(6390))
    );
    assert_eq!(
        (
            final_native["index"].as_u64(),
            final_native["time"].as_u64()
        ),
        (Some(90), Some(6461))
    );
    let native_draws = final_native["draws"].as_array().unwrap();
    let talk_draw = native_draws
        .iter()
        .find(|draw| draw["category"] == "talk")
        .unwrap();
    let submit = native_draws
        .iter()
        .find(|draw| draw["category"] == "submit")
        .unwrap();
    assert!(talk_draw["order"].as_u64().unwrap() < submit["order"].as_u64().unwrap());
    assert_eq!(talk_draw["crop"], json!([0, 0, 400, 100]));
    let text = talk_draw["text"].as_str().unwrap();

    let catalogs = catalog();
    let rules: BattleRules = serde_json::from_value(catalogs["rules"]["battle"].clone()).unwrap();
    let mut rng = ReplayRng::new(controlled["seed"].as_u64().unwrap());
    let mut game = BattleGame::new(
        serde_json::from_value(controlled["input"].clone()).unwrap(),
        serde_json::from_value(controlled["persistent"].clone()).unwrap(),
        &rules,
        &mut rng,
    )
    .unwrap();
    // Complete the real Opening transitions at its existing zero clock. No
    // result flag, actor frame, phase, text or RNG is assigned to reach Result.
    for _ in 0..26 {
        game.tick(0, &mut rng);
    }
    assert_eq!(game.phase, BattlePhase::Intro);
    while game.help {
        game.start().unwrap();
    }
    game.start().unwrap();
    let old = fixture("tests/fixtures/original-battle.json");
    for frame in old["sequences"][4]["frames"]
        .as_array()
        .unwrap()
        .iter()
        .take(90)
    {
        assert!(frame["select"].is_null());
        assert_eq!(frame["attack"], false);
        game.tick(
            frame["time"].as_u64().unwrap() as u32 - game.clock_ms,
            &mut rng,
        );
    }
    assert_eq!(game.phase, BattlePhase::Result);
    assert_eq!(game.text, text);
    assert!(game.bonus.is_none());
    compare_native(&game, &rng, previous);
    let mut finished = game.clone();
    let mut finished_rng = rng.clone();
    finished.tick(71, &mut finished_rng);
    assert_eq!(
        finished.phase,
        BattlePhase::Finished,
        "the genuine next loss-animation frame returns without a bonus"
    );
    assert!(finished.bonus.is_none());
    compare_native(&finished, &finished_rng, final_native);
    for (field, expected) in controlled["settled"].as_object().unwrap() {
        assert_eq!(serde_json::to_value(&finished).unwrap()[field], *expected);
    }

    let route = fixture("tests/fixtures/browser-battle-damage-text-route.json");
    assert_eq!(
        route["checkpoint"]["sha256"],
        "801cb771e1b8661decee2584995ec70e82cde5756e6026241f56d06a9be95159"
    );
    let natural: Value =
        serde_json::from_str(route["checkpoint"]["payload"].as_str().unwrap()).unwrap();
    let mut state = natural["state"].clone();
    // Controlled harness only: use the exact original replay as the active
    // game and RNG, retaining every real saved VM continuation/player field.
    state["hostActivity"]["game"] = serde_json::to_value(&game).unwrap();
    state["pending"]["state"] = serde_json::to_value(&game).unwrap();
    state["rng"] = serde_json::to_value(&rng).unwrap();
    assert_eq!(state["vm"], natural["state"]["vm"]);
    assert_eq!(state["legacyPlayer"], natural["state"]["legacyPlayer"]);
    assert_eq!(state["vm"]["pending"]["kind"], "native");
    assert_eq!(state["vm"]["pending"]["call"]["opcode"], 15);
    let mut content = catalogs["maps"].clone();
    for key in ["events", "rules", "questionnaires"] {
        content[key] = catalogs[key].clone();
    }
    let mut reference = GameSession::from_content(content).unwrap();
    // This test-only encoder calls the production restore validator. It does
    // not sign arbitrary bytes or bypass the normal save validation path.
    let payload = reference.save_test_state(state.clone()).unwrap();
    assert!(reference.validate_save(&payload).is_ok());
    let encoded: Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(encoded["state"], state);
    let response = reference.frame(FrameStep { elapsed_ms: 71 });
    assert!(response.ok, "{:?}", response.error);
    let completion = response
        .events
        .iter()
        .find(|event| event.kind == GameEffectKind::BattleCompleted)
        .unwrap();
    for (field, expected) in [
        ("hp", json!(finished.hp)),
        ("money", json!(finished.money)),
        ("experience", json!(finished.experience)),
        ("enemy", json!(finished.enemy)),
        ("result", json!(finished.return_code.unwrap())),
    ] {
        assert_eq!(
            completion.data[&field.to_owned()],
            expected,
            "native settlement before the real VM resumes: {field}"
        );
    }
    let expected_after: Value = serde_json::from_str(&reference.save()).unwrap();
    assert_ne!(expected_after["state"]["hostActivity"]["kind"], "battle");
    assert_ne!(expected_after["state"]["pending"]["kind"], "battle");

    let mut app = app();
    event(
        &mut app,
        "loadLegacy",
        json!({"payload":payload,"slot":"slot-1","sourceToken":"controlled-zero-money-native-loss"}),
    );
    frame(&mut app, 0);
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        assert_eq!(host.ui.screen, Screen::Game, "{}", host.notice);
        assert!(host.error.is_none(), "{:?}", host.error);
        host.loading = false;
    }
    assert_eq!(
        serde_json::from_str::<Value>(&saved_state(&app)).unwrap()["state"],
        state
    );
    frame(&mut app, 71);
    let settled: Value = serde_json::from_str(&saved_state(&app)).unwrap();
    assert_eq!(
        settled["state"], expected_after["state"],
        "the real schedule completes once and preserves the complete VM/business/RNG result"
    );
    assert_ne!(settled["state"]["pending"]["kind"], "battle");
    assert_ne!(settled["state"]["hostActivity"]["kind"], "battle");
    assert!(app.world().resource::<GameHost>().error.is_none());
    let final_scene = composed(&app);
    let mut failures = Vec::new();
    match final_scene
        .texts
        .iter()
        .find(|draw| draw.id == "battle-talk")
    {
        Some(draw) => {
            if draw.text != text {
                failures.push("the complete final Result text changed");
            }
            if draw.bounds != Rect::new(120, 360, 400, 100)
                || draw.line_height != 16
                || draw.font
                    != (TextFont::Gdi {
                        size: 16,
                        bold: true,
                    })
                || draw.color != [255, 255, 255, 255]
            {
                failures.push("the final Result text lost the original viewport/font request");
            }
        }
        None => failures.push("finish_battle discarded the final Result text before its submit"),
    }
    for draw in native_draws
        .iter()
        .filter(|draw| draw["category"] == "animation" || draw["category"] == "panel")
    {
        let matched = final_scene.sprites.iter().any(|sprite| {
            sprite.resource_id == draw["resource"].as_str().unwrap()
                && i64::from(sprite.x) == draw["x"].as_i64().unwrap()
                && i64::from(sprite.y) == draw["y"].as_i64().unwrap()
                && (draw["category"] != "animation"
                    || u64::from(sprite.frame) == draw["frame"].as_u64().unwrap())
        });
        if !matched {
            failures.push("finish_battle discarded a final original actor/panel submission");
        }
    }
    if !final_scene.controls.is_empty() {
        failures.push("controls became available before the final submitted Result was released");
    }
    assert!(
        failures.is_empty(),
        "zero-reward last-frame boundary after VM return: {failures:?}"
    );

    let business = saved_state(&app);
    for _ in 0..3 {
        let repeated = composed(&app);
        assert_eq!(repeated.texts, final_scene.texts);
        assert_eq!(repeated.sprites, final_scene.sprites);
        assert_eq!(
            saved_state(&app),
            business,
            "composition cannot replay settlement or consume RNG"
        );
    }
    let encoded_ui = serde_json::to_string(&app.world().resource::<GameHost>().ui).unwrap();
    let restored_ui: PresentationState = serde_json::from_str(&encoded_ui).unwrap();
    app.world_mut().resource_mut::<GameHost>().ui = restored_ui;
    assert_eq!(
        saved_state(&app),
        business,
        "restoring the final presentation cannot restore an old battle domain"
    );
    let restored_scene = composed(&app);
    assert_eq!(restored_scene.texts, final_scene.texts);
    assert_eq!(restored_scene.sprites, final_scene.sprites);
    frame(&mut app, 1);
    let next_scene = composed(&app);
    assert!(
        !next_scene.texts.iter().any(|draw| draw.id == "battle-talk"),
        "the next frame releases the completed battle presentation"
    );
    assert!(
        !next_scene
            .sprites
            .iter()
            .any(|sprite| sprite.id.starts_with("battle-")),
        "the following event/map cue replaces all retained battle layers"
    );
    assert!(app.world().resource::<GameHost>().error.is_none());
}
