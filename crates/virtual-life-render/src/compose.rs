//! The style pass cannot change the arrangement, crop, clock or input region.
use super::*;
use std::sync::LazyLock;
static GLYPHS: LazyLock<HashMap<char, i32>> = LazyLock::new(|| {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../../../assets/catalog/glyphs.json")).unwrap();
    data["characters"]
        .as_str()
        .unwrap()
        .chars()
        .enumerate()
        .map(|(n, c)| (c, n as i32))
        .collect()
});

pub fn compose(f: &RenderFrame, art: &Art) -> Vec<Layer> {
    let mut layers = Vec::with_capacity(f.layers.len());
    let pack = art
        .layouts
        .get(&f.camera.scene)
        .filter(|_| f.style != GraphicsStyle::Original && art.selected != GraphicsStyle::Original);
    for layer in &f.layers {
        let mut d = layer.clone();
        if let Some(layout) = pack {
            if let Some(key) = d.plate(layout)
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
                && d.glyphs.iter().all(|(ch, ..)| GLYPHS.contains_key(ch))
                && let Some(font) = art.images.get("font")
            {
                let size = d.size as i32;
                for &(ch, x, y, advance) in &d.glyphs {
                    if ch.is_whitespace() {
                        continue;
                    }
                    let k = GLYPHS[&ch];
                    let dest = [x + (advance - size) / 2, y, size, size];
                    let clip = viewport::intersection(dest, d.clip);
                    if clip[2] > 0 && clip[3] > 0 {
                        layers.push(Layer {
                            group: d.name.clone(),
                            name: d.name.clone(),
                            clip,
                            color: d.color,
                            source: [k % 100 * 40, k / 100 * 40, 40, 40],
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
        super::layout::arrange(f, layers)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn atlas_cuts_preserve_controls_and_scanline_clipping() {
        let mut f = RenderFrame {
            style: GraphicsStyle::Diorama,
            camera: CameraState::new("options"),
            ..Default::default()
        };
        let image = |w| {
            Arc::new(PixelImage {
                width: w,
                height: w,
                ..Default::default()
            })
        };
        let mut d = Layer::raster(Role::Control("返回".into()), [100, 60, 35, 20], image(64));
        d.asset = "install/bmp/atlas.bmp".into();
        d.source = [1, 21, 35, 20];
        d.clip = [102, 61, 32, 1];
        f.layers.push(d.clone());
        let mut art = Art {
            selected: GraphicsStyle::Diorama,
            ..Default::default()
        };
        art.layouts
            .insert("options".into(), Arc::new(Layout::default()));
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
