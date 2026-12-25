use super::*;
include!("../../../tests/support/reference_sprite.rs");

#[test]
fn mission_paper_scales_with_nearest_neighbour_and_preserves_its_color_key() {
    let image = PixelImage {
        width: 256,
        height: 171,
        rgba: (0..256 * 171)
            .flat_map(|i| [(i % 256) as u8, (i / 256) as u8, 245, 255])
            .collect(),
        indices: Some(
            (0..256 * 171)
                .map(|i| if i == 27 { 1 } else { 2 })
                .collect(),
        ),
    };
    for (width, height, pixel, source) in [
        (28, 18, (0, 0), [0, 0, 245, 255]),
        (28, 18, (3, 0), [0, 0, 0, 0]),
        (112, 72, (2, 2), [4, 4, 245, 255]),
        (140, 90, (4, 8), [7, 15, 245, 255]),
        (256, 171, (3, 2), [3, 2, 245, 255]),
    ] {
        let sprite = SceneSprite {
            width: Some(width),
            height: Some(height),
            transparent: Transparency::Index(1),
            ..Default::default()
        };
        let mut canvas = PixelCanvas::default();
        canvas.sprite(&sprite, &image, None, None, (0, 0));
        let offset = (pixel.1 * WIDTH as usize + pixel.0) * 4;
        assert_eq!(
            canvas.rgba[offset..offset + 4],
            source,
            "{width}x{height} at {pixel:?}"
        );
    }
}

#[test]
fn sprite_sampling_handles_overview_sizes_cropping_and_repeats() {
    let image = PixelImage {
        width: 640,
        height: 480,
        rgba: (0..640 * 480_u32)
            .flat_map(|i| [i as u8, (i / 641) as u8, (i / 256) as u8, 255])
            .collect(),
        indices: None,
    };
    for (repeat, source, width, height) in [
        (true, None, 213, 160),
        (false, Some(Rect::new(1, 2, 639, 478)), 213, 160),
        (false, None, 213, 160),
        (false, None, 127, 95),
        (false, None, 640, 480),
    ] {
        let sp = SceneSprite {
            x: -3,
            y: 2,
            width: Some(width),
            height: Some(height),
            clip: Some(Rect::new(7, 13, 600, 450)),
            source,
            repeat,
            transparent: Transparency::Opaque,
            ..Default::default()
        };
        let mut actual = PixelCanvas::default();
        let mut expected = PixelCanvas::default();
        actual.sprite(&sp, &image, None, None, (0, 0));
        scalar_reference_sprite(&mut expected, &sp, &image, None, None, (0, 0));
        assert!(actual.rgba == expected.rgba);
    }
}

#[test]
fn optimized_blits_match_the_scalar_renderer_for_clipping_palette_and_alpha() {
    let mut palette = [[0, 0, 0, 255]; 256];
    for (index, color) in palette.iter_mut().enumerate() {
        *color = [
            index as u8,
            (index as u8).wrapping_mul(17),
            255 - index as u8,
            if index % 11 == 0 {
                0
            } else if index % 7 == 0 {
                128
            } else {
                255
            },
        ];
    }
    for case in 0..256_u32 {
        let image = PixelImage {
            width: 13,
            height: 12,
            rgba: (0..156_u32)
                .flat_map(|pixel| {
                    [
                        pixel as u8,
                        (pixel * 19) as u8,
                        (pixel * 47) as u8,
                        if case & 128 == 0 {
                            255
                        } else {
                            [0, 65, 128, 254, 255][pixel as usize % 5]
                        },
                    ]
                })
                .collect(),
            indices: (case & 64 != 0)
                .then(|| (0..156_u32).map(|pixel| (pixel * 37) as u8).collect()),
        };
        let sp = SceneSprite {
            x: [-8, 3, 635, -25][case as usize % 4],
            y: [-4, 4, 475, 19][case as usize / 4 % 4],
            width: Some([3, 13, 27, 13][case as usize / 16 % 4]),
            height: Some([2, 12, 23, 12][case as usize / 64 % 4]),
            transparent: match case % 4 {
                0 => Transparency::Opaque,
                1 => Transparency::FirstPixel,
                2 => Transparency::Index(1),
                _ => Transparency::Index(33),
            },
            source: (case % 5 == 0).then(|| Rect::new(-2, 1, 8, 9)),
            frame_count: (case % 5 == 1).then_some(3),
            frame: case % 7,
            clip: (case % 3 == 0).then(|| Rect::new(2, 1, 636, 477)),
            repeat: case & 32 != 0,
            index_map: if case & 8 != 0 {
                vec![[0, 33], [37, 1], [74, 33], [74, 127]]
            } else {
                Vec::new()
            },
            ..Default::default()
        };
        let offset = if case % 2 == 0 { (-3, 2) } else { (1, -1) };
        let colors = (case & 4 != 0).then_some(&palette);
        let scale = (case & 16 != 0).then_some(([12, 180], [0.25, 0.999, 1.2]));
        let mut actual = PixelCanvas::default();
        for pixel in actual.rgba.chunks_exact_mut(4) {
            pixel.copy_from_slice(&[73, 24, 155, 37]);
        }
        let mut expected = PixelCanvas::default();
        expected.rgba.clone_from(&actual.rgba);
        actual.sprite(&sp, &image, colors, scale, offset);
        scalar_reference_sprite(&mut expected, &sp, &image, colors, scale, offset);
        if let Some(index) = actual
            .rgba
            .iter()
            .zip(&expected.rgba)
            .position(|(a, b)| a != b)
        {
            panic!(
                "case {case}, pixel ({}, {}), channel {}: actual {}, expected {}",
                index / 4 % WIDTH as usize,
                index / 4 / WIDTH as usize,
                index % 4,
                actual.rgba[index],
                expected.rgba[index]
            );
        }
    }
}

#[test]
fn reusable_layer_order_keeps_cross_type_ties_and_drops_removed_layers() {
    let mut bank = ImageBank::default();
    bank.decoded.insert(
        "red".into(),
        Decoded::Bitmap(Arc::new(PixelImage {
            width: 2,
            height: 1,
            rgba: vec![255, 0, 0, 255, 255, 0, 0, 255],
            indices: None,
        })),
    );
    let mut scene = SceneFrame {
        sprites: vec![SceneSprite {
            resource_id: "red".into(),
            z: 4,
            transparent: Transparency::Opaque,
            ..Default::default()
        }],
        fills: vec![
            SceneFill {
                bounds: Rect::new(0, 0, 1, 1),
                color: [0, 255, 0, 255],
                z: 4,
                ..Default::default()
            },
            SceneFill {
                bounds: Rect::new(1, 0, 1, 1),
                color: [0, 0, 255, 255],
                z: 4,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut canvas = PixelCanvas::default();
    canvas.compose(&scene, &mut bank);
    assert_eq!(&canvas.rgba[..8], &[0, 255, 0, 255, 0, 0, 255, 255]);
    scene.fills.pop();
    canvas.compose(&scene, &mut bank);
    assert_eq!(&canvas.rgba[..8], &[0, 255, 0, 255, 255, 0, 0, 255]);
    canvas.compose(&SceneFrame::default(), &mut bank);
    assert!(
        canvas
            .rgba
            .chunks_exact(4)
            .all(|pixel| pixel == [0, 0, 0, 255])
    );
}
#[test]
fn bitmap_gdi_remapping_precedes_the_destination_colorkey() {
    let image = PixelImage {
        width: 3,
        height: 1,
        rgba: vec![0; 12],
        indices: Some(vec![1, 2, 3]),
    };
    let mut palette = [[0, 0, 0, 255]; 256];
    palette[5] = [100, 200, 50, 255];
    palette[1] = [70, 80, 90, 255];
    let mut sp = SceneSprite {
        transparent: Transparency::Index(1),
        index_map: vec![[1, 5], [2, 1], [3, 5]],
        ..Default::default()
    };
    let mut canvas = PixelCanvas::default();
    canvas.sprite(&sp, &image, Some(&palette), None, (0, 0));
    assert_eq!(
        &canvas.rgba[..12],
        &[100, 200, 50, 255, 0, 0, 0, 0, 100, 200, 50, 255]
    );
    sp.transparent = Transparency::FirstPixel;
    let mut canvas = PixelCanvas::default();
    canvas.sprite(&sp, &image, Some(&palette), None, (0, 0));
    assert_eq!(
        &canvas.rgba[..12],
        &[0, 0, 0, 0, 70, 80, 90, 255, 0, 0, 0, 0]
    );
}
#[test]
fn pcx_palette_keeps_entries_not_used_by_the_background_pixels() {
    let mut bytes = vec![0u8; 128];
    bytes[0] = 10;
    bytes[2] = 1;
    bytes[3] = 8;
    bytes[65] = 1;
    bytes[66] = 2;
    bytes.extend_from_slice(&[1, 0, 12]);
    let mut colors = vec![0; 768];
    colors[3..6].copy_from_slice(&[12, 34, 56]);
    colors[9..12].copy_from_slice(&[91, 82, 73]);
    bytes.extend(colors);
    let mut bank = ImageBank::default();
    bank.insert("pcx".into(), bytes);
    assert_eq!(bank.palette("pcx").unwrap()[3], [91, 82, 73, 255]);
}
#[test]
fn flic_animation_counts_do_not_crop_an_already_decoded_frame() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let manifest: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("framework/data/manifest.json")).unwrap(),
    )
    .unwrap();
    let id = "install/ani/oka6.flc";
    let hash = &manifest["resources"][id]["sha256"];
    let object = manifest["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["sha256"] == *hash)
        .unwrap();
    let mut bank = ImageBank::default();
    bank.insert(
        id.into(),
        std::fs::read(
            root.join("graphics-2d")
                .join(object["path"].as_str().unwrap()),
        )
        .unwrap(),
    );
    let decoded = bank.image(id, 2).unwrap();
    let scene = SceneFrame {
        sprites: vec![SceneSprite {
            resource_id: id.into(),
            width: Some(decoded.width),
            height: Some(decoded.height),
            frame: 2,
            frame_count: Some(5),
            transparent: Transparency::Opaque,
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut canvas = PixelCanvas::default();
    canvas.compose(&scene, &mut bank);
    for y in 0..decoded.height as usize {
        assert_eq!(
            &canvas.rgba
                [y * WIDTH as usize * 4..y * WIDTH as usize * 4 + decoded.width as usize * 4],
            &decoded.rgba[y * decoded.width as usize * 4..(y + 1) * decoded.width as usize * 4]
        );
    }
}

#[test]
fn animation_first_frame_key_survives_seeking_and_asset_replacement() {
    fn animation(first_pixels: [u8; 2]) -> Vec<u8> {
        let mut bytes = vec![0u8; 128];
        bytes[..4].copy_from_slice(&176u32.to_le_bytes());
        bytes[4..6].copy_from_slice(&0xaf12u16.to_le_bytes());
        bytes[6..8].copy_from_slice(&2u16.to_le_bytes());
        bytes[8..10].copy_from_slice(&2u16.to_le_bytes());
        bytes[10..12].copy_from_slice(&1u16.to_le_bytes());
        for indices in [first_pixels, [6, 1]] {
            bytes.extend_from_slice(&24u32.to_le_bytes());
            bytes.extend_from_slice(&0xf1fau16.to_le_bytes());
            bytes.extend_from_slice(&1u16.to_le_bytes());
            bytes.extend_from_slice(&[0; 8]);
            bytes.extend_from_slice(&8u32.to_le_bytes());
            bytes.extend_from_slice(&16u16.to_le_bytes());
            bytes.extend_from_slice(&indices);
        }
        bytes
    }

    let mut bank = ImageBank::default();
    bank.insert("animation".into(), animation([1, 6]));
    let mut scene = SceneFrame {
        palette_rgba: Some(vec![0; 1024]),
        ..Default::default()
    };
    let palette = scene.palette_rgba.as_mut().unwrap();
    palette[4..8].copy_from_slice(&[124, 0, 0, 255]);
    palette[24..28].copy_from_slice(&[0, 132, 0, 255]);
    scene.sprites.push(SceneSprite {
        resource_id: "animation".into(),
        frame: 1,
        transparent: Transparency::FirstFramePixel,
        ..Default::default()
    });
    let mut canvas = PixelCanvas::default();
    canvas.compose(&scene, &mut bank);
    assert_eq!(&canvas.rgba[..8], &[0, 132, 0, 255, 0, 0, 0, 255]);

    scene.sprites[0].frame = 0;
    canvas.compose(&scene, &mut bank);
    assert_eq!(&canvas.rgba[..8], &[0, 0, 0, 255, 0, 132, 0, 255]);

    bank.insert("animation".into(), animation([6, 1]));
    scene.sprites[0].frame = 1;
    canvas.compose(&scene, &mut bank);
    assert_eq!(&canvas.rgba[..8], &[0, 0, 0, 255, 124, 0, 0, 255]);
}
#[test]
fn transparency_palette_and_integer_scale_are_exact() {
    let image = PixelImage {
        width: 2,
        height: 1,
        rgba: vec![255, 0, 0, 255, 0, 0, 255, 255],
        indices: Some(vec![1, 2]),
    };
    let mut canvas = PixelCanvas::default();
    let mut palette = [[0, 0, 0, 255]; 256];
    palette[2] = [101, 51, 255, 255];
    let sp = SceneSprite {
        transparent: Transparency::Index(1),
        ..Default::default()
    };
    canvas.sprite(
        &sp,
        &image,
        Some(&palette),
        Some(([2, 2], [0.5, 0.5, 0.5])),
        (0, 0),
    );
    assert_eq!(&canvas.rgba[0..4], &[0, 0, 0, 0]);
    assert_eq!(&canvas.rgba[4..8], &[50, 25, 127, 255]);
}

#[test]
fn n1_palette_effects_use_integer_channels_and_leave_other_indices_unchanged() {
    let mut bank = ImageBank::default();
    let mut palette = [[0, 0, 0, 255]; 256];
    palette[22] = [120, 60, 0, 255];
    palette[100] = [1, 2, 3, 255];
    bank.palettes.insert("effect".into(), palette);
    bank.decoded.insert(
        "effect".into(),
        Decoded::Bitmap(Arc::new(PixelImage {
            width: 2,
            height: 1,
            rgba: vec![120, 60, 0, 255, 1, 2, 3, 255],
            indices: Some(vec![22, 100]),
        })),
    );
    for (effect, expected) in [
        (
            PaletteEffect {
                grayscale: true,
                subtract: 0,
                ceiling: 255,
            },
            [60, 60, 60, 255],
        ),
        (
            PaletteEffect {
                grayscale: false,
                subtract: 6,
                ceiling: 255,
            },
            [114, 54, 1, 255],
        ),
        (
            PaletteEffect {
                grayscale: false,
                subtract: 0,
                ceiling: 12,
            },
            [12, 12, 0, 255],
        ),
    ] {
        let frame = SceneFrame {
            sprites: vec![SceneSprite {
                resource_id: "effect".into(),
                transparent: Transparency::Opaque,
                palette_effect: Some(effect),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut canvas = PixelCanvas::default();
        canvas.compose(&frame, &mut bank);
        assert_eq!(&canvas.rgba[..4], &expected);
        assert_eq!(&canvas.rgba[4..8], &[1, 2, 3, 255]);
    }
}
#[test]
fn projected_layers_keep_keyed_holes_clipping_and_pixel_order() {
    let image = PixelImage {
        width: 3,
        height: 1,
        rgba: vec![1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255],
        indices: Some(vec![0, 1, 2]),
    };
    let mut canvas = PixelCanvas {
        style: GraphicsStyle::Hd,
        ..Default::default()
    };
    let scene = SceneFrame::default();
    canvas.compose(&scene, &mut ImageBank::default());
    let opaque = SceneSprite {
        transparent: Transparency::Opaque,
        ..Default::default()
    };
    canvas.sprite(&opaque, &image, None, None, (0, 0));
    canvas.sprite(&SceneSprite::default(), &image, None, None, (-1, 0));
    let draws = &canvas.frame.layers;
    assert_eq!(draws[1].destination[0], -1);
    assert_eq!(draws[1].clip, [0, 0, 2, 1]);
    assert_eq!(draws[1].key, Some(1));
    assert_eq!(draws[1].image.as_ref().unwrap().indices, image.indices);
    assert_eq!(&canvas.rgba[..8], &[1, 2, 3, 255, 7, 8, 9, 255]);
    canvas.style = GraphicsStyle::Original;
    canvas.compose(&scene, &mut ImageBank::default());
    assert!(canvas.frame.layers.is_empty());
}

#[test]
fn source_strip_clip_and_repeat_preserve_original_pixels() {
    let image = PixelImage {
        width: 2,
        height: 2,
        rgba: vec![10, 0, 0, 255, 20, 0, 0, 255, 30, 0, 0, 255, 40, 0, 0, 255],
        indices: None,
    };
    let mut canvas = PixelCanvas::default();
    let sp = SceneSprite {
        width: Some(5),
        height: Some(1),
        frame_count: Some(2),
        frame: 1,
        repeat: true,
        clip: Some(Rect::new(1, 0, 3, 1)),
        ..Default::default()
    };
    canvas.sprite(&sp, &image, None, None, (0, 0));
    assert_eq!(
        (0..5).map(|x| canvas.rgba[x * 4]).collect::<Vec<_>>(),
        [0, 40, 30, 40, 0]
    );
}

#[test]
fn whole_frame_crop_scales_final_fill_layers_and_blackens_zero_source() {
    let mut bank = ImageBank::default();
    let mut canvas = PixelCanvas::default();
    let mut scene = SceneFrame::default();
    scene.fills.push(SceneFill {
        bounds: Rect::new(320, 240, 160, 120),
        color: [9, 19, 29, 255],
        ..Default::default()
    });
    scene.transform = Some(FrameTransform {
        source: Rect::new(320, 240, 320, 240),
        destination: Rect::new(0, 0, 640, 480),
    });
    canvas.compose(&scene, &mut bank);
    let at = |x: usize, y: usize| &canvas.rgba[(y * 640 + x) * 4..(y * 640 + x) * 4 + 4];
    assert_eq!(at(0, 0), [9, 19, 29, 255]);
    assert_eq!(at(319, 239), [9, 19, 29, 255]);
    assert_eq!(at(320, 240), [0, 0, 0, 255]);
    scene.transform.as_mut().unwrap().source = Rect::new(320, 240, 0, 0);
    canvas.compose(&scene, &mut bank);
    assert!(canvas.rgba.chunks_exact(4).all(|p| p == [0, 0, 0, 255]));
}
