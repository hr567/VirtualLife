use super::*;
use crate::pixels::{ImageBank, PixelCanvas};
use std::{collections::BTreeSet, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn catalogs() -> &'static (Value, Value, Value, Value, Value) {
    static DATA: OnceLock<(Value, Value, Value, Value, Value)> = OnceLock::new();
    DATA.get_or_init(|| {
        let read = |path: &str| {
            serde_json::from_slice::<Value>(&std::fs::read(root().join(path)).unwrap()).unwrap()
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
            read("tests/fixtures/original-native-overview-gdi.json"),
            read("tests/fixtures/original-overview-sampling.json"),
        )
    })
}

fn read(resource: &str) -> Vec<u8> {
    let manifest = &catalogs().0;
    let hash = s(&manifest["resources"][resource], "/sha256");
    std::fs::read(root().join(s(&manifest["_objects"][hash], "/path"))).unwrap()
}

fn load_palettes(frame: &SceneFrame, bank: &mut ImageBank) {
    for id in frame
        .palette
        .iter()
        .chain(frame.palette_sections.iter().map(|(id, _, _)| id))
    {
        if !bank.has(id) {
            bank.insert(id.clone(), read(id));
        }
    }
}

fn character_snapshot(character: usize) -> Value {
    let model = character % 31;
    json!({
        "player":{"sex":if character < 31 {"male"} else {"female"}},
        "life":{"stage":model.min(6),"profession":if model < 6 {-1} else {(model-6) as i32}},
        "mapFacing":character % 4
    })
}

fn observed_palette(fixture: &Value, context: &Value) -> Vec<u8> {
    a(
        &fixture["palettes"][n(context, "/palette") as usize],
        "/rgba",
    )
    .iter()
    .map(|v| v.as_u64().unwrap() as u8)
    .collect()
}

fn index_probe() -> Vec<u8> {
    let mut bytes = vec![0; 1334];
    bytes[..2].copy_from_slice(b"BM");
    bytes[2..6].copy_from_slice(&1334_u32.to_le_bytes());
    bytes[10..14].copy_from_slice(&1078_u32.to_le_bytes());
    bytes[14..18].copy_from_slice(&40_u32.to_le_bytes());
    bytes[18..22].copy_from_slice(&256_u32.to_le_bytes());
    bytes[22..26].copy_from_slice(&1_u32.to_le_bytes());
    bytes[26..28].copy_from_slice(&1_u16.to_le_bytes());
    bytes[28..30].copy_from_slice(&8_u16.to_le_bytes());
    bytes[46..50].copy_from_slice(&256_u32.to_le_bytes());
    for index in 0..256 {
        bytes[1078 + index] = index as u8;
    }
    bytes
}

#[test]
fn overview_shared_palette_and_sparse_maps_match_every_observed_character_context() {
    let (_, _, rules, fixture, _) = catalogs();
    let mut bank = ImageBank::default();
    bank.insert("overview-index-probe".into(), index_probe());
    let mut canvas = PixelCanvas::default();
    let mut checked = 0;
    for (map_id, row) in fixture["maps"].as_object().unwrap() {
        let meta = a(rules, "/mapOverview/maps")
            .iter()
            .find(|meta| meta["mapId"] == *map_id)
            .unwrap();
        let used: BTreeSet<_> = a(row, "/tiles")
            .iter()
            .flat_map(|tile| a(&fixture["tiles"][tile.as_str().unwrap()], "/indices"))
            .map(|pair| n(pair, "/0") as usize)
            .collect();
        for (character, context) in a(row, "/characters").iter().enumerate() {
            let mut frame = SceneFrame::default();
            let mapping = configure(&mut frame, &character_snapshot(character), meta);
            load_palettes(&frame, &mut bank);
            frame.sprites = vec![
                SceneSprite {
                    resource_id: "overview-index-probe".into(),
                    transparent: Transparency::Opaque,
                    ..Default::default()
                },
                SceneSprite {
                    resource_id: "overview-index-probe".into(),
                    y: 1,
                    transparent: Transparency::Opaque,
                    index_map: mapping,
                    ..Default::default()
                },
            ];
            canvas.compose(&frame, &mut bank);
            let expected = observed_palette(fixture, context);
            // All 256 entries cover both inclusive endpoints and the three
            // reserved entries, not just the colors used by this terrain.
            assert_eq!(&canvas.rgba[..1024], expected, "{map_id}/{character}");
            let observation = &fixture["observations"][n(context, "/observation") as usize];
            let observed: Vec<_> = a(observation, "/indexMap")
                .iter()
                .map(|pair| n(pair, "/1") as usize)
                .collect();
            assert_eq!(observed.len(), 256);
            for &index in &used {
                let at = (640 + index) * 4;
                let color = observed[index] * 4;
                assert_eq!(
                    &canvas.rgba[at..at + 4],
                    &expected[color..color + 4],
                    "{map_id}/{character}, source index {index}"
                );
            }
            checked += 1;
        }
    }
    assert_eq!(checked, 8 * 62);
}

#[test]
fn overview_terrain_pixels_match_independent_gdi_and_directdraw_observations() {
    let (manifest, maps, rules, fixture, sampling) = catalogs();
    let content = SceneContent {
        manifest,
        maps,
        rules,
    };
    let mut bank = ImageBank::default();
    let mut checked = 0;
    for (map_id, row) in fixture["maps"].as_object().unwrap() {
        let meta = a(rules, "/mapOverview/maps")
            .iter()
            .find(|meta| meta["mapId"] == *map_id)
            .unwrap();
        // One full render per distinct source palette, plus park's two other
        // observed green mappings. The complete character matrix is above.
        let characters: &[usize] = if map_id == "park" { &[0, 35, 40] } else { &[0] };
        let axes = a(sampling, "/cases")
            .iter()
            .find(|case| {
                case["destination"] == row["dimensions"]
                    && case["destinationOrigin"] == json!([0, 0])
            })
            .unwrap();
        for &character in characters {
            let mut snapshot = character_snapshot(character);
            snapshot["mapId"] = json!(map_id);
            snapshot["tileId"] = json!(0);
            // This test selects the overview layout independently of actor
            // age, as does the recorded map x character sensitivity matrix.
            snapshot["life"]["stage"] = meta["index"].clone();
            snapshot["life"]["traveling"] = meta["special"].clone();
            let model = character % 31;
            snapshot["life"]["profession"] = json!((model as i32 - n(meta, "/index")).max(0));
            let actual_character = (if character < 31 { 0 } else { 31 })
                + n(&snapshot, "/life/stage")
                + n(&snapshot, "/life/profession").max(0);
            let context = &row["characters"][actual_character as usize];
            let colors = observed_palette(fixture, context);
            let observation = &fixture["observations"][n(context, "/observation") as usize];
            let mapping: Vec<_> = a(observation, "/indexMap")
                .iter()
                .map(|pair| n(pair, "/1") as usize)
                .collect();
            let ui = PresentationState {
                camera: (300, 240),
                ..Default::default()
            };
            let mut frame = SceneFrame::default();
            map::overview(&mut frame, &content, &snapshot, &ui);
            frame.sprites.retain(|sprite| {
                sprite
                    .id
                    .strip_prefix("overview-")
                    .is_some_and(|id| id.parse::<usize>().is_ok())
            });
            frame.fills.clear();
            frame.texts.clear();
            load_palettes(&frame, &mut bank);
            let mut expected = [0, 0, 0, 255].repeat(640 * 480);
            for tile in a(meta, "/tiles") {
                let resource = s(tile, "/resource");
                let bytes = read(resource);
                assert_eq!(&bytes[..2], b"BM");
                assert_eq!(u16::from_le_bytes(bytes[28..30].try_into().unwrap()), 8);
                let start = u32::from_le_bytes(bytes[10..14].try_into().unwrap()) as usize;
                for (y, sy) in a(axes, "/sourceY").iter().enumerate() {
                    for (x, sx) in a(axes, "/sourceX").iter().enumerate() {
                        let index = bytes[start
                            + (479 - sy.as_u64().unwrap() as usize) * 640
                            + sx.as_u64().unwrap() as usize]
                            as usize;
                        let at =
                            ((n(tile, "/y") as usize + y) * 640 + n(tile, "/x") as usize + x) * 4;
                        let color = mapping[index] * 4;
                        expected[at..at + 4].copy_from_slice(&colors[color..color + 4]);
                    }
                }
                if !bank.has(resource) {
                    bank.insert(resource.into(), bytes);
                }
            }
            assert_eq!(frame.sprites.len(), a(meta, "/tiles").len());
            assert!(
                frame
                    .sprites
                    .iter()
                    .all(|sprite| sprite.transparent == Transparency::Opaque)
            );
            let mut canvas = PixelCanvas::default();
            canvas.compose(&frame, &mut bank);
            assert_eq!(canvas.rgba, expected, "{map_id}/{actual_character}");
            checked += 1;
        }
    }
    assert_eq!(checked, 10);
}
