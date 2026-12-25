//! The native bounce copies a completed 640x480 front surface. Reusing scene
//! objects is equivalent only if pixels outside that original capture cannot
//! enter its exposed band after translation. The native fixture supplies the
//! capture size, translation and absence of a bounce image at the selected
//! submission; the actual complete postfall raster supplies the captured bytes.
//! This tests preservation/cropping, not an original-device map/font golden.
use super::*;
use crate::pixels::{GlyphAtlas, ImageBank, PixelCanvas};
use std::{path::PathBuf, sync::OnceLock};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn read(path: &str) -> Value {
    serde_json::from_slice(&virtual_life_integration::read(root().join(path)).unwrap()).unwrap()
}
struct Data {
    manifest: Value,
    maps: Value,
    rules: Value,
    glyphs: Value,
    original: Value,
}
fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut manifest = read("assets/manifest.json");
        manifest["_objects"] = Value::Object(
            manifest["objects"]
                .as_array()
                .unwrap()
                .iter()
                .map(|object| {
                    (
                        object["sha256"].as_str().unwrap().to_owned(),
                        object.clone(),
                    )
                })
                .collect(),
        );
        manifest["_nativeProfile"] = read("assets/catalog/native-profile.json");
        Data {
            manifest,
            maps: read("assets/catalog/maps.json"),
            rules: read("assets/catalog/rules.json"),
            glyphs: read("assets/catalog/glyphs.json"),
            original: read("tests/fixtures/original-payroll-audio.json"),
        }
    })
}
fn content() -> SceneContent<'static> {
    let data = data();
    SceneContent {
        manifest: &data.manifest,
        maps: &data.maps,
        rules: &data.rules,
    }
}
fn source(resource: &str) -> Vec<u8> {
    let manifest = &data().manifest;
    let hash = manifest["resources"][resource]["sha256"]
        .as_str()
        .unwrap_or_else(|| panic!("missing visual resource {resource}"));
    let path = manifest["_objects"][hash]["path"].as_str().unwrap();
    virtual_life_integration::read(root().join(path)).unwrap()
}
fn bank() -> ImageBank {
    let mut bank = ImageBank::default();
    let mut glyphs: GlyphAtlas = serde_json::from_value(data().glyphs.clone()).unwrap();
    glyphs
        .set_pixels(source(crate::font::UI_FONT_RESOURCE))
        .unwrap();
    bank.glyphs = Some(glyphs);
    for resource in ["install/font/ascfont.16", "install/font/stdfont.16"] {
        bank.insert(resource.into(), source(resource));
    }
    bank
}
fn render(frame: &SceneFrame, bank: &mut ImageBank) -> Vec<u8> {
    assert!(
        frame.video.is_none() && frame.summary.is_none(),
        "a payroll capture is an ordinary complete map surface"
    );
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
        .chain(frame.fills.iter().filter_map(|fill| fill.palette.as_ref()))
    {
        if !bank.has(resource) {
            bank.insert(resource.clone(), source(resource));
        }
    }
    let mut canvas = PixelCanvas::default();
    canvas.compose(frame, bank);
    assert!(
        bank.failures.is_empty(),
        "full payroll map/font raster must decode: {:?}",
        bank.failures
    );
    canvas.rgba
}
fn start() -> (Value, PresentationState) {
    let c = content();
    let map = c.maps["maps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|map| map["id"] == "social")
        .unwrap();
    let chip = map["chips"].as_array().unwrap().get(98).unwrap();
    assert_eq!((&chip["row"], &chip["column"]), (&json!(41), &json!(20)));
    let before = json!({"lastSeq":42,"revision":42,"phase":"playing","mapId":"social","tileId":98,
        "mapFacing":2,"player":{"name":"工资捕获边界","sex":"male"},
        "stats":{"money":9000,"hp":100,"maxHp":100,"experience":140},
        "life":{"stage":6,"profession":0,"professionLevel":2,"lifeLevel":1,"year":2022},
        "spirits":{"active":0,"positions":[{"column":20,"row":41}]},
        "mapDecorations":{"loadSerial":1,"delaysMs":[0,0,0,0]},"pending":null,"scene":null});
    let mut after = before.clone();
    after["lastSeq"] = json!(43);
    after["revision"] = json!(43);
    after["stats"]["money"] = json!(9900);
    after["life"]["professionLevel"] = json!(1);
    let event = json!({"type":"payday","career":0,"landed":false,"beforeContext":before,"afterContext":after,
        "outcome":{"previousLevel":2,"level":1,"mastered":false,"salary":900,"spouseSalary":0,"total":900}});
    // Auto camera is essential: resident social.m32 then crosses the original
    // viewport's bottom. An off-canvas pointer avoids an unrelated cursor.
    let mut ui = PresentationState {
        screen: Screen::Game,
        pointer: (-1, -1),
        ..Default::default()
    };
    assert_eq!(ui.camera, (0, 0));
    assert_ne!(ui.profile["_cameraManual"], true);
    accept_response(&c, &before, &after, &[event], &mut ui);
    assert!(valid_sequence(&ui));
    update_presentation(&c, &after, &mut ui, 0);
    (after, ui)
}

#[test]
fn payroll_capture_original_front_surface_cannot_reveal_offscreen_map_pixels_in_its_bottom_band() {
    let native = data().original["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["case"]["name"] == "demotion-career0-rank2-to1")
        .unwrap();
    let bounce = native["phases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|phase| phase["kind"] == "bounce")
        .unwrap();
    let first = bounce["firstFrame"].as_u64().unwrap() as usize;
    let postfall = first - 1;
    let selected = first + 16; // Original bounce submission 16 has only the captured front surface.
    let expected_layers = native["frames"][selected]["layers"].as_array().unwrap();
    assert_eq!(expected_layers.len(), 2);
    assert_eq!(expected_layers[0], json!({"kind":"clear","color":0}));
    let capture = &expected_layers[1];
    assert_eq!(capture["resource"], "controlled-map-capture");
    assert_eq!(
        (capture["width"].as_u64(), capture["height"].as_u64()),
        (Some(640), Some(480))
    );
    assert_eq!(
        (capture["x"].as_i64(), capture["y"].as_i64()),
        (Some(0), Some(-20))
    );
    assert_eq!(
        capture["object"],
        native["frames"][first]["layers"][1]["object"]
    );
    assert_eq!(
        native["frames"][postfall]["layers"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        native["frames"][postfall]["layers"][1]["resource"],
        "install/bmp/pm0kc01.bmp"
    );

    let c = content();
    let (snapshot, mut ui) = start();
    let domain = snapshot.clone();
    let mut images = bank();
    let mut captured: Option<Vec<u8>> = None;
    let mut captured_map: Option<Value> = None;
    let mut actual: Option<Vec<u8>> = None;
    let mut entered = false;
    let mut submitted = false;
    let mut advanced = true;
    for call in native["calls"].as_array().unwrap() {
        if call["kind"] == "phaseEntry"
            && call["phase"]["kind"] == "payroll"
            && call["phase"]["mode"] == 2
        {
            entered = true;
            continue;
        }
        if !entered {
            continue;
        }
        if call["kind"] == "phaseReturn" && call["phase"]["kind"] == "payroll" {
            break;
        }
        if call["kind"] == "Sleep" {
            update_presentation(
                &c,
                &snapshot,
                &mut ui,
                call["milliseconds"].as_u64().unwrap().try_into().unwrap(),
            );
            advanced = true;
        } else if call["kind"] == "submitFrame" {
            if submitted && !advanced {
                update_presentation(&c, &snapshot, &mut ui, 0);
            }
            let index = call["frame"]["index"].as_u64().unwrap() as usize;
            if index == postfall || index == selected {
                let saved = serde_json::to_value(&ui).unwrap();
                let frame = compose(&c, &snapshot, &ui);
                assert_eq!(
                    serde_json::to_value(&ui).unwrap(),
                    saved,
                    "capture composition is pure"
                );
                assert_eq!(ui.camera, (0, 0));
                assert_ne!(ui.profile["_cameraManual"], true);
                assert!(
                    frame
                        .texts
                        .iter()
                        .any(|text| text.id.starts_with("payroll-rank-")),
                    "panel text participates in the captured raster"
                );
                assert!(frame.sprites.iter().any(|sprite| sprite.id == "spirit-0"));
                assert!(
                    frame
                        .sprites
                        .iter()
                        .any(|sprite| sprite.id == "dice-cannon")
                );
                let tile = frame
                    .sprites
                    .iter()
                    .find(|sprite| sprite.resource_id == "cd/data/map/social/social.m32")
                    .expect("the real bottom-crossing resident map tile must be drawn");
                assert_eq!(
                    (tile.x, tile.y, tile.width, tile.height),
                    (116, 148, Some(640), Some(480))
                );
                assert!(
                    tile.y + tile.height.unwrap() as i32 > 480,
                    "this is an actual capture-clipping witness"
                );
                if index == postfall {
                    assert_eq!(frame.offset, (0, 0));
                    let payroll: Vec<_> = frame
                        .sprites
                        .iter()
                        .filter(|sprite| sprite.id.starts_with("payroll-"))
                        .collect();
                    assert_eq!(payroll.len(), 1);
                    assert_eq!(payroll[0].resource_id, "install/bmp/pm0kc01.bmp");
                    captured_map = Some(serde_json::to_value(&ui.runtime.map).unwrap());
                    captured = Some(render(&frame, &mut images));
                } else {
                    assert_eq!(
                        frame.offset,
                        (
                            capture["x"].as_i64().unwrap() as i32,
                            capture["y"].as_i64().unwrap() as i32
                        )
                    );
                    assert!(
                        !frame
                            .sprites
                            .iter()
                            .any(|sprite| sprite.id == "payroll-bounce"
                                || sprite.id == "payroll-demotion")
                    );
                    assert_eq!(
                        serde_json::to_value(&ui.runtime.map).unwrap(),
                        captured_map.clone().unwrap()
                    );
                    actual = Some(render(&frame, &mut images));
                    break;
                }
            }
            submitted = true;
            advanced = false;
        }
    }
    assert_eq!(snapshot, domain);
    let captured =
        captured.expect("the original postfall submission must be reached before bounce");
    let actual =
        actual.expect("the selected original capture-only bounce submission must be reached");
    let width = capture["width"].as_u64().unwrap() as usize;
    let height = capture["height"].as_u64().unwrap() as usize;
    let dx = capture["x"].as_i64().unwrap();
    let dy = capture["y"].as_i64().unwrap();
    assert_eq!(captured.len(), width * height * 4);
    assert_eq!(actual.len(), captured.len());
    assert!(
        captured
            .chunks_exact(4)
            .any(|pixel| pixel != [0, 0, 0, 255]),
        "a missing or blank captured raster cannot pass"
    );
    // Independent scalar copy of the bounded original surface. This never
    // reads the product step array, sprite clips or the product frame offset.
    let mut expected = [0, 0, 0, 255].repeat(width * height);
    for y in 0..height {
        for x in 0..width {
            let sx = x as i64 - dx;
            let sy = y as i64 - dy;
            if (0..width as i64).contains(&sx) && (0..height as i64).contains(&sy) {
                let dest = (y * width + x) * 4;
                let source = (sy as usize * width + sx as usize) * 4;
                expected[dest..dest + 4].copy_from_slice(&captured[source..source + 4]);
            }
        }
    }
    let mismatches: Vec<_> = actual
        .chunks_exact(4)
        .zip(expected.chunks_exact(4))
        .enumerate()
        .filter(|(_, (actual, expected))| actual != expected)
        .map(|(at, _)| at)
        .collect();
    let first_exposed_row = (height as i64 + dy) as usize;
    let band_nonblack = actual[first_exposed_row * width * 4..]
        .chunks_exact(4)
        .filter(|pixel| *pixel != [0, 0, 0, 255])
        .count();
    assert_eq!(
        (mismatches.len(), band_nonblack),
        (0, 0),
        "the same complete bounded front surface must translate exactly; bottom {} rows must be black; first differing pixel {:?}",
        height - first_exposed_row,
        mismatches.first().map(|at| (at % width, at / width))
    );
}
