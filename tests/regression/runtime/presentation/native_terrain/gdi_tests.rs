use super::*;
use crate::pixels::{ImageBank, PixelCanvas};
use std::{collections::BTreeSet, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn catalogs() -> &'static (Value, Value, Value, Value) {
    static SOURCES: OnceLock<(Value, Value, Value, Value)> = OnceLock::new();
    SOURCES.get_or_init(|| {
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
            read("tests/fixtures/original-map-gdi.json"),
        )
    })
}

fn content() -> SceneContent<'static> {
    let (manifest, maps, rules, _) = catalogs();
    SceneContent {
        manifest,
        maps,
        rules,
    }
}

fn fixture() -> &'static Value {
    &catalogs().3
}

fn source(resource: &str) -> Vec<u8> {
    let manifest = &catalogs().0;
    let hash = s(&manifest["resources"][resource], "/sha256");
    assert!(!hash.is_empty(), "missing source {resource}");
    if let Some(record) = fixture()["tiles"]
        .get(resource)
        .or_else(|| fixture()["floaters"].get(resource))
    {
        assert_eq!(
            record["sha256"], hash,
            "original resource identity: {resource}"
        );
    }
    virtual_life_integration::read(root().join(s(&manifest["_objects"][hash], "/path"))).unwrap()
}

fn snapshot(map_id: &str, character: usize) -> Value {
    let model = character % 31;
    json!({"mapId":map_id, "mapFacing":character % 4, "mapDecorations":{"loadSerial":7},
        "player":{"sex":if character < 31 {"male"} else {"female"}},
        "life":{"stage":model.min(6),"profession":if model < 6 {-1} else {(model - 6) as i32}}})
}

fn phase(name: &str) -> Phase {
    match name {
        "initial" | "floaterInitial" => Phase::Initial,
        "nativeLoad" => Phase::NativeLoad,
        "ready" => Phase::Ready,
        _ if name.starts_with("cycle-") => Phase::Ready,
        _ => panic!("unknown fixture phase {name}"),
    }
}

fn context(map_id: &str, name: &str, character: usize) -> &'static Value {
    if name == "initial" {
        &fixture()["maps"][map_id][name]
    } else {
        &fixture()["maps"][map_id][name][character]
    }
}

fn colors(row: &Value) -> Vec<u8> {
    a(&fixture()["palettes"][n(row, "/palette") as usize], "/rgba")
        .iter()
        .map(|value| value.as_u64().unwrap() as u8)
        .collect()
}

fn observed_map(row: &Value) -> [u8; 256] {
    let observation = &fixture()["observations"][n(row, "/observation") as usize];
    assert_eq!(a(observation, "/indexMap").len(), 256);
    let mut result = [0; 256];
    for (index, pair) in a(observation, "/indexMap").iter().enumerate() {
        assert_eq!(n(pair, "/0") as usize, index);
        result[index] = n(pair, "/1") as u8;
    }
    result
}

fn animation(cycle: &Value) -> MapAnimationState {
    let mut mapping: Vec<_> = (0..=255).collect();
    for (offset, source) in a(cycle, "/sourceIndices").iter().enumerate() {
        mapping[155 + offset] = source.as_u64().unwrap() as u8;
    }
    MapAnimationState {
        map_id: "acient".into(),
        load_serial: 7,
        cycles: vec![PaletteCycle {
            first: 155,
            last: 161,
            mapping,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn frame(map_id: &str, character: usize, phase: Phase, cycle: Option<&Value>) -> SceneFrame {
    let mut result = SceneFrame::default();
    palette(&mut result, &content(), &snapshot(map_id, character), phase);
    if let Some(cycle) = cycle {
        // The construction lookup receives the same observed cycle state as
        // the display. Lifecycle scheduling is covered by the parent module.
        let resource = s(&fixture()["maps"][map_id], "/terrain");
        for (offset, source) in a(cycle, "/sourceIndices").iter().enumerate() {
            result.palette_overrides.push(PaletteOverride {
                resource_id: resource.into(),
                index: 155 + offset as u8,
                source_index: source.as_u64().unwrap() as u8,
            });
        }
    }
    result
}

fn load(frame: &SceneFrame, bank: &mut ImageBank) {
    for resource in frame
        .palette
        .iter()
        .chain(frame.palette_sections.iter().map(|part| &part.0))
        .chain(frame.palette_overrides.iter().map(|part| &part.resource_id))
        .chain(frame.sprites.iter().map(|sprite| &sprite.resource_id))
    {
        if !bank.has(resource) {
            bank.insert(resource.clone(), source(resource));
        }
    }
}

fn resolved_palette(frame: &SceneFrame, bank: &mut ImageBank) -> Vec<u8> {
    // Resolve the product's resource/range selection using the real ImageBank.
    // The independent GDI fixture owns the expected complete 256-color table.
    load(frame, bank);
    let mut actual = bank.palette(frame.palette.as_deref().unwrap()).unwrap();
    for (resource, first, last) in &frame.palette_sections {
        let source = bank.palette(resource).unwrap();
        actual[*first as usize..=*last as usize]
            .copy_from_slice(&source[*first as usize..=*last as usize]);
    }
    for over in &frame.palette_overrides {
        actual[over.index as usize] =
            bank.palette(&over.resource_id).unwrap()[over.source_index as usize];
    }
    actual.into_iter().flatten().collect()
}

fn assert_map(row: &Value, used: &BTreeSet<u8>, actual_id: usize, label: &str) {
    let expected = observed_map(row);
    let mut actual = std::array::from_fn::<_, 256, _>(|index| index as u8);
    let mut seen = BTreeSet::new();
    for [source, target] in index_map(actual_id) {
        assert!(
            used.contains(&source),
            "{label}: unexpected unused source index {source}"
        );
        assert!(
            seen.insert(source),
            "{label}: duplicate mapping for {source}"
        );
        assert_ne!(source, target, "{label}: redundant identity entry");
        actual[source as usize] = target;
    }
    for &source in used {
        assert_eq!(
            actual[source as usize], expected[source as usize],
            "{label}: numeric source {source}; equal RGB does not permit dropping aliases"
        );
    }
}

#[test]
fn all_construction_and_cycle_contexts_preserve_observed_numeric_indices_and_palettes() {
    assert_eq!(
        fixture()["sourceSha256"],
        "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
    );
    assert_eq!(data()["sourceSha256"], fixture()["sourceSha256"]);
    assert_eq!(data()["characters"], fixture()["characters"]);
    let mut bank = ImageBank::default();
    let mut checked = 0;
    for (map_id, map) in fixture()["maps"].as_object().unwrap() {
        let used = a(map, "/usedIndices")
            .iter()
            .map(|v| v.as_u64().unwrap() as u8)
            .collect();
        for name in ["initial", "nativeLoad", "ready"] {
            let count = if name == "initial" { 1 } else { 62 };
            for character in 0..count {
                let expected = context(map_id, name, character);
                let label = format!("{map_id}/{name}/{character}");
                let id = construction_map(
                    &snapshot(map_id, character),
                    phase(name),
                    &MapAnimationState::default(),
                );
                assert_map(expected, &used, id, &label);
                assert_eq!(
                    resolved_palette(&frame(map_id, character, phase(name), None), &mut bank),
                    colors(expected),
                    "{label}: shared display palette"
                );
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 8 + 8 * 62 * 2);
    let used = a(&fixture()["maps"]["acient"], "/usedIndices")
        .iter()
        .map(|value| value.as_u64().unwrap() as u8)
        .collect();
    let mut cycle_count = 0;
    for expected in a(fixture(), "/ancientCycles/contexts") {
        let character = n(expected, "/character") as usize;
        let id = construction_map(
            &snapshot("acient", character),
            Phase::Ready,
            &animation(expected),
        );
        assert_map(expected, &used, id, "ancient construction cycle");
        assert_eq!(
            resolved_palette(
                &frame("acient", character, Phase::Ready, Some(expected)),
                &mut bank
            ),
            colors(expected),
            "ancient cycle {cycle_count}"
        );
        cycle_count += 1;
    }
    assert_eq!(cycle_count, 1302);
    assert!(bank.failures.is_empty(), "{:?}", bank.failures);
}

fn bitmap(resource: &str) -> (usize, usize, Option<Vec<u8>>) {
    // Read uncompressed source indices directly, independently of bmp::decode.
    let bytes = source(resource);
    assert_eq!(&bytes[..2], b"BM");
    let width = i32::from_le_bytes(bytes[18..22].try_into().unwrap());
    let height = i32::from_le_bytes(bytes[22..26].try_into().unwrap());
    assert!(width > 0 && width <= 640 && height > 0 && height <= 480);
    let (width, height) = (width as usize, height as usize);
    assert_eq!(u32::from_le_bytes(bytes[30..34].try_into().unwrap()), 0);
    let depth = u16::from_le_bytes(bytes[28..30].try_into().unwrap());
    if depth == 24 {
        return (width, height, None);
    }
    assert_eq!(depth, 8);
    let start = u32::from_le_bytes(bytes[10..14].try_into().unwrap()) as usize;
    let stride = (width + 3) & !3;
    let pixels = (0..height)
        .flat_map(|y| {
            bytes[start + (height - 1 - y) * stride..start + (height - 1 - y) * stride + width]
                .to_vec()
        })
        .collect();
    (width, height, Some(pixels))
}

fn hex(value: &str) -> Vec<u8> {
    assert_eq!(value.len() % 2, 0);
    (0..value.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&value[at..at + 2], 16).unwrap())
        .collect()
}

fn expected_canvas(
    width: usize,
    indices: &[u8],
    colors: &[u8],
    key: Option<u8>,
    background: [u8; 4],
) -> Vec<u8> {
    let mut expected = background.repeat(640 * 480);
    for (pixel, &index) in indices.iter().enumerate() {
        if key == Some(index) {
            continue;
        }
        let at = ((pixel / width) * 640 + pixel % width) * 4;
        let color = index as usize * 4;
        expected[at..at + 4].copy_from_slice(&colors[color..color + 4]);
    }
    expected
}

fn differences(actual: &[u8], expected: &[u8]) -> usize {
    assert_eq!(actual.len(), expected.len());
    actual
        .chunks_exact(4)
        .zip(expected.chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count()
}

fn assert_pixels(actual: &[u8], expected: &[u8], label: &str) {
    let count = differences(actual, expected);
    let first = actual
        .chunks_exact(4)
        .zip(expected.chunks_exact(4))
        .position(|(a, b)| a != b);
    assert_eq!(count, 0, "{label}: first different pixel {first:?}");
}

fn cycle_for(name: &str, character: usize) -> &'static Value {
    let indices: Vec<u8> = name
        .strip_prefix("cycle-")
        .unwrap()
        .split('-')
        .map(|value| value.parse().unwrap())
        .collect();
    a(fixture(), "/ancientCycles/contexts")
        .iter()
        .find(|row| {
            n(row, "/character") as usize == character
                && s(row, "/kind") == "rotation"
                && n(row, "/second") == 0
                && a(row, "/sourceIndices")[..3]
                    .iter()
                    .map(|v| v.as_u64().unwrap() as u8)
                    .eq(indices.iter().copied())
        })
        .unwrap()
}

#[test]
fn complete_original_bmps_match_all_93_recorded_gdi_image_observations() {
    let mut bank = ImageBank::default();
    let mut canvas = PixelCanvas::default();
    let mut checked = 0;
    let mut pixels = 0;
    for record in a(fixture(), "/fullImageCrossChecks") {
        let (map_id, name, resource) = (
            s(record, "/mapId"),
            s(record, "/phase"),
            s(record, "/resource"),
        );
        let character = n(record, "/character") as usize;
        let cycle = name
            .starts_with("cycle-")
            .then(|| cycle_for(name, character));
        let expected = if name == "floaterInitial" {
            &fixture()["floaters"][resource]
        } else if let Some(cycle) = cycle {
            cycle
        } else {
            context(map_id, name, character)
        };
        let mut scene = frame(map_id, character, phase(name), cycle);
        let mut sprite = SceneSprite {
            resource_id: resource.into(),
            transparent: Transparency::Opaque,
            ..Default::default()
        };
        if name == "floaterInitial" {
            floater(&mut sprite);
        } else {
            let animation = cycle.map(animation).unwrap_or_default();
            sprite.index_map = index_map(construction_map(
                &snapshot(map_id, character),
                phase(name),
                &animation,
            ));
        }
        scene.sprites.push(sprite);
        load(&scene, &mut bank);
        let (width, height, source_indices) = bitmap(resource);
        let mapped = if let Some(indices) = source_indices {
            // This is the complete-image GDI observation, not its runtime catalog.
            let mut mapping = std::array::from_fn::<_, 256, _>(|index| index as u8);
            for pair in a(record, "/indexMap") {
                mapping[n(pair, "/0") as usize] = n(pair, "/1") as u8;
            }
            indices
                .into_iter()
                .map(|index| mapping[index as usize])
                .collect()
        } else {
            hex(s(expected, "/mappedIndicesHex"))
        };
        assert_eq!(mapped.len(), width * height);
        canvas.compose(&scene, &mut bank);
        assert_pixels(
            &canvas.rgba,
            &expected_canvas(width, &mapped, &colors(expected), None, [0, 0, 0, 255]),
            &format!("{resource}/{name}/{character}"),
        );
        checked += 1;
        pixels += mapped.len();
    }
    assert_eq!((checked, pixels), (93, 18_684_769));
    assert!(bank.failures.is_empty(), "{:?}", bank.failures);
}

#[test]
fn cached_numeric_aliases_keep_their_construction_mapping_after_a_character_change() {
    let mut bank = ImageBank::default();
    let mut canvas = PixelCanvas::default();
    for (map_id, resource, before, construction, after, changed_pixels) in [
        (
            "business",
            "cd/data/map/business/business.m13",
            6,
            "ready",
            7,
            2529,
        ),
        ("park", "cd/data/map/park/park.m00", 0, "initial", 8, 1),
        ("study", "cd/data/map/study/study.m00", 0, "initial", 27, 1),
    ] {
        let old = context(map_id, construction, before);
        let new = context(map_id, "ready", after);
        let (width, _, source_indices) = bitmap(resource);
        let source_indices = source_indices.unwrap();
        let mapping = observed_map(old);
        let retained: Vec<_> = source_indices
            .iter()
            .map(|&index| mapping[index as usize])
            .collect();
        let construction_id = construction_map(
            &snapshot(map_id, before),
            phase(construction),
            &MapAnimationState::default(),
        );
        let sprite = SceneSprite {
            resource_id: resource.into(),
            transparent: Transparency::Opaque,
            index_map: index_map(construction_id),
            ..Default::default()
        };
        let mut old_frame = frame(map_id, before, phase(construction), None);
        old_frame.sprites.push(sprite.clone());
        load(&old_frame, &mut bank);
        canvas.compose(&old_frame, &mut bank);
        assert_pixels(
            &canvas.rgba,
            &expected_canvas(width, &retained, &colors(old), None, [0, 0, 0, 255]),
            "constructed terrain",
        );

        let mut later = frame(map_id, after, Phase::Ready, None);
        later.sprites.push(sprite);
        load(&later, &mut bank);
        canvas.compose(&later, &mut bank);
        let displayed = canvas.rgba.clone();
        assert_pixels(
            &displayed,
            &expected_canvas(width, &retained, &colors(new), None, [0, 0, 0, 255]),
            "existing surface uses later colors at its retained numeric indices",
        );

        let fresh_id = construction_map(
            &snapshot(map_id, after),
            Phase::Ready,
            &MapAnimationState::default(),
        );
        later.sprites[0].index_map = index_map(fresh_id);
        canvas.compose(&later, &mut bank);
        let fresh_mapping = observed_map(new);
        let reconstructed: Vec<_> = source_indices
            .iter()
            .map(|&index| fresh_mapping[index as usize])
            .collect();
        assert_pixels(
            &canvas.rgba,
            &expected_canvas(width, &reconstructed, &colors(new), None, [0, 0, 0, 255]),
            "newly constructed surface",
        );
        assert_eq!(
            differences(&displayed, &canvas.rgba),
            changed_pixels,
            "{map_id}: a cache hit cannot be reconstructed using the new palette"
        );
    }
    assert!(bank.failures.is_empty(), "{:?}", bank.failures);
}

fn background(scene: &mut SceneFrame, color: [u8; 4]) {
    scene.fills.push(SceneFill {
        bounds: Rect::new(0, 0, 640, 480),
        color,
        z: -1,
        ..Default::default()
    });
}

#[test]
fn all_indexed_floaters_key_after_gdi_conversion_including_the_617_merged_pixels() {
    let mut bank = ImageBank::default();
    let mut canvas = PixelCanvas::default();
    let backdrop = [13, 57, 91, 255];
    let mut merged = 0;
    let mut checked = 0;
    for (resource, row) in fixture()["floaters"].as_object().unwrap() {
        if row["rgbMap"].is_array() {
            continue;
        }
        let map_id = s(row, "/mapId");
        let (width, _, source_indices) = bitmap(resource);
        let source_indices = source_indices.unwrap();
        let mapping = observed_map(row);
        let mapped: Vec<_> = source_indices
            .iter()
            .map(|&index| mapping[index as usize])
            .collect();
        let key = n(row, "/transparentIndex") as u8;
        assert_eq!(mapped[0], key);
        merged += source_indices
            .iter()
            .zip(&mapped)
            .filter(|(source, target)| **source != source_indices[0] && **target == key)
            .count();
        let mut scene = frame(map_id, 0, Phase::Ready, None);
        background(&mut scene, backdrop);
        let mut sprite = SceneSprite {
            resource_id: resource.clone(),
            transparent: Transparency::FirstPixel,
            ..Default::default()
        };
        floater(&mut sprite);
        scene.sprites.push(sprite);
        load(&scene, &mut bank);
        canvas.compose(&scene, &mut bank);
        assert_pixels(
            &canvas.rgba,
            &expected_canvas(
                width,
                &mapped,
                &colors(context(map_id, "ready", 0)),
                Some(key),
                backdrop,
            ),
            resource,
        );
        checked += 1;
    }
    assert_eq!((checked, merged), (32, 617));
    assert!(bank.failures.is_empty(), "{:?}", bank.failures);
}

#[test]
fn truecolor_bridge_keeps_all_observed_destination_indices_and_its_17401_key_pixels() {
    let resource = "cd/data/map/play/bridge.bmp";
    let row = &fixture()["floaters"][resource];
    let mapped = hex(s(row, "/mappedIndicesHex"));
    let key = n(row, "/transparentIndex") as u8;
    assert_eq!(
        (
            mapped.len(),
            key,
            mapped.iter().filter(|&&index| index == key).count()
        ),
        (31_104, 10, 17_401)
    );
    let mut bank = ImageBank::default();
    let mut canvas = PixelCanvas::default();
    let mut scene = frame("play", 0, Phase::Ready, None);
    let backdrop = [13, 57, 91, 255];
    background(&mut scene, backdrop);
    let mut sprite = SceneSprite {
        resource_id: resource.into(),
        transparent: Transparency::FirstPixel,
        ..Default::default()
    };
    floater(&mut sprite);
    assert_eq!(sprite.rgb_index_map.len(), 83);
    scene.sprites.push(sprite);
    load(&scene, &mut bank);
    let original = bank.image(resource, 0).unwrap();
    assert!(
        original.indices.is_none(),
        "the original BMP is actually 24-bit"
    );
    canvas.compose(&scene, &mut bank);
    assert_pixels(
        &canvas.rgba,
        &expected_canvas(
            216,
            &mapped,
            &colors(context("play", "ready", 0)),
            Some(key),
            backdrop,
        ),
        "complete original bridge GDI pixels and transparency",
    );

    // A diagnostic uniquely colored palette distinguishes numeric aliases
    // while reusing the warm ImageBank projection. This is not a game scene.
    let diagnostic: Vec<_> = (0..=255_u8)
        .flat_map(|index| [index, 255 - index, index.wrapping_mul(17), 255])
        .collect();
    scene.palette_rgba = Some(diagnostic.clone());
    canvas.compose(&scene, &mut bank);
    assert_pixels(
        &canvas.rgba,
        &expected_canvas(216, &mapped, &diagnostic, Some(key), backdrop),
        "cached RGB projection retains exact GDI destination indices",
    );
    let retained_source = bank.image(resource, 0).unwrap();
    assert!(retained_source.indices.is_none());
    assert_eq!(
        retained_source.rgba, original.rgba,
        "projection must not replace the source decoder image"
    );
    assert!(bank.failures.is_empty(), "{:?}", bank.failures);
}

#[test]
fn fps_digits_write_shared_index_one_on_all_eight_maps() {
    // N2Game.exe SHA256 e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0:
    // 004102E9 loads the current back surface; 004102EC..004102F7 calls
    // 0040E660(501, 26, 1, fps, surface). Its ASCII path is
    // 0040E580 -> 0040E4F0 -> 00458D70. The final 00458D85 instruction
    // (88 0C 10) writes the color byte directly into the indexed surface.
    // No terrain BMP palette or RGB conversion participates in this write.
    assert_eq!(
        fixture()["sourceSha256"],
        "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
    );
    let manifest = &catalogs().0;
    assert_eq!(
        manifest["resources"]["install/bmp/empty.bmp"]["sha256"],
        "5db53671c224826fe9d30774a02fd36b90ba78ca2d710739eafacc12b7332c72"
    );
    assert_eq!(
        manifest["resources"]["install/font/ascfont.16"]["sha256"],
        "a8bad6fd78475a6bc2a05438c19207a9bb8c0f4f4099f60384e158cdc3eba580"
    );
    // Read the expected color from the original BMP bytes, independently of
    // the product's palette builder, ImageBank decoder and GDI catalog.
    let index_one = |resource: &str| {
        let bytes = source(resource);
        assert_eq!(&bytes[..2], b"BM");
        assert_eq!(u16::from_le_bytes(bytes[28..30].try_into().unwrap()), 8);
        let header = u32::from_le_bytes(bytes[14..18].try_into().unwrap()) as usize;
        let entry = 14 + header + 4;
        [bytes[entry + 2], bytes[entry + 1], bytes[entry], 255]
    };
    let expected_color = index_one("install/bmp/empty.bmp");
    assert_eq!(expected_color, [255, 0, 127, 255]);
    let font = source("install/font/ascfont.16");
    assert_eq!(font.len(), 4096);
    let backdrop = [13, 57, 91, 255];
    let mut expected: Vec<u8> = backdrop.repeat(640 * 480);
    let mut glyph_pixels = 0;
    for (digit, character) in b"42".iter().enumerate() {
        for row in 0..16 {
            let bits = font[*character as usize * 16 + row];
            for column in 0..8 {
                if bits & (0x80 >> column) != 0 {
                    let offset = ((26 + row) * 640 + 501 + digit * 8 + column) * 4;
                    expected[offset..offset + 4].copy_from_slice(&expected_color);
                    glyph_pixels += 1;
                }
            }
        }
    }
    assert_eq!(
        glyph_pixels, 66,
        "original ASCII 4 and 2 have 66 set pixels"
    );

    let c = content();
    let mut checked = BTreeSet::new();
    let mut differing_source_palettes = 0;
    let mut mismatches = Vec::new();
    for map in a(c.maps, "/maps") {
        let map_id = s(map, "/id");
        checked.insert(map_id);
        if index_one(s(&map["backgroundTiles"][0], "/resourceId")) != expected_color {
            differing_source_palettes += 1;
        }
        let mut ui = PresentationState::default();
        ui.screen = Screen::Game;
        ui.profile = json!({"_showFps":true,"_fps":42});
        let mut scene = SceneFrame::default();
        super::super::map::compose(&mut scene, &c, &snapshot(map_id, 0), &ui);
        scene.sprites.clear();
        scene.fills.clear();
        scene.texts.retain(|text| text.id == "frame-rate");
        assert_eq!(scene.texts.len(), 1, "{map_id}: FPS must be drawn");
        background(&mut scene, backdrop);
        let mut bank = ImageBank::default();
        bank.insert("install/font/ascfont.16".into(), font.clone());
        load(&scene, &mut bank);
        for text in &scene.texts {
            if let Some(resource) = &text.palette
                && !bank.has(resource)
            {
                bank.insert(resource.clone(), source(resource));
            }
        }
        let mut canvas = PixelCanvas::default();
        canvas.compose(&scene, &mut bank);
        let count = differences(&canvas.rgba, &expected);
        if count != 0 {
            mismatches.push((map_id, count));
        }
        assert!(bank.failures.is_empty(), "{map_id}: {:?}", bank.failures);
    }
    assert_eq!(
        checked,
        BTreeSet::from([
            "acient", "business", "desert", "lost", "park", "play", "social", "study"
        ])
    );
    assert_eq!(differing_source_palettes, 5);
    assert_eq!(checked.len() * glyph_pixels, 528);
    assert!(
        mismatches.is_empty(),
        "FPS pixels must use shared color 1: {mismatches:?}"
    );
}

fn overlay_fixture() -> &'static Value {
    static OVERLAYS: OnceLock<Value> = OnceLock::new();
    OVERLAYS.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../../fixtures/original-map-overlay-gdi.json"
        ))
        .unwrap()
    })
}

fn spirit_description(character: usize, spirit: usize) -> SceneFrame {
    let model = character % 31;
    let mut view = snapshot("study", character);
    // Controlled snapshots expose each affected portrait palette through the
    // real attachment selector. This does not assert that every profession
    // naturally occurs at this life stage or on the study map.
    let stage = model.min(3);
    view["life"]["stage"] = json!(stage);
    view["life"]["profession"] = json!(model - stage);
    view["pending"] = json!({"kind":"choice", "spirit":spirit});
    let mut ui = PresentationState::default();
    ui.screen = Screen::Game;
    let mut scene = SceneFrame::default();
    assert!(super::super::native_map_events::spirit_panel(
        &mut scene,
        &content(),
        &view,
        &ui
    ));
    scene
        .sprites
        .retain(|sprite| sprite.id == "spirit-description");
    scene.texts.clear();
    scene.fills.clear();
    assert_eq!(scene.sprites.len(), 1);
    assert!(
        scene.sprites[0].palette.is_none(),
        "the original panel uses the shared display palette"
    );
    scene
}

fn overlay_mapping(image: &Value, context: &Value) -> Vec<u8> {
    let key = format!("{}:{}", n(image, "/group"), n(context, "/palette"));
    let mapping: Vec<_> = a(&overlay_fixture()["observations"][key], "")
        .iter()
        .map(|value| value.as_u64().unwrap() as u8)
        .collect();
    assert_eq!(mapping.len(), 256);
    mapping
}

fn expected_spirit_description(
    width: usize,
    pixels: &[u8],
    mapping: &[u8],
    colors: &[u8],
    backdrop: [u8; 4],
) -> Vec<u8> {
    let mut expected = backdrop.repeat(640 * 480);
    for (position, source) in pixels.iter().enumerate() {
        let index = mapping[*source as usize] as usize;
        if index == 1 {
            continue;
        }
        // 0041EA10's description draw is fixed at (133,66), independently of
        // the product's sprite metadata. These complete BMPs fit the canvas.
        let target = ((66 + position / width) * 640 + 133 + position % width) * 4;
        expected[target..target + 4].copy_from_slice(&colors[index * 4..index * 4 + 4]);
    }
    expected
}

#[test]
fn spirit_description_pixels_match_gdi_for_all_twelve_affected_characters() {
    // The independent fixture pins N2Game.exe e725c9c7...3687ef4c0 and the
    // constructor 0041EF7B -> 00458830, destination key 0041EF95 -> 00458B20,
    // and destruction 0041F4FE -> 00458860. GDI changes source 221 to 0;
    // reading source 221 directly from the current portrait palette is wrong.
    let evidence = overlay_fixture();
    assert_eq!(evidence["sourceSha256"], fixture()["sourceSha256"]);
    let affected = [10, 15, 16, 21, 33, 34, 39, 42, 43, 56, 57, 59];
    assert_eq!(
        evidence["requiredVisibleRemap"]["affectedCharacters"],
        json!(affected)
    );
    let backdrop = [13, 57, 91, 255];
    let identity: Vec<_> = (0..=255_u8).collect();
    let mut checked = 0;
    let mut image_pixels = 0;
    let mut unconverted_differences = 0;
    let mut mismatches = Vec::new();
    for (spirit, resource) in [
        (0, "cd/data/spirit/sen-03.bmp"),
        (3, "cd/data/spirit/sen-04.bmp"),
        (4, "cd/data/spirit/sen-05.bmp"),
    ] {
        let image = a(evidence, "/images")
            .iter()
            .find(|image| s(image, "/resource") == resource)
            .unwrap();
        assert_eq!(
            image["sha256"],
            catalogs().0["resources"][resource]["sha256"]
        );
        let (width, height, pixels) = bitmap(resource);
        let pixels = pixels.unwrap();
        assert_eq!((width, height), (374, 348));
        assert_eq!(pixels.iter().filter(|&&source| source == 221).count(), 651);
        for character in affected {
            let context = a(evidence, "/contexts")
                .iter()
                .find(|context| {
                    s(context, "/mapId") == "study"
                        && s(context, "/kind") == "ready"
                        && n(context, "/character") as usize == character
                })
                .unwrap();
            let mapping = overlay_mapping(image, context);
            assert_eq!(mapping[221], 0);
            assert_eq!(mapping[1], 1);
            let palette = colors(context);
            assert_ne!(&palette[221 * 4..222 * 4], &palette[..4]);
            let expected =
                expected_spirit_description(width, &pixels, &mapping, &palette, backdrop);
            let raw = expected_spirit_description(width, &pixels, &identity, &palette, backdrop);
            let old_count = differences(&raw, &expected);
            assert_eq!(
                old_count, 651,
                "{resource}/{character}: independent raw-index baseline"
            );
            unconverted_differences += old_count;

            let mut scene = spirit_description(character, spirit);
            assert_eq!(scene.sprites[0].resource_id, resource);
            assert!(matches!(
                scene.sprites[0].transparent,
                Transparency::Index(1)
            ));
            background(&mut scene, backdrop);
            let mut bank = ImageBank::default();
            load(&scene, &mut bank);
            let mut canvas = PixelCanvas::default();
            canvas.compose(&scene, &mut bank);
            let count = differences(&canvas.rgba, &expected);
            if count != 0 {
                mismatches.push((resource, character, count));
            }
            assert!(
                bank.failures.is_empty(),
                "{resource}/{character}: {:?}",
                bank.failures
            );
            checked += 1;
            image_pixels += pixels.len();
        }
    }
    assert_eq!(
        (checked, image_pixels, unconverted_differences),
        (36, 4_685_472, 23_436)
    );
    assert!(
        mismatches.is_empty(),
        "spirit description must preserve original black pixels: {mismatches:?}"
    );
}

#[test]
fn spirit_description_mapping_preserves_every_observed_palette_and_cycle_lifetime() {
    let evidence = overlay_fixture();
    assert_eq!(evidence["sourceSha256"], fixture()["sourceSha256"]);
    assert_eq!(a(evidence, "/contexts").len(), 1798);
    assert_eq!(a(evidence, "/fullImageCrossChecks").len(), 369);
    for target in a(evidence, "/targetPalettes") {
        assert_eq!(
            target["sha256"],
            fixture()["palettes"][n(target, "/sourceFixtureIndex") as usize]["sha256"]
        );
    }
    let mut cycle_palettes = std::collections::BTreeMap::<usize, BTreeSet<usize>>::new();
    for context in a(evidence, "/contexts")
        .iter()
        .filter(|context| s(context, "/mapId") == "acient")
    {
        cycle_palettes
            .entry(n(context, "/character") as usize)
            .or_default()
            .insert(n(context, "/palette") as usize);
    }
    assert_eq!(cycle_palettes.len(), 62);
    assert!(cycle_palettes.values().all(|palettes| palettes.len() == 3));
    let mut constructions = 0;
    let mut display_pairs = 0;
    let mut unconverted_differences = 0;
    let mut residual_pixels = 0;
    for (spirit, resource) in [
        (0, "cd/data/spirit/sen-03.bmp"),
        (3, "cd/data/spirit/sen-04.bmp"),
        (4, "cd/data/spirit/sen-05.bmp"),
    ] {
        let image = a(evidence, "/images")
            .iter()
            .find(|image| s(image, "/resource") == resource)
            .unwrap();
        let (_, _, pixels) = bitmap(resource);
        let mut actual_counts = [0_usize; 256];
        for source in pixels.unwrap() {
            actual_counts[source as usize] += 1;
        }
        let expected_counts: Vec<_> = actual_counts
            .iter()
            .enumerate()
            .filter(|(_, count)| **count > 0)
            .map(|(source, count)| json!([source, count]))
            .collect();
        assert_eq!(image["sourceIndexCounts"], json!(expected_counts));
        assert_eq!(expected_counts.len(), 30);
        assert_eq!(actual_counts[221], 651);
        let scene = spirit_description(0, spirit);
        assert_eq!(scene.sprites[0].resource_id, resource);
        let mut actual = std::array::from_fn::<_, 256, _>(|index| index as u8);
        for [source, destination] in &scene.sprites[0].index_map {
            actual[*source as usize] = *destination;
        }
        for context in a(evidence, "/contexts") {
            constructions += 1;
            let mapping = overlay_mapping(image, context);
            assert_eq!(mapping[221], 0);
            let display_ids = if s(context, "/mapId") == "acient" {
                cycle_palettes[&(n(context, "/character") as usize)].clone()
            } else {
                BTreeSet::from([n(context, "/palette") as usize])
            };
            for display in display_ids {
                display_pairs += 1;
                let palette = colors(&json!({"palette":display}));
                for (source, count) in actual_counts
                    .iter()
                    .enumerate()
                    .filter(|(_, count)| **count > 0)
                {
                    let original = mapping[source] as usize;
                    let converted = actual[source] as usize;
                    assert_eq!(
                        original == 1,
                        source == 1,
                        "original transparency key is stable"
                    );
                    assert_eq!(
                        converted == 1,
                        original == 1,
                        "product transparency key is stable"
                    );
                    if original == 1 {
                        continue;
                    }
                    let expected = &palette[original * 4..original * 4 + 4];
                    if &palette[source * 4..source * 4 + 4] != expected {
                        unconverted_differences += count;
                    }
                    if &palette[converted * 4..converted * 4 + 4] != expected {
                        residual_pixels += count;
                    }
                }
            }
        }
    }
    assert_eq!((constructions, display_pairs), (5_394, 13_578));
    assert_eq!(unconverted_differences, 1_710_828);
    assert_eq!(
        residual_pixels, 0,
        "retained overlay surfaces must match GDI under every later cycle palette"
    );
}

#[test]
fn spirit_slot_board_keys_apply_after_gdi_conversion() {
    let backdrop = [13, 57, 91, 255];
    for (spirit, resource, visible, keyed) in [
        (
            2,
            "cd/data/spirit/l2.bmp",
            [
                (421, 175, [247, 255, 239, 255]),
                (303, 185, [57, 16, 0, 255]),
            ],
            (191, 141),
        ),
        (
            3,
            "cd/data/spirit/l4.bmp",
            [
                (210, 316, [255, 255, 206, 255]),
                (216, 186, [239, 156, 57, 255]),
            ],
            (191, 141),
        ),
    ] {
        let mut view = snapshot("study", 34);
        view["pending"] = json!({"kind":"minigame","game":"spiritSlots","state":{
            "spirit":spirit,"phase":"stopping","positiveMoney":false,"attribute":{"value":0},
            "digits":[{"value":5},{"value":8},{"value":4},{"value":2}]
        }});
        let mut ui = PresentationState::default();
        ui.screen = Screen::Game;
        super::super::prepare_spirit_slot_palette(&content(), &view, &mut ui);
        let mut frame = super::super::compose(&content(), &view, &ui);
        frame.sprites.retain(|sprite| {
            matches!(sprite.id.as_str(), "spirit-panel" | "spirit-attribute")
                || sprite.id.starts_with("spirit-digit-")
        });
        frame.texts.clear();
        frame.fills.clear();
        assert_eq!(frame.sprites[0].resource_id, resource);
        assert!(
            frame
                .sprites
                .iter()
                .all(|sprite| sprite.bitmap_palette.is_some())
        );
        background(&mut frame, backdrop);
        let mut bank = ImageBank::default();
        load(&frame, &mut bank);
        let mut canvas = PixelCanvas::default();
        canvas.compose(&frame, &mut bank);
        // The visible samples include source index 1 in each board. In both
        // cases the upper-left source maps to the numeric destination key 1.
        for (x, y, expected) in visible.into_iter().chain([(keyed.0, keyed.1, backdrop)]) {
            let offset = (y * 640 + x) * 4;
            assert_eq!(
                &canvas.rgba[offset..offset + 4],
                expected,
                "{resource} at ({x}, {y})"
            );
        }
    }
}

#[test]
fn spirit_slots_keep_construction_palette_while_ancient_redraws_and_holds() {
    let mut view = snapshot("acient", 34);
    view["pending"] =
        json!({"kind":"minigame","game":"spiritSlots","state":{"spirit":2,"phase":"spinning"}});
    let mut ui = PresentationState::default();
    ui.screen = Screen::Game;
    super::super::prepare_map_surfaces(&content(), &view, &mut ui);
    let cycle_indices = |ui: &PresentationState| {
        let cycle = ui
            .runtime
            .map
            .cycles
            .iter()
            .find(|cycle| cycle.first == 155)
            .unwrap();
        cycle.mapping[155..=157].to_vec()
    };
    super::super::update_presentation(&content(), &view, &mut ui, 1);
    let construction = ui.runtime.spirit_slot_palette.clone().unwrap();
    assert_eq!(
        construction
            .overrides
            .iter()
            .find(|over| over.index == 155)
            .unwrap()
            .source_index,
        155
    );
    assert_eq!(cycle_indices(&ui), [157, 155, 156]);
    let saved = serde_json::to_vec(&ui).unwrap();
    ui = serde_json::from_slice(&saved).unwrap();
    view["pending"]["state"]["phase"] = json!("stopping");
    super::super::update_presentation(&content(), &view, &mut ui, 500);
    assert_eq!(cycle_indices(&ui), [157, 155, 156]);
    view["pending"]["state"]["phase"] = json!("result");
    super::super::update_presentation(&content(), &view, &mut ui, 1);
    assert_eq!(cycle_indices(&ui), [156, 157, 155]);
    super::super::update_presentation(&content(), &view, &mut ui, 999);
    assert_eq!(cycle_indices(&ui), [156, 157, 155]);
    assert_eq!(ui.runtime.spirit_slot_palette, Some(construction));
}
