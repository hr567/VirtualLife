use super::*;
use crate::pixels::{ImageBank, PixelCanvas};
use std::{path::PathBuf, sync::OnceLock};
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
            native: read("tests/fixtures/original-battle-background-three.json"),
            gdi: read("tests/fixtures/original-battle-retained-gdi.json"),
        }
    })
}

fn source(resource: &str) -> Vec<u8> {
    let manifest = &fixtures().manifest;
    let sha = s(&manifest["resources"][resource], "/sha256");
    virtual_life_integration::read(root().join(s(&manifest["_objects"][sha], "/path"))).unwrap()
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
        &json!({"player":{"name":"原版底板回放"},"pending":{"kind":"battle","game":"ordinary","state":game}}),
        &PresentationState {
            screen: Screen::Game,
            ..Default::default()
        },
    );
    frame
}

fn render(frame: &SceneFrame) -> Vec<u8> {
    let mut bank = ImageBank::default();
    for resource in frame
        .palette
        .iter()
        .chain(frame.palette_sections.iter().map(|section| &section.0))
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
    // The original panel's left 105 columns do not overlap Intro text, so
    // compose the complete scene without deleting text or other sprites.
    canvas.compose(frame, &mut bank);
    assert!(
        bank.failures.is_empty(),
        "original battle media decoding: {:?}",
        bank.failures
    );
    canvas.rgba
}

fn initial_game(case: &Value) -> (BattleGame, ReplayRng) {
    assert_eq!(case["seed"], 3);
    assert_eq!(case["input"]["stage"], 2);
    assert_eq!(case["input"]["career"], -1);
    assert_eq!(case["persistent"]["visits"], 1);
    let rules: BattleRules = serde_json::from_value(fixtures().rules["battle"].clone()).unwrap();
    let mut rng = ReplayRng::new(case["seed"].as_u64().unwrap());
    let mut game = BattleGame::new(
        serde_json::from_value(case["input"].clone()).unwrap(),
        serde_json::from_value(case["persistent"].clone()).unwrap(),
        &rules,
        &mut rng,
    )
    .unwrap();
    let initial = serde_json::to_value(&game).unwrap();
    for field in [
        "enemy",
        "background",
        "playerClass",
        "hp",
        "maxHp",
        "enemyHp",
        "enemyMaxHp",
        "experience",
        "cardCapacity",
        "cardCount",
        "playerCooldown",
        "enemyCooldown",
        "playerTenths",
        "enemyTenths",
        "playerSeconds",
        "enemySeconds",
        "remaining",
        "attackRepeats",
    ] {
        assert_eq!(
            initial[field], case["initial"][field],
            "fresh original seed-3 initialization: {field}"
        );
    }
    assert_eq!(
        u64::from(rng.state),
        case["initial"]["rngState"].as_u64().unwrap()
    );
    assert_eq!(rng.draws, case["initial"]["rngDraws"].as_u64().unwrap());
    assert_eq!(rng.state, 3173050);
    assert_eq!(rng.draws, 1);
    let before_opening = rng.clone();
    for _ in 0..26 {
        game.tick(0, &mut rng);
    }
    assert_eq!(game.phase, BattlePhase::Intro);
    assert!(!game.help);
    assert_eq!(game.clock_ms, 0);
    assert_eq!(rng, before_opening);
    assert_eq!((game.background, game.player_class, game.enemy), (3, 27, 0));
    // The 26th public tick retains the final VS drawing even though its
    // after-state is Intro. The next zero-time tick draws the real Intro.
    assert!(game.show_opening);
    game.tick(0, &mut rng);
    assert_eq!(game.phase, BattlePhase::Intro);
    assert!(!game.show_opening);
    assert_eq!(game.clock_ms, 0);
    assert_eq!(rng, before_opening);
    (game, rng)
}

fn verify_first_native_combat_frames(mut game: BattleGame, mut rng: ReplayRng, case: &Value) {
    game.start().unwrap();
    assert_eq!(game.phase, BattlePhase::Playing);
    assert_eq!(a(case, "/frames").len(), 3);
    for record in a(case, "/frames") {
        assert!(record["select"].is_null());
        assert!(!b(record, "/attack"));
        let time = n(record, "/time") as u32;
        game.tick(time - game.clock_ms, &mut rng);
        let expected = &record["after"];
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
            assert_eq!(
                actual[field], wanted,
                "fresh background-three native frame {time}: {field}"
            );
        }
        assert_eq!(json!(game.cards[..game.card_count]), expected["cards"]);
        assert_eq!(u64::from(rng.state), expected["rngState"].as_u64().unwrap());
        assert_eq!(rng.draws, expected["rngDraws"].as_u64().unwrap());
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
                "fresh background-three native frame {time}: track {name}"
            );
        }
        let wanted: Vec<_> = a(expected, "/layers")
            .iter()
            .map(|layer| {
                let name = s(layer, "/0");
                json!([game.tracks[name].resource, layer[1], layer[2], layer[3]])
            })
            .collect();
        let actual: Vec<_> = game
            .layers
            .iter()
            .map(|layer| json!([layer.resource, layer.frame, layer.x, layer.y]))
            .collect();
        assert_eq!(
            actual, wanted,
            "fresh background-three native frame {time}: animation draws"
        );
    }
}

fn original_panel_source_pixels(raw: &[u8]) -> Vec<(usize, usize)> {
    let u16_at = |at| u16::from_le_bytes(raw[at..at + 2].try_into().unwrap());
    let u32_at = |at| u32::from_le_bytes(raw[at..at + 4].try_into().unwrap());
    assert_eq!(&raw[..2], b"BM");
    assert_eq!(
        (u32_at(18), u32_at(22), u16_at(28), u32_at(30)),
        (640, 104, 8, 0)
    );
    let offset = u32_at(10) as usize;
    let mut points = Vec::new();
    for y in 0..104 {
        for x in 0..105 {
            if raw[offset + (103 - y) * 640 + x] == 255 {
                points.push((x, y + 356));
            }
        }
    }
    assert_eq!(points.len(), 724);
    assert_eq!(points[0], (0, 392));
    assert!(
        points
            .iter()
            .all(|&(x, y)| x <= 104 && (392..=433).contains(&y))
    );
    points
}

fn assert_original_intro_panel(case_name: &str, sex: usize) {
    let data = fixtures();
    assert_eq!(data.native["sourceSha256"], data.gdi["sourceSha256"]);
    assert_eq!(data.native["inputTemplate"]["newNativeExecution"], true);
    let native = &data.native["cases"][case_name];
    let observed = &data.gdi["cases"][case_name];
    assert_eq!(native["input"]["sex"], sex);
    assert_eq!(native["context"], observed["context"]);
    let context = &data.gdi["contexts"][s(observed, "/context")];
    let resource = s(observed, "/resource");
    assert_eq!(resource, "install/pm0e/pm0e11.bmp");
    let meta = &data.gdi["images"][resource];
    assert_eq!(
        meta["sourceSha256"],
        data.manifest["resources"][resource]["sha256"]
    );
    assert_eq!(
        meta["sourceSha256"],
        data.native["sources"][resource]["sourceSha256"]
    );
    assert_eq!((n(meta, "/width"), n(meta, "/height")), (640, 104));
    let source_palette = n(meta, "/sourcePalette").to_string();
    let observation = &data.gdi["observations"]
        [context["observations"][&source_palette].as_u64().unwrap() as usize];
    assert_eq!(observation["sourcePalette"], meta["sourcePalette"]);
    assert_eq!(observation["palette"], context["palette"]);
    let index_map = &data.gdi["indexMaps"][n(observation, "/indexMap") as usize];
    assert_eq!(a(index_map, "").len(), 256);
    assert_eq!(index_map[255], 45);
    let palette = &data.gdi["palettes"][n(context, "/palette") as usize]["rgba"];
    let expected = a(palette, "")[45 * 4..46 * 4]
        .iter()
        .map(|value| value.as_u64().unwrap() as u8)
        .collect::<Vec<_>>();
    let raw_color = a(palette, "")[255 * 4..256 * 4]
        .iter()
        .map(|value| value.as_u64().unwrap() as u8)
        .collect::<Vec<_>>();
    assert_eq!(expected, [254, 254, 252, 255]);
    assert_eq!(raw_color, [242, 242, 245, 255]);
    assert_eq!(observed["expectedRgba"], json!(expected));
    assert_eq!(observed["sourceIndex"], 255);
    assert_eq!(observed["pixels"], 724);
    assert_eq!(
        observed["sourceRegion"],
        json!({"x":0,"y":0,"width":105,"height":104})
    );
    let native_panel = a(native, "/introDraws").last().unwrap();
    assert_eq!(s(native_panel, "/category"), "panel");
    assert_eq!(s(native_panel, "/resource"), resource);
    assert_eq!(native_panel["panel"], 5);
    assert_eq!(native_panel["returnSite"], "00433058");
    assert_eq!((n(native_panel, "/x"), n(native_panel, "/y")), (0, 356));
    let (game, rng) = initial_game(native);
    let frame = compose_game(&game);
    let panel = frame
        .sprites
        .iter()
        .find(|sprite| sprite.id == "battle-front-panel-5")
        .unwrap();
    assert_eq!(panel.resource_id, resource);
    assert_eq!((panel.x, panel.y), (0, 356));
    let rgba = render(&frame);
    let points = original_panel_source_pixels(&source(resource));
    let mut mismatches = Vec::new();
    for (x, y) in points {
        let pixel = &rgba[(y * 640 + x) * 4..(y * 640 + x) * 4 + 4];
        if pixel != expected {
            mismatches.push(format!(
                "({x},{y}): expected {expected:?}, actual {pixel:?}"
            ));
        }
    }
    verify_first_native_combat_frames(game, rng, native);
    assert!(
        mismatches.is_empty(),
        "{case_name}: {} of 724 original panel source-255 pixels differ from independently observed GDI mapping 255 -> 45; first mismatches:\n{}",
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
fn original_background_three_male_intro_panel_matches_gdi() {
    assert_original_intro_panel("maleIntro", 0);
}

#[test]
fn original_background_three_female_intro_panel_matches_gdi() {
    assert_original_intro_panel("femaleIntro", 1);
}

// The tests below exercise controlled construction/rendering inputs. They do
// not claim natural reachability for every matrix coordinate; the two native
// executions above and the separate browser route establish concrete cases.
fn context_coordinates(key: &str) -> [usize; 4] {
    key.split(':')
        .map(|part| part.parse().unwrap())
        .collect::<Vec<_>>()
        .try_into()
        .unwrap()
}

fn observed_map(context: &str, resource: &str) -> [u8; 256] {
    let data = &fixtures().gdi;
    let group = n(&data["images"][resource], "/sourcePalette").to_string();
    let observation = data["contexts"][context]["observations"][group]
        .as_u64()
        .unwrap() as usize;
    let map = n(&data["observations"][observation], "/indexMap") as usize;
    assert_eq!(a(&data["indexMaps"][map], "").len(), 256);
    std::array::from_fn(|index| data["indexMaps"][map][index].as_u64().unwrap() as u8)
}

fn expanded_map(pairs: &[[u8; 2]]) -> [u8; 256] {
    let mut map = std::array::from_fn(|index| index as u8);
    let mut seen = std::collections::BTreeSet::new();
    for &[source, destination] in pairs {
        assert!(seen.insert(source), "duplicate retained source index");
        map[source as usize] = destination;
    }
    map
}

fn destination_key(meta: &Value, map: &[u8; 256]) -> Option<u8> {
    if meta["transparent"].is_null() {
        None
    } else if s(meta, "/transparent") == "firstPixel" {
        Some(map[n(meta, "/sourceFirstPixel") as usize])
    } else {
        Some(n(meta, "/transparent") as u8)
    }
}

fn original_transparency(meta: &Value) -> Transparency {
    if meta["transparent"].is_null() {
        Transparency::Opaque
    } else if s(meta, "/transparent") == "firstPixel" {
        Transparency::FirstPixel
    } else {
        Transparency::Index(n(meta, "/transparent") as u8)
    }
}

fn observed_palette(context: &str, effect: &str) -> Vec<u8> {
    let data = &fixtures().gdi;
    let index = n(&data["contexts"][context], "/palette") as usize;
    let mut colors: Vec<u8> = a(&data["palettes"][index], "/rgba")
        .iter()
        .map(|color| color.as_u64().unwrap() as u8)
        .collect();
    assert_eq!(colors.len(), 1024);
    if !effect.is_empty() {
        let palette = &data["effectPalettes"][effect];
        assert_eq!((n(palette, "/first"), n(palette, "/last")), (62, 101));
        let effect_colors = a(palette, "/rgba");
        assert_eq!(effect_colors.len(), 160);
        for (index, color) in effect_colors.iter().enumerate() {
            colors[62 * 4 + index] = color.as_u64().unwrap() as u8;
        }
    }
    colors
}

fn assert_observed_used_map(context: &str, resource: &str, pairs: &[[u8; 2]]) {
    let actual = expanded_map(pairs);
    let expected = observed_map(context, resource);
    let meta = &fixtures().gdi["images"][resource];
    for count in a(meta, "/sourceIndexCounts") {
        let source = n(count, "/0") as usize;
        assert_eq!(
            actual[source], expected[source],
            "{context}, {resource}, source {source}: original GDI index"
        );
    }
    assert_eq!(
        destination_key(meta, &actual),
        destination_key(meta, &expected),
        "{context}, {resource}: native destination key"
    );
}

#[test]
fn all_retained_constructor_contexts_match_original_used_indices_and_effect_boundaries() {
    let data = &fixtures().gdi;
    assert_eq!(data["coverage"]["complete"], true);
    assert_eq!(data["coverage"]["contexts"], 8370);
    assert_eq!(data["coverage"]["sourcePaletteGroups"], 13);
    assert_eq!(data["coverage"]["gdiStripObservations"], 37800);
    assert_eq!(data["effectPalettes"].as_object().unwrap().len(), 91);
    let mut compared = 0;
    let mut visible_pairs = 0;
    let mut seen = std::collections::BTreeSet::new();
    for (context, row) in data["contexts"].as_object().unwrap() {
        let coordinates = context_coordinates(context);
        let palette = &data["palettes"][n(row, "/palette") as usize]["rgba"];
        for (resource, meta) in data["images"].as_object().unwrap() {
            let constructed = a(meta, "/roles").iter().any(|role| {
                !["backgrounds", "backgroundOverlays"].contains(&s(role, "/group"))
                    || n(role, "/index") as usize == coordinates[0]
            });
            if !constructed {
                continue;
            }
            let actual = retained_index_map(coordinates, resource)
                .expect("observed retained constructor must be mapped");
            assert_observed_used_map(context, resource, &actual);
            let map = observed_map(context, resource);
            let key = destination_key(meta, &map);
            let raw_key = destination_key(meta, &std::array::from_fn(|index| index as u8));
            let mut differs = false;
            for count in a(meta, "/sourceIndexCounts") {
                let source = n(count, "/0") as usize;
                let destination = map[source] as usize;
                assert_eq!(
                    Some(destination as u8) == key,
                    Some(source as u8) == raw_key,
                    "{context}, {resource}: independently observed key mask"
                );
                if Some(destination as u8) == key {
                    continue;
                }
                assert!(
                    !(62..=101).contains(&destination),
                    "{context}, {resource}: retained destination inside later effect palette"
                );
                if a(palette, "")[source * 4..source * 4 + 4]
                    != a(palette, "")[destination * 4..destination * 4 + 4]
                {
                    assert_eq!(
                        (coordinates[0], source, destination),
                        (3, 255, 45),
                        "bounded visible difference"
                    );
                    differs = true;
                }
            }
            visible_pairs += usize::from(differs);
            compared += 1;
            seen.insert(resource);
        }
    }
    assert_eq!(compared, 548700);
    assert_eq!(visible_pairs, 46500);
    assert_eq!(seen.len(), 78);
    for context in [[9, 0, 0, 0], [0, 2, 0, 0], [0, 0, 31, 0], [0, 0, 0, 15]] {
        assert!(retained_index_map(context, "install/pm0e/pm0e11.bmp").is_none());
    }
    assert!(retained_index_map([3, 0, 27, 0], "install/pm0e/dx2.flc").is_none());
}

fn retained_bitmap(resource: &str) -> (usize, usize, Vec<u8>) {
    let bytes = source(resource);
    let u32_at = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    assert_eq!(&bytes[..2], b"BM");
    assert_eq!(&bytes[28..30], &8_u16.to_le_bytes());
    assert_eq!(u32_at(30), 0);
    let (width, height) = (u32_at(18) as usize, u32_at(22) as usize);
    let meta = &fixtures().gdi["images"][resource];
    assert_eq!(meta["width"], width);
    assert_eq!(meta["height"], height);
    assert_eq!(
        meta["sourceSha256"],
        fixtures().manifest["resources"][resource]["sha256"]
    );
    let offset = u32_at(10) as usize;
    let pitch = (width + 3) & !3;
    let indices = (0..height)
        .flat_map(|y| {
            bytes[offset + (height - 1 - y) * pitch..offset + (height - 1 - y) * pitch + width]
                .to_vec()
        })
        .collect();
    (width, height, indices)
}

const SENTINEL: [u8; 4] = [17, 29, 43, 255];

fn sentinel_canvas() -> Vec<u8> {
    SENTINEL.repeat(640 * 480)
}

fn sentinel_fill() -> crate::scene::SceneFill {
    crate::scene::SceneFill {
        id: "independent-underlay".into(),
        bounds: Rect::new(0, 0, 640, 480),
        color: SENTINEL,
        z: -1,
        ..Default::default()
    }
}

fn assert_canvas(label: &str, actual: &[u8], expected: &[u8]) {
    let mut count = 0;
    let mut first = None;
    for (index, (actual, expected)) in actual
        .chunks_exact(4)
        .zip(expected.chunks_exact(4))
        .enumerate()
    {
        if actual != expected {
            count += 1;
            if first.is_none() {
                first = Some((index % 640, index / 640, actual, expected));
            }
        }
    }
    assert_eq!(
        count, 0,
        "{label}: retained BMP pixels differ from original GDI, first {first:?}"
    );
}

#[test]
fn all_full_bitmap_gdi_observation_patterns_match_actual_pixel_canvas() {
    let data = &fixtures().gdi;
    let checks = a(data, "/fullImageCrossChecks");
    assert_eq!(
        checks.len(),
        n(&data["coverage"], "/fullImageCrossChecks") as usize
    );
    assert!(checks.len() >= 455);
    let mut patterns = std::collections::BTreeSet::new();
    let mut resources = std::collections::BTreeSet::new();
    let mut bank = ImageBank::default();
    let mut canvas = PixelCanvas::default();
    for check in checks {
        let context = s(check, "/context");
        let resource = s(check, "/resource");
        let meta = &data["images"][resource];
        let mapping = observed_map(context, resource);
        let key = destination_key(meta, &mapping);
        assert_eq!(
            check["destinationKey"],
            key.map_or(Value::Null, |value| json!(value))
        );
        let pairs = a(check, "/indexMap")
            .iter()
            .map(|pair| (n(pair, "/0") as u8, n(pair, "/1") as u8))
            .collect::<Vec<_>>();
        for &(source, destination) in &pairs {
            assert_eq!(mapping[source as usize], destination);
        }
        patterns.insert((resource.to_owned(), pairs));
        resources.insert(resource);
        let palette = observed_palette(context, "");
        let (width, height, indices) = retained_bitmap(resource);
        assert!(width <= 640 && height <= 480);
        let mut expected = sentinel_canvas();
        for y in 0..height {
            for x in 0..width {
                let destination = mapping[indices[y * width + x] as usize];
                if Some(destination) == key {
                    continue;
                }
                expected[(y * 640 + x) * 4..(y * 640 + x) * 4 + 4].copy_from_slice(
                    &palette[destination as usize * 4..destination as usize * 4 + 4],
                );
            }
        }
        let frame = SceneFrame {
            palette_rgba: Some(palette),
            fills: vec![sentinel_fill()],
            sprites: vec![crate::scene::SceneSprite {
                id: "complete-original-bmp".into(),
                resource_id: resource.into(),
                transparent: original_transparency(meta),
                index_map: retained_index_map(context_coordinates(context), resource).unwrap(),
                ..Default::default()
            }],
            ..Default::default()
        };
        if !bank.has(resource) {
            bank.insert(resource.into(), source(resource));
        }
        canvas.compose(&frame, &mut bank);
        assert_canvas(
            &format!("full original BMP {context}, {resource}"),
            &canvas.rgba,
            &expected,
        );
    }
    assert!(bank.failures.is_empty());
    assert_eq!(patterns.len(), 323);
    assert_eq!(resources.len(), 78);
}

fn controlled_retained_state(
    context: [usize; 4],
    kind: usize,
    selected_card: bool,
    legacy: bool,
) -> Value {
    let [background, sex, class, enemy] = context;
    let rendering = &fixtures().rules["battle"]["rendering"];
    let (stage, career) = if class < 25 {
        (6, class as i32)
    } else {
        (((class - 25).min(6)) as i32, -1)
    };
    let mut state = json!({"phase":"playing", "showOpening":false, "input":{"sex":sex,"stage":stage,"career":career},
        "background":background,"playerClass":class,"enemy":enemy,"paletteResource":"install/pm0e/dx2.flc",
        "help":false,"helpPage":0,"playerAttacking":false,"enemyAttacking":false,"attackPhase":9,"godEffect":kind%3,
        "cardCount":1,"cards":[{"kind":kind,"attack":30,"defense":20}],"selected":[selected_card],"cardX":[125]});
    let status = json!({"dealing":false,"remaining":80-kind,"playerCooldown":1,"playerTenths":20,"playerSeconds":2,
        "enemyCooldown":1,"enemyTenths":0,"maxHp":2000,"enemyMaxHp":2000,
        "displayedHp":270*(kind%5)+100,"displayedEnemyHp":270*(kind%5)+100,"lost":false,"won":false,"resultStarted":false,
        "drawnTitles":[0,0],"layers":[],"text":""});
    state
        .as_object_mut()
        .unwrap()
        .extend(status.as_object().unwrap().clone());
    state["tracks"] = json!({"player0":rendering["actors"][sex][class][0],
        "enemy0":rendering["enemyActors"][enemy][0],"help0":rendering["effectOverlays"][0]});
    state["drawnBitmaps"] = json!({"hand":[{"slot":0,"kind":kind,"selected":selected_card,"x":125}],
        "used":[{"slot":0,"kind":kind}],"comboCount":1,"godEffect":kind%3});
    if legacy {
        state.as_object_mut().unwrap().remove("drawnBitmaps");
    }
    state
}

fn controlled_retained_frame(state: &Value, button_frame: u32) -> SceneFrame {
    let data = fixtures();
    let snapshot = json!({"player":{"name":"构造矩阵"},"pending":{"kind":"battle","game":"ordinary","state":state}});
    let ui = PresentationState {
        screen: Screen::Game,
        hover: (button_frame == 1).then(|| "battle-attack".into()),
        pressed: (button_frame == 2).then(|| "battle-attack".into()),
        ..Default::default()
    };
    // A sprite owned by a previous compositor must keep its own constructor.
    let mut frame = SceneFrame {
        sprites: vec![crate::scene::SceneSprite {
            id: "earlier-owner".into(),
            resource_id: "install/pm0e/pm0e11.bmp".into(),
            index_map: vec![[255, 7]],
            ..Default::default()
        }],
        ..Default::default()
    };
    super::compose(
        &mut frame,
        &SceneContent {
            manifest: &data.manifest,
            maps: &data.maps,
            rules: &data.rules,
        },
        &snapshot,
        &ui,
    );
    assert_eq!(frame.sprites[0].index_map, vec![[255, 7]]);
    frame
}

fn assert_original_component(
    frame: &SceneFrame,
    sprite: &crate::scene::SceneSprite,
    context: &str,
    effect: &str,
) {
    let resource = &sprite.resource_id;
    let meta = &fixtures().gdi["images"][resource];
    let (width, height, indices) = retained_bitmap(resource);
    let mapping = observed_map(context, resource);
    let key = destination_key(meta, &mapping);
    let palette = observed_palette(context, effect);
    let count = sprite.frame_count.unwrap_or(1) as usize;
    let region = sprite
        .source
        .unwrap_or(Rect::new(0, 0, width as u32, (height / count) as u32));
    let y_start = region.y as usize
        + if sprite.frame_count.is_some() {
            sprite.frame as usize % count * (height / count)
        } else {
            0
        };
    let output_width = sprite.width.unwrap_or(region.width) as usize;
    let output_height = sprite.height.unwrap_or(region.height) as usize;
    assert_eq!(output_height, region.height as usize);
    assert!(sprite.repeat || output_width == region.width as usize);
    let mut expected = sentinel_canvas();
    for y in 0..output_height {
        for x in 0..output_width {
            let source_x = region.x as usize
                + if sprite.repeat {
                    x % region.width as usize
                } else {
                    x
                };
            let destination = mapping[indices[(y_start + y) * width + source_x] as usize];
            if Some(destination) == key {
                continue;
            }
            expected[(y * 640 + x) * 4..(y * 640 + x) * 4 + 4]
                .copy_from_slice(&palette[destination as usize * 4..destination as usize * 4 + 4]);
        }
    }
    let mut actual_sprite = sprite.clone();
    actual_sprite.x = 0;
    actual_sprite.y = 0;
    actual_sprite.z = 0;
    assert!(actual_sprite.clip.is_none());
    let mut isolated = frame.clone();
    isolated.sprites = vec![actual_sprite];
    isolated.texts.clear();
    isolated.fills = vec![sentinel_fill()];
    assert!(
        isolated.palette_rgba.is_none(),
        "exercise actual compose palette assembly"
    );
    let actual = render(&isolated);
    assert_canvas(
        &format!(
            "actual composed component {context}, {}, effect {effect}",
            sprite.id
        ),
        &actual,
        &expected,
    );
}

#[test]
fn actual_compose_maps_all_retained_resources_legacy_early_returns_and_bitmap_shapes() {
    let mut resources = std::collections::BTreeSet::new();
    let mut components = std::collections::BTreeSet::new();
    let mut contexts: Vec<_> = (0..9)
        .flat_map(|background| (0..2).map(move |sex| [background, sex, 27, 0]))
        .collect();
    contexts.push([3, 1, 30, 1]);
    for context in contexts {
        let context_key = context
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(":");
        for kind in 0..15 {
            for selected_card in [false, true] {
                for legacy in [false, true] {
                    let mut state = controlled_retained_state(context, kind, selected_card, legacy);
                    if kind == 14 {
                        state["lost"] = json!(true);
                        state["resultStarted"] = json!(true);
                        state["lossY"] = json!(80);
                    }
                    let frame = controlled_retained_frame(&state, (kind % 3) as u32);
                    for sprite in frame.sprites.iter().skip(1) {
                        if fixtures().gdi["images"].get(&sprite.resource_id).is_none() {
                            continue;
                        }
                        assert_observed_used_map(
                            &context_key,
                            &sprite.resource_id,
                            &sprite.index_map,
                        );
                        resources.insert(sprite.resource_id.clone());
                        if context == [3, 1, 30, 1]
                            && selected_card
                            && !legacy
                            && kind < 3
                            && [
                                "battle-card-0",
                                "battle-used-card-0",
                                "battle-god-0",
                                "battle-time-0",
                                "battle-attack",
                                "hp-full-0",
                                "hp-border-1",
                            ]
                            .contains(&sprite.id.as_str())
                        {
                            if sprite.id == "battle-attack" {
                                assert_eq!(
                                    (
                                        sprite.frame_count,
                                        sprite.frame,
                                        sprite.width,
                                        sprite.height
                                    ),
                                    (Some(3), kind as u32, Some(49), Some(49))
                                );
                            } else if sprite.id == "battle-time-0" {
                                assert_eq!(
                                    sprite.source,
                                    Some(Rect::new(0, ((80 - kind) / 10 * 23) as i32, 16, 23))
                                );
                            } else if sprite.id.starts_with("hp-") {
                                assert!(sprite.repeat);
                            }
                            assert_original_component(
                                &frame,
                                sprite,
                                &context_key,
                                "install/pm0e/dx2.flc",
                            );
                            components.insert((sprite.id.clone(), kind));
                        }
                    }
                }
            }
        }
        for phase in ["intro", "reward", "help"] {
            let mut state = controlled_retained_state(context, 0, false, false);
            state["phase"] = json!(if phase == "help" { "playing" } else { phase });
            state["help"] = json!(phase == "help");
            let frame = controlled_retained_frame(&state, 0);
            let mut checked = 0;
            for sprite in frame.sprites.iter().skip(1) {
                if fixtures().gdi["images"].get(&sprite.resource_id).is_some() {
                    assert_observed_used_map(&context_key, &sprite.resource_id, &sprite.index_map);
                    checked += 1;
                }
            }
            assert!(
                checked >= 1,
                "early path {phase} must retain its background"
            );
        }
    }
    assert_eq!(
        resources.len(),
        78,
        "actual compose must cover every retained resource"
    );
    assert_eq!(
        components.len(),
        21,
        "three actual button/crop/repeat/card/word states"
    );
}
