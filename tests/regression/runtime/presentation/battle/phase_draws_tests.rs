//! Actual original submissions determine the displayed battle view, independently
//! of the state after the iteration. The bottom 130 rows are reconstructed from
//! original BMP bytes/GDI index observations and a separate scalar WQY renderer.
//! WQY advances and glyphs are the approved font adaptation; the native fixture's
//! inert GDI metric responses are not used as historical font measurements.
use super::*;
use crate::pixels::{GlyphAtlas, ImageBank, PixelCanvas};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::OnceLock,
};
use virtual_life_core::{
    battle::{BattleGame, BattlePhase, BattleRules},
    rng::ReplayRng,
};

const BOTTOM: i32 = 350;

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
    gdi: Value,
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
            native: read("tests/fixtures/original-battle-phase-draws.json"),
            gdi: read("tests/fixtures/original-battle-retained-gdi.json"),
        }
    })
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
        &json!({"player":{"name":"原版战斗绘制边界"},"pending":{"kind":"battle","game":"ordinary","state":game}}),
        &PresentationState {
            screen: Screen::Game,
            ..Default::default()
        },
    );
    frame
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
        "battle phase media decoding: {:?}",
        bank.failures
    );
    canvas.rgba
}

fn new_game(case: &Value) -> (BattleGame, ReplayRng) {
    let rules: BattleRules = serde_json::from_value(fixtures().rules["battle"].clone()).unwrap();
    let mut rng = ReplayRng::new(case["seed"].as_u64().unwrap());
    let mut game = BattleGame::new(
        serde_json::from_value(case["input"].clone()).unwrap(),
        serde_json::from_value(case["persistent"].clone()).unwrap(),
        &rules,
        &mut rng,
    )
    .unwrap();
    let initial_rng = rng.clone();
    for _ in 0..26 {
        game.tick(0, &mut rng);
    }
    assert_eq!(game.phase, BattlePhase::Intro);
    assert!(game.show_opening);
    assert!(!game.help, "native phase cases already visited battle");
    assert_eq!(game.clock_ms, 0);
    assert_eq!(rng, initial_rng, "VS drawing must not consume combat RNG");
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

fn assert_numeric(
    game: &BattleGame,
    rng: &ReplayRng,
    expected: &Value,
    skipped: &[&str],
    label: &str,
) {
    let actual = serde_json::to_value(game).unwrap();
    for (field, value) in expected.as_object().unwrap() {
        if ["cards", "tracks", "layers", "rngState", "rngDraws"].contains(&field.as_str())
            || skipped.contains(&field.as_str())
        {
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
        u64::from(rng.state),
        expected["rngState"].as_u64().unwrap(),
        "{label}: RNG state"
    );
    assert_eq!(
        rng.draws,
        expected["rngDraws"].as_u64().unwrap(),
        "{label}: RNG draws"
    );
}

fn assert_tracks(game: &BattleGame, tracks: &Value, label: &str) {
    for (name, wanted) in tracks.as_object().unwrap() {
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
}

fn assert_after(
    game: &BattleGame,
    rng: &ReplayRng,
    expected: &Value,
    skipped: &[&str],
    label: &str,
) {
    assert_numeric(game, rng, expected, skipped, label);
    assert_eq!(
        json!(game.cards[..game.card_count]),
        expected["cards"],
        "{label}: cards"
    );
    assert_tracks(game, &expected["tracks"], label);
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
    assert_eq!(actual, wanted, "{label}: all original animation calls");
}

fn result_cases() -> Vec<(String, &'static Value)> {
    let data = fixtures();
    a(&data.native, "/resultCases")
        .iter()
        .map(|case| (format!("sequence-{}", n(case, "/sequenceIndex")), case))
        .chain(
            a(&data.native, "/controlledCases")
                .iter()
                .map(|case| (s(case, "/name").to_owned(), case)),
        )
        .collect()
}

type Replays = BTreeMap<(String, usize), (BattleGame, ReplayRng)>;

fn replays() -> &'static Replays {
    static DATA: OnceLock<Replays> = OnceLock::new();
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
        assert_eq!(data.native["verification"]["matchedFrames"], 1803);
        let mut replayed = BTreeMap::new();
        let mut original_frames = 0;
        let mut controlled_frames = 0;
        for (name, case) in result_cases() {
            let controlled = !case["basedOnSequenceIndex"].is_null();
            let sequence = n(
                case,
                if controlled {
                    "/basedOnSequenceIndex"
                } else {
                    "/sequenceIndex"
                },
            ) as usize;
            let old = &data.original["sequences"][sequence];
            for field in ["seed", "persistent", "step", "mode"] {
                assert_eq!(case[field], old[field], "{name}: {field}");
            }
            if controlled {
                assert_eq!(case["matchedOldFieldsExcept"], json!(["money"]));
                assert_eq!(case["input"]["money"], 0);
                for (field, value) in old["input"].as_object().unwrap() {
                    if field != "money" {
                        assert_eq!(
                            case["input"][field], *value,
                            "{name}: controlled input {field}"
                        );
                    }
                }
            } else {
                assert_eq!(case["input"], old["input"], "{name}: original input bytes");
            }
            let (mut game, mut rng) = new_game(case);
            game.start().unwrap();
            let frames = a(case, "/frames");
            let prefix = n(case, "/executedPrefixLength") as usize;
            assert_eq!(prefix, a(old, "/frames").len());
            let mut tracks = serde_json::Map::new();
            let mut selected = frames.iter().peekable();
            for index in 0..prefix {
                let record = &old["frames"][index];
                // These are the recorded raw input edges. No gameplay field,
                // phase, animation, text, RNG, or expected fixture is repaired.
                game.pending_select = record["select"].as_u64().map(|value| value as usize);
                game.pending_attack = b(record, "/attack");
                game.tick(n(record, "/time") as u32 - game.clock_ms, &mut rng);
                let expected = original_after(record, &mut tracks);
                assert_after(
                    &game,
                    &rng,
                    &expected,
                    if controlled { &["money"] } else { &[] },
                    &format!("{name}, old complete prefix frame {index}"),
                );
                if controlled {
                    assert_eq!(
                        game.money, 0,
                        "fresh zero-money execution stays at zero through its loss prefix"
                    );
                    controlled_frames += 1;
                } else {
                    original_frames += 1;
                }
                let Some(observed) = selected.peek() else {
                    continue;
                };
                if n(observed, "/index") as usize != index {
                    continue;
                }
                for field in ["time", "select", "attack"] {
                    assert_eq!(observed[field], record[field], "{name}, {index}: {field}");
                }
                assert_after(
                    &game,
                    &rng,
                    &observed["after"],
                    &[],
                    &format!("{name}, fresh native frame {index}"),
                );
                assert!(
                    replayed
                        .insert((name.clone(), index), (game.clone(), rng.clone()))
                        .is_none()
                );
                selected.next();
            }
            assert!(selected.next().is_none());
            assert_eq!(game.money, n(case, "/settled/money"));
            assert_eq!(game.experience, n(case, "/settled/experience"));
            assert_eq!(i32::from(game.hp), n(case, "/settled/hp"));
            assert_eq!(i32::from(game.enemy_hp), n(case, "/settled/enemyHp"));
            assert!(matches!(
                game.phase,
                BattlePhase::Reward | BattlePhase::Finished
            ));
        }
        assert_eq!((original_frames, controlled_frames), (1803, 91));
        replayed
    })
}

fn context(case: &Value, state: &Value) -> String {
    format!(
        "{}:{}:{}:{}",
        n(state, "/background"),
        n(case, "/input/sex"),
        n(state, "/playerClass"),
        n(state, "/enemy")
    )
}

fn palette(context: &str) -> Vec<[u8; 4]> {
    let gdi = &fixtures().gdi;
    let index = n(&gdi["contexts"][context], "/palette") as usize;
    a(&gdi["palettes"][index], "/rgba")
        .chunks_exact(4)
        .map(|rgba| std::array::from_fn(|i| rgba[i].as_u64().unwrap() as u8))
        .collect()
}

fn original_bitmap(pixels: &mut [u8], draw: &Value, context: &str) {
    let (x, y, width, height) = (
        n(draw, "/x"),
        n(draw, "/y"),
        n(draw, "/width"),
        n(draw, "/height"),
    );
    if y + height <= BOTTOM || y >= 480 {
        return;
    }
    let data = fixtures();
    let resource = s(draw, "/resource");
    let meta = &data.gdi["images"][resource];
    assert!(
        meta.is_object(),
        "independent retained GDI observation for {resource}"
    );
    assert_eq!(
        meta["sourceSha256"],
        data.native["resources"][resource]["sourceSha256"]
    );
    assert_eq!(
        meta["sourceSha256"],
        data.manifest["resources"][resource]["sha256"]
    );
    let raw = source(resource);
    let u16_at = |at| u16::from_le_bytes(raw[at..at + 2].try_into().unwrap());
    let u32_at = |at| u32::from_le_bytes(raw[at..at + 4].try_into().unwrap());
    assert_eq!(&raw[..2], b"BM");
    assert_eq!((u16_at(28), u32_at(30)), (8, 0));
    let (source_width, source_height) = (u32_at(18) as usize, u32_at(22) as usize);
    assert_eq!(
        (source_width, source_height),
        (n(meta, "/width") as usize, n(meta, "/height") as usize)
    );
    let crop = &draw["crop"];
    let (left, top, right, bottom) = (n(crop, "/0"), n(crop, "/1"), n(crop, "/2"), n(crop, "/3"));
    assert_eq!((right - left, bottom - top), (width, height));
    assert!(
        left >= 0 && top >= 0 && right <= source_width as i32 && bottom <= source_height as i32
    );
    let group = n(meta, "/sourcePalette").to_string();
    let observation = n(
        &data.gdi["contexts"][context]["observations"],
        &format!("/{group}"),
    ) as usize;
    let map_index = n(&data.gdi["observations"][observation], "/indexMap") as usize;
    let map = a(&data.gdi["indexMaps"][map_index], "");
    assert_eq!(map.len(), 256);
    let key = if meta["transparent"].is_null() {
        None
    } else if s(meta, "/transparent") == "firstPixel" {
        Some(map[n(meta, "/sourceFirstPixel") as usize].as_u64().unwrap() as usize)
    } else {
        Some(n(meta, "/transparent") as usize)
    };
    let palette = palette(context);
    let pitch = (source_width + 3) & !3;
    let offset = u32_at(10) as usize;
    for dy in 0..height {
        let screen_y = y + dy;
        if !(BOTTOM..480).contains(&screen_y) {
            continue;
        }
        for dx in 0..width {
            let screen_x = x + dx;
            if !(0..640).contains(&screen_x) {
                continue;
            }
            let index = raw
                [offset + (source_height - 1 - (top + dy) as usize) * pitch + (left + dx) as usize]
                as usize;
            let target = map[index].as_u64().unwrap() as usize;
            if key == Some(target) {
                continue;
            }
            // Audit24 measured that these retained BMP pixels never enter the
            // later effect-palette range. The expected base therefore uses the
            // construction observation, not the final Rust paletteResource.
            assert!(
                !(62..=101).contains(&target),
                "{resource}: unexpected dynamic palette pixel"
            );
            let at = (screen_y as usize * 640 + screen_x as usize) * 4;
            pixels[at..at + 4].copy_from_slice(&palette[target]);
        }
    }
}

fn gbk(hex: &str) -> String {
    assert_eq!(hex.len() % 2, 0);
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect::<Vec<_>>();
    let (decoded, _, bad) = encoding_rs::GBK.decode(&bytes);
    assert!(!bad);
    decoded.into_owned()
}

fn tokens(value: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut ascii = String::new();
    for ch in value.chars() {
        if ch == '\n' || ch == ' ' || !ch.is_ascii() {
            if !ascii.is_empty() {
                result.push(std::mem::take(&mut ascii));
            }
            result.push(ch.to_string());
        } else {
            ascii.push(ch);
        }
    }
    if !ascii.is_empty() {
        result.push(ascii);
    }
    result
}

fn original_talk(
    pixels: &mut [u8],
    draw: &Value,
    case: &Value,
    atlas: &GlyphAtlas,
) -> (usize, usize) {
    let value = s(draw, "/text");
    if value.is_empty() {
        return (0, 0);
    }
    let load = &case["textLoads"][n(draw, "/textLoadIndex") as usize];
    assert_eq!(load["text"], draw["text"]);
    assert_eq!(gbk(s(load, "/bytesHex")), value);
    let measured = a(load, "/extentRequests")
        .iter()
        .map(|request| {
            assert_eq!(gbk(s(request, "/bytesHex")), s(request, "/text"));
            s(request, "/text")
        })
        .collect::<String>();
    assert_eq!(
        measured,
        value.replace('\n', ""),
        "original helper must measure the complete source text"
    );
    assert_eq!(
        a(load, "/conditionalTextDraws")
            .iter()
            .map(|request| s(request, "/text"))
            .collect::<String>(),
        measured
    );
    let font = &load["font"];
    assert_eq!(
        (n(font, "/width"), n(font, "/height"), n(font, "/weight")),
        (0, 16, 700)
    );
    assert_eq!(font["faceBytesHex"], "cbcecce5");
    assert_eq!(font["createFontArguments"]["charSet"], 134);
    assert_eq!(font["createFontArguments"]["height"], 16);
    assert_eq!(font["createFontArguments"]["weight"], 700);
    let object = &draw["textObject"];
    assert_eq!(
        (
            n(object, "/width"),
            n(object, "/viewportHeight"),
            n(object, "/backingHeight")
        ),
        (400, 100, 400)
    );
    assert_eq!((n(draw, "/x"), n(draw, "/y")), (120, 360));
    assert_eq!(
        draw["crop"],
        json!([0, n(object, "/scrollY"), 400, n(object, "/scrollY") + 100])
    );
    assert_eq!(object["color"], 0x00ff_ffff);
    let (origin_x, origin_y, scroll) = (n(draw, "/x"), n(draw, "/y"), n(object, "/scrollY"));
    let mut pen_x = 0;
    let mut pen_y = 0;
    let mut visible = 0;
    // Independent scalar layout and glyph composition. In particular, do not
    // copy the current SceneText bounds or PixelCanvas's wrapping algorithm.
    for token in tokens(value) {
        if token == "\n" {
            pen_x = 0;
            pen_y += 16;
            continue;
        }
        let width = token
            .chars()
            .map(|ch| {
                assert!(
                    s(&fixtures().glyphs, "/characters").contains(ch),
                    "font coverage for {ch}"
                );
                atlas.glyph(ch, 16, true).unwrap().advance()
            })
            .sum::<i32>();
        if pen_x + width > 400 {
            pen_x = 0;
            pen_y += 16;
        }
        for ch in token.chars() {
            let glyph = atlas.glyph(ch, 16, true).unwrap();
            for gy in 0..glyph.height {
                for gx in 0..glyph.width() {
                    let alpha = glyph.alpha(gx, gy);
                    assert!(alpha == 0 || alpha == 255, "approved monochrome strike");
                    if alpha == 0 {
                        continue;
                    }
                    let (x, y) = (pen_x + gx as i32, pen_y + gy as i32 - scroll);
                    if !(0..400).contains(&x) || !(0..100).contains(&y) {
                        continue;
                    }
                    let at = (((origin_y + y) as usize * 640) + (origin_x + x) as usize) * 4;
                    pixels[at..at + 4].copy_from_slice(&[255, 255, 255, 255]);
                    visible += 1;
                }
            }
            pen_x += glyph.advance();
        }
    }
    (visible, pen_y as usize / 16 + 1)
}

fn expected_bottom(
    case: &Value,
    observed: &Value,
    state: &Value,
    atlas: &GlyphAtlas,
) -> (Vec<u8>, usize, usize) {
    let mut pixels = vec![0; 640 * 480 * 4];
    let context = context(case, state);
    let mut glyph_pixels = 0;
    let mut rows = 0;
    let draws = a(observed, "/draws");
    assert!(
        draws
            .windows(2)
            .all(|pair| n(&pair[0], "/order") < n(&pair[1], "/order"))
    );
    assert_eq!(
        draws
            .iter()
            .filter(|draw| s(draw, "/category") == "submit")
            .count(),
        1
    );
    for draw in draws {
        match s(draw, "/category") {
            "talk" => {
                let (count, lines) = original_talk(&mut pixels, draw, case, atlas);
                glyph_pixels += count;
                rows = rows.max(lines);
            }
            "animation" => {
                let meta = find_meta(
                    &fixtures().rules["battle"]["rendering"],
                    s(draw, "/resource"),
                )
                .unwrap();
                assert!(
                    n(draw, "/y") + n(meta, "/height") <= BOTTOM,
                    "selected native boundary must have no unobserved FLIC pixels in bottom oracle"
                );
            }
            "number" => assert!(
                n(draw, "/y") < BOTTOM,
                "selected native Result/Intro boundary unexpectedly submitted an attack/defense number"
            ),
            _ if s(draw, "/kind") == "bitmap" => original_bitmap(&mut pixels, draw, &context),
            _ if s(draw, "/kind") == "fill" => assert!(n(draw, "/rect/3") <= BOTTOM),
            _ => {}
        }
    }
    assert!(
        pixels[BOTTOM as usize * 640 * 4..]
            .chunks_exact(4)
            .all(|pixel| pixel[3] == 255),
        "actual original background call must initialize the full compared region"
    );
    (pixels, glyph_pixels, rows)
}

fn layout_resources() -> BTreeSet<String> {
    let r = &fixtures().rules["battle"]["rendering"];
    a(r, "/backgrounds")
        .iter()
        .chain(a(r, "/backgroundOverlays"))
        .chain(a(r, "/panels").iter().skip(5))
        .chain(std::iter::once(&r["cross"]))
        .map(|meta| s(meta, "/resource").to_owned())
        .collect()
}

fn layout_contract(frame: &SceneFrame, observed: &Value) -> (BTreeSet<String>, BTreeSet<String>) {
    let selected = layout_resources();
    let actual = frame
        .sprites
        .iter()
        .filter(|sprite| selected.contains(&sprite.resource_id))
        .map(|sprite| format!("{}@{},{}", sprite.resource_id, sprite.x, sprite.y))
        .collect();
    let expected = a(observed, "/draws")
        .iter()
        .filter(|draw| selected.contains(s(draw, "/resource")))
        .map(|draw| {
            format!(
                "{}@{},{}",
                s(draw, "/resource"),
                n(draw, "/x"),
                n(draw, "/y")
            )
        })
        .collect();
    (actual, expected)
}

fn actor_contract(
    frame: &SceneFrame,
    observed: &Value,
    case: &Value,
    state: &Value,
) -> (Vec<Value>, Vec<Value>) {
    let r = &fixtures().rules["battle"]["rendering"];
    let resources = a(
        &r["actors"][n(case, "/input/sex") as usize][n(state, "/playerClass") as usize],
        "",
    )
    .iter()
    .chain(a(&r["enemyActors"][n(state, "/enemy") as usize], ""))
    .map(|meta| s(meta, "/resource"))
    .collect::<BTreeSet<_>>();
    let actual = frame
        .sprites
        .iter()
        .filter(|sprite| resources.contains(sprite.resource_id.as_str()))
        .map(|sprite| json!([sprite.resource_id, sprite.frame, sprite.x, sprite.y]))
        .collect();
    let expected = a(observed, "/draws")
        .iter()
        .filter(|draw| {
            s(draw, "/category") == "animation" && resources.contains(s(draw, "/resource"))
        })
        .map(|draw| json!([draw["resource"], draw["frame"], draw["x"], draw["y"]]))
        .collect();
    (actual, expected)
}

fn check_frame(
    case: &Value,
    observed: &Value,
    state: &Value,
    game: &BattleGame,
    bank: &mut ImageBank,
    label: &str,
    errors: &mut Vec<String>,
) -> (usize, usize) {
    let unchanged = serde_json::to_value(game).unwrap();
    let frame = compose_game(game);
    let actual = render(&frame, bank);
    let (expected, glyphs, rows) =
        expected_bottom(case, observed, state, bank.glyphs.as_ref().unwrap());
    let mut different = 0;
    let mut first = None;
    let mut outside_viewport = 0;
    for index in BOTTOM as usize * 640..640 * 480 {
        let (x, y) = (index % 640, index / 640);
        if actual[index * 4..index * 4 + 4] != expected[index * 4..index * 4 + 4] {
            different += 1;
            first.get_or_insert((x, y));
            if !(120..520).contains(&x) || !(360..460).contains(&y) {
                outside_viewport += 1;
            }
        }
    }
    let wanted_text = a(observed, "/draws")
        .iter()
        .filter(|draw| s(draw, "/category") == "talk" && !s(draw, "/text").is_empty())
        .map(|draw| s(draw, "/text"))
        .collect::<Vec<_>>();
    let actual_text = frame
        .texts
        .iter()
        .filter(|text| text.id == "battle-talk")
        .map(|text| text.text.as_str())
        .collect::<Vec<_>>();
    let (actual_layout, wanted_layout) = layout_contract(&frame, observed);
    let (actual_actors, wanted_actors) = actor_contract(&frame, observed, case, state);
    let expired_controls = if b(observed, "/exitAccepted") {
        frame
            .controls
            .iter()
            .any(|control| ["battle-start", "battle-help-next"].contains(&control.id.as_str()))
    } else if matches!(game.phase, BattlePhase::Reward | BattlePhase::Finished)
        && a(observed, "/draws")
            .iter()
            .any(|draw| s(draw, "/category") == "talk")
    {
        frame
            .controls
            .iter()
            .any(|control| control.id.starts_with("battle-"))
    } else {
        false
    };
    if different != 0
        || actual_text != wanted_text
        || actual_layout != wanted_layout
        || actual_actors != wanted_actors
        || expired_controls
    {
        errors.push(format!("{label}: pixels={different}, outsideViewport={outside_viewport}, first={first:?}, glyphPixels={glyphs}, WQYRows={rows}, text={actual_text:?} vs {wanted_text:?}, layout={actual_layout:?} vs {wanted_layout:?}, actors={actual_actors:?} vs {wanted_actors:?}, expiredControls={expired_controls}"));
    }
    assert_eq!(
        serde_json::to_value(game).unwrap(),
        unchanged,
        "{label}: compose/render must not change domain state"
    );
    (glyphs, rows)
}

#[test]
fn original_intro_submissions_keep_complete_text_and_layout_at_timeout_and_input_exit() {
    let mut bank = image_bank();
    let mut errors = Vec::new();
    let mut checked = 0;
    let mut glyphs = 0;
    let mut max_rows = 0;
    for case in a(&fixtures().native, "/introCases") {
        let (mut game, mut rng) = new_game(case);
        for observed in a(case, "/frames") {
            let time = n(observed, "/time") as u32;
            match s(observed, "/input") {
                "none" => game.tick(time - game.clock_ms, &mut rng),
                "enter" | "mouse" => {
                    // Native explicitly observes a second iteration at the
                    // same clock. Its actors remain unchanged. No extra tick,
                    // manufactured layers, or elapsed time bridges this action.
                    assert_eq!(time, game.clock_ms);
                    game.start().unwrap();
                }
                other => panic!("unobserved Intro input {other}"),
            }
            let label = format!(
                "Intro {}, frame {}, time {time}",
                s(case, "/name"),
                n(observed, "/index")
            );
            // Native reflection storage is still its unused PE-initial zero;
            // core represents 'no reflection' as -1 before combat. Every
            // initialized numeric field and RNG state is otherwise compared.
            assert_numeric(&game, &rng, &observed["after"], &["reflection"], &label);
            assert_tracks(&game, &observed["actorTracks"], &label);
            let (count, rows) = check_frame(
                case,
                observed,
                &observed["after"],
                &game,
                &mut bank,
                &label,
                &mut errors,
            );
            glyphs += count;
            max_rows = max_rows.max(rows);
            checked += 1;
        }
    }
    assert_eq!(checked, 9);
    assert!(
        glyphs > 0 && max_rows >= 3,
        "complete mastered text must reach multiple rows"
    );
    println!(
        "native Intro submissions: frames={checked}, visibleGlyphPixels={glyphs}, maximumWQYRows={max_rows}"
    );
    assert!(
        errors.is_empty(),
        "{} native Intro frames differ:\n{}",
        errors.len(),
        errors.join("\n")
    );
}

#[test]
fn original_result_final_submissions_keep_full_text_actors_and_panels_before_reward_or_finish() {
    let mut bank = image_bank();
    let mut errors = Vec::new();
    let mut checked = 0;
    let mut max_rows = 0;
    let mut glyphs = 0;
    let mut finished = 0;
    for (name, case) in result_cases() {
        let prefix = n(case, "/executedPrefixLength") as usize;
        for observed in a(case, "/frames")
            .iter()
            .filter(|observed| n(observed, "/index") as usize + 2 >= prefix)
        {
            let index = n(observed, "/index") as usize;
            let (game, _) = &replays()[&(name.clone(), index)];
            let label = format!(
                "{name}, native final Result frame {index}, time {}",
                n(observed, "/time")
            );
            let (count, rows) = check_frame(
                case,
                observed,
                &observed["after"],
                game,
                &mut bank,
                &label,
                &mut errors,
            );
            glyphs += count;
            max_rows = max_rows.max(rows);
            checked += 1;
            if index + 1 == prefix && case["firstReward"].is_null() {
                assert!(a(case, "/bonusCalls").is_empty());
                assert_eq!(
                    game.phase,
                    BattlePhase::Finished,
                    "zero-money loss settles without any bonus"
                );
                finished += 1;
            }
        }
    }
    assert_eq!((checked, finished), (10, 1));
    assert!(glyphs > 0 && max_rows >= 3);
    println!(
        "native final Result submissions: frames={checked}, visibleGlyphPixels={glyphs}, maximumWQYRows={max_rows}"
    );
    assert!(
        errors.is_empty(),
        "{} native Result frames differ:\n{}",
        errors.len(),
        errors.join("\n")
    );
}

#[test]
fn original_first_reward_submission_releases_the_previous_result_on_the_next_real_tick() {
    let mut bank = image_bank();
    let mut errors = Vec::new();
    let mut checked = 0;
    for (name, case) in result_cases()
        .into_iter()
        .filter(|(_, case)| !case["firstReward"].is_null())
    {
        let index = n(case, "/executedPrefixLength") as usize - 1;
        let (mut game, mut rng) = replays()[&(name.clone(), index)].clone();
        let observed = &case["firstReward"];
        assert_eq!(n(observed, "/time") as u32, game.clock_ms);
        assert_eq!(observed["clockDeltaAfterFinalResult"], 0);
        assert_eq!(
            a(observed, "/draws")
                .iter()
                .map(|draw| s(draw, "/category"))
                .collect::<Vec<_>>(),
            ["background", "bonusBoundary", "submit"]
        );
        let before_rng = rng.clone();
        let before = (game.hp, game.enemy_hp, game.money, game.experience);
        game.tick(0, &mut rng);
        assert_eq!(game.phase, BattlePhase::Reward);
        assert_eq!(
            rng, before_rng,
            "the first BonusAnimation call only initializes its clock"
        );
        assert_eq!(
            (game.hp, game.enemy_hp, game.money, game.experience),
            before
        );
        assert!(!game.bonus.as_ref().unwrap().visible);
        let state = &a(case, "/frames").last().unwrap()["after"];
        check_frame(
            case,
            observed,
            state,
            &game,
            &mut bank,
            &format!("{name}, native first Reward"),
            &mut errors,
        );
        checked += 1;
    }
    assert_eq!(checked, 4);
    assert!(
        errors.is_empty(),
        "native first Reward boundary differs:\n{}",
        errors.join("\n")
    );
}

#[test]
fn original_result_entry_keeps_only_numbers_that_were_actually_submitted() {
    let mut checked_entry = 0;
    let mut checked_following = 0;
    let mut errors = Vec::new();
    for (name, case) in result_cases()
        .into_iter()
        .filter(|(_, case)| case["basedOnSequenceIndex"].is_null())
    {
        let frames = a(case, "/frames");
        let entry = frames
            .iter()
            .find(|observed| {
                b(&observed["after"], "/resultStarted")
                    && a(observed, "/draws")
                        .iter()
                        .any(|draw| s(draw, "/category") == "number")
            })
            .unwrap();
        let index = n(entry, "/index") as usize;
        for observed in frames
            .iter()
            .filter(|observed| [index, index + 1].contains(&(n(observed, "/index") as usize)))
        {
            let current = n(observed, "/index") as usize;
            let (game, _) = &replays()[&(name.clone(), current)];
            let frame = compose_game(game);
            let actual = frame
                .texts
                .iter()
                .filter(|text| {
                    ["battle-attack-power", "battle-defense-power"].contains(&text.id.as_str())
                })
                .map(|text| json!([text.bounds.x, text.bounds.y, text.text, text.color]))
                .collect::<Vec<_>>();
            let expected = a(observed, "/draws")
                .iter()
                .filter(|draw| s(draw, "/category") == "number")
                .map(|draw| {
                    let color = n(draw, "/color") as u32;
                    json!([
                        draw["x"],
                        draw["y"],
                        n(draw, "/value").to_string(),
                        [color as u8, (color >> 8) as u8, (color >> 16) as u8, 255]
                    ])
                })
                .collect::<Vec<_>>();
            if current == index {
                assert_eq!(expected.len(), 2);
                checked_entry += 1;
            } else {
                assert!(expected.is_empty());
                checked_following += 1;
            }
            if actual != expected {
                errors.push(format!(
                    "{name}, frame {current}: actual {actual:?}, native {expected:?}"
                ));
            }
        }
    }
    assert_eq!((checked_entry, checked_following), (4, 4));
    assert!(
        errors.is_empty(),
        "Result entry/next-frame numeric submissions differ:\n{}",
        errors.join("\n")
    );
}

#[test]
fn original_talk_geometry_keeps_the_complete_native_viewport_and_font_request() {
    fn check(game: &BattleGame, observed: &Value, label: &str, errors: &mut Vec<String>) {
        let wanted = a(observed, "/draws")
            .iter()
            .find(|draw| s(draw, "/category") == "talk" && !s(draw, "/text").is_empty())
            .unwrap();
        let bounds = Rect::new(
            n(wanted, "/x"),
            n(wanted, "/y"),
            n(wanted, "/width") as u32,
            n(wanted, "/height") as u32,
        );
        assert_eq!(bounds, Rect::new(120, 360, 400, 100));
        let frame = compose_game(game);
        let Some(text) = frame.texts.iter().find(|text| text.id == "battle-talk") else {
            errors.push(format!(
                "{label}: the actual original nonempty talk submission is missing"
            ));
            return;
        };
        let clip = text.clip.unwrap_or(text.bounds);
        if text.bounds != bounds
            || clip != bounds
            || text.font
                != (TextFont::Gdi {
                    size: 16,
                    bold: true,
                })
            || text.line_height != 16
            || text.spacing != 0
            || text.centered
        {
            errors.push(format!("{label}: bounds={:?}, effectiveClip={clip:?}, font={:?}, lineHeight={}, spacing={}, centered={}; native viewport={bounds:?}, adapted font=Gdi16bold, lineHeight16, spacing0",
                text.bounds, text.font, text.line_height, text.spacing, text.centered));
        }
    }
    let mut errors = Vec::new();
    let mut checked = 0;
    for case in a(&fixtures().native, "/introCases") {
        let (mut game, mut rng) = new_game(case);
        for observed in a(case, "/frames") {
            let time = n(observed, "/time") as u32;
            match s(observed, "/input") {
                "none" => game.tick(time - game.clock_ms, &mut rng),
                "enter" | "mouse" => {
                    assert_eq!(
                        time, game.clock_ms,
                        "actual native input repeats the same clock"
                    );
                    game.start().unwrap();
                }
                other => panic!("unobserved Intro input {other}"),
            }
            check(
                &game,
                observed,
                &format!(
                    "Intro {}, frame {}",
                    s(case, "/name"),
                    n(observed, "/index")
                ),
                &mut errors,
            );
            checked += 1;
        }
    }
    for (name, case) in result_cases() {
        let prefix = n(case, "/executedPrefixLength") as usize;
        for observed in a(case, "/frames")
            .iter()
            .filter(|observed| n(observed, "/index") as usize + 2 >= prefix)
        {
            let index = n(observed, "/index") as usize;
            check(
                &replays()[&(name.clone(), index)].0,
                observed,
                &format!("{name}, frame {index}"),
                &mut errors,
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 19);
    assert!(
        errors.is_empty(),
        "{} of {checked} native text submissions have wrong geometry/style:\n{}",
        errors.len(),
        errors.join("\n")
    );
}

#[test]
fn original_power_submissions_precede_equipment_commit_and_roundtrip_optional_history() {
    // Supplementary AFTER coverage: these new native observations were not
    // executed against an old binary. The missing-history checks below are
    // explicitly compatibility fallbacks, not recovered original submissions.
    fn powers(game: &BattleGame) -> Vec<Value> {
        compose_game(game)
            .texts
            .iter()
            .filter(|text| {
                ["battle-attack-power", "battle-defense-power"].contains(&text.id.as_str())
            })
            .map(|text| json!([text.bounds.x, text.bounds.y, text.text, text.color]))
            .collect()
    }
    fn native_numbers(observed: &Value) -> Vec<&Value> {
        a(observed, "/draws")
            .iter()
            .filter(|draw| s(draw, "/category") == "number")
            .collect()
    }
    fn check_powers(game: &BattleGame, observed: &Value, label: &str) {
        let actual = powers(game);
        let expected = native_numbers(observed)
            .iter()
            .map(|draw| {
                let color = n(draw, "/color") as u32;
                json!([
                    draw["x"],
                    draw["y"],
                    n(draw, "/value").to_string(),
                    [color as u8, (color >> 8) as u8, (color >> 16) as u8, 255]
                ])
            })
            .collect::<Vec<_>>();
        assert_eq!(
            expected.len() % 2,
            0,
            "{label}: complete native attack/defense pairs"
        );
        if expected.is_empty() {
            assert!(actual.is_empty(), "{label}: no numeric helper was called");
        } else {
            assert_eq!(
                actual.len(),
                2,
                "{label}: both submitted values must remain visible"
            );
            // Frame 28 submits the committed pair in the attack helper and
            // then repeats the identical pair in the main loop. Check every
            // call; coalescing the same opaque glyphs preserves final pixels.
            for pair in expected.chunks_exact(2) {
                assert_eq!(
                    actual.as_slice(),
                    pair,
                    "{label}: each original numeric submission"
                );
            }
        }
    }
    fn tick_record(game: &mut BattleGame, rng: &mut ReplayRng, record: &Value) {
        game.pending_select = record["select"].as_u64().map(|value| value as usize);
        game.pending_attack = b(record, "/attack");
        game.tick(n(record, "/time") as u32 - game.clock_ms, rng);
    }

    let native: Value = serde_json::from_slice(
        &virtual_life_integration::read(
            root().join("tests/fixtures/original-battle-power-text.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(native["sourceSha256"], fixtures().original["sourceSha256"]);
    assert_eq!(
        native["verification"]["matchedFrameFields"],
        fixtures().original["frameFields"]
    );
    assert_eq!(native["verification"]["matchedFrames"], 58);
    assert_eq!(native["verification"]["selectedFrames"], 6);
    assert_eq!(
        a(&native, "/cases")
            .iter()
            .map(|case| n(case, "/sequenceIndex"))
            .collect::<Vec<_>>(),
        [28, 29]
    );
    let mut replayed = BTreeMap::new();
    let (mut checked_prefix, mut checked_frames, mut checked_calls) = (0, 0, 0);
    for case in a(&native, "/cases") {
        let sequence = n(case, "/sequenceIndex") as usize;
        let old = &fixtures().original["sequences"][sequence];
        for key in ["seed", "input", "persistent", "step", "mode"] {
            assert_eq!(
                case[key], old[key],
                "power sequence {sequence}: unchanged original {key}"
            );
        }
        assert_eq!(case["acceptedFrameIndex"], 27);
        assert_eq!(case["shownPowersAtSubmission"], json!([9, 252]));
        let prefix = n(case, "/executedPrefixLength") as usize;
        assert_eq!(prefix, 29);
        assert!(prefix <= a(old, "/frames").len());
        assert_eq!(
            a(case, "/frames")
                .iter()
                .map(|frame| n(frame, "/index"))
                .collect::<Vec<_>>(),
            [26, 27, 28]
        );
        let (mut game, mut rng) = new_game(case);
        game.start().unwrap();
        let mut tracks = serde_json::Map::new();
        let mut selected = a(case, "/frames").iter().peekable();
        for index in 0..prefix {
            let record = &old["frames"][index];
            tick_record(&mut game, &mut rng, record);
            assert_after(
                &game,
                &rng,
                &original_after(record, &mut tracks),
                &[],
                &format!("power sequence {sequence}, complete original prefix frame {index}"),
            );
            checked_prefix += 1;
            let Some(observed) = selected.peek() else {
                continue;
            };
            if n(observed, "/index") as usize != index {
                continue;
            }
            for key in ["time", "select", "attack"] {
                assert_eq!(observed[key], record[key]);
            }
            let label = format!("power sequence {sequence}, actual submission frame {index}");
            assert_after(&game, &rng, &observed["after"], &[], &label);
            check_powers(&game, observed, &label);
            let calls = native_numbers(observed);
            let sites = calls
                .iter()
                .map(|draw| s(draw, "/returnSite"))
                .collect::<Vec<_>>();
            if index == 28 {
                assert_eq!(sites, ["00431EA3", "00431EC7", "00433E42", "00433E66"]);
            } else {
                assert_eq!(sites, ["00433E42", "00433E66"]);
            }
            assert!(
                calls
                    .windows(2)
                    .all(|pair| n(pair[0], "/order") < n(pair[1], "/order"))
            );
            let fonts = a(observed, "/fontRequests");
            assert_eq!(fonts.len() * 2, calls.len());
            for (font, pair) in fonts.iter().zip(calls.chunks_exact(2)) {
                assert_eq!(s(font, "/helper"), "00458BA0");
                assert_eq!(
                    (n(font, "/width"), n(font, "/height"), n(font, "/weight")),
                    (0, 16, 700)
                );
                assert_eq!(font["faceBytesHex"], "cbcecce5");
                assert_eq!(n(font, "/orderBeforeNextDraw"), n(pair[0], "/order"));
            }
            for text in compose_game(&game).texts.iter().filter(|text| {
                ["battle-attack-power", "battle-defense-power"].contains(&text.id.as_str())
            }) {
                assert_eq!(
                    text.font,
                    TextFont::Gdi {
                        size: 16,
                        bold: true
                    },
                    "{label}: approved font adaptation"
                );
            }
            if index == 27 {
                assert_eq!(observed["time"], 2800);
                assert_eq!(observed["attack"], true);
                let release = a(observed, "/inputQueries")
                    .iter()
                    .find(|query| n(query, "/returned") == 1)
                    .unwrap();
                assert!(
                    calls
                        .iter()
                        .all(|draw| n(draw, "/order") < n(release, "/orderBeforeNextDraw")),
                    "the original submits both preview numbers before accepting the release"
                );
            }
            checked_frames += 1;
            checked_calls += calls.len();
            assert!(
                replayed
                    .insert((sequence, index), (game.clone(), rng.clone()))
                    .is_none()
            );
            selected.next();
        }
        assert!(selected.next().is_none());
    }
    assert_eq!((checked_prefix, checked_frames, checked_calls), (58, 6, 16));

    for (sequence, committed) in [(28, [14, 252]), (29, [9, 403])] {
        let case = a(&native, "/cases")
            .iter()
            .find(|case| n(case, "/sequenceIndex") as usize == sequence)
            .unwrap();
        assert_eq!(case["powersAfterAcceptedAttack"], json!(committed));
        let accepted = &case["frames"][1];
        let following = &case["frames"][2];
        let (game, rng) = &replayed[&(sequence, 27)];
        let saved = serde_json::to_value(game).unwrap();
        assert_eq!(saved["drawnHud"]["powers"], json!([9, 252]));
        assert_eq!(
            [i32::from(game.attack_power), i32::from(game.defense_power)],
            committed
        );
        let restored: BattleGame = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(serde_json::to_value(&restored).unwrap(), saved);
        for _ in 0..2 {
            check_powers(
                &restored,
                accepted,
                "saved accepted release retains its actual preview values",
            );
        }
        assert_eq!(
            serde_json::to_value(&restored).unwrap(),
            saved,
            "repeated composition does not consume draw history"
        );
        for mode in ["missing", "null"] {
            let mut legacy = saved.clone();
            if mode == "missing" {
                legacy["drawnHud"].as_object_mut().unwrap().remove("powers");
            } else {
                legacy["drawnHud"]["powers"] = Value::Null;
            }
            let mut old: BattleGame = serde_json::from_value(legacy.clone()).unwrap();
            legacy["drawnHud"].as_object_mut().unwrap().remove("powers");
            assert_eq!(
                serde_json::to_value(&old).unwrap(),
                legacy,
                "{mode}: loading does not fabricate missing preview history"
            );
            assert!(old.drawn_hud.as_ref().unwrap().powers.is_none());
            let fallback = vec![
                json!([478, 426, committed[0].to_string(), [255, 0, 0, 255]]),
                json!([478, 441, committed[1].to_string(), [255, 0, 0, 255]]),
            ];
            for _ in 0..2 {
                assert_eq!(
                    powers(&old),
                    fallback,
                    "{mode}: explicit legacy scalar fallback, not a native claim"
                );
            }
            assert_ne!(
                powers(&old),
                powers(&restored),
                "the lost precommit value cannot be recovered from a legacy save"
            );
            assert_eq!(serde_json::to_value(&old).unwrap(), legacy);
            let (mut old_rng, mut modern_rng) = (rng.clone(), rng.clone());
            let mut modern = restored.clone();
            let next_record = &fixtures().original["sequences"][sequence]["frames"][28];
            tick_record(&mut old, &mut old_rng, next_record);
            tick_record(&mut modern, &mut modern_rng, next_record);
            assert_eq!(
                old, modern,
                "{mode}: the first real tick replaces missing history"
            );
            assert_eq!(old_rng, modern_rng);
            assert_eq!(
                (&modern, &modern_rng),
                (&replayed[&(sequence, 28)].0, &replayed[&(sequence, 28)].1)
            );
            assert_after(
                &old,
                &old_rng,
                &following["after"],
                &[],
                "next original frame after legacy power restore",
            );
            check_powers(
                &old,
                following,
                "next original frame submits the committed pair twice",
            );
        }
    }

    // Real stable states distinguish a recorded absence from two actual zero
    // values. Neither phase nor the current Finished display is fabricated.
    let case = a(&fixtures().native, "/resultCases")
        .iter()
        .find(|case| n(case, "/sequenceIndex") == 0)
        .unwrap();
    for (index, wanted, phase) in [
        (0usize, json!([0, 0]), BattlePhase::Playing),
        (158, json!([null, null]), BattlePhase::Result),
    ] {
        let (game, _) = &replays()[&("sequence-0".to_owned(), index)];
        assert_eq!(game.phase, phase);
        let observed = a(case, "/frames")
            .iter()
            .find(|frame| n(frame, "/index") as usize == index)
            .unwrap();
        let saved = serde_json::to_value(game).unwrap();
        assert_eq!(saved["drawnHud"]["powers"], wanted);
        let restored: BattleGame = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(serde_json::to_value(&restored).unwrap(), saved);
        check_powers(
            &restored,
            observed,
            "actual zero labels and actual absent labels remain distinct after restore",
        );
    }
    println!(
        "supplementary native power submissions: originalPrefixFrames={checked_prefix}, observedFrames={checked_frames}, numericCalls={checked_calls}"
    );
}
