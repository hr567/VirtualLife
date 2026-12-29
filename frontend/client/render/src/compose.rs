//! The style pass cannot change the arrangement, crop, clock or input region.
use super::*;
use std::sync::LazyLock;
static GLYPHS: LazyLock<HashMap<char, Box2>> = LazyLock::new(|| {
    let data: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../framework/data/catalog/glyphs.json"
    ))
    .unwrap();
    data["characters"]
        .as_str()
        .unwrap()
        .chars()
        .enumerate()
        .map(|(n, c)| {
            let x = n as i32 % 100 * 40;
            let y = n as i32 / 100 * 40;
            // The disc's Chinese outlines occupy rows 6..34 in each cell.
            // Trim the common padding so the ink fits the original square
            // character box. Keep the baseline and descenders of Latin text.
            let source = if ('一'..='\u{9fff}').contains(&c) {
                [x, y + 6, 40, 28]
            } else {
                [x, y, 40, 40]
            };
            (c, source)
        })
        .collect()
});

// Some characters in the bitmap catalogue have no outline on the disc.
// In that case retain the complete native text layer, including its spacing.
fn has_outline(font: &PixelImage, ch: char) -> bool {
    let Some(&[x, y, w, h]) = GLYPHS.get(&ch) else {
        return false;
    };
    let Some(mask) = &font.indices else {
        return false;
    };
    (y..y + h).any(|row| {
        let start = row as usize * font.width as usize + x as usize;
        mask.get(start..start + w as usize)
            .is_some_and(|pixels| pixels.iter().any(|&v| v != 0))
    })
}

pub fn compose(f: &RenderFrame, art: &Art) -> Vec<Layer> {
    let mut layers = Vec::with_capacity(f.layers.len());
    let enhanced = f.style != GraphicsStyle::Original && f.style == art.selected;
    let layout = art.layouts.get(&f.camera.scene);
    let font = art.images.get("font");
    for layer in &f.layers {
        let mut d = layer.clone();
        if enhanced {
            if f.style == GraphicsStyle::Diorama
                && let Some(layout) = layout
                && let Some(key) = d.plate(layout)
                && let Some(image) = art.images.get(&key)
                && d.image.as_ref().is_some_and(|src| {
                    src.width * 2 == image.width && src.height * 2 == image.height
                })
            {
                d.source = d.source.map(|n| 2 * n);
                d.image = Some(image.clone());
                d.palette = None;
                d.mapping = None;
                d.refined = true;
            } else if d.role == Role::Text
                && !d.glyphs.is_empty()
                && let Some(font) = font
                && d.glyphs
                    .iter()
                    .all(|&(ch, ..)| ch.is_whitespace() || has_outline(font, ch))
            {
                let size = d.size as i32;
                for &(ch, x, y, advance) in &d.glyphs {
                    if ch.is_whitespace() {
                        continue;
                    }
                    // Wide Latin outlines would overlap the next half-width
                    // character (for example HP or 50%). Digits already have
                    // half-width ink centred in their square atlas cells.
                    let width = if ch.is_ascii_alphabetic() || ch == '%' {
                        advance.min(size)
                    } else {
                        size
                    };
                    let dest = [x + (advance - width) / 2, y, width, size];
                    let clip = viewport::intersection(dest, d.clip);
                    if clip[2] > 0 && clip[3] > 0 {
                        layers.push(Layer {
                            group: d.name.clone(),
                            name: d.name.clone(),
                            clip,
                            color: d.color,
                            source: GLYPHS[&ch],
                            ..Layer::raster(Role::Glyph, dest, font.clone())
                        });
                    }
                }
                continue;
            }
        }
        layers.push(d);
    }
    if f.camera.view.page == viewport::Page::Reference {
        layers
    } else {
        super::layout::arrange(f, layers, art.selected)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enhanced_controls_keep_the_selected_frame_palette_and_clip() {
        let image = Arc::new(PixelImage {
            width: 155,
            height: 75,
            ..Default::default()
        });
        let mut button = Layer::raster(
            Role::Control("开始新游戏".into()),
            [237, 143, 155, 25],
            image.clone(),
        );
        button.asset = "install/bmp/pm0202.bmp".into();
        button.name = "menu-0".into();
        button.palette = Some(Arc::new([[67, 32, 20, 255]; 256]));
        button.mapping = Some(Arc::new(std::array::from_fn(|i| 255 - i as u8)));
        button.clip = [239, 145, 151, 20];
        let mut f = RenderFrame {
            camera: CameraState::new("menu"),
            ..Default::default()
        };
        f.camera.view = viewport::View::new(viewport::Page::Menu, (1100., 820.), [0.; 4]);
        let mut art = Art::default();
        art.layouts
            .insert("menu".into(), Arc::new(Layout::default()));
        art.images.insert("font".into(), image.clone());
        art.images.insert(
            format!("art/{}", button.asset),
            Arc::new(PixelImage {
                width: 310,
                height: 150,
                ..Default::default()
            }),
        );
        for frame in 0..3 {
            button.frame = frame;
            button.source = [0, frame as i32 * 25, 155, 25];
            f.layers = vec![button.clone()];
            f.style = GraphicsStyle::Original;
            art.selected = f.style;
            let original = compose(&f, &art);
            for style in [GraphicsStyle::Hd, GraphicsStyle::Diorama] {
                f.style = style;
                art.selected = style;
                let actual = compose(&f, &art);
                assert_eq!(actual.len(), original.len());
                for (d, reference) in actual.iter().zip(&original) {
                    assert_eq!(d.role, reference.role);
                    assert_eq!(d.color, reference.color);
                    assert_eq!(d.frame, reference.frame);
                    assert_eq!(d.source, reference.source);
                    assert_eq!(d.destination, reference.destination);
                    assert_eq!(d.clip, reference.clip);
                    assert_eq!(d.palette, reference.palette);
                    assert_eq!(d.mapping, reference.mapping);
                }
                let draw = actual.iter().find(|d| d.name == "menu-0").unwrap();
                assert!(Arc::ptr_eq(draw.image.as_ref().unwrap(), &image));
            }
        }
    }

    #[test]
    fn enhanced_glyphs_keep_the_text_ink_and_clip_without_a_stage() {
        let mut text = Layer::fill([10, 20, 12, 16], [215, 15, 34, 255]);
        text.role = Role::Text;
        text.size = 16;
        text.glyphs.push(('人', 10, 20, 16));
        let mut f = RenderFrame {
            layers: vec![text.clone()],
            ..Default::default()
        };
        let mut art = Art::default();
        let [x, y, ..] = GLYPHS[&'人'];
        let mut mask = vec![0; 4000 * (y + 1) as usize];
        mask[(y * 4000 + x) as usize] = 255;
        art.images.insert(
            "font".into(),
            Arc::new(PixelImage {
                width: 4000,
                height: (y + 1) as u32,
                indices: Some(mask),
                ..Default::default()
            }),
        );
        for style in [GraphicsStyle::Hd, GraphicsStyle::Diorama] {
            f.style = style;
            art.selected = style;
            f.layers[0].glyphs[0].0 = '人';
            let layers = compose(&f, &art);
            assert_eq!(layers.len(), 1);
            assert_eq!(layers[0].role, Role::Glyph);
            assert_eq!(layers[0].source, [x, y, 40, 28]);
            assert_eq!(layers[0].color, text.color);
            assert_eq!(layers[0].clip, text.clip);
            f.layers[0].glyphs[0].0 = '一';
            assert_eq!(compose(&f, &art)[0].role, Role::Text);
        }
    }

    #[test]
    fn item_description_keeps_half_width_letters_in_their_own_cells() {
        let mut text = Layer::fill([0, 0, 40, 16], [255; 4]);
        text.role = Role::Text;
        text.size = 16;
        text.glyphs = "HP50%"
            .chars()
            .enumerate()
            .map(|(i, c)| (c, i as i32 * 8, 0, 8))
            .collect();
        let mut f = RenderFrame {
            layers: vec![text],
            ..Default::default()
        };
        let mut art = Art::default();
        art.images.insert(
            "font".into(),
            Arc::new(PixelImage {
                width: 4000,
                height: 40,
                indices: Some(vec![255; 4000 * 40]),
                ..Default::default()
            }),
        );
        for style in [GraphicsStyle::Hd, GraphicsStyle::Diorama] {
            f.style = style;
            art.selected = style;
            let layers = compose(&f, &art);
            assert_eq!(layers.len(), 5);
            assert_eq!(layers[0].destination, [0, 0, 8, 16]);
            assert_eq!(layers[1].destination, [8, 0, 8, 16]);
            assert_eq!(layers[4].destination, [32, 0, 8, 16]);
        }
    }

    #[test]
    fn scene_plates_preserve_scanline_clipping() {
        let mut f = RenderFrame {
            style: GraphicsStyle::Diorama,
            camera: CameraState::new("event/bg228.bmp"),
            ..Default::default()
        };
        let image = |w| {
            Arc::new(PixelImage {
                width: w,
                height: w,
                ..Default::default()
            })
        };
        let mut d = Layer::raster(Role::Event, [100, 60, 35, 20], image(64));
        d.asset = "install/bmp/atlas.bmp".into();
        d.source = [1, 21, 35, 20];
        d.clip = [102, 61, 32, 1];
        f.layers.push(d.clone());
        let mut art = Art {
            selected: GraphicsStyle::Diorama,
            ..Default::default()
        };
        art.layouts
            .insert(f.camera.scene.clone(), Arc::new(Layout::default()));
        art.images.insert(format!("art/{}", d.asset), image(128));
        let result = &compose(&f, &art)[0];
        assert_eq!(result.destination, d.destination);
        assert_eq!(result.clip, d.clip);
        assert_eq!(result.role, d.role);
        assert_eq!(result.source, [2, 42, 70, 40]);
        f.layers[0].live_palette = true;
        assert!(!compose(&f, &art)[0].refined);
        f.layers[0].live_palette = false;
        f.style = GraphicsStyle::Original;
        assert!(!compose(&f, &art)[0].refined);
    }
}
