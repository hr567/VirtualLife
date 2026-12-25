//! The style pass cannot change the arrangement, crop, clock or input region.
use super::*;
use std::sync::LazyLock;
static GLYPHS: LazyLock<HashMap<char, i32>> = LazyLock::new(|| {
    let data: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../framework/data/catalog/glyphs.json"
    ))
    .unwrap();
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
    let hd = art.selected == GraphicsStyle::Hd && f.style != GraphicsStyle::Original;
    let empty = Arc::new(Layout::default());
    let pack = art
        .layouts
        .get(&f.camera.scene)
        .or_else(|| hd.then_some(&empty))
        .filter(|_| f.style != GraphicsStyle::Original && art.selected != GraphicsStyle::Original);
    for layer in &f.layers {
        let mut d = layer.clone();
        if let Some(layout) = pack {
            if !hd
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
    let mut output = if f.camera.view.page == viewport::Page::Reference {
        layers
    } else {
        super::layout::arrange(f, layers, art.selected)
    };
    if (hd || art.selected == GraphicsStyle::Diorama && f.style == art.selected)
        && let Some(font) = art.images.get("font")
    {
        match f.camera.view.page {
            viewport::Page::Menu => menu(&mut output, &f.camera.view, font, hd),
            viewport::Page::Map => status(&mut output, &f.camera.view, font),
            _ => {}
        }
        if hd {
            city(&mut output, f, art, font);
        }
    }
    output
}

fn caption(out: &mut Vec<Layer>, font: &Arc<PixelImage>, text: &str, rect: Box2, size: i32) {
    let [x, y, w, h] = rect;
    let left = x + (w - text.chars().count() as i32 * size) / 2;
    for (i, ch) in text.chars().enumerate() {
        let Some(&k) = GLYPHS.get(&ch) else { continue };
        let dst = [left + i as i32 * size, y + (h - size) / 2, size, size];
        out.push(Layer {
            source: [k % 100 * 40, k / 100 * 40, 40, 40],
            color: [255, 239, 193, 255],
            ..Layer::raster(Role::Glyph, dst, font.clone())
        });
    }
}

// The indexed faces use a different numbering system from CharAni. In
// particular school/child portraits are not jobs 01–04.
#[cfg(feature = "gpu")]
fn status_portrait(path: &str) -> Option<Box2> {
    let file = path.rsplit('/').next()?.strip_prefix('u')?;
    let sex = file.get(..1)?;
    if !matches!(sex, "m" | "w") {
        return None;
    }
    let job = match file.get(1..4)? {
        "f01" => "27",
        "f02" => "28",
        "f03" => "29",
        "f04" => "26",
        role => role.strip_prefix('2')?,
    };
    virtual_life_2dhd::portrait(&format!("{sex}{job}"))
}

fn profile_widget(out: &mut Vec<Layer>, font: &Arc<PixelImage>, l: &Layer) -> bool {
    let [x, y, w, h] = l.destination;
    let id = l.name.as_str();
    let mut frame = l.frame;
    let mut area = l.destination;
    let panel = |rect, frame| Layer {
        role: Role::Panel,
        frame,
        ..Layer::fill(rect, [17, 37, 58, 255])
    };
    let text = match id {
        "profile-zodiac" => {
            // pm04k01..12 follows the disc's sprite order, not the calendar.
            let signs = [
                "射手座",
                "双子座",
                "水瓶座",
                "天蝎座",
                "白羊座",
                "处女座",
                "天秤座",
                "双鱼座",
                "巨蟹座",
                "金牛座",
                "狮子座",
                "摩羯座",
            ];
            let Some(index) = l
                .asset
                .rsplit_once("pm04k")
                .and_then(|(_, s)| s.get(..2)?.parse::<usize>().ok())
                .and_then(|i| i.checked_sub(1))
                .filter(|&i| i < 12)
            else {
                return false;
            };
            let stars: [[(i32, i32); 6]; 12] = [
                [(2, 5), (6, 6), (9, 3), (11, 5), (10, 8), (14, 6)],
                [(3, 8), (6, 5), (5, 2), (9, 3), (10, 6), (13, 8)],
                [(2, 3), (5, 5), (7, 3), (9, 6), (12, 5), (13, 8)],
                [(2, 6), (4, 8), (7, 7), (9, 4), (11, 3), (14, 4)],
                [(2, 7), (5, 5), (9, 4), (12, 4), (13, 6), (13, 7)],
                [(2, 3), (5, 6), (7, 4), (10, 6), (11, 8), (14, 5)],
                [(3, 8), (4, 5), (8, 2), (12, 5), (13, 8), (4, 5)],
                [(2, 4), (4, 3), (5, 5), (9, 8), (12, 3), (13, 5)],
                [(3, 8), (8, 5), (8, 3), (7, 2), (8, 5), (13, 7)],
                [(2, 4), (6, 5), (9, 7), (11, 4), (14, 2), (10, 6)],
                [(2, 7), (5, 4), (9, 6), (11, 3), (13, 3), (14, 5)],
                [(2, 3), (6, 5), (11, 3), (13, 2), (10, 7), (2, 3)],
            ];
            out.push(panel(area, 0));
            let points = stars[index].map(|(u, v)| (x + w * u / 16, y + h * v / 14));
            for line in points.windows(2) {
                let (a, b) = line[0];
                let (u, v) = (line[1].0 - a, line[1].1 - b);
                let steps = (u.abs().max(v.abs()) / 3).max(1);
                for k in 1..steps {
                    out.push(Layer::fill(
                        [a + u * k / steps, b + v * k / steps, 2, 2],
                        [102, 166, 188, 255],
                    ));
                }
            }
            for (i, (u, v)) in points.into_iter().enumerate() {
                let r = if i == 2 { 3 } else { 2 };
                out.push(Layer::fill(
                    [u - r, v - r, 2 * r + 1, 2 * r + 1],
                    [255, 207, 126, 255],
                ));
            }
            caption(
                out,
                font,
                signs[index],
                [x, y + h * 2 / 3, w, h / 3],
                (h / 5).clamp(9, 24),
            );
            return true;
        }
        "profile-blood" => match l.asset.rsplit('/').next() {
            Some("pm04k13.bmp") => "A",
            Some("pm04k14.bmp") => "AB",
            Some("pm04k15.bmp") => "B",
            Some("pm04k16.bmp") => "O",
            _ => return false,
        },
        "profile-male" => "男",
        "profile-female" => "女",
        "profile-name" => "姓名",
        "profile-confirm-0" | "profile-confirm-1" | "profile-cancel-0" | "profile-cancel-1" => {
            frame = if id.ends_with("-1") { 1 } else { 0 };
            area = [x + 1, y + h / 5, w - 2, h * 3 / 5];
            if id.starts_with("profile-confirm") {
                "确定"
            } else {
                "返回"
            }
        }
        "profile-month-next"
        | "profile-month-previous"
        | "profile-day-next"
        | "profile-day-previous"
        | "profile-blood-next"
        | "profile-blood-previous" => {
            out.push(panel(area, frame));
            let step = (w.min(h) / 9).max(1);
            let sign = if id.ends_with("-next") { 1 } else { -1 };
            for j in -2i32..=2 {
                let (u, v) = if id.starts_with("profile-blood") {
                    (sign * (1 - j.abs()), j)
                } else {
                    (j, sign * (j.abs() - 1))
                };
                out.push(Layer::fill(
                    [
                        x + w / 2 + u * step - step / 2,
                        y + h / 2 + v * step - step / 2,
                        step + 1,
                        step + 1,
                    ],
                    [242, 205, 139, 255],
                ));
            }
            return true;
        }
        _ => return false,
    };
    out.push(panel(area, frame));
    caption(
        out,
        font,
        text,
        area,
        (area[3] * 3 / 5)
            .min((w - 3) / text.chars().count() as i32)
            .clamp(8, 40),
    );
    true
}

fn city(out: &mut Vec<Layer>, f: &RenderFrame, art: &Art, font: &Arc<PixelImage>) {
    let original = std::mem::take(out);
    let view = &f.camera.view;
    let shot = art.layouts.get(&f.camera.scene).and_then(|l| l.hd.as_ref());
    for mut l in original {
        let id = l.name.as_str();
        let [x, y, w, h] = l.destination;
        if view.page == viewport::Page::Profile && profile_widget(out, font, &l) {
            continue;
        }
        if view.page == viewport::Page::Battle {
            // The original front panel is a second copy of the dotted card
            // rail, submitted after actors. Keep the actor occlusion order.
            match id {
                "battle-panel-5" => continue,
                "battle-front-panel-5" => {
                    out.push(Layer {
                        role: Role::Panel,
                        ..Layer::fill(l.destination, [11, 27, 53, 250])
                    });
                    continue;
                }
                "battle-panel-0" | "battle-panel-1" => {
                    out.push(Layer::fill(l.destination, [18, 39, 57, 245]));
                    continue;
                }
                "battle-panel-2" | "battle-panel-3" => {
                    out.push(Layer::fill(l.destination, [238, 176, 85, 255]));
                    continue;
                }
                "battle-panel-4" => {
                    let timer = view.parts[0].project([286, 15, 68, 50]);
                    out.push(Layer {
                        role: Role::Panel,
                        ..Layer::fill(timer, [15, 31, 55, 255])
                    });
                    caption(out, font, "时间", l.destination, h);
                    continue;
                }
                _ if id.starts_with("hp-full-") || id.ends_with("-cooldown") => {
                    let col = if id.ends_with("-cooldown") {
                        [17, 35, 57, 255]
                    } else {
                        [76, 208, 184, 255]
                    };
                    out.push(Layer::fill(l.destination, col));
                    continue;
                }
                "battle-enemy-name" if l.role == Role::Glyph => l.color = [36, 22, 32, 255],
                _ => {}
            }
        }
        // The length heading and volume legend on the disc are baked into
        // the mixer face. Rebuild them in the same source coordinate system.
        if id == "main-options-background" {
            let rect = view.base.project([153, 88, 332, 318]);
            out.push(l);
            // Hide the disc's printed headings under the translucent panel.
            out.push(Layer::fill(view.base.dst, [8, 20, 37, 255]));
            out.push(Layer {
                role: Role::Panel,
                ..Layer::fill(rect, [13, 30, 54, 255])
            });
            for (s, b) in [
                ("游戏长度", [183, 117, 115, 25]),
                ("音量调节", [183, 249, 115, 25]),
                ("低", [213, 310, 25, 27]),
                ("高", [411, 310, 25, 27]),
            ] {
                let dst = view.base.project(b);
                caption(out, font, s, dst, dst[3] * 4 / 5);
            }
            continue;
        }
        if let Some(n) = id.strip_prefix("length-")
            && n.chars().all(|d| d.is_ascii_digit())
        {
            let [_, top, _, height] = view.base.project([0, 169, 1, 19]);
            let slot = [x + 1, top, (w - 2).max(1), height];
            out.push(Layer {
                role: Role::Panel,
                frame: l.frame,
                ..Layer::fill(slot, [17, 38, 63, 255])
            });
            caption(out, font, n, slot, (height * 3 / 4).min((w - 3) / 3));
            continue;
        }
        if matches!(id, "main-options-back" | "options-back") {
            let rect = [x, y + h / 5, w, h * 3 / 5];
            out.push(Layer {
                role: Role::Panel,
                frame: l.frame,
                ..Layer::fill(rect, [16, 34, 56, 255])
            });
            caption(out, font, "返回", rect, (w / 3).min(h / 3));
            continue;
        }
        if matches!(id, "volume-track" | "main-volume-track") {
            out.push(Layer::fill([x, y + h / 2 - 2, w, 4], [107, 171, 187, 255]));
            continue;
        }
        if matches!(id, "volume-thumb" | "main-volume-thumb") {
            out.push(Layer::fill(l.destination, [247, 193, 103, 255]));
            out.push(Layer::fill(
                [x + w / 2, y + 2, 1, (h - 4).max(1)],
                [65, 46, 36, 255],
            ));
            continue;
        }
        if l.role == Role::Glyph && l.color[0] > 180 && l.color[1] > 180 {
            l.color = [255, 242, 212, 255];
        }
        if matches!(
            id,
            "pm06a010" | "pm06a012" | "hud-faceback" | "event-talk" | "hp-frame" | "hp-bar"
        ) {
            l.color = if id == "hp-bar" {
                [80, 207, 182, 255]
            } else {
                [15, 31, 55, 250]
            };
            l.role = if id.starts_with("hp-") {
                Role::Fill
            } else {
                Role::Panel
            };
            l.image = None;
        }
        if let Role::Control(label) = &l.role
            && ((id.starts_with("hud-") && id.len() == 5)
                || id
                    .strip_prefix("options-")
                    .is_some_and(|s| s.parse::<u32>().is_ok())
                || matches!(id, "exit-yes" | "exit-no"))
            && label.chars().all(|ch| GLYPHS.contains_key(&ch))
        {
            let panel = Layer {
                role: Role::Panel,
                frame: l.frame,
                ..Layer::fill(l.destination, [18, 43, 65, 255])
            };
            out.push(panel);
            caption(
                out,
                font,
                label,
                l.destination,
                ((w - 6) / (label.chars().count() as i32).max(1))
                    .min(h / 2)
                    .clamp(7, 18),
            );
            continue;
        }
        #[cfg(feature = "gpu")]
        if matches!(id, "portrait" | "parameters-portrait")
            && let Some(src) = status_portrait(&l.asset).or_else(|| {
                f.layers
                    .iter()
                    .find(|l| l.name == "map-player")
                    .and_then(Layer::actor)
                    .and_then(virtual_life_2dhd::portrait)
            })
            && let Some(sheet) = art.images.get("art/hd2d/pixels")
        {
            out.push(Layer {
                role: Role::Panel,
                ..Layer::fill([x - 1, y - 1, w + 2, h + 2], [15, 31, 55, 255])
            });
            l = Layer {
                source: src,
                name: "pixel-portrait".into(),
                ..Layer::raster(Role::Sprite, l.destination, sheet.clone())
            };
        }
        if l.role == Role::Summary {
            let rect = if view.portrait() {
                view.parts[0].dst
            } else {
                [x + w * 46 / 100, y, w * 54 / 100, h]
            };
            let [left, top, bw, bh] = rect;
            out.push(l);
            let banner = [
                left + bw / 6,
                top + bh * 81 / 100,
                bw * 2 / 3,
                (bh / 10).max(20),
            ];
            out.push(Layer {
                role: Role::Panel,
                ..Layer::fill(banner, [15, 31, 55, 240])
            });
            if let Some(cue) = shot {
                caption(
                    out,
                    font,
                    &cue.title,
                    banner,
                    (banner[3] * 2 / 3).min(banner[2] / 6),
                );
            }
            if !view.portrait() {
                out.push(Layer::fill([x, y, w * 46 / 100, h], [6, 16, 32, 229]));
            }
            continue;
        }
        out.push(l);
    }
}

fn status(out: &mut Vec<Layer>, v: &viewport::View, font: &Arc<PixelImage>) {
    let Some(at) = out.iter().rposition(|l| l.name == "pm06a010") else {
        return;
    };
    let mut text = Vec::new();
    for (x, label) in [
        (6, "金钱"),
        (114, "生命"),
        (274, "智力"),
        (366, "道德"),
        (458, "魅力"),
        (550, "体能"),
    ] {
        let area = v.parts[usize::from(v.portrait() && x >= 270)];
        for (i, ch) in label.chars().enumerate() {
            let Some(&k) = GLYPHS.get(&ch) else {
                continue;
            };
            let dest = area.project([x + i as i32 * 14, 5, 14, 14]);
            text.push(Layer {
                color: [255, 229, 143, 255],
                source: [k % 100 * 40, k / 100 * 40, 40, 40],
                ..Layer::raster(Role::Glyph, dest, font.clone())
            });
        }
    }
    out.splice(at + 1..at + 1, text);
}

// Reuse the verified glyph atlas on top of the 3D menu. The native press
// states and control rectangles remain the only source of interaction.
fn menu(out: &mut Vec<Layer>, v: &viewport::View, font: &Arc<PixelImage>, hd: bool) {
    let mut labels = Vec::new();
    let [x, y, w, _] = v.safe;
    let headroom = (v.parts[0].dst[1] - y - 35).max(1);
    let title = (headroom * 2 / 3).min(54).min(w / 6);
    for d in out.iter_mut() {
        if let Role::Control(label) = &d.role
            && d.name.starts_with("menu-")
            && label.chars().all(|ch| GLYPHS.contains_key(&ch))
        {
            let [l, t, b, h] = d.destination;
            let color = match d.frame {
                1 => [242, 128, 48, 255],
                2 => [42, 84, 150, 255],
                _ => [15, 132, 158, 255],
            };
            labels.push((
                label.clone(),
                l + b / 2,
                t + h / 2,
                (h * 3 / 5).max(1),
                false,
            ));
            *d = Layer {
                role: Role::Panel,
                frame: if hd { d.frame } else { 0 },
                ..Layer::fill(d.destination, color)
            };
        }
    }
    if title > 10 {
        let width = 4 * (title + 3) + 28;
        out.push(Layer {
            role: Role::Panel,
            ..Layer::fill(
                [
                    x + (w - width) / 2,
                    y + headroom / 2 + 3 - title / 2 - 8,
                    width,
                    title + 19,
                ],
                [27, 64, 118, 249],
            )
        });
    }
    labels.push((
        "虚拟人生".into(),
        x + w / 2,
        y + headroom / 2 + 3,
        title,
        true,
    ));
    for (label, cx, cy, size, title) in labels {
        let advance = if title { size + 3 } else { size + 2 };
        let left = cx - label.chars().count() as i32 * advance / 2;
        for (dy, color) in [
            (if title { 5 } else { 2 }, [25, 42, 85, 255]),
            (
                0,
                if title {
                    [255, 238, 151, 255]
                } else {
                    [255; 4]
                },
            ),
        ] {
            for (i, ch) in label.chars().enumerate() {
                let k = GLYPHS[&ch];
                let dst = [left + i as i32 * advance, cy - size / 2 + dy, size, size];
                out.push(Layer {
                    source: [k % 100 * 40, k / 100 * 40, 40, 40],
                    color,
                    ..Layer::raster(Role::Glyph, dst, font.clone())
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "gpu")]
    #[test]
    fn indexed_status_faces_match_their_walking_actors() {
        for sex in ["m", "w"] {
            for n in 1..=29 {
                let face = match n {
                    26 => "f04".to_owned(),
                    27 => "f01".to_owned(),
                    28 => "f02".to_owned(),
                    29 => "f03".to_owned(),
                    _ => format!("2{n:02}"),
                };
                let src = status_portrait(&format!("install/bmp/u{sex}{face}a.bmp"));
                assert!(src.is_some());
                assert_eq!(src, crate::world::portrait(&format!("{sex}{n:02}")));
            }
        }
        assert!(status_portrait("install/bmp/unknown.bmp").is_none());
    }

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
