//! The native scene describes game coordinates. A view assigns independently
//! movable regions of that scene to the canvas. Both picking and drawing use
//! these same rectangles, even for invisible touch targets and animated art.
use super::Box2;

pub const SCREEN: Box2 = [0, 0, 640, 480];

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    #[default]
    Reference,
    Menu,
    Profile,
    Options,
    Saves,
    Status,
    Inventory,
    Counter,
    Map,
    Overview,
    Battle,
    Arcade,
    Story,
    Panel,
    Movie,
    Summary,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub src: Box2,
    pub dst: Box2,
}

pub fn inside([x, y, w, h]: Box2, p: [f32; 2]) -> bool {
    p[0] >= x as f32 && p[0] < (x + w) as f32 && p[1] >= y as f32 && p[1] < (y + h) as f32
}
pub fn intersection(a: Box2, b: Box2) -> Box2 {
    let x = a[0].max(b[0]);
    let y = a[1].max(b[1]);
    [
        x,
        y,
        (a[0] + a[2]).min(b[0] + b[2]) - x,
        (a[1] + a[3]).min(b[1] + b[3]) - y,
    ]
}
impl Area {
    pub fn fit(src: Box2, dst: Box2) -> Self {
        let s = (dst[2] as f32 / src[2] as f32).min(dst[3] as f32 / src[3] as f32);
        let w = ((src[2] as f32 * s).round() as i32).max(1);
        let h = ((src[3] as f32 * s).round() as i32).max(1);
        Self {
            src,
            dst: [dst[0] + (dst[2] - w) / 2, dst[1] + (dst[3] - h) / 2, w, h],
        }
    }
    pub fn project(self, b: Box2) -> Box2 {
        let edge = |i: usize, q: i32| {
            self.dst[i]
                + ((q - self.src[i]) as f32 * self.dst[i + 2] as f32 / self.src[i + 2] as f32)
                    .round() as i32
        };
        let (x, y) = (edge(0, b[0]), edge(1, b[1]));
        [x, y, edge(0, b[0] + b[2]) - x, edge(1, b[1] + b[3]) - y]
    }
    pub fn inverse(self, p: [f32; 2]) -> (i32, i32) {
        let coord = |i: usize| {
            self.src[i]
                + ((p[i] - self.dst[i] as f32) * self.src[i + 2] as f32 / self.dst[i + 2] as f32)
                    .floor() as i32
        };
        (coord(0), coord(1))
    }
}
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct View {
    pub page: Page,
    pub compact_hd: bool,
    pub size: [i32; 2],
    pub safe: Box2,
    pub base: Area,
    pub world: Option<Area>,
    pub parts: Vec<Area>,
    pub pointer: Option<[i32; 2]>,
    pub modal: bool,
}
impl View {
    pub fn new(page: Page, (cw, ch): (f32, f32), insets: [f32; 4]) -> Self {
        let [l, t, r, b] = insets;
        let (sw, sh) = ((cw - l - r).max(1.), (ch - t - b).max(1.));
        let scale = if sw >= sh {
            (sw / 640.).min(sh / 480.)
        } else {
            sw / (640. * sw / sh).clamp(396., 600.)
        };
        // Very long windows must still fit a WebGPU texture.
        let unit = scale.max(cw.max(ch) / 4096.);
        let w = (cw / unit).round().max(1.) as i32;
        let h = (ch / unit).round().max(1.) as i32;
        let [l, t, r, b] = insets.map(|x| (x / unit).ceil() as i32);
        let safe = [l, t, (w - l - r).max(1), (h - t - b).max(1)];
        let mut v = Self {
            page,
            compact_hd: sw.min(sh) <= 450.,
            size: [w, h],
            safe,
            base: Area::fit(SCREEN, safe),
            ..Default::default()
        };
        v.place();
        v
    }
    pub fn world_layer(role: &super::Role, id: &str) -> bool {
        use super::Role::*;
        matches!(
            role,
            Terrain | Decoration | Foreground | Character | Decal | Shadow
        ) || id.starts_with("spirit-") && id.as_bytes().get(7).is_some_and(u8::is_ascii_digit)
    }
    pub fn clip(&self, role: &super::Role, id: &str) -> Box2 {
        if let Some(world) = self.world
            && Self::world_layer(role, id)
        {
            return world.src;
        }
        SCREEN
    }
    pub fn extent(&self) -> [i32; 2] {
        if self.page == Page::Reference {
            [640, 480]
        } else {
            self.size
        }
    }
    pub fn portrait(&self) -> bool {
        self.safe[2] < self.safe[3]
    }
    fn place(&mut self) {
        let [x, y, w, h] = self.safe;
        let tall = self.portrait();
        let mid = x + w / 2;
        let mut add = |src, dst| self.parts.push(Area::fit(src, dst));
        match self.page {
            Page::Menu => {
                // Four buttons; the originals contain only the 25px artwork.
                let step = if tall { (h / 15).clamp(43, 56) } else { 51 };
                let cy = if tall {
                    y + h * 34 / 100
                } else {
                    y + h / 2 - 10
                };
                for i in 0..4 {
                    add(
                        [237, 143 + 49 * i, 155, 25],
                        [mid - 106, cy - 2 * step + step * i + 4, 212, step - 8],
                    );
                }
            }
            Page::Profile => {
                // Actor/name, birthday, blood type, then the confirmation row.
                if tall {
                    let end = y + h - 72;
                    let row = (h - 85).min(740);
                    let top = y + (h - 72 - row) / 2;
                    add([12, 75, 230, 362], [x + 8, top, w - 16, row * 48 / 100]);
                    add(
                        [258, 76, 282, 155],
                        [x + 8, top + row * 48 / 100, w - 16, row * 26 / 100],
                    );
                    add(
                        [258, 250, 282, 155],
                        [x + 8, top + row * 74 / 100, w - 16, row * 26 / 100],
                    );
                    add([480, 416, 127, 62], [mid - 76, end, 152, 62]);
                } else {
                    let span = w.min(840);
                    add(
                        [12, 75, 230, 362],
                        [mid - span / 2 + 14, y + 38, span * 42 / 100, h - 54],
                    );
                    add(
                        [258, 76, 282, 155],
                        [mid - 15, y + 26, span / 2, h * 38 / 100],
                    );
                    add(
                        [258, 250, 282, 155],
                        [mid - 15, y + 32 + h * 38 / 100, span / 2, h * 38 / 100],
                    );
                    add(
                        [480, 416, 127, 62],
                        [mid + span / 4 - 76, y + h - 69, 152, 62],
                    );
                }
            }
            Page::Map => {
                let field = if tall {
                    let top = (h / 5).clamp(115, 143);
                    let bar = if w >= 460 { 80 } else { 68 };
                    let width = w.min(500);
                    let left = mid - width / 2;
                    add(
                        [0, 0, 270, 24],
                        [left + 92, y + 7, width - 100, (top - 12) / 3],
                    );
                    add(
                        [270, 0, 370, 24],
                        [
                            left + 92,
                            y + 7 + (top - 12) / 3,
                            width - 100,
                            (top - 12) / 3,
                        ],
                    );
                    add([534, 30, 99, 122], [left + 5, y + 4, 82, top - 8]);
                    add(
                        [532, 153, 102, 53],
                        [left + 92, y + 6 + (top - 12) * 2 / 3, 104, (top - 12) / 3],
                    );
                    add(
                        [532, 207, 67, 33],
                        [left + 200, y + 6 + (top - 12) * 2 / 3, 68, (top - 12) / 3],
                    );
                    add(
                        [602, 212, 26, 26],
                        [left + width - 53, y + top - 48, 42, 42],
                    );
                    let step = (width - 84) / 4;
                    for i in 0..4 {
                        add(
                            [558, 247 + 37 * i, 52, 30],
                            [left + 3 + step * i, y + h - bar, step - 6, bar],
                        );
                    }
                    add(
                        [538, 392, 94, 85],
                        [left + width - 82, y + h - bar, 82, bar],
                    );
                    add([7, 449, 36, 24], [x + 8, y + top + 6, 52, 38]);
                    [x, y + top, w, h - top - bar]
                } else {
                    let rail = 126;
                    let top = 34;
                    let status = w.min(865);
                    add([0, 0, 640, 24], [mid - status / 2, y, status, top]);
                    add([528, 24, 112, 456], [x + w - rail, y + top, rail, h - top]);
                    add([7, 449, 36, 24], [x + 8, y + top + 6, 54, 38]);
                    [x, y + top, w - rail, h - top]
                };
                let [fx, fy, fw, fh] = field;
                self.world = Some(Area {
                    src: [320 - fw / 2, 245 - fh / 2, fw, fh],
                    dst: field,
                });
                add([120, 407, 408, 63], [fx + 6, fy + fh - 77, fw - 12, 72]);
            }
            Page::Overview => {
                let strip = 62;
                let button = [540, 425, 88, 44];
                let (map, back) = if tall {
                    (
                        [x + 4, y, w - 8, h - strip],
                        [mid - 55, y + h - strip, 110, strip - 6],
                    )
                } else {
                    ([x, y, w - 112, h], [x + w - 108, y + h - 64, 102, 58])
                };
                self.base = Area::fit(SCREEN, map);
                add(button, back);
            }
            Page::Saves => {
                let height = (h - 112).min(516);
                let top = y + (h - height - 100) / 2;
                add([108, 24, 406, 394], [x + 3, top, w - 6, height]);
                add([529, 368, 84, 80], [x + w - 88, top + height, 82, 73]);
                add([0, 448, 320, 32], [x + 5, top + height, w - 96, 42]);
                add([320, 448, 320, 32], [x + 5, top + height + 42, w - 96, 42]);
            }
            Page::Status => {
                if tall {
                    let unit = (h - 48).min(860);
                    let top = y + (h - unit) / 2;
                    add([8, 25, 166, 319], [mid - 175, top, 154, unit * 36 / 100]);
                    add(
                        [180, 26, 330, 315],
                        [x + 5, top + unit * 36 / 100, w - 10, unit * 45 / 100],
                    );
                    add(
                        [16, 350, 493, 110],
                        [x + 3, top + unit * 81 / 100, w - 6, unit * 19 / 100],
                    );
                    for i in 0..4 {
                        add(
                            [543, 148 + i * 54, 78, 54],
                            [
                                mid + 5 + (i % 2) * 85,
                                top + 8 + (i / 2) * unit / 9,
                                78,
                                unit / 9,
                            ],
                        );
                    }
                    add(
                        [537, 373, 86, 86],
                        [mid + 45, top + unit * 24 / 100, 82, unit / 9],
                    );
                } else {
                    let bw = (w - 120).min(h * 510 / 460);
                    add([0, 0, 510, 460], [mid - bw / 2 - 59, y, bw, h]);
                    add([529, 90, 108, 370], [mid + bw / 2 - 51, y, 110, h]);
                }
            }
            Page::Inventory => {
                if tall {
                    let span = (h - 16).min(926);
                    let top = y + (h - span) / 2;
                    add([22, 0, 256, 414], [x + 6, top, w - 12, span * 49 / 100]);
                    add(
                        [296, 40, 225, 374],
                        [x + 6, top + span * 50 / 100, w - 12, span * 40 / 100],
                    );
                    add(
                        [23, 415, 320, 40],
                        [x + 4, top + span * 90 / 100, w - 86, span / 10],
                    );
                    add(
                        [529, 368, 88, 86],
                        [x + w - 80, top + span * 90 / 100, 78, span / 10],
                    );
                } else {
                    add(
                        [20, 0, 260, 415],
                        [mid - w * 43 / 100, y, w * 40 / 100, h - 54],
                    );
                    add(
                        [296, 40, 225, 374],
                        [mid + 10, y + 20, w * 38 / 100, h - 76],
                    );
                    add(
                        [23, 415, 320, 40],
                        [mid - w * 42 / 100, y + h - 50, w * 55 / 100, 46],
                    );
                    add([529, 368, 88, 86], [x + w - 91, y + h - 90, 86, 86]);
                }
            }
            Page::Counter => {
                // Native counters have a stat strip and an independent lower
                // dialogue surface. Keep the character and shelf in one space.
                if tall {
                    let middle = y + h / 2;
                    let bh = w * 305 / 640;
                    add([0, 43, 640, 307], [x, middle - bh / 2, w, bh]);
                    add([0, 0, 320, 43], [x + 6, middle - bh / 2 - 113, w - 12, 52]);
                    add([320, 0, 320, 43], [x + 6, middle - bh / 2 - 59, w - 12, 52]);
                    add(
                        [97, 350, 440, 112],
                        [x + 5, middle + bh / 2 + 16, w - 10, 140],
                    );
                } else {
                    let span = (w * 65 / 100).min(850);
                    add([0, 43, 640, 307], [x + 4, y + 50, span - 8, h - 60]);
                    add([0, 0, 640, 43], [x + 8, y + 5, w - 16, 50]);
                    add(
                        [97, 350, 440, 112],
                        [x + span + 4, y + 70, w - span - 8, h - 80],
                    );
                }
            }
            Page::Options => {
                self.base = Area::fit([145, 60, 348, 360], [x + 6, y + 6, w - 12, h - 84]);
                add([500, 340, 112, 112], [x + w - 106, y + h - 95, 100, 94]);
            }
            Page::Arcade => {
                // The play area and every moving object share a single scale.
                // Side instructions and score are separate pieces of the BMP.
                if tall {
                    let bh = (w * 365 / 452).min(h * 65 / 100);
                    let by = y + (h - bh) / 2;
                    add([96, 48, 448, 367], [x + 3, by, w - 6, bh]);
                    add(
                        [0, 137, 96, 205],
                        [mid - 156, by - (by - y).min(198), 96, (by - y).min(193)],
                    );
                    add(
                        [410, 414, 222, 66],
                        [x + 6, by + bh + 8, w - 12, (y + h - by - bh - 10).min(91)],
                    );
                    add(
                        [483, 0, 157, 44],
                        [mid - 55, y + 14, 215, (by - y - 24).min(64)],
                    );
                } else {
                    let fw = (w - 192).min((h - 76) * 448 / 367);
                    add([96, 48, 448, 367], [mid - fw / 2, y + 27, fw, h - 76]);
                    add([0, 137, 96, 205], [x + 2, y + 40, (w - fw) / 2 - 4, h - 80]);
                    add([410, 414, 222, 66], [mid - 105, y + h - 53, 210, 53]);
                    add(
                        [483, 0, 157, 44],
                        [mid + fw / 2 + 3, y + 7, (w - fw) / 2 - 6, 60],
                    );
                }
            }
            Page::Battle => {
                let bh = if tall {
                    (w * 315 / 640).min(h / 2)
                } else {
                    (h - 152).min(w * 315 / 640)
                };
                let by = y + (h - bh) / 2 - 20;
                add(
                    [0, 0, 640, 68],
                    [x + 5, y + 4, w - 10, (by - y - 5).min(100)],
                );
                add([0, 68, 640, 282], [x, by, w, bh]);
                add(
                    [0, 350, 640, 130],
                    [x + 4, by + bh + 2, w - 8, y + h - by - bh - 6],
                );
            }
            Page::Story => {
                if tall {
                    let bh = w * 268 / 500;
                    let top = y + (h - bh - 262).max(0) / 2;
                    add([70, 31, 500, 268], [x + 5, top, w - 10, bh]);
                    add(
                        [166, 304, 308, 118],
                        [x + 10, top + bh + 68, w - 20, y + h - top - bh - 72],
                    );
                    add([70, 304, 88, 114], [x + 12, top + bh + 4, 56, 60]);
                    add([482, 304, 88, 114], [x + w - 68, top + bh + 4, 56, 60]);
                } else {
                    let bw = (w * 58 / 100).min(700);
                    add([70, 31, 500, 268], [x + 8, y + 8, bw - 16, h - 16]);
                    add(
                        [166, 304, 308, 118],
                        [x + bw + 3, y + h / 2 - 15, w - bw - 11, h / 2],
                    );
                    add([70, 304, 88, 114], [x + bw + 12, y + 20, 96, h / 2 - 40]);
                    add([482, 304, 88, 114], [x + w - 108, y + 20, 96, h / 2 - 40]);
                }
            }
            Page::Summary if tall => {
                add([296, 0, 344, 480], [x, y, w, h / 2]);
                add([0, 0, 296, 480], [x, y + h / 2, w, h - h / 2]);
            }
            _ => {}
        }
    }
    pub fn position(&self, size: (f32, f32), p: (f32, f32)) -> [f32; 2] {
        [
            p.0 * self.size[0] as f32 / size.0,
            p.1 * self.size[1] as f32 / size.1,
        ]
    }
    pub fn region(&self, b: Box2) -> Area {
        let center = [
            b[0] as f32 + b[2] as f32 / 2.,
            b[1] as f32 + b[3] as f32 / 2.,
        ];
        if self.page == Page::Counter && center[1] >= 43. {
            return if inside(self.parts.last().unwrap().src, center) {
                *self.parts.last().unwrap()
            } else {
                self.parts[0]
            };
        }
        self.parts
            .iter()
            .copied()
            .find(|a| inside(a.src, center))
            .unwrap_or(self.base)
    }
    pub fn bounds(&self, b: Box2) -> Box2 {
        if b == SCREEN {
            return self.safe;
        }
        if self.modal {
            self.base.project(b)
        } else {
            self.region(b).project(b)
        }
    }
    pub fn pick(&self, p: [f32; 2]) -> (i32, i32) {
        if self.modal {
            return self.base.inverse(p);
        }
        for a in &self.parts {
            if inside(a.dst, p) {
                return a.inverse(p);
            }
        }
        if matches!(
            self.page,
            Page::Saves | Page::Inventory | Page::Status | Page::Counter | Page::Overview
        ) {
            return if inside(self.safe, p) {
                (0, 0)
            } else {
                (-1, -1)
            };
        }
        if self.page == Page::Map
            && let Some(a) = self.world
            && inside(a.dst, p)
        {
            let (x, y) = a.inverse(p);
            return (x.clamp(45, 500), y.clamp(35, 399));
        }
        if matches!(
            self.page,
            Page::Menu | Page::Map | Page::Profile | Page::Arcade | Page::Battle | Page::Story
        ) {
            return if inside(self.safe, p) {
                (0, 0)
            } else {
                (-1, -1)
            };
        }
        self.base.inverse(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEVICES: [(f32, f32); 8] = [
        (640., 480.),
        (1280., 720.),
        (390., 844.),
        (844., 390.),
        (768., 1024.),
        (2560., 1080.),
        (320., 568.),
        (480., 480.),
    ];

    #[test]
    fn new_view_covers_css_box_and_preserves_proportions() {
        for size in DEVICES {
            for page in [
                Page::Menu,
                Page::Map,
                Page::Profile,
                Page::Saves,
                Page::Overview,
                Page::Options,
                Page::Arcade,
                Page::Status,
                Page::Inventory,
                Page::Battle,
                Page::Story,
                Page::Counter,
            ] {
                let v = View::new(page, size, [0.; 4]);
                let [w, h] = v.extent();
                assert!((w as f32 / h as f32 - size.0 / size.1).abs() < 0.003);
                for a in &v.parts {
                    let [x, y, aw, ah] = a.dst;
                    assert!(
                        x >= 0 && y >= 0 && aw > 0 && ah > 0 && x + aw <= w && y + ah <= h,
                        "{size:?} {page:?} {a:?}"
                    );
                    assert!(
                        (aw * a.src[3] - ah * a.src[2]).abs() <= a.src[2].max(a.src[3]),
                        "{a:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn menu_and_map_controls_round_trip_after_rotation() {
        for size in DEVICES {
            for (page, targets) in [
                (Page::Menu, vec![[237, 143, 155, 25], [237, 290, 155, 25]]),
                (
                    Page::Map,
                    vec![
                        [558, 247, 52, 30],
                        [558, 358, 52, 30],
                        [549, 402, 73, 68],
                        [602, 212, 26, 26],
                        [120, 407, 51, 63],
                    ],
                ),
                (
                    Page::Profile,
                    vec![[139, 91, 82, 26], [480, 416, 62, 62], [344, 125, 21, 18]],
                ),
                (Page::Arcade, vec![[127, 178, 70, 55], [411, 66, 125, 348]]),
            ] {
                let view = View::new(page, size, [0.; 4]);
                for b in targets {
                    let [x, y, w, h] = view.bounds(b);
                    let p = [x as f32 + w as f32 / 2., y as f32 + h as f32 / 2.];
                    let (i, j) = view.pick(p);
                    assert!(
                        inside(b, [i as f32, j as f32]),
                        "{page:?} {size:?} {p:?} -> {i},{j} expected {b:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn wider_pages_extend_the_world_and_safe_insets_protect_controls() {
        let normal = View::new(Page::Map, (640., 480.), [0.; 4]);
        let wide = View::new(Page::Map, (1920., 1080.), [0.; 4]);
        let keyboard = View::new(Page::Profile, (390., 844.), [0., 40., 0., 408.]);
        for a in keyboard.parts {
            assert_eq!(intersection(a.dst, keyboard.safe), a.dst);
        }
        let phone = View::new(Page::Map, (390., 844.), [0., 48., 0., 34.]);
        assert!(wide.world.unwrap().src[2] > normal.world.unwrap().src[2] + 200);
        assert!(phone.world.unwrap().src[3] > normal.world.unwrap().src[3] + 100);
        for a in phone.parts {
            assert_eq!(intersection(a.dst, phone.safe), a.dst);
        }
    }
}
