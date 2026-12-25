//! Original TextOutA submissions determine damage text, placement and timing.
//! Both complete scenes use the approved WQY replacement glyphs; these pixel
//! comparisons do not claim to reproduce Windows GDI glyph rasterization.
use super::*;
use crate::pixels::{GlyphAtlas, ImageBank, PixelCanvas};
use std::{collections::BTreeMap, path::PathBuf, sync::OnceLock};
use virtual_life_core::{
    battle::{BattleGame, BattlePhase, BattleRules},
    rng::ReplayRng,
};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

struct Fixtures {
    manifest: Value,
    maps: Value,
    rules: Value,
    glyphs: Value,
    original: Value,
    native: Value,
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
        let mut manifest = read("assets/manifest.json");
        manifest["_objects"] = Value::Object(
            a(&manifest, "/objects")
                .iter()
                .map(|object| (s(object, "/sha256").to_owned(), object.clone()))
                .collect(),
        );
        Fixtures {
            manifest,
            maps: read("assets/catalog/maps.json"),
            rules: read("assets/catalog/rules.json"),
            glyphs: read("assets/catalog/glyphs.json"),
            original: read("tests/fixtures/original-battle.json"),
            native: read("tests/fixtures/original-battle-damage-text.json"),
        }
    })
}

fn initial_game(sequence: usize) -> (BattleGame, ReplayRng) {
    let case = &fixtures().original["sequences"][sequence];
    let rules: BattleRules = serde_json::from_value(fixtures().rules["battle"].clone()).unwrap();
    let mut rng = ReplayRng::new(case["seed"].as_u64().unwrap());
    let mut game = BattleGame::new(
        serde_json::from_value(case["input"].clone()).unwrap(),
        serde_json::from_value(case["persistent"].clone()).unwrap(),
        &rules,
        &mut rng,
    )
    .unwrap();
    let before_opening = rng.clone();
    for _ in 0..26 {
        game.tick(0, &mut rng);
    }
    assert_eq!(game.phase, BattlePhase::Intro);
    assert_eq!(rng, before_opening, "opening must not consume combat RNG");
    while game.help {
        game.start().unwrap();
    }
    game.start().unwrap();
    assert_eq!(game.phase, BattlePhase::Playing);
    assert_eq!(game.clock_ms, 0);
    (game, rng)
}

fn original_after(frame: &Value, tracks: &mut serde_json::Map<String, Value>) -> Value {
    let original = &fixtures().original;
    let mut expected = if frame["after"].is_array() {
        Value::Object(
            a(original, "/frameFields")
                .iter()
                .zip(a(frame, "/after"))
                .map(|(name, value)| (name.as_str().unwrap().to_owned(), value.clone()))
                .collect(),
        )
    } else {
        frame["after"].clone()
    };
    if expected["tracks"].is_array() {
        for change in a(&expected, "/tracks") {
            tracks.insert(
                original["trackNames"][n(&change[0], "") as usize]
                    .as_str()
                    .unwrap()
                    .into(),
                change[1].clone(),
            );
        }
        expected["tracks"] = Value::Object(tracks.clone());
        for layer in expected["layers"].as_array_mut().unwrap() {
            layer[0] = original["trackNames"][n(&layer[0], "") as usize].clone();
        }
    }
    expected
}

fn assert_after(game: &BattleGame, rng: &ReplayRng, expected: &Value, label: &str) {
    let mut inspected = game.clone();
    inspected.rules.rendering = Value::Null;
    let actual = serde_json::to_value(inspected).unwrap();
    for (field, value) in expected.as_object().unwrap() {
        if ["cards", "tracks", "layers", "rngState", "rngDraws"].contains(&field.as_str()) {
            continue;
        }
        let wanted = if actual[field].is_boolean() && value.is_number() {
            json!(value.as_i64().unwrap() != 0)
        } else {
            value.clone()
        };
        assert_eq!(actual[field], wanted, "{label}: {field}");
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
    for (name, wanted) in expected["tracks"].as_object().unwrap() {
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
    let wanted = a(expected, "/layers")
        .iter()
        .map(|layer| {
            json!([
                game.tracks[s(&layer[0], "")].resource,
                layer[1],
                layer[2],
                layer[3]
            ])
        })
        .collect::<Vec<_>>();
    let actual = game
        .layers
        .iter()
        .map(|layer| json!([layer.resource, layer.frame, layer.x, layer.y]))
        .collect::<Vec<_>>();
    assert_eq!(actual, wanted, "{label}: animation calls");
}

type Replayed = BTreeMap<(usize, usize), (BattleGame, ReplayRng)>;

fn replays() -> &'static Replayed {
    static DATA: OnceLock<Replayed> = OnceLock::new();
    DATA.get_or_init(|| {
        let data = fixtures();
        assert_eq!(data.native["sourceSha256"], data.original["sourceSha256"]);
        assert_eq!(
            data.native["sourceSha256"],
            "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
        );
        assert_eq!(
            data.native["verification"]["matchedFrameFields"],
            data.original["frameFields"]
        );
        assert_eq!(data.native["verification"]["matchedFrames"], 2620);
        let mut replays = BTreeMap::new();
        for case in a(&data.native, "/cases") {
            let sequence = n(case, "/sequenceIndex") as usize;
            for key in ["seed", "input", "persistent", "step", "mode"] {
                assert_eq!(
                    case[key], data.original["sequences"][sequence][key],
                    "native sequence {sequence}: {key}"
                );
            }
            let frames = a(case, "/frames");
            assert!(!frames.is_empty());
            assert!(
                frames
                    .windows(2)
                    .all(|pair| n(&pair[0], "/index") < n(&pair[1], "/index"))
            );
            let (mut game, mut rng) = initial_game(sequence);
            let mut tracks = serde_json::Map::new();
            let mut selected = frames.iter().peekable();
            for index in 0..=n(frames.last().unwrap(), "/index") as usize {
                let record = &data.original["sequences"][sequence]["frames"][index];
                // Only recorded input edges enter the game. No damage, timer,
                // phase, card, track, RNG or drawing-history state is injected.
                game.pending_select = record["select"].as_u64().map(|value| value as usize);
                game.pending_attack = b(record, "/attack");
                game.tick(n(record, "/time") as u32 - game.clock_ms, &mut rng);
                assert_after(
                    &game,
                    &rng,
                    &original_after(record, &mut tracks),
                    &format!("old sequence {sequence}, frame {index}"),
                );
                let Some(observed) = selected.peek() else {
                    break;
                };
                if n(observed, "/index") as usize != index {
                    continue;
                }
                for key in ["time", "select", "attack"] {
                    assert_eq!(
                        observed[key], record[key],
                        "native sequence {sequence}, frame {index}: {key}"
                    );
                }
                assert_after(
                    &game,
                    &rng,
                    &observed["after"],
                    &format!("fresh native sequence {sequence}, frame {index}"),
                );
                assert!(
                    replays
                        .insert((sequence, index), (game.clone(), rng.clone()))
                        .is_none()
                );
                selected.next();
            }
            assert!(selected.next().is_none());
        }
        replays
    })
}

fn compose_game(game: &BattleGame) -> SceneFrame {
    let data = fixtures();
    let mut frame = SceneFrame::default();
    super::compose(
        &mut frame,
        &SceneContent {
            manifest: &data.manifest,
            maps: &data.maps,
            rules: &data.rules,
        },
        &json!({"player":{"name":"原版伤害文字回放"},"pending":{"kind":"battle","game":"ordinary","state":game}}),
        &PresentationState {
            screen: Screen::Game,
            ..Default::default()
        },
    );
    frame
}

fn source(resource: &str) -> Vec<u8> {
    let manifest = &fixtures().manifest;
    let sha = s(&manifest["resources"][resource], "/sha256");
    virtual_life_integration::read(root().join(s(&manifest["_objects"][sha], "/path"))).unwrap()
}

fn image_bank() -> ImageBank {
    let mut bank = ImageBank::default();
    let mut glyphs: GlyphAtlas = serde_json::from_value(fixtures().glyphs.clone()).unwrap();
    glyphs
        .set_pixels(source(crate::font::UI_FONT_RESOURCE))
        .unwrap();
    bank.glyphs = Some(glyphs);
    bank.insert(
        "install/font/ascfont.16".into(),
        source("install/font/ascfont.16"),
    );
    bank.insert(
        "install/font/stdfont.16".into(),
        source("install/font/stdfont.16"),
    );
    bank
}

fn render(frame: &SceneFrame, bank: &mut ImageBank) -> Vec<u8> {
    for resource in frame
        .palette
        .iter()
        .chain(frame.palette_sections.iter().map(|section| &section.0))
        .chain(
            frame
                .palette_overrides
                .iter()
                .map(|entry| &entry.resource_id),
        )
        .chain(frame.sprites.iter().map(|sprite| &sprite.resource_id))
        .chain(
            frame
                .sprites
                .iter()
                .filter_map(|sprite| sprite.palette.as_ref()),
        )
        .chain(frame.texts.iter().filter_map(|text| text.palette.as_ref()))
    {
        if !bank.has(resource) {
            bank.insert(resource.clone(), source(resource));
        }
    }
    let mut canvas = PixelCanvas::default();
    canvas.compose(frame, bank);
    assert!(
        bank.failures.is_empty(),
        "damage text media decoding: {:?}",
        bank.failures
    );
    canvas.rgba
}

fn damage_draws(observed: &Value) -> Vec<&Value> {
    a(observed, "/draws")
        .iter()
        .filter(|draw| s(draw, "/category") == "damage")
        .collect()
}

fn native_text(draw: &Value) -> SceneText {
    let text = s(draw, "/text");
    let hex = s(draw, "/bytesHex");
    assert!(!text.is_empty() && hex.len().is_multiple_of(2));
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap())
        .collect::<Vec<_>>();
    let (decoded, _, bad) = encoding_rs::GBK.decode(&bytes);
    assert!(!bad);
    assert_eq!(
        decoded, text,
        "fixture text must decode the actual original submitted bytes"
    );
    for field in ["x", "y", "color", "bytesHex"] {
        assert_eq!(
            draw["gdi"][field], draw[field],
            "actual TextOutA submission: {field}"
        );
    }
    assert_eq!(n(&draw["gdi"], "/byteCount") as usize, bytes.len());
    assert_eq!(
        draw["gdi"]["backgroundMode"], 1,
        "native transparent GDI background"
    );
    assert_eq!(draw["gdi"]["returnSite"], "00458CD5");
    assert_eq!(
        draw["stateAtCall"], draw["stateAfterCall"],
        "original text submission has no gameplay side effect"
    );
    assert_eq!(
        draw["returnSite"],
        if s(draw, "/side") == "player" {
            "00431231"
        } else {
            "004313AE"
        }
    );
    assert!(
        text.chars()
            .all(|ch| s(&fixtures().glyphs, "/characters").contains(ch)),
        "approved font must contain every observed character, without fallback glyphs"
    );
    let font = &draw["font"];
    let size = n(font, "/height").unsigned_abs();
    assert_eq!(size, 16);
    assert_eq!(n(font, "/weight"), 700);
    assert_eq!(font["faceBytesHex"], "cbcecce5");
    assert_eq!(font["width"], 0);
    for field in ["height", "width", "weight"] {
        assert_eq!(
            font["createFontArguments"][field], font[field],
            "actual CreateFontA argument: {field}"
        );
    }
    assert_eq!(font["createFontArguments"]["charSet"], 134);
    let color = n(draw, "/color") as u32;
    SceneText {
        id: format!("battle-damage-{}", n(draw, "/x")),
        text: text.into(),
        bounds: Rect::new(n(draw, "/x"), n(draw, "/y"), 640, size + 4),
        color: [color as u8, (color >> 8) as u8, (color >> 16) as u8, 255],
        font: TextFont::Gdi {
            size,
            bold: n(font, "/weight") >= 700,
        },
        // 00430F20 submits damage after HP and before ready/actor/attack
        // animations. Existing HUD bitmaps occupy z<=4 and animations z>=5.
        // This maps the observed relative order, not the product's z=900.
        z: 4,
        line_height: size,
        ..Default::default()
    }
}

fn damage_texts(frame: &SceneFrame) -> Vec<&SceneText> {
    frame
        .texts
        .iter()
        .filter(|text| text.id.starts_with("battle-damage-"))
        .collect()
}

fn text_contract(texts: &[&SceneText]) -> Vec<Value> {
    texts
        .iter()
        .map(|text| {
            json!([
                text.text,
                text.bounds.x,
                text.bounds.y,
                text.color,
                text.font
            ])
        })
        .collect()
}

fn pixel_difference(actual: &[u8], expected: &[u8]) -> (usize, Option<(usize, usize)>) {
    assert_eq!(actual.len(), 640 * 480 * 4);
    assert_eq!(actual.len(), expected.len());
    let mut count = 0;
    let mut first = None;
    for (index, (a, b)) in actual
        .chunks_exact(4)
        .zip(expected.chunks_exact(4))
        .enumerate()
    {
        if a != b {
            count += 1;
            first.get_or_insert((index % 640, index / 640));
        }
    }
    (count, first)
}

fn overlapping_impact(observed: &Value) -> bool {
    ["player", "enemy"].iter().any(|side| {
        n(&observed["before"], &format!("/{side}DamageFrames")) > 0
            && observed["before"][format!("{side}Damage")]
                != observed["after"][format!("{side}Damage")]
    })
}

fn assert_native_damage_text(overlap: bool) -> Vec<(usize, usize)> {
    let mut bank = image_bank();
    let mut checked = Vec::new();
    let mut mismatches = Vec::new();
    let mut visible_text_pixels = 0;
    let mut layer_pixels_total = 0;
    for case in a(&fixtures().native, "/cases") {
        let sequence = n(case, "/sequenceIndex") as usize;
        for observed in a(case, "/frames") {
            if overlapping_impact(observed) != overlap {
                continue;
            }
            let index = n(observed, "/index") as usize;
            let (game, _) = &replays()[&(sequence, index)];
            let before = serde_json::to_value(game).unwrap();
            let frame = compose_game(game);
            let draws = damage_draws(observed);
            for draw in &draws {
                assert!(
                    a(observed, "/animations")
                        .iter()
                        .all(|animation| n(animation, "/order") > n(draw, "/order")),
                    "native damage submission must precede the observed animation calls"
                );
            }
            let native = draws.into_iter().map(native_text).collect::<Vec<_>>();
            let mut expected = frame.clone();
            expected
                .texts
                .retain(|text| !text.id.starts_with("battle-damage-"));
            let background = render(&expected, &mut bank);
            expected.texts.extend(native.clone());
            let expected_pixels = render(&expected, &mut bank);
            visible_text_pixels += pixel_difference(&background, &expected_pixels).0;
            if !native.is_empty() {
                let blank = SceneFrame::default();
                let mut glyphs = blank.clone();
                glyphs.texts = native.clone();
                assert!(
                    pixel_difference(&render(&blank, &mut bank), &render(&glyphs, &mut bank)).0 > 0,
                    "sequence {sequence}, frame {index}: the loaded font must produce nonempty glyphs"
                );
            }
            let actual_pixels = render(&frame, &mut bank);
            let (different, first) = pixel_difference(&actual_pixels, &expected_pixels);
            // Separate text-value differences from actual opaque occlusion:
            // this same native text at the current top layer is diagnostic,
            // while only the original-order scene above is the pixel oracle.
            let mut top_text = expected.clone();
            for text in &mut top_text.texts {
                if text.id.starts_with("battle-damage-") {
                    text.z = 900;
                }
            }
            let top_pixels = render(&top_text, &mut bank);
            let layer_pixels = pixel_difference(&top_pixels, &expected_pixels).0;
            layer_pixels_total += layer_pixels;
            let value_pixels = pixel_difference(&actual_pixels, &top_pixels).0;
            let actual = text_contract(&damage_texts(&frame));
            let wanted = text_contract(&native.iter().collect::<Vec<_>>());
            if actual != wanted || different != 0 {
                mismatches.push(format!("sequence {sequence}, frame {index}, time {}: {different} visible pixels, first {first:?}, valuePixels={value_pixels}, layerPixels={layer_pixels}; actual {actual:?}, original {wanted:?}", observed["time"]));
            }
            assert_eq!(
                serde_json::to_value(game).unwrap(),
                before,
                "composition cannot mutate the replayed domain state"
            );
            checked.push((sequence, index));
        }
    }
    assert!(!checked.is_empty());
    assert_eq!(
        checked.len(),
        if overlap { 9 } else { 52 },
        "all observed boundaries must be compared"
    );
    assert!(
        visible_text_pixels > 0,
        "full-scene comparison must include visible damage text"
    );
    println!(
        "original damage text: overlap={overlap}, frames={}, visibleTextPixels={visible_text_pixels}, layerPixels={layer_pixels_total}",
        checked.len()
    );
    assert!(
        mismatches.is_empty(),
        "{} of {} damage-text frames differ from original TextOutA submissions:\n{}",
        mismatches.len(),
        checked.len(),
        mismatches.join("\n")
    );
    checked
}

#[test]
fn original_damage_text_keeps_the_value_drawn_before_overlapping_impacts() {
    let checked = assert_native_damage_text(true);
    assert_eq!(
        checked.len(),
        9,
        "all nine independently observed overlap windows are required"
    );
    assert!(checked.contains(&(8, 122)));
}

#[test]
fn original_damage_text_preserves_first_hit_and_expiry_boundaries_on_both_sides() {
    let checked = assert_native_damage_text(false);
    for anchor in [
        (8, 99),
        (8, 100),
        (8, 121),
        (8, 123),
        (8, 182),
        (8, 183),
        (2, 181),
        (2, 182),
        (2, 241),
        (2, 242),
    ] {
        assert!(
            checked.contains(&anchor),
            "missing native adjacent-frame control {anchor:?}"
        );
    }
    assert!(
        checked.iter().any(|(sequence, _)| *sequence == 2),
        "player-damage control is required"
    );
}

fn native_observation(sequence: usize, index: usize) -> &'static Value {
    let case = a(&fixtures().native, "/cases")
        .iter()
        .find(|case| n(case, "/sequenceIndex") as usize == sequence)
        .unwrap();
    a(case, "/frames")
        .iter()
        .find(|frame| n(frame, "/index") as usize == index)
        .unwrap()
}

fn assert_saved_damage_text(
    game: &BattleGame,
    observed: &Value,
    bank: &mut ImageBank,
    label: &str,
) {
    let saved = serde_json::to_value(game).unwrap();
    let actual = compose_game(game);
    let native = damage_draws(observed)
        .into_iter()
        .map(native_text)
        .collect::<Vec<_>>();
    let mut expected = actual.clone();
    expected
        .texts
        .retain(|text| !text.id.starts_with("battle-damage-"));
    expected.texts.extend(native.clone());
    assert_eq!(
        text_contract(&damage_texts(&actual)),
        text_contract(&native.iter().collect::<Vec<_>>()),
        "{label}: actual original text submission"
    );
    assert_eq!(
        pixel_difference(&render(&actual, bank), &render(&expected, bank)),
        (0, None),
        "{label}: complete scene with original text"
    );
    assert_eq!(
        serde_json::to_value(game).unwrap(),
        saved,
        "{label}: composition is read-only"
    );
}

fn advance_observed_frame(
    game: &mut BattleGame,
    rng: &mut ReplayRng,
    sequence: usize,
    index: usize,
) {
    let record = &fixtures().original["sequences"][sequence]["frames"][index];
    game.pending_select = record["select"].as_u64().map(|value| value as usize);
    game.pending_attack = b(record, "/attack");
    game.tick(n(record, "/time") as u32 - game.clock_ms, rng);
    assert_after(
        game,
        rng,
        &native_observation(sequence, index)["after"],
        &format!("restored sequence {sequence}, frame {index}"),
    );
}

#[test]
fn original_damage_text_roundtrips_missing_history_and_lifecycle_boundaries() {
    let mut bank = image_bank();
    let (game, rng) = &replays()[&(8, 122)];
    let saved = serde_json::to_value(game).unwrap();
    assert_eq!(saved["enemyDamage"], 75);
    assert_eq!(saved["drawnHud"]["damage"], json!([null, 38]));
    let restored: BattleGame = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(serde_json::to_value(&restored).unwrap(), saved);
    assert_saved_damage_text(
        &restored,
        native_observation(8, 122),
        &mut bank,
        "new save retains the drawn 38 beside actual damage 75",
    );

    // Missing damage history inside an existing HUD, explicit outer null, and
    // a save predating the whole HUD record all retain the legacy display.
    // Loading/composing does not invent the lost old-38 submission. The next
    // real tick initializes all three from the independently observed old 75.
    for mode in ["missing-damage", "null-damage", "missing-hud"] {
        let mut legacy = saved.clone();
        match mode {
            "missing-damage" => {
                legacy["drawnHud"].as_object_mut().unwrap().remove("damage");
            }
            "null-damage" => {
                legacy["drawnHud"]["damage"] = Value::Null;
            }
            "missing-hud" => {
                legacy.as_object_mut().unwrap().remove("drawnHud");
            }
            _ => unreachable!(),
        }
        let mut old: BattleGame = serde_json::from_value(legacy.clone()).unwrap();
        if mode == "null-damage" {
            legacy["drawnHud"].as_object_mut().unwrap().remove("damage");
        }
        assert_eq!(
            serde_json::to_value(&old).unwrap(),
            legacy,
            "{mode}: absent optional history stays absent"
        );
        assert!(
            old.drawn_hud
                .as_ref()
                .is_none_or(|hud| hud.damage.is_none())
        );
        // Only the text is compared with the next native call here. The game
        // has not advanced; this is a compatibility fallback, not a claim
        // that a legacy save recovered its missing original drawing.
        assert_saved_damage_text(&old, native_observation(8, 123), &mut bank, mode);
        assert_saved_damage_text(
            &old,
            native_observation(8, 123),
            &mut bank,
            "repeated legacy composition",
        );
        assert_eq!(serde_json::to_value(&old).unwrap(), legacy);
        let mut old_rng = rng.clone();
        let mut modern = restored.clone();
        let mut modern_rng = rng.clone();
        advance_observed_frame(&mut old, &mut old_rng, 8, 123);
        advance_observed_frame(&mut modern, &mut modern_rng, 8, 123);
        assert_eq!(
            old, modern,
            "{mode}: first real tick converges with a new save"
        );
        assert_eq!(old_rng, modern_rng);
        assert_eq!(
            serde_json::to_value(&old).unwrap()["drawnHud"]["damage"],
            json!([null, 75])
        );
        assert_saved_damage_text(
            &old,
            native_observation(8, 123),
            &mut bank,
            "first real tick after legacy restore",
        );
    }

    // Inner null is a recorded absence, distinct from missing outer history;
    // zero is an actual submitted number, distinct from an absent label.
    for (sequence, index, wanted) in [
        (8, 99, json!([null, null])),
        (8, 100, json!([null, 38])),
        (8, 182, json!([null, 75])),
        (8, 183, json!([null, null])),
        (2, 181, json!([null, null])),
        (2, 182, json!([39, null])),
        (2, 241, json!([39, null])),
        (2, 242, json!([null, null])),
        (22, 492, json!([null, 0])),
    ] {
        let (current, _) = &replays()[&(sequence, index)];
        let saved = serde_json::to_value(current).unwrap();
        assert_eq!(
            saved["drawnHud"]["damage"], wanted,
            "sequence {sequence}, frame {index}: captured absence/value"
        );
        let restored: BattleGame = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(serde_json::to_value(&restored).unwrap(), saved);
        assert_saved_damage_text(
            &restored,
            native_observation(sequence, index),
            &mut bank,
            "saved first-hit/expiry/zero boundary",
        );
    }
    let (entry, _) = initial_game(8);
    assert!(entry.drawn_hud.is_none());
    assert!(
        damage_texts(&compose_game(&entry)).is_empty(),
        "entry cannot invent a damage submission before its first combat tick"
    );

    // Help hides combat labels immediately. Its zero-time frame discards the
    // last drawing, without advancing damage lifetimes or consuming RNG.
    let mut help = restored.clone();
    let mut help_rng = rng.clone();
    help.show_help().unwrap();
    assert!(damage_texts(&compose_game(&help)).is_empty());
    let before_help = (help.player_damage_frames, help.enemy_damage_frames);
    help.tick(0, &mut help_rng);
    assert!(help.drawn_hud.is_none());
    assert_eq!(
        (help.player_damage_frames, help.enemy_damage_frames),
        before_help
    );
    assert_eq!(&help_rng, rng);
    assert!(damage_texts(&compose_game(&help)).is_empty());
    let saved_help = serde_json::to_value(&help).unwrap();
    let mut help: BattleGame = serde_json::from_value(saved_help.clone()).unwrap();
    assert_eq!(serde_json::to_value(&help).unwrap(), saved_help);
    while help.help {
        help.start().unwrap();
    }
    assert!(help.drawn_hud.is_none());
    advance_observed_frame(&mut help, &mut help_rng, 8, 123);
    assert_saved_damage_text(
        &help,
        native_observation(8, 123),
        &mut bank,
        "first real tick after help",
    );

    // Continue the original winning sequence through its observed result and
    // reward transition. No phase, outcome, damage or animation is injected.
    let (won, won_rng) = &replays()[&(6, 562)];
    let mut result = won.clone();
    let mut result_rng = won_rng.clone();
    let records = a(&fixtures().original["sequences"][6], "/frames");
    let mut tracks = serde_json::Map::new();
    for record in &records[..=562] {
        original_after(record, &mut tracks);
    }
    let mut saw_result = false;
    for (index, record) in records.iter().enumerate().skip(563) {
        result.pending_select = record["select"].as_u64().map(|value| value as usize);
        result.pending_attack = b(record, "/attack");
        result.tick(n(record, "/time") as u32 - result.clock_ms, &mut result_rng);
        assert_after(
            &result,
            &result_rng,
            &original_after(record, &mut tracks),
            &format!("original result lifecycle, sequence 6, frame {index}"),
        );
        if result.phase == BattlePhase::Result && !saw_result {
            saw_result = true;
            assert_eq!(index, 579, "actual original win-result boundary");
            assert_eq!(
                serde_json::to_value(&result).unwrap()["drawnHud"]["damage"],
                json!([null, 285])
            );
            let saved_result = serde_json::to_value(&result).unwrap();
            let restored_result: BattleGame = serde_json::from_value(saved_result.clone()).unwrap();
            assert_eq!(
                serde_json::to_value(&restored_result).unwrap(),
                saved_result
            );
            assert_eq!(
                render(&compose_game(&result), &mut bank),
                render(&compose_game(&restored_result), &mut bank)
            );
            assert!(
                !damage_texts(&compose_game(&restored_result)).is_empty(),
                "result entry retains its last submitted damage text"
            );
        }
        if result.phase == BattlePhase::Reward {
            break;
        }
    }
    assert!(saw_result);
    assert_eq!(result.phase, BattlePhase::Reward);
    // The new phase oracle retains the final Result drawing. This sequence's
    // damage labels are absent because both lifetimes have already expired,
    // not because entering Reward discards the submitted combat view.
    let phases: Value = serde_json::from_slice(
        &virtual_life_integration::read(
            root().join("tests/fixtures/original-battle-phase-draws.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(phases["sourceSha256"], fixtures().original["sourceSha256"]);
    let case = a(&phases, "/resultCases")
        .iter()
        .find(|case| n(case, "/sequenceIndex") == 6)
        .unwrap();
    assert_eq!(n(case, "/executedPrefixLength") as usize, records.len());
    let observed = a(case, "/frames").last().unwrap();
    assert_eq!(n(observed, "/index") as usize + 1, records.len());
    assert_eq!(n(observed, "/time") as u32, result.clock_ms);
    assert_after(
        &result,
        &result_rng,
        &observed["after"],
        "fresh native final winning Result",
    );
    assert_eq!(
        (
            n(observed, "/after/playerDamageFrames"),
            n(observed, "/after/enemyDamageFrames")
        ),
        (0, 0)
    );
    assert!(
        !a(observed, "/draws")
            .iter()
            .any(|draw| s(draw, "/category") == "text"
                && s(draw, "/helper") == "00458C90"
                && n(draw, "/y") == 2
                && [100, 420].contains(&n(draw, "/x"))),
        "the final original Result submits no damage labels after their natural expiry"
    );
    assert_eq!(
        serde_json::to_value(&result).unwrap()["drawnHud"]["damage"],
        json!([null, null])
    );
    let frame = compose_game(&result);
    let talk = a(observed, "/draws")
        .iter()
        .find(|draw| s(draw, "/category") == "talk")
        .unwrap();
    assert_eq!(
        frame
            .texts
            .iter()
            .find(|text| text.id == "battle-talk")
            .unwrap()
            .text,
        s(talk, "/text")
    );
    assert!(
        damage_texts(&frame).is_empty(),
        "the retained final Result has naturally expired damage labels"
    );
    result.tick(0, &mut result_rng);
    assert!(
        result.drawn_hud.is_none(),
        "reward animation clears the last combat drawing"
    );
    assert!(damage_texts(&compose_game(&result)).is_empty());
    let saved_reward = serde_json::to_value(&result).unwrap();
    let restored_reward: BattleGame = serde_json::from_value(saved_reward.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(&restored_reward).unwrap(),
        saved_reward
    );
    assert!(damage_texts(&compose_game(&restored_reward)).is_empty());
}
