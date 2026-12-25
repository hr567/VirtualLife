//! Destination-index provenance and native palette arithmetic, independent of
//! final-battle timing. End-to-end native fixtures cover the caller's schedule.
use super::*;

fn expected_channel(value: u8, target: u8, steps: u8) -> u8 {
    (0..steps).fold(value, |color, _| {
        match i16::from(color) - i16::from(target) {
            difference if difference > 5 => color - 3,
            difference if difference < -5 => color + 3,
            _ => target,
        }
    })
}

fn expected_color(mut color: [u8; 4], index: u8, ops: &[NativePaletteOp]) -> [u8; 4] {
    if index != 0 {
        for &op in ops {
            for channel in 0..3 {
                let (target, steps) = match op {
                    NativePaletteOp::Toward { target, steps } => (target[channel], steps),
                    NativePaletteOp::Darken | NativePaletteOp::Restore => continue,
                };
                color[channel] = expected_channel(color[channel], target, steps);
            }
        }
    }
    color
}

fn pixel(canvas: &PixelCanvas, x: usize, y: usize) -> [u8; 4] {
    let start = (y * WIDTH as usize + x) * 4;
    canvas.rgba[start..start + 4].try_into().unwrap()
}

fn insert_image(bank: &mut ImageBank, id: &str, image: PixelImage) {
    bank.decoded
        .insert(id.into(), Decoded::Bitmap(Arc::new(image)));
}

fn solid_glyph() -> GlyphAtlas {
    let mut atlas: GlyphAtlas = serde_json::from_value(serde_json::json!({
        "formatVersion": 2, "resource": crate::font::UI_FONT_RESOURCE,
        "pixelFormat": "mono1", "bytes": 3, "glyphCount": 3,
        "characters": "?□A", "halfWidthCharacters": "", "narrowCharacters": "",
        "strikes": [{"height": 1, "offset": 0, "rowBytes": 1, "bytesPerGlyph": 1}]
    }))
    .unwrap();
    atlas.set_pixels(vec![0x80; 3]).unwrap();
    atlas
}

#[test]
fn native_palette_channels_match_closed_form_for_every_byte_and_native_step() {
    for target in [0, 5, 127, 250, 255] {
        for steps in 0..=83 {
            let ops = [NativePaletteOp::Toward {
                target: [target; 3],
                steps,
            }];
            let lookup = NativePaletteLookup::new(&ops);
            for value in 0..=255_u8 {
                let input = [value, 255 - value, value.wrapping_mul(17), value];
                assert_eq!(
                    indexed_palette_color(input, Some(1), Some(&lookup)),
                    expected_color(input, 1, &ops),
                    "value={value}, target={target}, steps={steps}",
                );
                assert_eq!(indexed_palette_color(input, Some(0), Some(&lookup)), input);
                assert_eq!(indexed_palette_color(input, None, Some(&lookup)), input);
            }
        }
    }
    let red = NativePaletteLookup::new(&[NativePaletteOp::Toward {
        target: [255, 0, 0],
        steps: 83,
    }]);
    assert_eq!(
        indexed_palette_color([0, 255, 255, 17], Some(1), Some(&red)),
        [249, 6, 6, 17]
    );
    let mut stored = serde_json::to_value(SceneFrame::default()).unwrap();
    stored["palette_ops"] = serde_json::json!(["Darken", "Restore"]);
    let stored: SceneFrame = serde_json::from_value(stored).unwrap();
    let lookup = NativePaletteLookup::new(&stored.palette_ops);
    assert_eq!(
        indexed_palette_color([252, 12, 38, 255], Some(1), Some(&lookup)),
        [252, 12, 38, 255]
    );
}

#[test]
fn native_palette_uses_all_destination_indices_and_never_infers_rgba_provenance() {
    let mut bank = ImageBank::default();
    let mut palette =
        std::array::from_fn::<_, 256, _>(|i| [i as u8, 255 - i as u8, i as u8 ^ 85, 255]);
    palette[0] = [12, 34, 56, 255];
    palette[1] = palette[0]; // Equal colours must retain distinct index identities.
    let original_rgba: Vec<_> = (0..256).flat_map(|_| [255, 0, 0, 255]).collect();
    insert_image(
        &mut bank,
        "indexed",
        PixelImage {
            width: 256,
            height: 1,
            rgba: original_rgba.clone(),
            indices: Some((0..=255).collect()),
        },
    );
    insert_image(
        &mut bank,
        "rgb",
        PixelImage {
            width: 1,
            height: 1,
            rgba: vec![255, 0, 0, 255],
            indices: None,
        },
    );
    let sprite = |y| SceneSprite {
        resource_id: "indexed".into(),
        y,
        transparent: Transparency::Opaque,
        ..Default::default()
    };
    let mut scene = SceneFrame {
        palette_rgba: Some(palette.iter().flatten().copied().collect()),
        palette_ops: vec![NativePaletteOp::Toward {
            target: [255, 0, 0],
            steps: 83,
        }],
        sprites: vec![
            sprite(0),
            SceneSprite {
                index_map: (0..=255_u8).map(|i| [i, 255 - i]).collect(),
                ..sprite(1)
            },
            SceneSprite {
                index_map: vec![[0, 2], [2, 0]],
                transparent: Transparency::Index(0),
                ..sprite(2)
            },
            SceneSprite {
                resource_id: "rgb".into(),
                ..sprite(3)
            },
            SceneSprite {
                resource_id: "rgb".into(),
                rgb_index_map: vec![[0xff0000, 81]],
                ..sprite(4)
            },
        ],
        ..Default::default()
    };
    let mut canvas = PixelCanvas::default();
    canvas.compose(&scene, &mut bank);
    assert!(bank.failures.is_empty());
    for source in 0..=255_u8 {
        for (y, index) in [(0, source), (1, 255 - source)] {
            assert_eq!(
                pixel(&canvas, source as usize, y),
                expected_color(palette[index as usize], index, &scene.palette_ops)
            );
        }
    }
    assert_ne!(pixel(&canvas, 0, 0), pixel(&canvas, 1, 0));
    assert_eq!(
        pixel(&canvas, 0, 2),
        expected_color(palette[2], 2, &scene.palette_ops)
    );
    assert_eq!(
        pixel(&canvas, 2, 2),
        [0, 0, 0, 255],
        "destination colour key precedes the palette program"
    );
    assert_eq!(
        pixel(&canvas, 0, 3),
        [255, 0, 0, 255],
        "literal RGB has no inferred palette index"
    );
    assert_eq!(
        pixel(&canvas, 0, 4),
        expected_color(palette[81], 81, &scene.palette_ops)
    );
    let first = canvas.rgba.clone();
    canvas.compose(&scene, &mut bank);
    assert_eq!(
        canvas.rgba, first,
        "redraws are absolute, not another palette step"
    );
    assert_eq!(bank.image("indexed", 0).unwrap().rgba, original_rgba);
    scene.palette_ops.clear();
    canvas.compose(&scene, &mut bank);
    assert_eq!(pixel(&canvas, 0, 0), palette[0]);
    assert_eq!(pixel(&canvas, 1, 0), palette[1]);
}

#[test]
fn native_palette_preserves_palette_priority_local_effect_scale_and_fallback_order() {
    let mut bank = ImageBank::default();
    let mut own = [[20, 40, 60, 255]; 256];
    own[22] = [90, 60, 30, 128];
    own[23] = [9, 9, 9, 0];
    bank.palettes.insert("own".into(), own);
    bank.palettes
        .insert("base".into(), [[10, 20, 30, 255]; 256]);
    bank.palettes
        .insert("section".into(), [[40, 50, 60, 255]; 256]);
    bank.palettes
        .insert("override".into(), [[100, 110, 120, 255]; 256]);
    insert_image(
        &mut bank,
        "two",
        PixelImage {
            width: 2,
            height: 1,
            rgba: vec![1, 2, 3, 255, 80, 40, 20, 128],
            indices: Some(vec![22, 23]),
        },
    );
    let mut scene = SceneFrame {
        palette: Some("base".into()),
        palette_sections: vec![("section".into(), 0, 255)],
        palette_rgba: Some([70, 80, 90, 255].repeat(256)),
        palette_overrides: vec![PaletteOverride {
            resource_id: "override".into(),
            index: 22,
            source_index: 0,
        }],
        palette_ops: vec![NativePaletteOp::Toward {
            target: [255, 0, 0],
            steps: 1,
        }],
        sprites: vec![
            SceneSprite {
                resource_id: "two".into(),
                transparent: Transparency::Opaque,
                ..Default::default()
            },
            SceneSprite {
                resource_id: "two".into(),
                y: 1,
                palette: Some("own".into()),
                palette_effect: Some(PaletteEffect {
                    grayscale: true,
                    subtract: 5,
                    ceiling: 50,
                }),
                color_scale: Some(([22, 23], [0.5, 1.0, 2.0])),
                transparent: Transparency::Opaque,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut canvas = PixelCanvas::default();
    canvas.compose(&scene, &mut bank);
    assert_eq!(
        pixel(&canvas, 0, 0),
        [103, 107, 117, 255],
        "override follows explicit RGBA"
    );
    assert_eq!(
        pixel(&canvas, 1, 0),
        [73, 77, 87, 255],
        "explicit RGBA follows sections"
    );
    assert_eq!(
        pixel(&canvas, 0, 1),
        [14, 24, 49, 255],
        "own palette -> N1 -> scale -> native -> alpha"
    );
    assert_eq!(
        pixel(&canvas, 1, 1),
        [22, 19, 19, 255],
        "palette hole retains source fallback, scale and alpha"
    );
    scene.sprites[1].palette_effect = None;
    scene.sprites[1].color_scale = None;
    scene.sprites[1].index_map.push([23, 22]);
    scene.sprites[1]
        .palette_sections
        .push(("section".into(), 22, 22));
    canvas.compose(&scene, &mut bank);
    assert_eq!(
        pixel(&canvas, 0, 0),
        [103, 107, 117, 255],
        "sprite sections do not change the scene palette"
    );
    assert_eq!(
        pixel(&canvas, 1, 1),
        [43, 47, 57, 255],
        "remapped index uses sprite section then native operation"
    );
    assert_eq!(
        bank.palettes["own"], own,
        "source palettes remain immutable"
    );
    scene.palette_rgba = None;
    scene.palette_overrides.clear();
    canvas.compose(&scene, &mut bank);
    assert_eq!(
        pixel(&canvas, 0, 0),
        [43, 47, 57, 255],
        "section follows base"
    );
    scene.palette_sections.clear();
    canvas.compose(&scene, &mut bank);
    assert_eq!(pixel(&canvas, 0, 0), [13, 17, 27, 255]);

    insert_image(
        &mut bank,
        "no-palette",
        PixelImage {
            width: 2,
            height: 1,
            rgba: [80, 40, 20, 255].repeat(2),
            indices: Some(vec![0, 1]),
        },
    );
    scene.palette = None;
    scene.sprites = vec![SceneSprite {
        resource_id: "no-palette".into(),
        transparent: Transparency::Opaque,
        ..Default::default()
    }];
    canvas.compose(&scene, &mut bank);
    assert_eq!(pixel(&canvas, 0, 0), [80, 40, 20, 255]);
    assert_eq!(
        pixel(&canvas, 1, 0),
        [83, 37, 17, 255],
        "indexed source-RGBA fast path must not bypass the operation"
    );
}

#[test]
fn native_palette_reaches_indexed_fills_text_edges_and_only_once_before_frame_stretch() {
    let mut bank = ImageBank::default();
    bank.glyphs = Some(solid_glyph());
    let mut ascii = vec![0; 128 * 16];
    ascii[b'A' as usize * 16] = 0x80;
    bank.insert("install/font/ascfont.16".into(), ascii);
    bank.palettes.insert("own".into(), [[70, 80, 90, 255]; 256]);
    let mut palette = [[100, 110, 120, 255]; 256];
    palette[0] = [40, 50, 60, 255];
    palette[246] = [10, 20, 30, 255];
    palette[255] = [210, 220, 230, 255];
    let text = |x, y| SceneText {
        text: "A".into(),
        bounds: Rect::new(x, y, 1, 1),
        font: TextFont::Gdi {
            size: 1,
            bold: false,
        },
        line_height: 1,
        ..Default::default()
    };
    let mut scene = SceneFrame {
        palette_rgba: Some(palette.iter().flatten().copied().collect()),
        palette_ops: vec![NativePaletteOp::Toward {
            target: [255, 0, 0],
            steps: 1,
        }],
        fills: vec![
            SceneFill {
                bounds: Rect::new(0, 0, 1, 1),
                palette_index: Some(0),
                ..Default::default()
            },
            SceneFill {
                bounds: Rect::new(1, 0, 1, 1),
                palette: Some("own".into()),
                palette_index: Some(2),
                ..Default::default()
            },
            SceneFill {
                bounds: Rect::new(2, 0, 1, 1),
                color: [70, 80, 90, 255],
                ..Default::default()
            },
        ],
        texts: vec![
            SceneText {
                palette_index: Some(0),
                ..text(0, 5)
            },
            SceneText {
                palette: Some("own".into()),
                palette_index: Some(2),
                ..text(1, 5)
            },
            SceneText {
                color: [70, 80, 90, 255],
                ..text(2, 5)
            },
            SceneText {
                palette_index: Some(0),
                edge_palette: true,
                clip: Some(Rect::new(0, 0, 640, 480)),
                ..text(3, 0)
            },
            SceneText {
                palette_index: Some(0),
                edge_palette: true,
                clip: Some(Rect::new(0, 0, 640, 480)),
                ..text(3, 69)
            },
            SceneText {
                font: TextFont::Ascii,
                bounds: Rect::new(4, 5, 8, 16),
                palette_index: Some(2),
                ..text(4, 5)
            },
        ],
        ..Default::default()
    };
    let mut canvas = PixelCanvas::default();
    canvas.compose(&scene, &mut bank);
    for y in [0, 5] {
        assert_eq!(pixel(&canvas, 0, y), [40, 50, 60, 255]);
        assert_eq!(pixel(&canvas, 1, y), [73, 77, 87, 255]);
        assert_eq!(pixel(&canvas, 2, y), [70, 80, 90, 255]);
    }
    assert_eq!(
        pixel(&canvas, 3, 0),
        [13, 17, 27, 255],
        "edge selects index246 rather than base index0"
    );
    assert_eq!(pixel(&canvas, 3, 69), [213, 217, 227, 255]);
    assert_eq!(
        pixel(&canvas, 4, 5),
        [103, 107, 117, 255],
        "original bitmap-font path"
    );
    scene.transform = Some(FrameTransform {
        source: Rect::new(0, 0, 4, 1),
        destination: Rect::new(20, 20, 8, 2),
    });
    canvas.compose(&scene, &mut bank);
    assert_eq!(pixel(&canvas, 20, 20), [40, 50, 60, 255]);
    assert_eq!(pixel(&canvas, 22, 20), [73, 77, 87, 255]);
    assert_eq!(
        pixel(&canvas, 26, 20),
        [13, 17, 27, 255],
        "stretch must not apply the program again"
    );

    scene.transform = None;
    scene.palette_rgba = None;
    scene.fills = vec![SceneFill {
        bounds: Rect::new(0, 0, 1, 1),
        color: [80, 40, 20, 128],
        palette_index: Some(2),
        ..Default::default()
    }];
    scene.texts = vec![SceneText {
        color: [80, 40, 20, 128],
        palette_index: Some(2),
        ..text(1, 0)
    }];
    canvas.compose(&scene, &mut bank);
    assert_eq!(pixel(&canvas, 0, 0), [42, 19, 9, 255]);
    assert_eq!(
        pixel(&canvas, 1, 0),
        [42, 19, 9, 255],
        "indexed text fallback keeps alpha and provenance"
    );
}

#[test]
fn native_palette_uses_the_summary_destination_remap_including_zero() {
    let mut bank = ImageBank::default();
    insert_image(
        &mut bank,
        "actor",
        PixelImage {
            width: 1,
            height: 71,
            rgba: [150, 0, 0, 255].repeat(71),
            indices: Some(vec![2; 71]),
        },
    );
    insert_image(
        &mut bank,
        "portrait",
        PixelImage {
            width: 1,
            height: 1,
            rgba: vec![0; 4],
            indices: Some(vec![1]),
        },
    );
    let mut original = vec![[0, 0, 0]; 256];
    original[2] = [150, 0, 0];
    let mut palette = [[10, 20, 30, 255]; 256];
    palette[0] = [30, 40, 50, 255];
    let scene = SceneFrame {
        palette_rgba: Some(palette.iter().flatten().copied().collect()),
        palette_ops: vec![NativePaletteOp::Toward {
            target: [255, 0, 0],
            steps: 1,
        }],
        summary: Some(SceneSummary {
            actor_resource: "actor".into(),
            portrait_resource: "portrait".into(),
            actor_y: 0,
            clip: Rect::new(0, 0, 640, 480),
            original_palette: original,
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut canvas = PixelCanvas::default();
    canvas.compose(&scene, &mut bank);
    assert_eq!(
        pixel(&canvas, 110, 0),
        [30, 40, 50, 255],
        "summary remapped index0 remains unchanged"
    );
    assert_eq!(pixel(&canvas, 110, 70), [13, 17, 27, 255]);
}
