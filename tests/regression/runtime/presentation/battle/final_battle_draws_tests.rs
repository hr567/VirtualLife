//! Original final-combat submissions, independently of committed state.
//!
//! The existing native fixture explicitly starts at a controlled combat-entry
//! boundary. We reuse that same baseline, then send only its real action/tick
//! stream. It is not represented as a public full-life route. Numeric size 14 is
//! the existing approved WQY adaptation environment, not an inferred original
//! DC font: the native numeric helper makes no font request or selection.
use super::*;
use crate::pixels::{GlyphAtlas, ImageBank, PixelCanvas};
use sha2::{Digest, Sha256};
use std::{path::PathBuf, sync::OnceLock};
use virtual_life_core::{
    final_battle::{FinalBattleGame, FinalBattleInput, FinalBattlePhase, FinalBattleRules},
    rng::ReplayRng,
};

struct Fixtures {
    manifest: Value,
    maps: Value,
    rules: Value,
    glyphs: Value,
    original: Value,
    draws: Value,
    gdi: Value,
    bitmaps: Value,
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixtures() -> &'static Fixtures {
    static DATA: OnceLock<Fixtures> = OnceLock::new();
    DATA.get_or_init(|| {
        let read = |path: &str| {
            serde_json::from_slice::<Value>(
                &virtual_life_integration::read(root().join(path)).unwrap(),
            )
            .unwrap()
        };
        let gdi_bytes = virtual_life_integration::read(
            root().join("tests/fixtures/final-battle-gdi-color-map.json"),
        )
        .unwrap();
        assert_eq!(
            sha256(&gdi_bytes),
            "93e69c95c28a5c60b950b5db24b2113880e34243b97ad8f7393f70be418dfd81"
        );
        let gdi: Value = serde_json::from_slice(&gdi_bytes).unwrap();
        assert_eq!(
            gdi["paletteRgbaSha256"],
            "a6e09b44dc2087a84c88167fc98aedd9eed5f834529b4a76d97ebeca6062a403"
        );
        let gdi_palette = a(&gdi, "/paletteRgba")
            .iter()
            .map(|value| u8::try_from(value.as_u64().unwrap()).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            sha256(&gdi_palette),
            gdi["paletteRgbaSha256"].as_str().unwrap()
        );
        for (name, colorref, index) in [("red", "000000ff", 81), ("white", "00ffffff", 255)] {
            assert_eq!(gdi["mappings"][name]["colorref"], colorref);
            assert_eq!(gdi["mappings"][name]["index"], index);
        }
        let mut manifest = read("assets/manifest.json");
        manifest["_objects"] = Value::Object(
            a(&manifest, "/objects")
                .iter()
                .map(|object| (s(object, "/sha256").to_owned(), object.clone()))
                .collect(),
        );
        let result = Fixtures {
            manifest,
            maps: read("assets/catalog/maps.json"),
            rules: read("assets/catalog/rules.json"),
            glyphs: read("assets/catalog/glyphs.json"),
            original: read("tests/fixtures/original-final-battle.json"),
            draws: read("tests/fixtures/original-final-battle-draws.json"),
            gdi,
            bitmaps: read("assets/catalog/native-final-battle-gdi.json"),
        };
        assert_eq!(
            result.gdi["nativeSource"]["originalExe"]["sha256"],
            result.original["sourceSha256"]
        );
        assert_eq!(
            result.draws["sourceSha256"],
            result.original["sourceSha256"]
        );
        assert_eq!(
            result.bitmaps["sourceSha256"],
            result.original["sourceSha256"]
        );
        assert_eq!(
            result.bitmaps["paletteRgbaSha256"],
            result.gdi["paletteRgbaSha256"]
        );
        assert_eq!(
            result.draws["verification"],
            json!({"completeOldFramesMatched":400,"drawCalls":2601,
            "numberCalls":800,"handCalls":1793,"selectedAnimationCalls":8})
        );
        for (resource, observed) in result.draws["resources"].as_object().unwrap() {
            assert_eq!(
                observed["sourceSha256"],
                result.manifest["resources"][resource]["sha256"]
            );
        }
        for (pointer, object) in result.draws["constructorObjects"].as_object().unwrap() {
            assert_eq!(
                object["constructorArguments"],
                result.rules["finalBattle"]["runtimeObjects"][pointer]
            );
            assert_eq!(object["flcHeader"]["frames"], 2);
            assert_eq!(
                object["initializedFields"],
                json!({"frame":0,"previousFrame":0,"lastTick":0,"first":true})
            );
        }
        result
    })
}

fn content() -> SceneContent<'static> {
    let f = fixtures();
    SceneContent {
        manifest: &f.manifest,
        maps: &f.maps,
        rules: &f.rules,
    }
}

fn initial_game(case: &Value) -> (FinalBattleGame, FinalBattleRules, ReplayRng) {
    let original = &fixtures().original["sequences"][n(case, "/sequenceIndex") as usize];
    for key in ["seed", "initial", "strategy"] {
        assert_eq!(case[key], original[key], "native baseline {key}");
    }
    let rules: FinalBattleRules =
        serde_json::from_value(fixtures().rules["finalBattle"].clone()).unwrap();
    let mut game = FinalBattleGame::new(
        FinalBattleInput {
            sex: 0,
            career: -1,
            life_level: 1,
            equipped_count: 0,
            valuation: [0; 14],
        },
        &rules,
    )
    .unwrap();
    // Exactly the pre-existing x86 combat harness's initial memory, also used
    // by final_battle::tests::combat_loop_matches_original_x86_frames_and_rng.
    // No expected after-state, card selection, draw record or RNG is injected.
    game.phase = FinalBattlePhase::Playing;
    game.hp = 30000;
    game.displayed_hp = 30000;
    game.power = 20;
    let mut value = serde_json::to_value(&game).unwrap();
    for (key, initial) in original["initial"].as_object().unwrap() {
        value[key] = initial.clone();
    }
    game = serde_json::from_value(value).unwrap();
    assert!(game.valid_saved_state(&rules));
    (game, rules, ReplayRng::new(case["seed"].as_u64().unwrap()))
}

fn replay(
    game: &mut FinalBattleGame,
    rules: &FinalBattleRules,
    rng: &mut ReplayRng,
    case: &Value,
    index: usize,
) {
    let sequence = n(case, "/sequenceIndex") as usize;
    let record = &fixtures().original["sequences"][sequence]["frames"][index];
    let observed = &case["frames"][index];
    if let Some(action) = record["action"].as_str() {
        game.action(
            action,
            record["index"].as_u64().map(|index| index as usize),
            rules,
        )
        .unwrap();
    }
    game.tick(record["elapsedMs"].as_u64().unwrap() as u32, rules, rng)
        .unwrap();
    let actual = serde_json::to_value(&*game).unwrap();
    for (key, expected) in record["after"].as_object().unwrap() {
        let actual_field = match key.as_str() {
            "rngState" => json!(rng.state),
            "rngDraws" => json!(rng.draws),
            _ => actual[key].clone(),
        };
        assert_eq!(
            actual_field, *expected,
            "sequence {sequence}, frame {index}: original {key}"
        );
    }
    assert_eq!(game.clock_ms, n(observed, "/time") as u32);
    assert_eq!(observed["elapsedMs"], record["elapsedMs"]);
    assert_eq!(observed["action"], record["action"]);
    assert_eq!(observed["indexArg"], record["index"]);
    assert_eq!(observed["rngState"], json!(rng.state));
    assert_eq!(observed["rngDraws"], json!(rng.draws));
}

fn compose_game(game: &FinalBattleGame, ui: &mut PresentationState, elapsed_ms: u32) -> SceneFrame {
    let snapshot = json!({"player":{"name":"最终战原提交回放"},"pending":{"kind":"battle","game":"final","state":game}});
    // This is the same post-domain-frame presentation update used by the host,
    // including the existing independent hover/selection clock state.
    super::update(&content(), &snapshot, ui, elapsed_ms);
    let before = serde_json::to_value(game).unwrap();
    let mut frame = SceneFrame::default();
    super::compose(&mut frame, &content(), &snapshot, ui);
    assert_eq!(
        serde_json::to_value(game).unwrap(),
        before,
        "compose is read-only"
    );
    frame
}

#[test]
fn final_shop_submits_its_opaque_farewell_before_starting_the_movie() {
    let rules: FinalBattleRules =
        serde_json::from_value(fixtures().rules["finalBattle"].clone()).unwrap();
    let mut game = FinalBattleGame::new(
        FinalBattleInput {
            sex: 0,
            career: -1,
            life_level: 1,
            equipped_count: 0,
            valuation: [0; 14],
        },
        &rules,
    )
    .unwrap();
    game.phase = FinalBattlePhase::Shop;
    game.shop_panel_y = 2;
    game.money = 2_000;
    let prior = game.shop_message.clone();
    let mut rng = ReplayRng::new(42);
    game.action("continue", None, &rules).unwrap();
    game.tick(1, &rules, &mut rng).unwrap();
    let mut restored: FinalBattleGame =
        serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(restored.shop_farewell.as_deref(), Some(prior.as_str()));
    let ui = PresentationState {
        screen: Screen::Game,
        pointer: (296, 240),
        ..Default::default()
    };
    let snapshot =
        |game: &FinalBattleGame| json!({"pending":{"kind":"battle","game":"final","state":game}});
    let frame = crate::presentation::compose(&content(), &snapshot(&restored), &ui);
    assert!(frame.controls.is_empty() && frame.video.is_none());
    let overlay = frame
        .sprites
        .iter()
        .find(|sp| sp.id == "final-shop-farewell")
        .unwrap();
    assert_eq!(
        (overlay.x, overlay.y, &overlay.transparent),
        (328, 3, &Transparency::Opaque)
    );
    assert_eq!(overlay.resource_id, "install/endfight/pm0x01.bmp");
    let normal = frame
        .texts
        .iter()
        .find(|line| line.id == "final-dialogue")
        .unwrap();
    let farewell = frame
        .texts
        .iter()
        .find(|line| line.id == "final-farewell-line")
        .unwrap();
    assert_eq!(normal.text, prior);
    assert_eq!(farewell.text, restored.shop_message);
    assert!(overlay.z > normal.z && overlay.z > farewell.z);
    let cursor = frame
        .sprites
        .iter()
        .find(|sp| sp.id == "shell-cursor")
        .unwrap();
    assert_eq!(cursor.resource_id, "install/public/mouse10.bmp");
    assert_eq!(cursor.source, Some(Rect::new(0, 0, 24, 24)));
    assert!(cursor.z > overlay.z);

    restored.tick(101, &rules, &mut rng).unwrap();
    let video = crate::presentation::compose(&content(), &snapshot(&restored), &ui);
    assert_eq!(video.video.unwrap().time_ms, 0);
    assert!(restored.shop_farewell.is_none());
    assert_eq!(rng.draws, 0);
}

#[test]
fn final_opening_submits_black_before_the_first_combat_update() {
    let rules: FinalBattleRules =
        serde_json::from_value(fixtures().rules["finalBattle"].clone()).unwrap();
    for skip in [false, true] {
        let mut game = FinalBattleGame::new(
            FinalBattleInput {
                sex: 0,
                career: -1,
                life_level: 1,
                equipped_count: 0,
                valuation: [0; 14],
            },
            &rules,
        )
        .unwrap();
        let mut ui = PresentationState::default();
        let mut rng = ReplayRng::new(42);
        game.phase = FinalBattlePhase::Opening;
        if skip {
            game.action("continue", None, &rules).unwrap();
        } else {
            game.clock_ms = rules.opening_duration_ms - 1;
        }
        game.tick(1, &rules, &mut rng).unwrap();
        let mut game: FinalBattleGame =
            serde_json::from_value(serde_json::to_value(game).unwrap()).unwrap();
        let frame = compose_game(&game, &mut ui, 1);
        assert_eq!(game.phase, FinalBattlePhase::Playing);
        assert!(game.drawn_opening_clear && game.cards.is_empty());
        assert_eq!(rng.draws, 0);
        assert!(
            frame.video.is_none()
                && frame.controls.is_empty()
                && frame.sprites.is_empty()
                && frame.texts.is_empty()
        );
        assert!(frame.sounds.is_empty());
        let mut canvas = PixelCanvas::default();
        canvas.compose(&frame, &mut ImageBank::default());
        assert!(
            canvas
                .rgba
                .chunks_exact(4)
                .all(|pixel| pixel == [0, 0, 0, 255])
        );
        game.tick(1, &rules, &mut rng).unwrap();
        assert!(!game.drawn_opening_clear);
        assert_eq!(game.cards.len(), 5);
        assert_eq!(rng.draws, 15);
        assert!(
            compose_game(&game, &mut ui, 1)
                .sprites
                .iter()
                .any(|sprite| sprite.id == "final-background")
        );
    }
}

fn numeric_inventory(frame: &SceneFrame) -> Vec<Value> {
    ["final-attack-value", "final-defense-value"]
        .into_iter()
        .filter_map(|id| {
            frame.texts.iter().find(|text| text.id == id).map(|text| {
                json!({
                    "text":text.text,"x":text.bounds.x,"y":text.bounds.y,"color":text.color,
                })
            })
        })
        .collect()
}

fn wanted_numbers(observed: &Value) -> Vec<Value> {
    a(observed, "/draws")
        .iter()
        .filter(|draw| s(draw, "/kind") == "number")
        .map(|draw| {
            assert_eq!(draw["fontRequests"], json!([]));
            assert_eq!(draw["fontSelections"], json!([]));
            assert_eq!(
                a(draw, "/deviceCalls")
                    .iter()
                    .map(|call| s(call, "/helper"))
                    .collect::<Vec<_>>(),
                ["00458C50", "00458C90", "00458C70"]
            );
            let color = n(draw, "/color") as u32;
            json!({"text":draw["text"],"x":draw["x"],"y":draw["y"],
            "color":[color as u8,(color>>8)as u8,(color>>16)as u8,255]})
        })
        .collect()
}

fn card_sprite(sprite: &SceneSprite) -> bool {
    sprite.id.starts_with("final-card-")
}

fn sprite_inventory(frame: &SceneFrame) -> Vec<Value> {
    let mut sprites = frame
        .sprites
        .iter()
        .enumerate()
        .filter(|(_, sprite)| card_sprite(sprite))
        .collect::<Vec<_>>();
    sprites.sort_by_key(|(index, sprite)| (sprite.z, *index));
    sprites.into_iter().map(|(_,sprite)| json!({"resource":sprite.resource_id,"x":sprite.x,"y":sprite.y,
        "frame":sprite.frame,"sourceRect":sprite.source.map(|rect| [rect.x,rect.y,rect.width as i32,rect.height as i32])})).collect()
}

fn wanted_sprites(observed: &Value) -> Vec<Value> {
    a(observed, "/draws")
        .iter()
        .filter(|draw| s(draw, "/kind") != "number")
        .map(|draw| {
            json!({"resource":draw["resource"],"x":draw["x"],"y":draw["y"],
            "frame":draw["frame"].as_u64().unwrap_or(0),"sourceRect":draw["sourceRect"]})
        })
        .collect()
}

#[test]
fn original_final_numeric_submissions_precede_selection_recalculation_and_item_effects() {
    let mut mismatches = Vec::new();
    let mut compared = 0;
    for case in a(&fixtures().draws, "/cases") {
        let (mut game, rules, mut rng) = initial_game(case);
        let mut ui = PresentationState {
            screen: Screen::Game,
            ..Default::default()
        };
        for (index, observed) in a(case, "/frames").iter().enumerate() {
            replay(&mut game, &rules, &mut rng, case, index);
            let frame = compose_game(&game, &mut ui, n(observed, "/elapsedMs") as u32);
            let wanted = wanted_numbers(observed);
            let actual = numeric_inventory(&frame);
            if actual != wanted {
                mismatches.push(format!(
                    "sequence {} frame {index} @{}ms: wanted {wanted:?}, actual {actual:?}",
                    case["sequenceIndex"], game.clock_ms
                ));
            }
            compared += wanted.len();
        }
    }
    assert_eq!(compared, 800);
    assert!(
        mismatches.is_empty(),
        "{} of 400 final frames submit different numeric values/positions/colors; first differences:\n{}",
        mismatches.len(),
        mismatches
            .iter()
            .take(8)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn original_final_hand_and_independent_selected_animations_preserve_every_submission_order() {
    let mut mismatches = Vec::new();
    let mut compared = 0;
    for case in a(&fixtures().draws, "/cases") {
        let (mut game, rules, mut rng) = initial_game(case);
        let mut ui = PresentationState {
            screen: Screen::Game,
            ..Default::default()
        };
        for (index, observed) in a(case, "/frames").iter().enumerate() {
            replay(&mut game, &rules, &mut rng, case, index);
            let frame = compose_game(&game, &mut ui, n(observed, "/elapsedMs") as u32);
            let wanted = wanted_sprites(observed);
            let actual = sprite_inventory(&frame);
            if actual != wanted {
                mismatches.push(format!(
                    "sequence {} frame {index} @{}ms: wanted {wanted:?}, actual {actual:?}",
                    case["sequenceIndex"], game.clock_ms
                ));
            }
            compared += wanted.len();
        }
    }
    assert_eq!(compared, 1801);
    assert!(
        mismatches.is_empty(),
        "{} of 400 final frames differ in original hand/selected-FLIC submission inventory; first differences:\n{}",
        mismatches.len(),
        mismatches
            .iter()
            .take(8)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

fn source(resource: &str) -> Vec<u8> {
    let manifest = &fixtures().manifest;
    let hash = s(&manifest["resources"][resource], "/sha256");
    virtual_life_integration::read(root().join(s(&manifest["_objects"][hash], "/path"))).unwrap()
}

fn image_bank() -> ImageBank {
    let mut bank = ImageBank::default();
    let mut glyphs: GlyphAtlas = serde_json::from_value(fixtures().glyphs.clone()).unwrap();
    glyphs
        .set_pixels(source(crate::font::UI_FONT_RESOURCE))
        .unwrap();
    bank.glyphs = Some(glyphs);
    bank
}

fn scoped_actual(frame: &SceneFrame) -> SceneFrame {
    // Isolate all scoped submissions over the same original combat palette.
    // No product sprite is used to construct the expected hand or glyph layout.
    SceneFrame {
        palette: frame.palette.clone(),
        palette_sections: frame.palette_sections.clone(),
        sprites: frame
            .sprites
            .iter()
            .filter(|sprite| card_sprite(sprite))
            .cloned()
            .collect(),
        texts: frame
            .texts
            .iter()
            .filter(|text| {
                ["final-attack-value", "final-defense-value"].contains(&text.id.as_str())
            })
            .cloned()
            .collect(),
        ..Default::default()
    }
}

fn hex_bytes(value: &str) -> Vec<u8> {
    assert_eq!(value.len() % 2, 0);
    (0..value.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&value[i..i + 2], 16).unwrap())
        .collect()
}

fn original_pixels(observed: &Value, actual: &SceneFrame, glyphs: &GlyphAtlas) -> Vec<u8> {
    let evidence = &fixtures().draws["pixelEvidence"];
    assert_eq!(
        actual.palette.as_deref(),
        evidence["backgroundFirstFrame"]["resource"].as_str()
    );
    assert!(actual.palette_sections.is_empty());
    let palette = a(evidence, "/paletteRgba")
        .iter()
        .map(|channel| channel.as_u64().unwrap() as u8)
        .collect::<Vec<_>>();
    assert_eq!(palette.len(), 1024);
    assert_eq!(
        sha256(&palette),
        fixtures().gdi["paletteRgbaSha256"].as_str().unwrap()
    );
    assert_eq!(evidence["paletteRgba"], fixtures().gdi["paletteRgba"]);
    let mut rgba = vec![0; 640 * 480 * 4];
    for pixel in rgba.chunks_exact_mut(4) {
        pixel[3] = 255;
    }
    for draw in a(observed, "/draws") {
        let (x, y) = (n(draw, "/x"), n(draw, "/y"));
        if s(draw, "/kind") == "number" {
            let color = n(draw, "/color") as u32;
            // Recorded modern offscreen GDI maps COLORREF into this exact
            // display palette. This does not establish Win9x or glyph fidelity;
            // the explicit WQY14 layout below remains unchanged.
            let colorref = format!("{color:08x}");
            let mapping = fixtures().gdi["mappings"]
                .as_object()
                .unwrap()
                .values()
                .find(|mapping| mapping["colorref"].as_str() == Some(colorref.as_str()))
                .expect("Original numeric COLORREF requires a fixed GDI observation");
            let index = u8::try_from(mapping["index"].as_u64().unwrap()).unwrap() as usize;
            let color: [u8; 4] = palette[index * 4..index * 4 + 4].try_into().unwrap();
            assert_eq!(json!(color), mapping["rgba"]);
            let mut pen = x;
            for ch in s(draw, "/text").chars() {
                assert!(ch.is_ascii_digit() || ch == '-');
                // Independently place the whole observed string using the
                // explicitly retained WQY14 condition. No SceneText layout or
                // product text renderer supplies these expected pixels.
                let glyph = glyphs.glyph(ch, 14, false).unwrap();
                for gy in 0..glyph.height {
                    for gx in 0..glyph.width() {
                        let alpha = glyph.alpha(gx, gy);
                        assert!(alpha == 0 || alpha == 255);
                        if alpha == 255 {
                            let (px, py) = (pen + gx as i32, y + gy as i32);
                            assert!((0..640).contains(&px) && (360..480).contains(&py));
                            let start = (py as usize * 640 + px as usize) * 4;
                            rgba[start..start + 4].copy_from_slice(&color);
                        }
                    }
                }
                pen += glyph.advance();
            }
        } else {
            let (indices, source_width, width, height, key) = if s(draw, "/kind") == "hand" {
                let resource = s(draw, "/resource");
                let raw = source(resource);
                let u16_at = |at| u16::from_le_bytes(raw[at..at + 2].try_into().unwrap());
                let u32_at = |at| u32::from_le_bytes(raw[at..at + 4].try_into().unwrap());
                assert_eq!(&raw[..2], b"BM");
                assert_eq!(u16_at(28), 8);
                assert_eq!(u32_at(30), 0);
                let (sw, sh) = (u32_at(18) as usize, u32_at(22) as usize);
                assert!(sw > 0 && sh > 0 && sh < 1000);
                let pitch = (sw + 3) & !3;
                let offset = u32_at(10) as usize;
                let mut plane = Vec::with_capacity(sw * sh);
                for row in 0..sh {
                    plane.extend_from_slice(
                        &raw[offset + (sh - 1 - row) * pitch..offset + (sh - 1 - row) * pitch + sw],
                    );
                }
                let mut table = std::array::from_fn::<_, 256, _>(|index| index as u8);
                let changes = fixtures().bitmaps["indexMaps"][resource]
                    .as_array()
                    .unwrap();
                for pair in changes {
                    table[n(pair, "/0") as usize] = n(pair, "/1") as u8;
                }
                for index in &mut plane {
                    *index = table[*index as usize];
                }
                let (width, height) = if draw["sourceRect"].is_array() {
                    assert_eq!(draw["sourceRect"], json!([0, 0, 55, 66]));
                    (55, 66)
                } else {
                    (sw, sh)
                };
                (plane, sw, width, height, n(draw, "/transparentIndex") as u8)
            } else {
                assert_eq!(s(draw, "/kind"), "selectedAnimation");
                let native = &evidence["selectedAnimation"];
                assert_eq!(draw["resource"], native["resource"]);
                let frame = &native["frames"][n(draw, "/frame") as usize];
                assert_eq!(frame["frame"], draw["frame"]);
                let width = n(native, "/width") as usize;
                let height = n(native, "/height") as usize;
                let plane = hex_bytes(s(frame, "/indicesHex"));
                assert_eq!(plane.len(), width * height);
                let key = hex_bytes(s(&native["frames"][0], "/indicesHex"))[0];
                assert!(b(draw, "/firstPixelTransparent"));
                (plane, width, width, height, key)
            };
            for sy in 0..height {
                for sx in 0..width {
                    let index = indices[sy * source_width + sx];
                    if index == key {
                        continue;
                    }
                    let (px, py) = (x + sx as i32, y + sy as i32);
                    if !(0..640).contains(&px) || !(360..480).contains(&py) {
                        continue;
                    }
                    let start = (py as usize * 640 + px as usize) * 4;
                    rgba[start..start + 4]
                        .copy_from_slice(&palette[index as usize * 4..index as usize * 4 + 4]);
                }
            }
        }
    }
    rgba
}

fn render(frame: &SceneFrame, bank: &mut ImageBank) -> Vec<u8> {
    for resource in frame
        .palette
        .iter()
        .chain(frame.palette_sections.iter().map(|part| &part.0))
        .chain(frame.sprites.iter().map(|sprite| &sprite.resource_id))
    {
        if !bank.has(resource) {
            bank.insert(resource.clone(), source(resource));
        }
    }
    let mut canvas = PixelCanvas::default();
    canvas.compose(frame, bank);
    assert!(
        bank.failures.is_empty(),
        "final native draw resource decoding: {:?}",
        bank.failures
    );
    canvas.rgba
}

#[test]
fn original_final_draw_boundaries_match_complete_lower_canvas_and_survive_roundtrip() {
    let mut bank = image_bank();
    let mut mismatches = Vec::new();
    let mut frames_compared = 0;
    for (sequence, boundaries) in [
        (
            0,
            &[0, 5, 6, 28, 29, 30, 31, 32, 33, 104, 105, 106, 107][..],
        ),
        (1, &[29, 30, 31, 32, 33][..]),
        (6, &[29, 30, 31, 32, 33, 34][..]),
    ] {
        let case = a(&fixtures().draws, "/cases")
            .iter()
            .find(|case| n(case, "/sequenceIndex") == sequence)
            .unwrap();
        let (mut game, rules, mut rng) = initial_game(case);
        let mut ui = PresentationState {
            screen: Screen::Game,
            ..Default::default()
        };
        for index in 0..=*boundaries.last().unwrap() {
            let observed = &case["frames"][index];
            replay(&mut game, &rules, &mut rng, case, index);
            let composed = compose_game(&game, &mut ui, n(observed, "/elapsedMs") as u32);
            if !boundaries.contains(&index) {
                continue;
            }
            let actual = render(&scoped_actual(&composed), &mut bank);
            let wanted = original_pixels(observed, &composed, bank.glyphs.as_ref().unwrap());
            let mut changed = 0;
            let mut first = None;
            for y in 360..480 {
                for x in 0..640 {
                    let start = (y * 640 + x) * 4;
                    if actual[start..start + 4] != wanted[start..start + 4] {
                        changed += 1;
                        first.get_or_insert((x, y));
                    }
                }
            }
            if changed > 0 {
                mismatches.push(format!("sequence {sequence} frame {index}: {changed}/76800 pixels differ; first {first:?}"));
            }
            let encoded = serde_json::to_value(&game).unwrap();
            let restored: FinalBattleGame = serde_json::from_value(encoded.clone()).unwrap();
            assert_eq!(serde_json::to_value(&restored).unwrap(), encoded);
            let snapshot = json!({"player":{"name":"最终战原提交回放"},"pending":{"kind":"battle","game":"final","state":restored}});
            let mut roundtrip = SceneFrame::default();
            super::compose(&mut roundtrip, &content(), &snapshot, &ui);
            assert_eq!(
                render(&scoped_actual(&roundtrip), &mut bank),
                actual,
                "sequence {sequence} frame {index}: roundtrip changes a submitted frame"
            );
            frames_compared += 1;
        }
    }
    assert_eq!(frames_compared, 24);
    assert!(
        mismatches.is_empty(),
        "{} of 24 original final draw boundaries differ across the complete 640x120 lower canvas; first differences:\n{}",
        mismatches.len(),
        mismatches
            .iter()
            .take(12)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
