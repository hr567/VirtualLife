//! Style projection of one ordered logical frame. Controls never change their hit boxes.
use super::*;
use std::sync::LazyLock;
const SCREEN: Box2 = [0, 0, 640, 480];
const GOLD: [u8; 4] = [255, 214, 134, 255];
const INK: [u8; 4] = [24, 43, 63, 250];
const IVORY: [u8; 4] = [255, 245, 212, 255];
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
fn intersect(a: Box2, b: Box2) -> Box2 {
    let x = a[0].max(b[0]);
    let y = a[1].max(b[1]);
    [
        x,
        y,
        (a[0] + a[2]).min(b[0] + b[2]) - x,
        (a[1] + a[3]).min(b[1] + b[3]) - y,
    ]
}
struct Canvas<'a> {
    list: Vec<Layer>,
    font: &'a Arc<PixelImage>,
    hd: bool,
}
impl Canvas<'_> {
    fn shape(&mut self, role: Role, b: Box2, color: [u8; 4]) {
        self.list.push(Layer {
            role,
            ..Layer::fill(b, color)
        });
    }
    fn plate(&mut self, b: Box2) {
        self.shape(
            Role::Panel,
            b,
            if self.hd { INK } else { [39, 35, 59, 249] },
        );
    }
    fn glyph(&mut self, ch: char, x: i32, y: i32, size: i32, color: [u8; 4], clip: Box2) {
        let Some(&k) = GLYPHS.get(&ch) else {
            return;
        };
        if ch.is_whitespace() {
            return;
        }
        let dest = [x, y, size, size];
        let clip = intersect(dest, clip);
        if clip[2] <= 0 || clip[3] <= 0 {
            return;
        }
        self.list.push(Layer {
            source: [k % 100 * 40, k / 100 * 40, 40, 40],
            clip,
            color,
            ..Layer::raster(Role::Glyph, dest, self.font.clone())
        });
    }
    fn label(&mut self, s: &str, x: i32, y: i32, size: i32, color: [u8; 4]) {
        let advance = |c: char| if c.is_ascii() { size * 3 / 5 } else { size };
        let mut left = x - s.chars().map(advance).sum::<i32>() / 2;
        for ch in s.chars() {
            self.glyph(
                ch,
                left + (advance(ch) - size) / 2,
                y - size / 2,
                size,
                color,
                SCREEN,
            );
            left += advance(ch);
        }
    }
    fn button(&mut self, [x, y, w, h]: Box2, label: &str, frame: u32) {
        let on = matches!(frame, 1 | 2);
        let y = y + i32::from(frame == 2);
        self.shape(Role::Panel, [x, y + 2, w, h], [12, 19, 29, 192]);
        self.shape(
            Role::Panel,
            [x, y, w, h],
            if on {
                [239, 186, 97, 255]
            } else if self.hd {
                [40, 72, 95, 255]
            } else {
                [57, 52, 82, 255]
            },
        );
        let size = 16
            .min(h - 4)
            .min((w - 5) / (label.chars().count() as i32).max(1))
            .max(7);
        self.label(
            label,
            x + w / 2,
            y + h / 2,
            size,
            if on { INK } else { IVORY },
        );
    }
    fn ui(&mut self, id: &str, f: &RenderFrame) {
        match id {
            "menu" => {
                for (x, y) in [(318, 63), (322, 63), (320, 66), (320, 61)] {
                    self.label("虚拟人生", x, y, 48, INK);
                }
                self.label("虚拟人生", 320, 63, 48, IVORY);
                self.plate([245, 93, 150, 19]);
                self.label("V I R T U A L   L I F E", 320, 102, 11, GOLD);
                self.plate([222, 126, 185, 206]);
            }
            "profile" => {
                self.shape(Role::Fill, SCREEN, [7, 28, 55, 96]);
                for b in [[36, 79, 198, 83], [262, 79, 273, 148], [262, 254, 273, 148]] {
                    self.plate(b);
                }
                for (s, x, y) in [
                    ("姓名", 64, 107),
                    ("生日", 291, 108),
                    ("月", 326, 141),
                    ("日", 326, 191),
                    ("血型", 291, 278),
                ] {
                    self.label(s, x, y, 15, GOLD);
                }
            }
            "main-options" => {
                self.plate([174, 79, 297, 312]);
                self.label("游戏选项", 322, 109, 22, GOLD);
                for (s, x, y) in [
                    ("游戏长度", 322, 145),
                    ("音量调节", 322, 271),
                    ("低", 246, 303),
                    ("高", 405, 303),
                ] {
                    self.label(s, x, y, 15, IVORY);
                }
            }
            "options" => {
                self.plate([162, 87, 289, 247]);
                if f.layers.iter().any(|x| x.name == "volume-track") {
                    self.label("游戏选项", 306, 121, 21, GOLD);
                    self.label("音量调节", 306, 169, 15, IVORY);
                    self.label("低", 220, 206, 14, GOLD);
                    self.label("高", 395, 206, 14, GOLD);
                }
            }
            "final" => {
                self.plate([14, 373, 420, 101]);
                self.plate([461, 373, 168, 101]);
            }
            _ => {}
        }
    }
    fn stage(&mut self, art: &Art, l: &Layout, b: Box2, clip: Box2) {
        let variant = l.variant as i32;
        let is_variant = l.id.contains('/');
        let mut layer = if self.hd {
            let Some(image) = art.images.get(&format!("art/{}", l.id)) else {
                return;
            };
            let mut painted = Layer::raster(Role::Art, b, image.clone());
            if is_variant {
                let w = image.width as i32;
                let h = image.height as i32;
                let dx = w * (8 + variant % 11) / 100;
                let dy = h * (12 + variant % 7) / 100;
                painted.source = [
                    dx * (variant * 7 % 19) / 19,
                    dy * (variant * 13 % 17) / 17,
                    w - dx,
                    h - dy,
                ];
            }
            painted
        } else {
            Layer {
                role: Role::World,
                ..Layer::fill(b, [255; 4])
            }
        };
        layer.clip = intersect(clip, b);
        self.list.push(layer);
        if is_variant {
            let [x, y, w, h] = b;
            let glow = [
                [255, 206, 116, 58],
                [234, 135, 94, 55],
                [120, 183, 239, 51],
                [255, 230, 169, 70],
                [170, 150, 255, 54],
            ][l.variant % 5];
            let mut light = Layer {
                role: Role::Light,
                frame: l.variant as u32,
                ..Layer::fill([x, y, w, h], glow)
            };
            light.clip = intersect(clip, light.destination);
            self.list.push(light);
            if self.hd
                && let Some(image) = art.images.get("art/props")
            {
                let n = l.prop as i32;
                let size = w / 8 + variant % 12;
                let left = if variant % 2 == 0 {
                    x + 6
                } else {
                    x + w - size - 6
                };
                let bottom = y + h - size - 7;
                let rect = [left, bottom, size, size];
                let shadow = [left, bottom + size * 3 / 4, size, size / 4];
                self.list.push(Layer {
                    role: Role::Shadow,
                    clip: intersect(shadow, clip),
                    ..Layer::fill(shadow, [50, 25, 12, 150])
                });
                self.list.push(Layer {
                    source: [n % 4 * 256, n / 4 * 256, 256, 256],
                    clip: intersect(rect, clip),
                    ..Layer::raster(Role::Art, rect, image.clone())
                });
            }
        }
    }
}
pub fn compose(f: &RenderFrame, art: &Art) -> Vec<Layer> {
    let cam = &f.camera;
    let id = cam.scene.as_str();
    let (Some(font), Some(l)) = (art.images.get("font"), art.layouts.get(id)) else {
        return f.layers.clone();
    };
    if art.selected == GraphicsStyle::Original || f.style == GraphicsStyle::Original {
        return f.layers.clone();
    }
    let mut c = Canvas {
        list: Vec::with_capacity(f.layers.len()),
        font,
        hd: art.selected == GraphicsStyle::Hd,
    };
    let mut terrain = false;
    let game = matches!(
        id,
        "hammer" | "firebee" | "gas" | "fire" | "fist" | "tracking"
    );
    for d in &f.layers {
        let [x, y, w, h] = d.destination;
        let name = d.name.as_str();
        match &d.role {
            Role::Terrain => {
                let cols = cam.columns.max(1) as i32;
                let rows = cam.rows.max(1) as i32;
                if !terrain {
                    let bounds = if c.hd && !l.ground.is_empty() {
                        [
                            -cam.x / cols,
                            -cam.y / rows,
                            l.ground[0].len() as i32 * 8 / cols,
                            l.ground.len() as i32 * 8 / rows,
                        ]
                    } else {
                        SCREEN
                    };
                    c.stage(art, l, bounds, SCREEN);
                    terrain = true;
                }
                for xy in &l.cells {
                    let [wx, wy, ..] = xy[..] else { continue };
                    let cx = (wx - cam.x) / cols;
                    let cy = (wy - cam.y) / rows;
                    let a = l.chip.width / cols / 2;
                    let b = l.chip.height / rows / 2;
                    let clip = intersect([cx - a, cy - b, a * 2, b * 2], d.clip);
                    if clip[2] > 0 && clip[3] > 0 {
                        c.list.push(Layer {
                            role: Role::Decal,
                            clip,
                            diamond: [cx, cy, a, b],
                            ..d.clone()
                        });
                    }
                }
            }
            Role::Character => {
                c.shape(Role::Shadow, [291, 236, 56, 18], [28, 18, 37, 121]);
                c.list.push(d.clone());
            }
            Role::Backdrop => {
                c.stage(art, l, d.destination, d.clip);
                c.ui(id, f);
                if game {
                    for b in [[490, y, 119, 37], [202, y + 410, 217, 69]] {
                        if b[1] != y && !matches!(id, "tracking" | "gas" | "firebee") {
                            continue;
                        }
                        c.list.push(Layer {
                            clip: intersect(d.clip, b),
                            ..d.clone()
                        });
                    }
                    if matches!(id, "hammer" | "fist" | "firebee") {
                        c.plate([418, 420 + y, 142, 43]);
                        c.label("得分", 447, 442 + y, 15, GOLD);
                    }
                }
                if id == "choice"
                    || (id == "options"
                        && !f
                            .layers
                            .iter()
                            .any(|s| s.name == "volume-track" || s.name == "options-0"))
                {
                    c.list.push(Layer {
                        clip: intersect(d.clip, [22, 14, 596, 452]),
                        ..d.clone()
                    });
                }
            }
            Role::Board => {
                c.plate([x - 5, y - 5, w + 10, h + 10]);
                if matches!(id, "hammer" | "firebee") {
                    c.list.push(d.clone());
                } else {
                    c.stage(art, l, d.destination, d.clip);
                }
            }
            Role::Summary => {
                c.stage(art, l, SCREEN, SCREEN);
                c.shape(Role::Panel, [94, 14, 452, 452], [18, 23, 46, 136]);
            }
            Role::Event => {
                let b = if h == 1 {
                    [x, 31, 500, 268]
                } else {
                    d.destination
                };
                c.stage(art, l, b, d.clip);
                if l.variant >= 49 && h > 1 && d.image.is_some() {
                    let inset = [x + 18, y + 12, w * 2 / 5, h * 2 / 5];
                    c.plate([inset[0] - 3, inset[1] - 3, inset[2] + 6, inset[3] + 6]);
                    c.list.push(Layer {
                        destination: inset,
                        clip: inset,
                        ..d.clone()
                    });
                }
            }
            Role::Panel if name == "event-frame" => {
                c.shape(Role::Fill, SCREEN, [8, 24, 40, 168]);
                c.plate([55, 19, 530, 440]);
                c.plate([66, 300, 508, 121]);
            }
            Role::Panel => c.shape(Role::Fill, d.destination, GOLD),
            Role::Hud => {
                c.plate([528, 21, 113, 460]);
                c.plate([538, 32, 92, 117]);
                c.plate([536, 156, 92, 24]);
                c.plate([539, 394, 88, 79]);
                c.shape(Role::Fill, [540, 240, 84, 1], GOLD);
            }
            Role::Status => {
                c.plate([0, 0, 640, 24]);
                for (s, x) in [
                    ("金", 16),
                    ("血", 133),
                    ("智力", 287),
                    ("道德", 379),
                    ("魅力", 470),
                    ("体能", 564),
                ] {
                    c.label(s, x, 12, 14, GOLD);
                }
                for x in [109, 269, 363, 455, 547] {
                    c.shape(Role::Fill, [x, 4, 1, 16], GOLD);
                }
            }
            Role::Control(label) => {
                let title = match name {
                    "hud-help" => "?",
                    "hud-mission" => "信",
                    "exit-yes" => "确定",
                    "exit-no" => "取消",
                    _ => label.as_str(),
                };
                c.button(d.destination, title, d.frame);
            }
            Role::Text
                if !d.glyphs.is_empty()
                    && d.glyphs.iter().all(|(ch, ..)| GLYPHS.contains_key(ch)) =>
            {
                for &(ch, x, y, advance) in &d.glyphs {
                    let size = d.size as i32;
                    c.glyph(ch, x + (advance - size) / 2, y, size, d.color, d.clip);
                }
            }
            _ => match name {
                "battle-panel-5" | "battle-front-panel-5" => {
                    c.plate([x + 107, y, w - 214, h - 2]);
                    c.shape(Role::Fill, [x, y + 42, 108, 3], GOLD);
                    c.shape(Role::Fill, [x + w - 108, y + 42, 108, 3], GOLD);
                }
                "battle-panel-0"
                | "battle-panel-1"
                | "battle-front-panel-0"
                | "battle-front-panel-1"
                | "event-talk"
                | "hp-frame" => c.plate(d.destination),
                "hp-bar" => c.shape(Role::Panel, d.destination, [231, 70, 73, 255]),
                "main-options-back" | "options-back" => {
                    c.button(d.destination, "返回", u32::from(d.asset.contains("backb")))
                }
                "profile-name" => c.button(d.destination, "重新命名", d.frame),
                "profile-male" | "profile-female" => c.button(
                    d.destination,
                    if name == "profile-male" { "男" } else { "女" },
                    d.frame,
                ),
                "volume-track" | "main-volume-track" => c.plate([x, y + h / 2 - 3, w, 6]),
                "volume-thumb" | "main-volume-thumb" => c.shape(Role::Panel, d.destination, GOLD),
                _ if name.starts_with("length-") => {
                    c.button([x + 1, 165, w - 3, 22], &name[7..], d.frame)
                }
                _ => c.list.push(d.clone()),
            },
        }
    }
    c.list
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(style: GraphicsStyle) -> (RenderFrame, Art) {
        let mut frame = RenderFrame {
            camera: CameraState {
                scene: "park".into(),
                x: 211,
                y: 30,
                columns: 1,
                rows: 1,
            },
            style,
            ..Default::default()
        };
        let mut art = Art {
            selected: style,
            ..Default::default()
        };
        art.layouts.insert(
            "park".into(),
            Arc::new(Layout {
                id: "park".into(),
                chip: Chip {
                    width: 132,
                    height: 76,
                },
                cells: vec![vec![640, 270, 24001]],
                ground: vec![" ".repeat(240); 180],
                ..Default::default()
            }),
        );
        let image = Arc::new(PixelImage {
            width: 640,
            height: 480,
            ..Default::default()
        });
        for name in ["art/park", "font"] {
            art.images.insert(name.into(), image.clone());
        }
        for x in [-211, 429] {
            let mut tile = Layer::raster(Role::Terrain, [x, -30, 640, 480], image.clone());
            tile.clip = intersect(tile.destination, SCREEN);
            frame.layers.push(tile);
        }
        frame
            .layers
            .push(Layer::raster(Role::Character, [220, 96, 200, 160], image));
        (frame, art)
    }

    #[test]
    fn projected_markings_are_seamless_across_two_native_textures() {
        for style in [GraphicsStyle::Hd, GraphicsStyle::Diorama] {
            let (frame, art) = map(style);
            let layers = compose(&frame, &art);
            assert_eq!(layers.len(), 5);
            let expected_role = if style == GraphicsStyle::Hd {
                Role::Art
            } else {
                Role::World
            };
            assert_eq!(layers[0].role, expected_role);
            assert_eq!(layers[1].clip, [363, 202, 66, 76]);
            assert_eq!(layers[2].clip, [429, 202, 66, 76]);
            for d in &layers[1..3] {
                assert_eq!(d.diamond, [429, 240, 66, 38]);
            }
            assert_eq!(layers[4].destination, frame.layers[2].destination);
        }
    }

    #[test]
    fn overview_divides_world_coordinates_before_clipping() {
        let (mut frame, art) = map(GraphicsStyle::Hd);
        frame.camera = CameraState {
            columns: 3,
            rows: 3,
            ..CameraState::new("park")
        };
        let layers = compose(&frame, &art);
        assert_eq!(layers[0].destination, SCREEN);
        assert_eq!(layers[1].diamond, [213, 90, 22, 12]);
    }

    #[test]
    fn original_or_missing_pack_keeps_native_layers_and_resources() {
        for style in [GraphicsStyle::Original, GraphicsStyle::Diorama] {
            let (frame, mut art) = map(style);
            if style == GraphicsStyle::Diorama {
                art.layouts.clear();
            }
            let layers = compose(&frame, &art);
            assert_eq!(layers.len(), frame.layers.len());
            for (a, b) in layers.iter().zip(&frame.layers) {
                assert_eq!(a.role, b.role);
                assert_eq!(a.clip, b.clip);
                assert_eq!(a.destination, b.destination);
                assert!(Arc::ptr_eq(
                    a.image.as_ref().unwrap(),
                    b.image.as_ref().unwrap()
                ));
            }
        }
    }

    #[test]
    fn control_keeps_its_label_and_screen_rect_in_enhanced_projection() {
        let (mut frame, art) = map(GraphicsStyle::Diorama);
        frame.layers = vec![Layer {
            role: Role::Control("游戏选项".into()),
            ..Layer::fill([237, 241, 155, 25], [0; 4])
        }];
        let list = compose(&frame, &art);
        assert_eq!(list[1].destination, frame.layers[0].destination);
        assert_eq!(list.iter().filter(|l| l.role == Role::Glyph).count(), 4);
    }
}
