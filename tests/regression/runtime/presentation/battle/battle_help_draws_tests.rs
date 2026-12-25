//! Native HELP submissions, including the suspended caller's retained surface.
//! The actual side uses the production action/advance schedule and PixelCanvas.
//! The oracle paints original indexed media in native call order, independently
//! of SceneFrame; only the approved WQY font replaces historical GDI glyphs.
use super::*;
use crate::{
    PlatformRequests,
    pixels::{GlyphAtlas, ImageBank, PixelCanvas},
    runtime::{Actions, GameHost, advance_game, apply_actions},
};
use bevy::prelude::{App, AppExit, IntoScheduleConfigs, Time, Update};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, OnceLock},
    time::Duration,
};
use virtual_life_core::{
    GameSession,
    battle::{BattleGame, BattlePhase, BattleRules},
    rng::ReplayRng,
};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn read(path: &str) -> Value {
    serde_json::from_slice(&virtual_life_integration::read(root().join(path)).unwrap()).unwrap()
}

struct Fixtures {
    catalogs: Value,
    native: Value,
    original: Value,
    gdi: Value,
    glyphs: Value,
    route: Value,
}
fn fixtures() -> &'static Fixtures {
    static DATA: OnceLock<Fixtures> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut manifest = read("assets/manifest.json");
        manifest["_objects"] = Value::Object(
            a(&manifest, "/objects")
                .iter()
                .map(|item| (s(item, "/sha256").to_owned(), item.clone()))
                .collect(),
        );
        let native = read("tests/fixtures/original-battle-help.json");
        let original = read("tests/fixtures/original-battle.json");
        assert_eq!(
            native["sourceSha256"],
            "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
        );
        assert_eq!(native["sourceSha256"], original["sourceSha256"]);
        assert_eq!(
            native["baselineSha256"],
            "fcb57b1a1d54b99b6f9040ee91ed7c0a6dbb3c5f06ca640355856243fae6a0c2"
        );
        assert_eq!(native["verification"]["helperSubmittedFrames"], 39);
        assert_eq!(native["verification"]["controlMatchedFrames"], 840);
        assert_eq!(
            native["verification"]["injectedCallerMatchedPrefixFrames"],
            800
        );
        assert_eq!(
            native["verification"]["matchedFrameFields"],
            original["frameFields"]
        );
        assert_eq!(
            native["completionEvidence"]["priorFixtureSha256"],
            "be5437d4514eb3513d85d8f770a0a878ae499472a90e8e7c889644173dcc49c5"
        );
        assert_eq!(
            native["completionEvidence"]["priorProjectionSha256"],
            "0d23b2d6daa5f60b2c360dee03bfb7eaf325b7965fec13451855f75785e5bf4f"
        );
        assert_eq!(
            native["completionEvidence"]["addedCategories"],
            json!(["helpMarker", "enemyName"])
        );
        for help in a(&native, "/helpSources") {
            assert_eq!(
                help["sourceSha256"],
                manifest["resources"][s(help, "/metadata/resource")]["sha256"]
            );
            assert_eq!(help["metadata"]["transparent"], 1);
        }
        Fixtures {
            catalogs: json!({"manifest":manifest,"maps":read("assets/catalog/maps.json"),
            "rules":read("assets/catalog/rules.json"),"events":read("assets/catalog/events.json"),
            "questionnaires":read("assets/catalog/questionnaires.json")}),
            native,
            original,
            gdi: read("tests/fixtures/original-battle-retained-gdi.json"),
            glyphs: read("assets/catalog/glyphs.json"),
            route: read("tests/fixtures/browser-battle-damage-text-route.json"),
        }
    })
}

fn source(resource: &str) -> Vec<u8> {
    let manifest = &fixtures().catalogs["manifest"];
    let sha = s(&manifest["resources"][resource], "/sha256");
    assert!(!sha.is_empty(), "original resource {resource}");
    virtual_life_integration::read(root().join(s(&manifest["_objects"][sha], "/path"))).unwrap()
}
fn image_bank() -> ImageBank {
    let mut bank = ImageBank::default();
    let mut glyphs: GlyphAtlas = serde_json::from_value(fixtures().glyphs.clone()).unwrap();
    glyphs
        .set_pixels(source(crate::font::UI_FONT_RESOURCE))
        .unwrap();
    bank.glyphs = Some(glyphs);
    for resource in ["install/font/ascfont.16", "install/font/stdfont.16"] {
        bank.insert(resource.into(), source(resource));
    }
    bank
}

fn new_game(case: &Value) -> (BattleGame, ReplayRng) {
    let rules: BattleRules =
        serde_json::from_value(fixtures().catalogs["rules"]["battle"].clone()).unwrap();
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
    assert!(!game.help);
    game.tick(0, &mut rng); // Actual first Intro submission releases the VS image.
    assert!(!game.show_opening);
    assert_eq!(rng, initial_rng);
    game.start().unwrap();
    assert_eq!(game.phase, BattlePhase::Playing);
    (game, rng)
}

fn app_with(game: &BattleGame, rng: &ReplayRng) -> App {
    let data = fixtures();
    assert_eq!(
        data.route["checkpoint"]["sha256"],
        "801cb771e1b8661decee2584995ec70e82cde5756e6026241f56d06a9be95159"
    );
    let natural: Value = serde_json::from_str(s(&data.route, "/checkpoint/payload")).unwrap();
    let mut state = natural["state"].clone();
    // Explicit controlled replay, preserving the real saved VM continuation.
    // No phase/timer/track/RNG is assigned to manufacture the tested boundary.
    state["hostActivity"]["game"] = json!(game);
    state["pending"]["state"] = json!(game);
    state["rng"] = json!(rng);
    assert_eq!(state["vm"], natural["state"]["vm"]);
    assert_eq!(state["legacyPlayer"], natural["state"]["legacyPlayer"]);
    assert_eq!(state["vm"]["pending"]["call"]["opcode"], 15);
    let mut content = data.catalogs["maps"].clone();
    for key in ["rules", "events", "questionnaires"] {
        content[key] = data.catalogs[key].clone();
    }
    let mut session = GameSession::from_content(content).unwrap();
    let payload = session.save_test_state(state.clone()).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&payload).unwrap()["state"],
        state
    );
    let mut host = GameHost::default();
    host.snapshot = json!(session.snapshot());
    host.session = Some(session);
    host.catalogs = data.catalogs.clone();
    host.loading = false;
    host.ui.screen = Screen::Game;
    host.ui.pointer = (-1, -1);
    host.ui.time_ms = u64::from(game.clock_ms);
    // Real zero-millisecond endpoints still execute a visible frame. Test
    // clock zero instead freezes the whole host and is intentionally not used.
    assert!(!host.test_clock);
    let mut app = App::new();
    app.insert_resource(host)
        .insert_resource(Time::<bevy::time::Real>::default())
        .init_resource::<Actions>()
        .init_resource::<PlatformRequests>()
        .init_resource::<crate::assets::AssetStore>()
        .add_message::<AppExit>()
        .add_systems(Update, (apply_actions, advance_game).chain());
    app
}
fn visible_frame(app: &mut App, elapsed: u32) {
    app.world_mut()
        .resource_mut::<Time<bevy::time::Real>>()
        .advance_by(Duration::from_millis(u64::from(elapsed)));
    app.update();
    let host = app.world().resource::<GameHost>();
    assert!(host.error.is_none(), "{:?}", host.error);
    assert!(
        host.ui.profile["_nativeError"].is_null(),
        "{}",
        host.ui.profile["_nativeError"]
    );
}
fn composed(app: &App) -> SceneFrame {
    let host = app.world().resource::<GameHost>();
    crate::presentation::compose(
        &SceneContent {
            manifest: &host.catalogs["manifest"],
            maps: &host.catalogs["maps"],
            rules: &host.catalogs["rules"],
        },
        &host.snapshot,
        &host.ui,
    )
}
fn game_state(app: &App) -> Value {
    app.world().resource::<GameHost>().snapshot["pending"]["state"].clone()
}
fn saved_state(app: &App) -> Value {
    serde_json::from_str::<Value>(
        &app.world()
            .resource::<GameHost>()
            .session
            .as_ref()
            .unwrap()
            .save(),
    )
    .unwrap()["state"]
        .clone()
}
fn queue_control(app: &mut App, id: &str, input: &str) {
    let frame = composed(app);
    let control = frame
        .controls
        .iter()
        .find(|control| control.id == id && control.enabled)
        .unwrap_or_else(|| panic!("missing actual visible {id}, input={input}"));
    if input == "enter" {
        assert!(control.keys.iter().any(|key| key == "Enter"));
    }
    if input == "F1" {
        assert!(control.keys.iter().any(|key| key == "F1"));
    }
    if input == "mouse" {
        assert_eq!(control.bounds, Rect::new(0, 0, 640, 480));
    }
    assert!(matches!(control.action, Action::Game(_)));
    app.world_mut()
        .resource_mut::<Actions>()
        .0
        .push_back(control.action.clone());
}
fn render(frame: &SceneFrame, bank: &mut ImageBank) -> Vec<u8> {
    for resource in frame
        .palette
        .iter()
        .chain(frame.palette_sections.iter().map(|item| &item.0))
        .chain(frame.palette_overrides.iter().map(|item| &item.resource_id))
        .chain(frame.sprites.iter().map(|item| &item.resource_id))
        .chain(
            frame
                .sprites
                .iter()
                .filter_map(|item| item.palette.as_ref()),
        )
        .chain(frame.texts.iter().filter_map(|item| item.palette.as_ref()))
    {
        if !bank.has(resource) {
            bank.insert(resource.clone(), source(resource));
        }
    }
    let mut canvas = PixelCanvas::default();
    canvas.compose(frame, bank);
    assert!(bank.failures.is_empty(), "HELP media: {:?}", bank.failures);
    canvas.rgba
}

struct Indexed {
    width: usize,
    height: usize,
    indices: Vec<u8>,
}
#[derive(Default)]
struct Oracle {
    images: BTreeMap<(String, u32), Arc<Indexed>>,
}
impl Oracle {
    fn image(&mut self, resource: &str, frame: u32) -> Arc<Indexed> {
        self.images
            .entry((resource.into(), frame))
            .or_insert_with(|| {
                let raw = source(resource);
                let image = if resource.ends_with(".flc") {
                    let mut decoder = virtual_life_2d::flic::Decoder::new(&raw).unwrap();
                    assert!((frame as usize) < decoder.frame_count);
                    for _ in 0..=frame {
                        decoder.next_frame().unwrap();
                    }
                    Indexed {
                        width: decoder.width,
                        height: decoder.height,
                        indices: decoder.indices(),
                    }
                } else {
                    assert_eq!(frame, 0);
                    let decoded = virtual_life_2d::bmp::decode(&raw).unwrap();
                    Indexed {
                        width: decoded.width as usize,
                        height: decoded.height as usize,
                        indices: decoded.indices.expect("original battle BMP is indexed"),
                    }
                };
                Arc::new(image)
            })
            .clone()
    }
    fn pixels(
        &mut self,
        case: &Value,
        state: &Value,
        draws: &[Value],
        effect: &str,
        atlas: &GlyphAtlas,
    ) -> Vec<u8> {
        let gdi = &fixtures().gdi;
        let context = format!(
            "{}:{}:{}:{}",
            n(state, "/background"),
            n(case, "/input/sex"),
            n(state, "/playerClass"),
            n(state, "/enemy")
        );
        let context = &gdi["contexts"][context];
        let mut palette = a(&gdi["palettes"][n(context, "/palette") as usize], "/rgba")
            .iter()
            .map(|value| value.as_u64().unwrap() as u8)
            .collect::<Vec<_>>();
        assert_eq!(palette.len(), 1024);
        if !effect.is_empty() {
            let colors = &gdi["effectPalettes"][effect];
            assert_eq!((n(colors, "/first"), n(colors, "/last")), (62, 101));
            for (i, color) in a(colors, "/rgba").iter().enumerate() {
                palette[62 * 4 + i] = color.as_u64().unwrap() as u8;
            }
        }
        let mut pixels = [0, 0, 0, 255].repeat(640 * 480);
        for draw in draws {
            match s(draw, "/category") {
                "clear" => {
                    for pixel in pixels.chunks_exact_mut(4) {
                        let index = n(draw, "/color") as usize;
                        pixel.copy_from_slice(&palette[index * 4..index * 4 + 4]);
                    }
                }
                "text" | "number" | "talk" | "enemyName" => scalar_text(&mut pixels, draw, atlas),
                _ if s(draw, "/kind") == "fill" => {
                    let rect = &draw["rect"];
                    for y in n(rect, "/1").max(0)..n(rect, "/3").min(480) {
                        for x in n(rect, "/0").max(0)..n(rect, "/2").min(640) {
                            let at = (y as usize * 640 + x as usize) * 4;
                            let index = n(draw, "/colorIndex") as usize * 4;
                            pixels[at..at + 4].copy_from_slice(&palette[index..index + 4]);
                        }
                    }
                }
                _ if s(draw, "/kind") == "bitmap" || s(draw, "/category") == "animation" => {
                    let resource = s(draw, "/resource");
                    let animation = s(draw, "/category") == "animation";
                    let image = self.image(
                        resource,
                        if animation {
                            n(draw, "/frame") as u32
                        } else {
                            0
                        },
                    );
                    let (map, key, left, top, width, height) = if animation {
                        let meta = find_meta(
                            &fixtures().catalogs["rules"]["battle"]["rendering"],
                            resource,
                        )
                        .unwrap();
                        assert_eq!(
                            (n(meta, "/width") as usize, n(meta, "/height") as usize),
                            (image.width, image.height)
                        );
                        let key = if s(meta, "/transparent") == "firstPixel" {
                            Some(self.image(resource, 0).indices[0])
                        } else {
                            meta["transparent"].as_u64().map(|value| value as u8)
                        };
                        (
                            std::array::from_fn::<_, 256, _>(|i| i as u8),
                            key,
                            0,
                            0,
                            image.width,
                            image.height,
                        )
                    } else {
                        let meta = &gdi["images"][resource];
                        assert_eq!(
                            meta["sourceSha256"],
                            fixtures().catalogs["manifest"]["resources"][resource]["sha256"]
                        );
                        let group = n(meta, "/sourcePalette").to_string();
                        let observation = n(&context["observations"][group], "") as usize;
                        let map_index = n(&gdi["observations"][observation], "/indexMap") as usize;
                        let map: [u8; 256] =
                            std::array::from_fn(|i| n(&gdi["indexMaps"][map_index][i], "") as u8);
                        let key = if s(meta, "/transparent") == "firstPixel" {
                            Some(map[n(meta, "/sourceFirstPixel") as usize])
                        } else {
                            meta["transparent"].as_u64().map(|value| value as u8)
                        };
                        let crop = &draw["crop"];
                        (
                            map,
                            key,
                            n(crop, "/0") as usize,
                            n(crop, "/1") as usize,
                            n(draw, "/width") as usize,
                            n(draw, "/height") as usize,
                        )
                    };
                    assert!(left + width <= image.width && top + height <= image.height);
                    for dy in 0..height {
                        let y = n(draw, "/y") + dy as i32;
                        if !(0..480).contains(&y) {
                            continue;
                        }
                        for dx in 0..width {
                            let x = n(draw, "/x") + dx as i32;
                            if !(0..640).contains(&x) {
                                continue;
                            }
                            let index =
                                map[image.indices[(top + dy) * image.width + left + dx] as usize];
                            if key == Some(index) {
                                continue;
                            }
                            let at = (y as usize * 640 + x as usize) * 4;
                            let color = usize::from(index) * 4;
                            pixels[at..at + 4].copy_from_slice(&palette[color..color + 4]);
                        }
                    }
                }
                _ => {}
            }
        }
        pixels
    }
}

fn scalar_text(pixels: &mut [u8], draw: &Value, atlas: &GlyphAtlas) {
    let value = s(draw, "/text");
    let bitmap_text = ["talk", "enemyName"].contains(&s(draw, "/category"));
    let (width, height, scroll) = if bitmap_text {
        let (width, height, scroll) = (
            n(draw, "/textObject/width"),
            n(draw, "/textObject/viewportHeight"),
            n(draw, "/textObject/scrollY"),
        );
        assert_eq!(draw["crop"], json!([0, scroll, width, scroll + height]));
        (width, height, scroll)
    } else {
        (640, 20, 0)
    };
    let (font_size, bold) = if s(draw, "/category") == "enemyName" {
        let font = &draw["font"];
        assert_eq!(
            (n(font, "/height"), n(font, "/width"), n(font, "/weight")),
            (16, 0, 700)
        );
        assert_eq!(font["faceBytesHex"], "cbcecce5");
        assert_eq!(font["createFontArguments"]["charSet"], 134);
        assert_eq!(
            (n(draw, "/x"), n(draw, "/y"), width, height),
            (10, 1, 100, 20)
        );
        assert_eq!(draw["callerReturnSite"], "00433D08");
        assert_eq!(draw["returnSite"], "0045BAA7");
        (n(font, "/height") as u32, n(font, "/weight") >= 700)
    } else {
        (16, true)
    };
    let color = if bitmap_text {
        n(draw, "/textObject/color") as u32
    } else {
        n(draw, "/color") as u32
    };
    let rgba = [color as u8, (color >> 8) as u8, (color >> 16) as u8, 255];
    let mut tokens = Vec::new();
    let mut ascii = String::new();
    for ch in value.chars() {
        if ch == '\n' || ch == ' ' || !ch.is_ascii() {
            if !ascii.is_empty() {
                tokens.push(std::mem::take(&mut ascii));
            }
            tokens.push(ch.to_string());
        } else {
            ascii.push(ch);
        }
    }
    if !ascii.is_empty() {
        tokens.push(ascii);
    }
    let (mut pen_x, mut pen_y) = (0, 0);
    for token in tokens {
        if token == "\n" {
            pen_x = 0;
            pen_y += font_size as i32;
            continue;
        }
        let token_width = token
            .chars()
            .map(|ch| atlas.glyph(ch, font_size, bold).unwrap().advance())
            .sum::<i32>();
        if pen_x + token_width > width {
            pen_x = 0;
            pen_y += font_size as i32;
        }
        for ch in token.chars() {
            assert!(s(&fixtures().glyphs, "/characters").contains(ch));
            let glyph = atlas.glyph(ch, font_size, bold).unwrap();
            for gy in 0..glyph.height {
                for gx in 0..glyph.width() {
                    let alpha = glyph.alpha(gx, gy);
                    assert!(alpha == 0 || alpha == 255);
                    if alpha == 0 {
                        continue;
                    }
                    let (x, y) = (pen_x + gx as i32, pen_y + gy as i32 - scroll);
                    let (sx, sy) = (n(draw, "/x") + x, n(draw, "/y") + y);
                    if !(0..width).contains(&x)
                        || !(0..height).contains(&y)
                        || !(0..640).contains(&sx)
                        || !(0..480).contains(&sy)
                    {
                        continue;
                    }
                    let at = (sy as usize * 640 + sx as usize) * 4;
                    pixels[at..at + 4].copy_from_slice(&rgba);
                }
            }
            pen_x += glyph.advance();
        }
    }
}

fn difference(actual: &[u8], expected: &[u8]) -> (usize, Option<(usize, usize)>) {
    assert_eq!(actual.len(), 640 * 480 * 4);
    assert_eq!(expected.len(), actual.len());
    let mut count = 0;
    let mut first = None;
    for (i, (left, right)) in actual
        .chunks_exact(4)
        .zip(expected.chunks_exact(4))
        .enumerate()
    {
        if left != right {
            count += 1;
            first.get_or_insert((i % 640, i / 640));
        }
    }
    (count, first)
}
fn check_scene(
    app: &App,
    expected: &[u8],
    draws: &[Value],
    label: &str,
    bank: &mut ImageBank,
    errors: &mut Vec<String>,
) -> usize {
    let before = saved_state(app);
    let frame = composed(app);
    let actual = render(&frame, bank);
    let (pixels, first) = difference(&actual, expected);
    let actual_flcs = frame
        .sprites
        .iter()
        .filter(|sprite| sprite.resource_id.ends_with(".flc"))
        .map(|sprite| json!([sprite.resource_id, sprite.frame, sprite.x, sprite.y]))
        .collect::<Vec<_>>();
    let expected_flcs = draws
        .iter()
        .filter(|draw| s(draw, "/category") == "animation")
        .map(|draw| json!([draw["resource"], draw["frame"], draw["x"], draw["y"]]))
        .collect::<Vec<_>>();
    if pixels != 0 || actual_flcs != expected_flcs {
        errors.push(format!("{label}: differingPixels={pixels}, first={first:?}, actualFLCs={actual_flcs:?}, nativeFLCs={expected_flcs:?}"));
    }
    assert_eq!(
        saved_state(app),
        before,
        "{label}: composing/rendering must not alter domain state"
    );
    pixels
}

#[test]
fn original_help_input_and_timeout_submit_all_39_old_pages_and_actual_animation_frames() {
    let (mut bank, mut oracle) = (image_bank(), Oracle::default());
    let (mut errors, mut checked, mut different) = (Vec::new(), 0, 0);
    for case in a(&fixtures().native, "/helperCases") {
        let (mut game, rng) = new_game(case);
        let effect = game.palette_resource.clone();
        game.show_help().unwrap();
        let mut app = app_with(&game, &rng);
        let initial = saved_state(&app);
        let mut previous_time = 0;
        for observed in a(case, "/frames") {
            let input = s(observed, "/input");
            if input != "none" {
                queue_control(&mut app, "battle-help-next", input);
            }
            let time = n(observed, "/time") as u32;
            visible_frame(&mut app, time - previous_time);
            previous_time = time;
            let label = format!(
                "{}: native submit {} at {time}, page {} -> {}",
                s(case, "/name"),
                n(observed, "/index"),
                n(observed, "/pageBefore"),
                n(observed, "/pageAfter")
            );
            let draws = a(observed, "/draws");
            let expected = oracle.pixels(
                case,
                &case["entry"]["state"],
                draws,
                &effect,
                bank.glyphs.as_ref().unwrap(),
            );
            different += check_scene(&app, &expected, draws, &label, &mut bank, &mut errors);
            let state = game_state(&app);
            if state["helpPage"] != observed["pageAfter"] {
                errors.push(format!(
                    "{label}: accepted page {} vs {}",
                    state["helpPage"], observed["pageAfter"]
                ));
            }
            let after = saved_state(&app);
            if after["rng"] != initial["rng"] {
                errors.push(format!("{label}: HELP consumed combat RNG"));
            }
            checked += 1;
        }
    }
    assert_eq!(checked, 39);
    println!(
        "HELP native submits: frames={checked}, comparedPixels={}, differingPixels={different}",
        checked * 640 * 480
    );
    assert!(
        errors.is_empty(),
        "{} HELP discrepancies:\n{}",
        errors.len(),
        errors.join("\n")
    );
}

fn original_after(record: &Value, tracks: &mut serde_json::Map<String, Value>) -> Value {
    let original = &fixtures().original;
    let mut after = if record["after"].is_array() {
        Value::Object(
            a(original, "/frameFields")
                .iter()
                .zip(a(record, "/after"))
                .map(|(name, value)| (name.as_str().unwrap().to_owned(), value.clone()))
                .collect(),
        )
    } else {
        record["after"].clone()
    };
    if after["tracks"].is_array() {
        for pair in a(&after, "/tracks") {
            tracks.insert(
                s(&original["trackNames"][n(&pair[0], "") as usize], "").into(),
                pair[1].clone(),
            );
        }
        after["tracks"] = Value::Object(tracks.clone());
        for layer in after["layers"].as_array_mut().unwrap() {
            layer[0] = original["trackNames"][n(&layer[0], "") as usize].clone();
        }
    }
    after
}
fn check_native_state(
    game: &BattleGame,
    rng: &ReplayRng,
    expected: &Value,
    errors: &mut Vec<String>,
    label: &str,
) {
    let state = json!(game);
    for (field, value) in expected.as_object().unwrap() {
        let actual = match field.as_str() {
            "layers" => {
                // Only this one suspended outer iteration contains all eleven
                // HELP submissions plus its caller. Each is checked separately
                // above; every ordinary prefix/following frame stays exact.
                if a(value, "")
                    .iter()
                    .any(|layer| s(&layer[0], "").starts_with("help"))
                {
                    continue;
                }
                let wanted = a(value, "")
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
                if actual != wanted {
                    errors.push(format!(
                        "{label}: complete animation calls {actual:?} vs {wanted:?}"
                    ));
                }
                continue;
            }
            "rngState" => json!(rng.state),
            "rngDraws" => json!(rng.draws),
            "cards" => json!(&game.cards[..game.card_count]),
            "tracks" => {
                for (name, values) in value.as_object().unwrap() {
                    let track = &game.tracks[name];
                    let actual = json!([
                        track.frame,
                        track.last_tick,
                        i32::from(track.initial_frame),
                        track.x,
                        track.y
                    ]);
                    if actual != *values {
                        errors.push(format!("{label}: track {name}: {actual} vs {values}"));
                    }
                }
                continue;
            }
            _ => state[field].clone(),
        };
        let wanted = if actual.is_boolean() && value.is_number() {
            json!(value.as_i64().unwrap() != 0)
        } else {
            value.clone()
        };
        if actual != wanted {
            errors.push(format!("{label}: {field}: {actual} vs {wanted}"));
        }
    }
}

#[test]
fn f1_return_redraws_the_battle_surface_and_preserves_the_original_result_deadline() {
    let case = &fixtures().native["callerCases"][0];
    assert_eq!(case["sequenceIndex"], 3);
    assert_eq!(case["sameIterationAfterHelpClearCalls"], 0);
    assert_eq!(case["finalFrameCount"], 802);
    let name = &case["callerNameSource"];
    assert_eq!(name["returnSite"], "00433BE8");
    assert_eq!(name["pathPointer"], "00484110");
    assert_eq!(name["text"], "忧郁魔影");
    assert_eq!(
        a(name, "/conditionalTextDraws")
            .iter()
            .map(|draw| s(draw, "/text"))
            .collect::<String>(),
        s(name, "/text")
    );
    assert_eq!(
        a(name, "/extentRequests")
            .iter()
            .map(|draw| s(draw, "/bytesHex"))
            .collect::<String>(),
        s(name, "/bytesHex")
    );
    let marker = &case["callerMarkerSource"];
    assert_eq!(marker["resource"], "install/pm0e/pm0ehh.bmp");
    assert_eq!(
        marker["sourceSha256"],
        fixtures().catalogs["manifest"]["resources"][s(marker, "/resource")]["sha256"]
    );
    assert_eq!(
        (
            n(marker, "/width"),
            n(marker, "/height"),
            n(marker, "/transparentIndex")
        ),
        (17, 23, 1)
    );
    let last_stages = &a(case, "/submissionStages")[10..];
    assert_eq!(
        last_stages
            .iter()
            .map(|stage| (s(stage, "/stage"), n(stage, "/time")))
            .collect::<Vec<_>>(),
        [
            ("help", 170100),
            ("resumed-caller", 170100),
            ("following-caller", 170200),
            ("first-reward-wrapper", 170200)
        ]
    );
    let (mut game, mut rng) = new_game(case);
    let mut tracks = serde_json::Map::new();
    let mut prefix_errors = Vec::new();
    for (index, record) in a(&fixtures().original["sequences"][3], "/frames")
        .iter()
        .take(800)
        .enumerate()
    {
        game.pending_select = record["select"].as_u64().map(|value| value as usize);
        game.pending_attack = b(record, "/attack");
        game.tick(n(record, "/time") as u32 - game.clock_ms, &mut rng);
        check_native_state(
            &game,
            &rng,
            &original_after(record, &mut tracks),
            &mut prefix_errors,
            &format!("old prefix {index}"),
        );
    }
    assert!(
        prefix_errors.is_empty(),
        "unmodified 800-frame prefix: {}",
        prefix_errors.join("\n")
    );
    assert_eq!(
        (game.phase, game.clock_ms, game.phase_since),
        (BattlePhase::Result, 80000, 80000)
    );
    let effect = game.palette_resource.clone();
    let mut app = app_with(&game, &rng);
    let (mut bank, mut oracle, mut errors) = (image_bank(), Oracle::default(), Vec::new());
    queue_control(&mut app, "battle-help", "F1");
    visible_frame(&mut app, 100);
    let entry = game_state(&app);
    if entry["helpSince"] != 80100 {
        errors.push(format!(
            "native F1 sampled at 80100: helpSince={}",
            entry["helpSince"]
        ));
    }
    let mut previous_time = 80100;
    let mut different = 0;
    for observed in a(case, "/helpFrames") {
        let time = n(observed, "/time") as u32;
        visible_frame(&mut app, time - previous_time);
        previous_time = time;
        let draws = a(observed, "/draws");
        let expected = oracle.pixels(
            case,
            &case["helpEntry"]["state"],
            draws,
            &effect,
            bank.glyphs.as_ref().unwrap(),
        );
        different += check_scene(
            &app,
            &expected,
            draws,
            &format!("F1 helper submit {} at {time}", observed["index"]),
            &mut bank,
            &mut errors,
        );
    }
    let last_help = oracle.pixels(
        case,
        &case["helpEntry"]["state"],
        a(&case["helpFrames"][10], "/draws"),
        &effect,
        bank.glyphs.as_ref().unwrap(),
    );
    for (i, elapsed, label) in [
        (0usize, 0, "same-iteration caller after last HELP submit"),
        (
            1,
            100,
            "next caller iteration expires the unchanged Result deadline",
        ),
    ] {
        // These are actual visible host frames: if a presentation cue owns the
        // last HELP submission, advance_game releases it without a core tick.
        visible_frame(&mut app, elapsed);
        let submission = &case["callerSubmissions"][i];
        let draws = a(submission, "/effectiveDrawsSinceLastClear");
        let expected = oracle.pixels(
            case,
            &case["helpEntry"]["state"],
            draws,
            &effect,
            bank.glyphs.as_ref().unwrap(),
        );
        for category in ["enemyName", "helpMarker"] {
            let omitted = draws
                .iter()
                .filter(|draw| s(draw, "/category") != category)
                .cloned()
                .collect::<Vec<_>>();
            let missing = oracle.pixels(
                case,
                &case["helpEntry"]["state"],
                &omitted,
                &effect,
                bank.glyphs.as_ref().unwrap(),
            );
            println!(
                "completed HELP evidence: stage={i}, originalCategory={category}, omissionWrongPixels={}",
                difference(&expected, &missing).0
            );
        }
        if i == 0 {
            let retained_only_difference = difference(&last_help, &expected).0;
            assert!(
                retained_only_difference > 0,
                "oracle must reject retaining only the help illustration"
            );
            // Rebuild the opening layers from the next complete battle submission.
            // The resumed actor, health, and result layers still use this exact iteration.
            let same_iteration = draws
                .iter()
                .position(|draw| s(draw, "/category") == "hp")
                .unwrap();
            let next = a(
                &case["callerSubmissions"][1],
                "/effectiveDrawsSinceLastClear",
            );
            let complete_prefix = next
                .iter()
                .position(|draw| s(draw, "/category") == "hp")
                .unwrap();
            let rebuilt = next[..complete_prefix]
                .iter()
                .chain(&draws[same_iteration..])
                .cloned()
                .collect::<Vec<_>>();
            let rebuilt_pixels = oracle.pixels(
                case,
                &case["helpEntry"]["state"],
                &rebuilt,
                &effect,
                bank.glyphs.as_ref().unwrap(),
            );
            assert!(difference(&rebuilt_pixels, &expected).0 > 0);
            different += check_scene(
                &app,
                &rebuilt_pixels,
                &rebuilt,
                label,
                &mut bank,
                &mut errors,
            );
        } else {
            different += check_scene(&app, &expected, draws, label, &mut bank, &mut errors);
        }
        let saved = saved_state(&app);
        let actual: BattleGame =
            serde_json::from_value(saved["hostActivity"]["game"].clone()).unwrap();
        let actual_rng: ReplayRng = serde_json::from_value(saved["rng"].clone()).unwrap();
        check_native_state(
            &actual,
            &actual_rng,
            &case["frames"][i + 1]["after"],
            &mut errors,
            label,
        );
        if actual.phase_since != 80000 {
            errors.push(format!(
                "{label}: resultSince={} vs native 80000",
                actual.phase_since
            ));
        }
        if actual.clock_ms != n(submission, "/timers/wallClock") as u32 {
            errors.push(format!(
                "{label}: wallClock={} vs native {}",
                actual.clock_ms, submission["timers"]["wallClock"]
            ));
        }
    }
    // The wrapper's subsequent submission is a distinct same-clock boundary.
    visible_frame(&mut app, 0);
    let reward = composed(&app);
    let saved = saved_state(&app);
    if s(&saved, "/hostActivity/game/phase") != "reward"
        || n(&saved, "/hostActivity/game/clockMs") != 170200
    {
        errors.push(format!(
            "first reward wrapper: phase={}, clock={} vs native reward@170200",
            saved["hostActivity"]["game"]["phase"], saved["hostActivity"]["game"]["clockMs"]
        ));
    }
    if reward
        .sprites
        .iter()
        .any(|sprite| sprite.resource_id == "install/pm0e/hgf09.flc")
        || reward.texts.iter().any(|text| text.id == "battle-talk")
    {
        errors.push("first reward wrapper retained a prior HELP/Result submission".into());
    }
    println!(
        "F1 HELP lifecycle: prefix=800, helperSubmits=11, callerSubmits=2, distinctReward=1, differingPixels={different}"
    );
    assert!(
        errors.is_empty(),
        "{} HELP caller discrepancies:\n{}",
        errors.len(),
        errors.join("\n")
    );
}
