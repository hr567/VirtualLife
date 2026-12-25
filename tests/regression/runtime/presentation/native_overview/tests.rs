use super::*;
use crate::pixels::{ImageBank, PixelCanvas};
use std::{path::PathBuf, sync::OnceLock};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn catalogs() -> &'static (Value, Value, Value) {
    static DATA: OnceLock<(Value, Value, Value)> = OnceLock::new();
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
        )
    })
}

fn read(resource: &str) -> Vec<u8> {
    let manifest = &catalogs().0;
    let hash = s(&manifest["resources"][resource], "/sha256");
    virtual_life_integration::read(root().join(s(&manifest["_objects"][hash], "/path"))).unwrap()
}

#[test]
fn every_overview_layout_draws_scaled_opaque_terrain_in_each_tiles_own_colours() {
    let (manifest, maps, rules) = catalogs();
    let content = SceneContent {
        manifest,
        maps,
        rules,
    };
    let mut bank = ImageBank::default();
    let layouts = a(rules, "/mapOverview/maps");
    assert!(!layouts.is_empty());
    for meta in layouts {
        let snapshot = json!({
            "mapId": meta["mapId"],
            "tileId": 0,
            "life": {"stage":meta["index"], "traveling":meta["special"]}
        });
        let mut frame = SceneFrame::default();
        map::overview(
            &mut frame,
            &content,
            &snapshot,
            &PresentationState::default(),
        );
        frame.sprites.retain(|sprite| {
            sprite
                .id
                .strip_prefix("overview-")
                .is_some_and(|id| id.parse::<usize>().is_ok())
        });
        frame.fills.clear();
        let tiles = a(meta, "/tiles");
        assert_eq!(frame.sprites.len(), tiles.len());
        let width = n(meta, "/tileWidth") as usize;
        let height = n(meta, "/tileHeight") as usize;
        let mut expected = [0, 0, 0, 255].repeat(640 * 480);
        for (tile, sprite) in tiles.iter().zip(&frame.sprites) {
            let resource = s(tile, "/resource");
            assert_eq!(sprite.transparent, Transparency::Opaque);
            let bytes = read(resource);
            let image = virtual_life_2d::bmp::decode(&bytes).unwrap();
            assert_eq!((image.width, image.height), (640, 480));
            let left = n(tile, "/x") as usize;
            let top = n(tile, "/y") as usize;
            for y in 0..height {
                for x in 0..width {
                    let source = ((y * 480 / height) * 640 + x * 640 / width) * 4;
                    let dest = ((top + y) * 640 + left + x) * 4;
                    expected[dest..dest + 4].copy_from_slice(&image.rgba[source..source + 4]);
                }
            }
            if !bank.has(resource) {
                bank.insert(resource.into(), bytes);
            }
        }
        if let Some(id) = frame.palette.as_ref() {
            bank.insert(id.clone(), read(id));
        }
        for (id, _, _) in &frame.palette_sections {
            if !bank.has(id) {
                bank.insert(id.clone(), read(id));
            }
        }
        let mut canvas = PixelCanvas::default();
        canvas.compose(&frame, &mut bank);
        assert!(bank.failures.is_empty());
        assert!(canvas.rgba == expected, "{}", meta["mapId"]);
    }
}

#[test]
fn a_camera_outline_at_the_left_edge_does_not_wrap_to_the_previous_row() {
    let mut frame = SceneFrame::default();
    draw_border(&mut frame, -2, 5, 4, 3);
    for edge in &mut frame.fills {
        edge.palette_index = None;
        edge.color = [255, 128, 0, 255];
    }
    let mut canvas = PixelCanvas::default();
    canvas.compose(&frame, &mut ImageBank::default());
    let pixel = |x: usize, y: usize| &canvas.rgba[(y * 640 + x) * 4..(y * 640 + x) * 4 + 4];
    assert_eq!(pixel(639, 4), [0, 0, 0, 255]);
    assert_eq!(pixel(0, 5), [255, 128, 0, 255]);
    assert_eq!(pixel(2, 7), [255, 128, 0, 255]);
    assert_eq!(pixel(3, 7), [0, 0, 0, 255]);
}
