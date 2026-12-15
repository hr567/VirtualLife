//! Small scenic groups for the foreground. Their feet stay inside the opening.
//! Mission cards keep the middle 270 pixels clear. Evaluation text scrolls at x=100..360.
use super::*;

pub fn layout(id: &str, variant: usize, themes: &Value) -> Value {
    let (kind, file) = id.split_once('/').unwrap();
    let ending = kind == "summary";
    let shot = if ending {
        &themes["careers"][variant % 26]
    } else {
        &themes["events"][file]
    };
    let place = shot["place"].as_str().expect("missing story location");
    let set = &themes["locations"][place];
    let (light, dark) = match set["palette"].as_str().unwrap() {
        "oak" => ("#e1b27c", "#896343"),
        "walnut" => ("#b38967", "#5e3c30"),
        "lawn" => ("#98bc68", "#476b46"),
        "rose" => ("#dfa67b", "#93494f"),
        "ice" => ("#a4d1dc", "#5a7b95"),
        "dusk" => ("#636c9a", "#27203f"),
        "shore" => ("#f8cb8a", "#bf884c"),
        "navy" => ("#425586", "#12203b"),
        "frost" => ("#e9f9ff", "#a3bbdd"),
        "amber" => ("#ecb063", "#9a482c"),
        "night" => ("#565176", "#1d1a33"),
        "stone" => ("#bac1ca", "#736f77"),
        "olive" => ("#b6ae6a", "#576044"),
        "velvet" => ("#b26764", "#602042"),
        "sand" => ("#efb76f", "#af7347"),
        "sea" => ("#61c0d1", "#236689"),
        _ => panic!("Unknown palette for {id}"),
    };
    let feature = set["feature"].as_str().unwrap();
    let accent = set["accent"].as_str().unwrap();
    let prop = shot["prop"].as_u64().unwrap() as usize;
    let mut props = vec![];
    let mut add = |name: &str, x: i32, y: i32, scale: f32, angle: f32| {
        props.push(json!([name, x, y, scale, angle]));
    };
    let v = variant as i32;
    if ending {
        let alternate = variant >= 26;
        let (x, size, angle) = if alternate {
            (531, 1.32, 0.32)
        } else {
            (466, 1.34, -0.38)
        };
        let size = match feature {
            "highrise" => 0.84,
            "church" | "castle" | "bookcase" | "wheel" | "tower" | "school" => 1.11,
            _ => size,
        };
        add(feature, x, 421 + v % 4 * 3, size, angle);
        add(
            accent,
            if alternate { 419 } else { 585 },
            435,
            if alternate { 0.75 } else { 0.84 },
            -angle,
        );
        add(accent, 46, 345 + v % 7 * 11, 0.69, angle);
    } else {
        // Card and character inserts fill the middle of the aperture. Keep
        // the foreground on the visible strips without clipping the silhouettes.
        let inset = !file.starts_with("bg") || file == "bg254.bmp";
        let sign = match file {
            "bg247.bmp" => -1,
            _ if variant.is_multiple_of(2) => 1,
            _ => -1,
        };
        let offset = if inset { 245 } else { 235 };
        let near = 320 - sign * offset;
        let far = 320 + sign * offset;
        let turn = sign as f32 * 0.36;
        let size = match file {
            "bg254.bmp" => 0.9,
            _ if inset => 1.02,
            _ => 1.24 + 0.033 * (v % 4) as f32,
        };
        let accent = if file == "bg216.bmp" { "bench" } else { accent };
        add(feature, near, 386 + v % 5 * 7, size, -turn);
        add(
            accent,
            far,
            359 + v % 7 * 9,
            if inset { 0.93 } else { 1.16 },
            turn,
        );
        if !inset
            && !matches!(
                place,
                "port" | "stars" | "lake" | "beach" | "storm" | "crater"
            )
        {
            let detail = match place {
                "camp" | "house" | "civic" | "fair" | "chapel" | "rail" | "airport"
                | "hospital" | "campus" => "lamp",
                "snow" | "dunes" | "ski" | "peak" | "campsite" | "castle" => "rock",
                "river" | "zoo" | "autumn" | "lane" | "station" | "bank" | "midway" => "flowers",
                "arcade" | "club" | "runway" | "film" | "theater" | "court" => "stool",
                _ => "planter",
            };
            add(detail, far - sign * 62, 435, 0.82, turn);
        }
    }
    json!({"id":id,"variant":variant,"place":place,"art":set["art"],"title":shot["title"],"prop":prop,"props":props,"light":light,"dark":dark})
}

const OAK: u32 = 0xbd7544;
const INK: u32 = 0x283756;
const GOLD: u32 = 0xffc451;
const CREAM: u32 = 0xffefcc;
const RED: u32 = 0xd24942;
const SEA: u32 = 0x64c4d9;

impl Kit {
    fn stand(&mut self) {
        for x in [-29., 29.] {
            for z in [-18., 18.] {
                self.cube([x, 0., z], [5., 30., 5.], 0x76432c);
            }
        }
        self.cube([0., 27., 0.], [74., 6., 48.], OAK);
        self.cube([0., 32., 0.], [76., 2., 50.], 0xe8b978);
    }
    fn pot(&mut self, x: f32, y: f32, z: f32, r: f32, c: u32) {
        self.shape([x, y, z], [r, 12., r], 1.25, 12, c);
        self.shape([x, y + 11., z], [r * 1.3, 3., r * 1.3], 1., 12, CREAM);
    }
}

pub fn models(k: &mut Kit) {
    k.model("lectern", |m| {
        m.cube([0., 0., 0.], [53., 5., 32.], 0x753623);
        m.shape([0., 5., 0.], [37., 44., 22.], 1.12, 4, OAK);
        m.cube([0., 48., 0.], [54., 4., 29.], 0x753623);
        m.cube([0., 24., 13.], [12., 12., 2.], GOLD);
        m.cube([-15., 52., 0.], [2., 15., 2.], INK);
        m.cube([-15., 65., -2.], [5., 4., 8.], INK);
    });
    k.model("blocks", |m| {
        for (i, c) in [RED, GOLD, SEA].into_iter().enumerate() {
            m.cube([i as f32 * 21. - 21., 0., 0.], [20., 20., 20.], c);
        }
        m.cube([-21., 20., 0.], [20., 20., 20.], SEA);
        m.shape([-21., 40., 0.], [24., 19., 24.], 0., 4, GOLD);
        m.shape([16., 20., 0.], [17., 22., 17.], 1., 10, RED);
    });
    k.model("bars", |m| {
        for i in -3..=3 {
            m.cube([i as f32 * 10., 0., 0.], [4., 86., 5.], INK);
        }
        for y in [0., 32., 80.] {
            m.cube([0., y, 0.], [68., 6., 7.], 0x4a566c);
        }
        m.cube([24., 30., 4.], [12., 14., 2.], GOLD);
        m.cube([24., 34., 6.], [3., 6., 1.], INK);
    });
    k.model("field-tent", |m| {
        let (a, b, c) = ([-39., 0., 30.], [39., 0., 30.], [0., 49., 30.]);
        m.triangle(a, b, c, 0xa79d6a);
        m.triangle([-20., 0., 31.], [20., 0., 31.], [0., 39., 31.], 0x383628);
        for (foot, shade) in [(a, 0x697044), (b, 0x828450)] {
            let back = [foot[0], 0., -30.];
            m.triangle(foot, c, back, shade);
            m.triangle(c, [0., 49., -30.], back, shade);
        }
        m.cube([0., 48., 0.], [4., 3., 65.], OAK);
    });
    k.model("buoy", |m| {
        m.shape([0., 0., 0.], [38., 6., 38.], 1., 12, RED);
        m.shape([0., 6., 0.], [25., 11., 25.], 0.67, 12, CREAM);
        m.shape([0., 17., 0.], [17., 12., 17.], 0.56, 12, RED);
        m.shape([0., 29., 0.], [5., 14., 5.], 1., 8, INK);
        m.shape([0., 43., 0.], [8., 8., 8.], 1., 8, GOLD);
    });
    k.model("mesa", |m| {
        for (x, y, z, r) in [(-9., 49., -6., 48.), (16., 24., 9., 27.)] {
            m.shape([x, 0., z], [r, y, r], 0.63, 7, 0x9c4933);
            m.shape([x, y, z], [r * 0.74, 7., r * 0.74], 0.9, 7, 0xdd8952);
        }
    });
    k.model("coconut", |m| {
        m.shape([0., 0., 0.], [11., 68., 11.], 0.6, 9, OAK);
        for i in 0..9 {
            let a = i as f32 * std::f32::consts::TAU / 9.;
            let (s, c) = a.sin_cos();
            let tip = [c * 40., 57. + (i % 3) as f32 * 5., s * 40.];
            let side = |v: f32| [20. * c - v * s, 79., 20. * s + v * c];
            for v in [-10., 10.] {
                m.triangle([0., 67., 0.], side(v), side(0.), 0x34825a);
                m.triangle(side(0.), side(v), tip, 0x519a51);
            }
        }
        for x in [-5., 5.] {
            m.shape([x, 56., 6.], [9., 10., 9.], 0.9, 8, 0x75432b);
        }
    });
    k.model("podium", |m| {
        for (x, h, c) in [(-25., 19., 0xb2ccde), (0., 29., GOLD), (25., 12., 0xda854d)] {
            m.cube([x, 0., 0.], [24., h, 25.], INK);
            m.cube([x, h, 0.], [25., 4., 26.], c);
            m.cube([x, h - 9., 13.], [7., 7., 1.], c);
        }
    });
    k.model("ferris", |m| {
        m.cube([0., 0., 0.], [58., 5., 22.], INK);
        for x in [-24., 24.] {
            m.triangle([x - 4., 3., 9.], [x + 4., 3., 9.], [0., 58., 9.], INK);
        }
        let point = |i: usize, r: f32| {
            let (s, c) = (i as f32 * std::f32::consts::TAU / 12.).sin_cos();
            [r * c, 54. + r * s, 0.]
        };
        for i in 0..12 {
            let p = point(i, 40.);
            m.triangle(p, point(i + 1, 40.), point(i, 37.), GOLD);
            m.triangle(point(i + 1, 40.), point(i + 1, 37.), point(i, 37.), GOLD);
            m.triangle([-2., 52., 0.], [2., 56., 0.], p, CREAM);
            m.cube(p, [12., 10., 9.], [RED, SEA, GOLD][i % 3]);
            m.cube([p[0], p[1] + 3., 5.], [9., 5., 1.], INK);
        }
        m.cube([0., 48., 8.], [12., 12., 5.], RED);
    });
    k.model("pine", |m| {
        m.cube([0., 0., 0.], [8., 34., 8.], OAK);
        for (i, c) in [0x175259, 0x247168, 0x489279].into_iter().enumerate() {
            let r = 61. - i as f32 * 12.;
            m.shape([0., 17. + i as f32 * 20., 0.], [r, 40., r], 0.02, 9, c);
        }
    });
    k.model("snowman", |m| {
        for (y, r) in [(0., 36.), (29., 25.)] {
            m.shape([0., y, 0.], [r, r * 0.45, r], 1.2, 12, 0xd9efff);
            m.shape(
                [0., y + r * 0.45, 0.],
                [r * 1.2, r * 0.45, r * 1.2],
                0.6,
                12,
                0xffffff,
            );
        }
        m.shape([0., 27., 0.], [32., 5., 32.], 1., 12, RED);
        m.cube([9., 15., 18.], [6., 14., 4.], RED);
        for x in [-6., 6.] {
            m.cube([x, 42., 13.], [3., 3., 3.], INK);
        }
        m.cube([0., 37., 16.], [4., 4., 9.], 0xff8e48);
        m.shape([0., 50., 0.], [32., 3., 32.], 1., 12, INK);
        m.shape([0., 53., 0.], [21., 12., 21.], 1., 12, INK);
    });
    k.model("planter", |m| {
        m.pot(0., 0., 0., 21., 0xa44a39);
        for (x, h) in [(-8., 21.), (7., 29.), (0., 40.)] {
            m.shape([x, 11., 0.], [14., h, 14.], 0.2, 7, 0x4c9557);
        }
    });
    k.model("table", |m| {
        m.stand();
        for x in [-19., 19.] {
            m.shape([x, 34., 0.], [22., 2., 22.], 1., 14, CREAM);
            m.shape([x, 36., 0.], [13., 3., 13.], 0.91, 12, 0xc67247);
            m.cube([x + 13., 34., 0.], [2., 2., 18.], 0xe3e0dc);
        }
        m.pot(0., 34., -15., 9., SEA);
    });
    k.model("cake", |m| {
        m.stand();
        m.shape([0., 34., 0.], [47., 15., 47.], 1., 16, 0xefba82);
        m.shape([0., 46., 0.], [48., 5., 48.], 1., 16, CREAM);
        for x in [-12., 0., 12.] {
            m.cube([x, 51., -1.], [3., 12., 3.], RED);
            m.shape([x, 63., -1.], [6., 8., 6.], 0., 7, GOLD);
            m.shape([x, 50., 11.], [8., 7., 8.], 0.4, 7, RED);
        }
    });
    k.model("chair", |m| {
        for x in [-14., 14.] {
            for z in [-12., 12.] {
                m.cube([x, 0., z], [4., 20., 4.], OAK);
            }
        }
        m.cube([0., 19., 0.], [37., 5., 33.], RED);
        m.cube([0., 21., -14.], [36., 31., 5.], OAK);
        m.cube([0., 26., -11.], [29., 22., 3.], RED);
    });
    k.model("stool", |m| {
        for y in [0., 21.] {
            m.shape([0., y, 0.], [27., 4., 27.], 1., 12, INK);
        }
        m.shape([0., 4., 0.], [7., 18., 7.], 1., 10, 0xc6c8d1);
        m.shape([0., 24., 0.], [28., 7., 28.], 0.94, 12, RED);
    });
    k.model("boat", |m| {
        m.shape([0., 0., 0.], [64., 15., 28.], 1.35, 10, 0xe4f1fa);
        m.shape([0., 12., 0.], [84., 4., 36.], 1., 10, 0x3374a1);
        m.cube([-4., 16., 0.], [46., 14., 23.], CREAM);
        m.cube([-4., 22., 0.], [42., 6., 24.], INK);
        m.cube([-4., 30., 0.], [49., 3., 27.], CREAM);
        m.cube([-8., 33., 0.], [2., 20., 2.], INK);
        m.cube([-15., 44., 0.], [14., 8., 2.], RED);
    });
    k.model("fence", |m| {
        for x in -4..=4 {
            m.cube([x as f32 * 10., 0., 0.], [6., 34., 5.], OAK);
        }
        for y in [6., 24.] {
            m.cube([0., y, 3.], [91., 5., 4.], 0xdfa16e);
        }
    });
    k.model("fire", |m| {
        for i in 0..8 {
            let t = i as f32 * std::f32::consts::FRAC_PI_4;
            m.shape(
                [t.cos() * 23., 0., t.sin() * 23.],
                [16., 9., 16.],
                0.6,
                7,
                0x796c6a,
            );
        }
        for (x, h, c) in [(-10., 28., 0xff652b), (3., 44., 0xff9035), (11., 25., GOLD)] {
            m.shape([x, 4., 0.], [18., h, 21.], 0., 7, c);
        }
    });
    k.model("peak", |m| {
        m.shape([0., 0., 0.], [98., 53., 76.], 0.35, 7, 0x8c93ac);
        m.shape([0., 53., 0.], [35., 28., 27.], 0., 7, 0xf9fbff);
    });

    for (name, col) in [("bank", CREAM), ("church", 0xd3b999), ("castle", 0x9ab6ce)] {
        k.model(name, |m| {
            m.cube([0., 0., 0.], [94., 6., 62.], 0x907c73);
            m.cube([0., 6., 0.], [84., 43., 46.], col);
            m.cube([0., 7., 24.], [17., 28., 4.], 0x65423a);
            m.shape([0., 49., 0.], [98., 21., 55.], 0.1, 4, INK);
            for x in [-32.0_f32, 32.] {
                if name == "bank" {
                    for i in [0., 14.] {
                        m.shape([x - x.signum() * i, 6., 26.], [8., 39., 8.], 1., 8, CREAM);
                    }
                    m.cube([0., 43., 26.], [85., 5., 7.], GOLD);
                } else {
                    m.cube([x, 5., 14.], [22., 64., 27.], col);
                    m.cube([x, 39., 28.], [9., 22., 2.], INK);
                    m.shape([x, 69., 14.], [27., 32., 33.], 0.03, 4, INK);
                    if name == "castle" {
                        m.cube([x + 6., 98., 14.], [13., 8., 2.], RED);
                    }
                }
            }
            if name == "church" {
                m.cube([0., 33., 25.], [4., 17., 3.], GOLD);
                m.cube([0., 42., 25.], [13., 4., 3.], GOLD);
            }
        });
    }
    k.model("hoop", |m| {
        m.cube([0., 0., 0.], [41., 5., 30.], INK);
        m.cube([0., 4., 0.], [6., 70., 7.], 0x558bab);
        m.cube([0., 58., 4.], [52., 34., 3.], CREAM);
        m.cube([0., 62., 6.], [23., 18., 2.], RED);
        m.cube([0., 64., 7.], [18., 14., 2.], CREAM);
        for i in 0..12 {
            let t = i as f32 * std::f32::consts::TAU / 12.;
            m.cube([11. * t.cos(), 62., 19. + 11. * t.sin()], [6., 3., 4.], RED);
            m.cube(
                [10. * t.cos(), 48., 19. + 10. * t.sin()],
                [1., 14., 1.],
                CREAM,
            );
        }
    });
    k.model("barre", |m| {
        for x in [-36., 36.] {
            m.cube([x, 0., 0.], [7., 4., 29.], INK);
            m.cube([x, 2., 0.], [4., 43., 4.], INK);
        }
        m.cube([0., 41., 0.], [95., 5., 5.], OAK);
    });
    k.model("piano", |m| {
        for x in [-31., 31.] {
            m.cube([x, 0., 0.], [6., 31., 33.], INK);
        }
        m.cube([0., 17., -7.], [73., 41., 22.], 0x312d3a);
        m.cube([0., 30., 9.], [75., 6., 19.], INK);
        m.cube([0., 36., 12.], [70., 3., 15.], CREAM);
        for i in -6..=6 {
            m.cube([i as f32 * 5., 39., 10.], [2., 2., 9.], INK);
        }
        m.cube([0., 58., -7.], [76., 4., 25.], INK);
        m.cube([0., 45., 6.], [26., 2., 2.], GOLD);
    });
    for name in ["cabinet", "sofa", "bed", "chest"] {
        k.model(name, |m| {
            let bed = name == "bed";
            let tall = name == "cabinet";
            let d = if bed { 74. } else { 34. };
            m.cube([0., 0., 0.], [69., 20., d], OAK);
            if tall {
                m.cube([0., 18., 0.], [70., 41., 34.], CREAM);
                for y in [9., 27., 45.] {
                    m.cube([0., y - 6., 18.], [63., 15., 3.], 0xd99857);
                    m.cube([0., y, 21.], [17., 3., 3.], GOLD);
                }
            } else if name == "chest" {
                m.shape([0., 20., 0.], [70., 15., 36.], 0.85, 4, 0x90502b);
                for x in [-23., 23.] {
                    m.cube([x, 0., 0.], [5., 33., 36.], GOLD);
                }
                m.cube([0., 13., 19.], [11., 12., 2.], GOLD);
            } else {
                m.cube(
                    [0., 19., 0.],
                    [70., 9., d],
                    if bed { 0x6587ad } else { 0xb14e45 },
                );
                m.cube(
                    [0., 19., -d / 2.],
                    [70., 23., 6.],
                    if bed { OAK } else { RED },
                );
                for x in [-17., 17.] {
                    m.cube([x, 27., 9. - d / 2.], [26., 7., 14.], CREAM);
                }
            }
        });
    }
    k.model("plane", |m| {
        m.cube([0., 0., 0.], [24., 5., 21.], INK);
        m.cube([0., 3., 0.], [4., 27., 4.], GOLD);
        m.cube([0., 28., 0.], [97., 11., 13.], CREAM);
        m.cube([0., 33., 0.], [85., 3., 15.], SEA);
        m.cube([0., 30., 0.], [23., 4., 74.], 0xd7e4ed);
        m.cube([41., 37., 0.], [12., 19., 5.], RED);
        m.cube([37., 37., 0.], [15., 3., 35.], CREAM);
    });
    k.model("train", |m| {
        m.cube([0., 0., 0.], [98., 6., 32.], INK);
        m.cube([0., 5., 0.], [95., 35., 30.], CREAM);
        m.cube([0., 11., 0.], [96., 6., 31.], RED);
        for x in -3..=3 {
            m.cube([x as f32 * 13., 22., 0.], [10., 13., 31.], INK);
        }
        m.cube([0., 39., 0.], [98., 5., 33.], 0x70808e);
        m.cube([0., 22., 0.], [96., 13., 22.], INK);
    });
    k.model("flasks", |m| {
        m.stand();
        for (x, c) in [(-21., SEA), (0., 0x7fb559), (21., RED)] {
            m.shape([x, 34., 0.], [21., 18., 21.], 0.36, 10, c);
            m.shape([x, 52., 0.], [7., 13., 7.], 1., 10, 0xbce9f3);
            m.shape([x, 65., 0.], [10., 3., 10.], 1., 10, CREAM);
        }
    });
    k.model("scales", |m| {
        m.stand();
        m.cube([0., 34., 0.], [5., 51., 5.], GOLD);
        m.cube([0., 76., 0.], [56., 4., 4.], GOLD);
        for x in [-23., 23.] {
            m.cube([x, 54., 0.], [2., 25., 2.], GOLD);
            m.shape([x, 50., 0.], [13., 6., 13.], 1.65, 10, GOLD);
        }
    });
    for name in ["speaker", "arcade", "vault"] {
        k.model(name, |m| {
            if name == "vault" {
                m.cube([0., 0., 0.], [67., 66., 44.], INK);
                m.cube([0., 6., 22.], [55., 54., 4.], 0x7f8b9e);
                for t in -1..=1 {
                    m.cube([t as f32 * 15., 21., 26.], [6., 22., 5.], GOLD);
                }
            } else if name == "arcade" {
                m.cube([0., 0., 0.], [43., 71., 31.], 0x2e498c);
                m.cube([0., 67., 0.], [49., 12., 42.], RED);
                m.cube([0., 39., 16.], [34., 23., 2.], SEA);
                m.cube([0., 32., 21.], [46., 5., 17.], GOLD);
                m.cube([-10., 37., 24.], [5., 8., 5.], RED);
            } else {
                m.cube([0., 0., 0.], [37., 68., 27.], INK);
                for y in [19., 49.] {
                    m.cube([0., y - 12., 14.], [25., 25., 3.], 0x606478);
                    m.cube([0., y - 8., 16.], [16., 16., 3.], 0x222232);
                    m.cube([0., y - 3., 18.], [7., 7., 3.], GOLD);
                }
            }
        });
    }
    for name in ["lights", "camera"] {
        k.model(name, |m| {
            m.cube([0., 0., 0.], [34., 4., 24.], INK);
            m.cube([0., 4., 0.], [4., 48., 4.], INK);
            if name == "lights" {
                m.cube([0., 51., 0.], [68., 5., 5.], INK);
                for (x, c) in [(-22., 0xff5274), (0., SEA), (22., GOLD)] {
                    m.cube([x, 33., 0.], [20., 18., 22.], INK);
                    m.cube([x, 35., 12.], [15., 13., 3.], c);
                }
            } else {
                m.cube([0., 43., 0.], [27., 20., 33.], INK);
                m.cube([0., 46., 22.], [15., 14., 12.], 0x454455);
                m.cube([0., 48., 29.], [11., 10., 2.], SEA);
                for z in [-10., 10.] {
                    m.cube([0., 63., z], [14., 17., 16.], 0x3c3849);
                }
            }
        });
    }
    for name in [
        "medical", "computer", "coffee", "donation", "writing", "graph",
    ] {
        k.model(name, |m| {
            m.stand();
            match name {
                "medical" => {
                    m.cube([0., 34., 0.], [44., 29., 22.], CREAM);
                    m.cube([0., 40., 12.], [6., 17., 2.], RED);
                    m.cube([0., 46., 12.], [17., 6., 2.], RED);
                    m.cube([0., 62., 0.], [16., 5., 5.], OAK);
                }
                "coffee" => {
                    m.shape([0., 34., 0.], [33., 3., 33.], 1., 12, CREAM);
                    m.shape([0., 37., 0.], [16., 16., 16.], 1.3, 12, 0xc8edff);
                    m.shape([0., 53., 0.], [19., 1., 19.], 1., 12, 0x753828);
                    m.cube([12., 40., 0.], [6., 10., 4.], CREAM);
                }
                "donation" => {
                    for x in [-20., 20.] {
                        m.cube([x, 34., 0.], [23., 28., 21.], RED);
                        m.cube([x, 62., 0.], [16., 1., 3.], INK);
                        m.cube([x, 44., 11.], [9., 7., 1.], CREAM);
                    }
                }
                "writing" => {
                    for (i, c) in [INK, RED, 0x4a9374].into_iter().enumerate() {
                        m.cube(
                            [-8. + (i % 2) as f32 * 4., 34. + 8. * i as f32, 0.],
                            [38., 8., 28.],
                            c,
                        );
                        m.cube(
                            [-8. + (i % 2) as f32 * 4., 35. + 8. * i as f32, 14.],
                            [34., 5., 2.],
                            CREAM,
                        );
                    }
                    m.pot(23., 34., 0., 12., SEA);
                }
                _ => {
                    let chart = name == "graph";
                    m.cube(
                        [0., 34., -9.],
                        [51., 34., if chart { 4. } else { 21. }],
                        if chart { CREAM } else { INK },
                    );
                    if chart {
                        for i in 0..5 {
                            m.cube(
                                [-17. + i as f32 * 8., 38., -6.],
                                [5., 6. + i as f32 * 5., 2.],
                                SEA,
                            );
                        }
                    } else {
                        m.cube([0., 39., 2.], [41., 24., 2.], 0x277483);
                        for y in [42., 48., 54.] {
                            m.cube([-4., y, 4.], [23., 2., 1.], 0x8bffdc);
                        }
                        m.cube([0., 34., 14.], [41., 3., 13.], CREAM);
                        for z in [11., 15.] {
                            m.cube([0., 37., z], [34., 1., 2.], INK);
                        }
                    }
                }
            }
        });
    }
}
