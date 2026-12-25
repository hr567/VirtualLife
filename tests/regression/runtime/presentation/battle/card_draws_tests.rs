use super::*;
use crate::pixels::{ImageBank, PixelCanvas};
use std::{collections::BTreeMap, path::PathBuf, sync::OnceLock};
use virtual_life_core::{
    battle::{BattleGame, BattlePhase, BattleRules},
    rng::ReplayRng,
};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn catalogs() -> &'static (Value, Value, Value, Value, Value) {
    static DATA: OnceLock<(Value, Value, Value, Value, Value)> = OnceLock::new();
    DATA.get_or_init(|| {
        let read = |path: &str| {
            serde_json::from_slice::<Value>(
                &virtual_life_integration::read(root().join(path)).unwrap(),
            )
            .unwrap()
        };
        let mut manifest = read("assets/manifest.json");
        manifest["_objects"] = Value::Object(
            a(&manifest, "/objects")
                .iter()
                .map(|object| (s(object, "/sha256").to_owned(), object.clone()))
                .collect(),
        );
        (
            manifest,
            read("assets/catalog/maps.json"),
            read("assets/catalog/rules.json"),
            read("tests/fixtures/original-battle.json"),
            read("tests/fixtures/original-battle-card-draws.json"),
        )
    })
}

fn original() -> &'static Value {
    &catalogs().3
}

fn initial_game(sequence: usize) -> (BattleGame, ReplayRng) {
    let case = &original()["sequences"][sequence];
    let rules: BattleRules = serde_json::from_value(catalogs().2["battle"].clone()).unwrap();
    let mut rng = ReplayRng::new(case["seed"].as_u64().unwrap());
    let mut game = BattleGame::new(
        serde_json::from_value(case["input"].clone()).unwrap(),
        serde_json::from_value(case["persistent"].clone()).unwrap(),
        &rules,
        &mut rng,
    )
    .unwrap();
    let before_opening = rng.clone();
    // Reach the x86 loop's clock-zero boundary through the actual public
    // opening/help/start path, without importing or rewriting a save.
    for _ in 0..26 {
        game.tick(0, &mut rng);
    }
    assert_eq!(game.phase, BattlePhase::Intro);
    assert_eq!(rng, before_opening);
    while game.help {
        game.start().unwrap();
    }
    game.start().unwrap();
    assert_eq!(game.phase, BattlePhase::Playing);
    assert_eq!(game.clock_ms, 0);
    (game, rng)
}

fn frame_evidence(record: &Value) -> Value {
    if record["after"].is_object() {
        return record["after"].clone();
    }
    Value::Object(
        a(original(), "/frameFields")
            .iter()
            .zip(a(record, "/after"))
            .map(|(name, value)| (name.as_str().unwrap().to_owned(), value.clone()))
            .collect(),
    )
}

fn replay_frame(
    game: &mut BattleGame,
    rng: &mut ReplayRng,
    sequence: usize,
    index: usize,
    tracks: &mut BTreeMap<String, Value>,
) {
    let record = &original()["sequences"][sequence]["frames"][index];
    // The original loop consumes these recorded input edges after animation
    // and dealing. They do not force an attack phase or a rendering outcome.
    game.pending_select = record["select"].as_u64().map(|value| value as usize);
    game.pending_attack = b(record, "/attack");
    let time = n(record, "/time") as u32;
    game.tick(time - game.clock_ms, rng);
    let expected = frame_evidence(record);
    let label = format!("sequence {sequence}, frame {index}, time {time}");
    let mut inspected = game.clone();
    inspected.rules.rendering = Value::Null;
    let actual = serde_json::to_value(inspected).unwrap();
    for (name, value) in expected.as_object().unwrap() {
        if ["cards", "tracks", "layers", "rngState", "rngDraws"].contains(&name.as_str()) {
            continue;
        }
        let wanted = if actual[name].is_boolean() && value.is_number() {
            json!(value.as_i64().unwrap() != 0)
        } else {
            value.clone()
        };
        assert_eq!(actual[name], wanted, "{label}: {name}");
    }
    assert_eq!(
        json!(game.cards[..game.card_count]),
        expected["cards"],
        "{label}: cards"
    );
    assert_eq!(
        u64::from(rng.state),
        expected["rngState"].as_u64().unwrap(),
        "{label}: RNG state"
    );
    assert_eq!(
        rng.draws,
        expected["rngDraws"].as_u64().unwrap(),
        "{label}: RNG draws"
    );
    for change in a(&expected, "/tracks") {
        tracks.insert(
            s(&original()["trackNames"][n(change, "/0") as usize], "").to_owned(),
            change[1].clone(),
        );
    }
    for (name, wanted) in tracks.iter() {
        let track = &game.tracks[name];
        assert_eq!(
            json!([
                track.frame,
                track.last_tick,
                i32::from(track.initial_frame),
                track.x,
                track.y
            ]),
            *wanted,
            "{label}: track {name}"
        );
    }
    let wanted: Vec<_> = a(&expected, "/layers")
        .iter()
        .map(|layer| {
            let name = s(&original()["trackNames"][n(layer, "/0") as usize], "");
            json!([game.tracks[name].resource, layer[1], layer[2], layer[3]])
        })
        .collect();
    let actual: Vec<_> = game
        .layers
        .iter()
        .map(|layer| json!([layer.resource, layer.frame, layer.x, layer.y]))
        .collect();
    assert_eq!(actual, wanted, "{label}: drawn animation layers");
}

fn compose_game(game: &BattleGame) -> SceneFrame {
    let (manifest, maps, rules, _, _) = catalogs();
    let mut frame = SceneFrame::default();
    super::compose(
        &mut frame,
        &SceneContent {
            manifest,
            maps,
            rules,
        },
        &json!({"player":{"name":"原版绘制回放"},"pending":{"kind":"battle","game":"ordinary","state":game}}),
        &PresentationState {
            screen: Screen::Game,
            ..Default::default()
        },
    );
    frame
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Draw {
    resource: String,
    x: i32,
    y: i32,
    selected: bool,
}

fn observed_draws(frame: &Value, category: &str) -> Vec<Draw> {
    a(frame, "/draws")
        .iter()
        .filter(|draw| s(draw, "/category") == category)
        .map(|draw| Draw {
            resource: s(draw, "/resource").to_owned(),
            x: n(draw, "/x"),
            y: n(draw, "/y"),
            selected: b(draw, "/selected"),
        })
        .collect()
}

fn actual_draws(frame: &SceneFrame, category: &str) -> Vec<Draw> {
    let prefix = match category {
        "hand" => "battle-card-",
        "used" => "battle-used-card-",
        "god" => "battle-god-",
        _ => panic!("unknown draw category"),
    };
    let rendering = &catalogs().2["battle"]["rendering"];
    // Preserve draw order and repeated dealing blits. IDs only identify the
    // sprite category; duplicate native calls may need distinct ID suffixes.
    frame
        .sprites
        .iter()
        .filter(|sprite| sprite.id.starts_with(prefix))
        .map(|sprite| Draw {
            resource: sprite.resource_id.clone(),
            x: sprite.x,
            y: sprite.y,
            selected: category == "hand"
                && a(rendering, "/selectedCards")
                    .iter()
                    .any(|card| s(card, "/resource") == sprite.resource_id),
        })
        .collect()
}

fn assert_replayed_draws(category: &str, sequences: &[usize]) {
    let fixture = &catalogs().4;
    assert_eq!(fixture["sourceSha256"], original()["sourceSha256"]);
    let mut mismatches = Vec::new();
    let mut compared = 0;
    for &sequence in sequences {
        let case = a(fixture, "/cases")
            .iter()
            .find(|case| n(case, "/sequence") as usize == sequence)
            .unwrap();
        for key in ["seed", "input", "persistent", "step", "mode"] {
            assert_eq!(
                case[key],
                original()["sequences"][sequence][key],
                "sequence {sequence}: independent capture {key}"
            );
        }
        let (mut game, mut rng) = initial_game(sequence);
        let mut tracks = BTreeMap::new();
        for (index, observed) in a(case, "/frames").iter().enumerate() {
            assert_eq!(n(observed, "/index") as usize, index);
            replay_frame(&mut game, &mut rng, sequence, index, &mut tracks);
            let recorded = &original()["sequences"][sequence]["frames"][index];
            for key in ["time", "select", "attack"] {
                assert_eq!(
                    observed[key], recorded[key],
                    "sequence {sequence}, frame {index}: capture {key}"
                );
            }
            assert_eq!(observed["rngState"].as_u64().unwrap(), u64::from(rng.state));
            assert_eq!(observed["rngDraws"].as_u64().unwrap(), rng.draws);
            let expected = observed_draws(observed, category);
            let actual = actual_draws(&compose_game(&game), category);
            if actual != expected {
                mismatches.push(format!("sequence {sequence}, frame {index}, phase {} -> {}: expected {expected:?}, actual {actual:?}",
                    observed["phaseBefore"], observed["attackPhase"]));
            }
            compared += 1;
        }
    }
    assert!(
        mismatches.is_empty(),
        "{category}: {} of {compared} frames differ from actual original bitmap calls; first mismatches:\n{}",
        mismatches.len(),
        mismatches
            .iter()
            .take(6)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn original_hand_cards_match_dealing_selection_and_attack_commit_draw_calls() {
    assert_replayed_draws("hand", &[0]);
}

#[test]
fn original_used_cards_match_combo_entry_and_final_drawn_frame() {
    assert_replayed_draws("used", &[0, 19]);
}

#[test]
fn original_god_words_match_helper_entry_and_exit_draw_calls() {
    assert_replayed_draws("god", &[9]);
}

fn case_draws(sequence: usize) -> &'static Value {
    a(&catalogs().4, "/cases")
        .iter()
        .find(|case| n(case, "/sequence") as usize == sequence)
        .unwrap()
}

fn assert_all_draws(game: &BattleGame, observed: &Value, label: &str) {
    let frame = compose_game(game);
    for category in ["hand", "used", "god"] {
        assert_eq!(
            actual_draws(&frame, category),
            observed_draws(observed, category),
            "{label}: {category}"
        );
    }
}

#[test]
fn original_bitmap_draw_boundaries_survive_save_roundtrips_and_upgrade_legacy_on_tick() {
    for (sequence, boundaries) in [(0, &[0, 18, 43][..]), (9, &[89, 90, 112][..])] {
        let case = case_draws(sequence);
        let (mut game, mut rng) = initial_game(sequence);
        let mut tracks = BTreeMap::new();
        for index in 0..=*boundaries.last().unwrap() {
            replay_frame(&mut game, &mut rng, sequence, index, &mut tracks);
            if !boundaries.contains(&index) {
                continue;
            }
            let label = format!("sequence {sequence}, frame {index}");
            let saved = serde_json::to_value(&game).unwrap();
            assert!(
                saved["drawnBitmaps"].is_object(),
                "{label}: new saves retain the drawn frame"
            );
            let mut restored: BattleGame = serde_json::from_value(saved.clone()).unwrap();
            assert_eq!(
                serde_json::to_value(&restored).unwrap(),
                saved,
                "{label}: complete new save roundtrip"
            );
            assert_all_draws(&restored, &case["frames"][index], &label);

            // This removes only the new optional presentation record, exactly
            // as in a save written before this field existed.
            let mut legacy_value = saved;
            legacy_value.as_object_mut().unwrap().remove("drawnBitmaps");
            let mut legacy: BattleGame = serde_json::from_value(legacy_value.clone()).unwrap();
            assert_eq!(
                serde_json::to_value(&legacy).unwrap(),
                legacy_value,
                "{label}: read-only legacy roundtrip"
            );
            let fallback = compose_game(&legacy);
            // Pin old behavior at observed before-fix boundaries instead of
            // reimplementing the entire fallback's phase-selection logic.
            if sequence == 0 && index == 0 {
                let expected = [("kba01.bmp", 500), ("kbd01.bmp", 580), ("kbe09.bmp", 580)]
                    .into_iter()
                    .map(|(file, x)| Draw {
                        resource: format!("install/pm0e/{file}"),
                        x,
                        y: 378,
                        selected: false,
                    })
                    .collect::<Vec<_>>();
                assert_eq!(
                    actual_draws(&fallback, "hand"),
                    expected,
                    "legacy first-deal fallback"
                );
            } else if sequence == 0 && index == 18 {
                assert_eq!(
                    actual_draws(&fallback, "used"),
                    vec![Draw {
                        resource: "install/pm0e/kba01.bmp".into(),
                        x: 246,
                        y: 187,
                        selected: false
                    }],
                    "legacy attack-commit fallback"
                );
            } else if sequence == 0 && index == 43 {
                assert!(
                    actual_draws(&fallback, "used").is_empty(),
                    "legacy combo-tail fallback"
                );
            } else if sequence == 9 && index == 89 {
                assert_eq!(
                    actual_draws(&fallback, "god"),
                    observed_draws(&case["frames"][90], "god"),
                    "legacy god-entry fallback"
                );
            } else if sequence == 9 && index == 112 {
                assert!(
                    actual_draws(&fallback, "god").is_empty(),
                    "legacy god-exit fallback"
                );
            }
            assert_eq!(
                serde_json::to_value(&legacy).unwrap(),
                legacy_value,
                "{label}: composing must not upgrade old saves"
            );
            assert!(
                serde_json::to_value(&legacy)
                    .unwrap()
                    .get("drawnBitmaps")
                    .is_none()
            );

            let mut restored_rng = rng.clone();
            let mut legacy_rng = rng.clone();
            replay_frame(
                &mut restored,
                &mut restored_rng,
                sequence,
                index + 1,
                &mut tracks.clone(),
            );
            replay_frame(
                &mut legacy,
                &mut legacy_rng,
                sequence,
                index + 1,
                &mut tracks.clone(),
            );
            assert_all_draws(
                &legacy,
                &case["frames"][index + 1],
                &format!("{label}: first real tick after old save"),
            );
            assert_eq!(
                legacy, restored,
                "{label}: old and new saves converge on the next actual frame"
            );
            assert_eq!(legacy_rng, restored_rng);

            if sequence == 0 && index == 43 {
                let mut help = game.clone();
                let mut help_rng = rng.clone();
                help.show_help().unwrap();
                help.tick(100, &mut help_rng);
                let saved_help = serde_json::to_value(&help).unwrap();
                assert!(a(&saved_help["drawnBitmaps"], "/hand").is_empty());
                assert!(a(&saved_help["drawnBitmaps"], "/used").is_empty());
                assert!(saved_help["drawnBitmaps"]["godEffect"].is_null());
                let frame = compose_game(&help);
                for category in ["hand", "used", "god"] {
                    assert!(actual_draws(&frame, category).is_empty());
                }
                assert_eq!(help_rng, rng, "opening help does not consume combat RNG");
            }
        }
    }
}

fn source(resource: &str) -> Vec<u8> {
    let manifest = &catalogs().0;
    let hash = s(&manifest["resources"][resource], "/sha256");
    virtual_life_integration::read(root().join(s(&manifest["_objects"][hash], "/path"))).unwrap()
}

fn rendered(mut frame: SceneFrame, bank: &mut ImageBank) -> Vec<u8> {
    // The independent bitmap/FLIC overlap excludes the approved font change.
    frame.texts.clear();
    for resource in frame
        .palette
        .iter()
        .chain(frame.palette_sections.iter().map(|part| &part.0))
        .chain(frame.sprites.iter().map(|sprite| &sprite.resource_id))
        .chain(
            frame
                .sprites
                .iter()
                .filter_map(|sprite| sprite.palette.as_ref()),
        )
    {
        if !bank.has(resource) {
            bank.insert(resource.clone(), source(resource));
        }
    }
    let mut canvas = PixelCanvas::default();
    canvas.compose(&frame, bank);
    assert!(
        bank.failures.is_empty(),
        "ordinary battle source decoding: {:?}",
        bank.failures
    );
    canvas.rgba
}

#[test]
fn original_god_effect_overlays_words_at_all_observed_opaque_intersections() {
    let fixture: Value = serde_json::from_slice(
        &virtual_life_integration::read(
            root().join("tests/fixtures/original-battle-god-overlap.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(fixture["sourceSha256"], original()["sourceSha256"]);
    assert_eq!(
        fixture["effectSourceSha256"],
        catalogs().0["resources"][s(&fixture, "/resource")]["sha256"]
    );
    for (resource, glyph) in fixture["glyphSources"].as_object().unwrap() {
        assert_eq!(
            glyph["sourceSha256"],
            catalogs().0["resources"][resource]["sha256"],
            "independent glyph bytes: {resource}"
        );
    }
    let sequence = n(&fixture, "/sequence") as usize;
    assert_eq!(sequence, 9);
    assert_eq!(fixture["originalFrames"], json!([92, 93]));
    let point = a(&fixture, "/pixels")
        .iter()
        .find(|point| n(point, "/x") == 341 && n(point, "/y") == 142)
        .unwrap();
    assert_eq!(point["expectedRgba"], json!([76, 72, 72, 255]));
    assert_eq!(point["reversedRgba"], json!([0, 0, 0, 255]));
    assert_eq!(fixture["overlap"]["opaque"], 1095);
    assert_eq!(fixture["overlap"]["visibleDifferences"], 1092);
    assert_eq!(a(&fixture, "/pixels").len(), 1092);
    let unique: std::collections::BTreeSet<_> = a(&fixture, "/pixels")
        .iter()
        .map(|pixel| (n(pixel, "/x"), n(pixel, "/y")))
        .collect();
    assert_eq!(
        unique.len(),
        1092,
        "independent overlap coordinates must not repeat"
    );
    let (mut game, mut rng) = initial_game(sequence);
    let mut tracks = BTreeMap::new();
    let mut bank = ImageBank::default();
    let mut mismatches = Vec::new();
    for index in 0..=93 {
        replay_frame(&mut game, &mut rng, sequence, index, &mut tracks);
        if !a(&fixture, "/originalFrames")
            .iter()
            .any(|value| value.as_u64() == Some(index as u64))
        {
            continue;
        }
        assert_eq!(game.palette_resource, s(&fixture, "/resource"));
        assert!(
            game.layers
                .iter()
                .any(|layer| layer.resource == s(&fixture, "/resource")
                    && layer.frame == n(&fixture, "/frame"))
        );
        let pixels = rendered(compose_game(&game), &mut bank);
        for observed in a(&fixture, "/pixels") {
            let (x, y) = (n(observed, "/x") as usize, n(observed, "/y") as usize);
            let expected: Vec<u8> = a(observed, "/expectedRgba")
                .iter()
                .map(|value| value.as_u64().unwrap() as u8)
                .collect();
            assert_eq!(expected.len(), 4);
            let actual = &pixels[(y * 640 + x) * 4..(y * 640 + x) * 4 + 4];
            if actual != expected {
                mismatches.push(format!("sequence {sequence}, frame {index}, pixel ({x},{y}): expected {expected:?}, actual {actual:?}"));
            }
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} god/word overlap pixels differ from original x86-decoded draw order; first mismatches:\n{}",
        mismatches.len(),
        mismatches
            .iter()
            .take(6)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
