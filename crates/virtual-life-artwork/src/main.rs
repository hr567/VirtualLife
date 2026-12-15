//! Offline deterministic mesh authoring. All dimensions are logical world pixels.
use serde_json::{Value, json};
use std::{fs, path::Path};
type P = [f32; 3];
#[derive(Default)]
struct Kit {
    vertices: Vec<u8>,
    nodes: Vec<Value>,
    accessors: Vec<Value>,
    meshes: Vec<Value>,
}
impl Kit {
    fn triangle(&mut self, a: P, b: P, c: P, rgb: u32) {
        let sub = |a: P, b: P| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let [x, y, z] = sub(b, a);
        let [u, v, w] = sub(c, a);
        let n = [y * w - z * v, z * u - x * w, x * v - y * u];
        let l = n.iter().map(|v| v * v).sum::<f32>().sqrt();
        if l < 0.00001 {
            return;
        }
        for point in [a, b, c] {
            for f in point
                .into_iter()
                .chain([1.])
                .chain(n.map(|v| v / l))
                .chain([0.])
                .chain([16, 8, 0].map(|s| ((rgb >> s) & 255) as f32 / 255.))
                .chain([1.])
            {
                self.vertices.extend(f.to_le_bytes());
            }
        }
    }
    fn shape(&mut self, p: P, size: P, ratio: f32, sides: usize, color: u32) {
        let [x, y, z] = p;
        let [a, b, c] = size;
        let point = |i: usize, top: bool| {
            let angle = (i as f32 + 0.5) * std::f32::consts::TAU / sides as f32;
            let r = if top { ratio } else { 1. }
                * if sides == 4 {
                    std::f32::consts::SQRT_2
                } else {
                    1.
                };
            [
                x + angle.cos() * r * a / 2.,
                y + if top { b } else { 0. },
                z + angle.sin() * r * c / 2.,
            ]
        };
        for i in 0..sides {
            let [u, v, w, t] = [
                point(i, false),
                point(i, true),
                point(i + 1, true),
                point(i + 1, false),
            ];
            self.triangle(u, v, t, color);
            self.triangle(t, v, w, color);
            self.triangle([x, y + b, z], w, v, color);
            self.triangle(p, u, t, color);
        }
    }
    fn cube(&mut self, p: P, s: P, c: u32) {
        self.shape(p, s, 1., 4, c)
    }
    fn model(&mut self, name: &str, make: impl FnOnce(&mut Self)) {
        let start = self.vertices.len();
        make(self);
        let count = (self.vertices.len() - start) / 48;
        let base = self.accessors.len();
        let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
        for v in self.vertices[start..].as_chunks::<48>().0 {
            for i in 0..3 {
                let n = f32::from_le_bytes(v[i * 4..i * 4 + 4].try_into().unwrap());
                min[i] = min[i].min(n);
                max[i] = max[i].max(n);
            }
        }
        for offset in [0, 16, 32] {
            let mut accessor = json!({"bufferView":0,"byteOffset":start+offset,"componentType":5126,"count":count,"type":"VEC3"});
            if offset == 0 {
                accessor["min"] = json!(min);
                accessor["max"] = json!(max);
            }
            self.accessors.push(accessor);
        }
        let index = self.nodes.len();
        self.nodes.push(json!({"name":name,"mesh":index}));
        self.meshes.push(json!({"primitives":[{"attributes":{"POSITION":base,"NORMAL":base+1,"COLOR_0":base+2}}]}));
    }
    fn export(self) -> Vec<u8> {
        let mut meta=serde_json::to_vec(&json!({"asset":{"version":"2.0","generator":"virtual-life-artwork"},"scene":0,"scenes":[{"nodes":(0..self.nodes.len()).collect::<Vec<_>>()}],"nodes":self.nodes,"meshes":self.meshes,"accessors":self.accessors,"buffers":[{"byteLength":self.vertices.len()}],"bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":self.vertices.len(),"byteStride":48,"target":34962}]})).unwrap();
        while !meta.len().is_multiple_of(4) {
            meta.push(32);
        }
        let mut file = Vec::new();
        for i in [
            0x46546c67,
            2,
            (28 + meta.len() + self.vertices.len()) as u32,
            meta.len() as u32,
            0x4e4f534a,
        ] {
            file.extend(i.to_le_bytes());
        }
        file.extend(meta);
        file.extend((self.vertices.len() as u32).to_le_bytes());
        file.extend(b"BIN\0");
        file.extend(self.vertices);
        file
    }
}
fn kit() -> Vec<u8> {
    let mut k = Kit::default();
    k.model("paving", |m| {
        m.shape([0., -10., 0.], [136., 8., 136.], 0.98, 4, 0x91725b);
        m.cube([0., -2., 0.], [128., 2., 128.], 0xffefce);
    });
    for (name, leaf) in [
        ("tree", 0x63a458),
        ("maple", 0xd95c33),
        ("blossom", 0xf59db1),
        ("palm", 0x4aaa76),
    ] {
        k.model(name, |m| {
            m.shape([0., 0., 0.], [9., 52., 9.], 0.62, 8, 0x8c5342);
            for (a, b, c, r) in [
                (-11., 28., 5., 32.),
                (12., 32., 6., 31.),
                (0., 36., -10., 38.),
                (0., 47., 0., 35.),
            ] {
                m.shape([a, b, c], [r, 13., r], 1.18, 8, leaf - 0x14201b);
                m.shape([a, b + 13., c], [r * 1.18, 14., r * 1.18], 0.48, 8, leaf);
            }
        });
    }
    for (name, wall, roof, h) in [
        ("cottage", 0xffddad, 0xb74e35, 34.),
        ("shop", 0xffe7c7, 0x32918e, 41.),
        ("tower", 0xa7c9c8, 0x436587, 94.),
        ("school", 0xffe6b6, 0x577da1, 60.),
        ("temple", 0xc54234, 0x36495d, 45.),
        ("highrise", 0x5a6c98, 0x384567, 132.),
        ("studio", 0xffd08f, 0x9f4642, 42.),
        ("clinic", 0xf0f6ff, 0x4cb7c5, 48.),
    ] {
        k.model(name, |m| {
            m.cube([0., 0., 0.], [78., 5., 57.], 0x867972);
            m.cube([0., 5., 0.], [72., h, 52.], wall);
            for level in 0..(h / 16.) as i32 {
                let y = 9. + level as f32 * 16.;
                for x in [-26., -13., 0., 13., 26.] {
                    m.cube([x, y, 26.], [10., 11., 1.6], roof);
                    m.cube(
                        [x, y + 1., 27.],
                        [7., 9., 1.],
                        if h > 80. && (x as i32 + level) % 3 == 0 {
                            0xffcd70
                        } else {
                            0x54839e
                        },
                    );
                    m.cube([x, y + 6., 28.], [8., 1., 1.], wall);
                }
                for z in [-16., 0., 16.] {
                    for x in [-36., 36.] {
                        m.cube([x, y, z], [1., 11., 9.], 0x487196);
                    }
                }
                m.cube([0., y - 2., 0.], [74., 1., 54.], 0xf6dfbb);
            }
            m.cube([0., 4., 27.], [14., 18., 2.], 0x763f34);
            m.cube([0., 21., 31.], [22., 2., 11.], roof);
            m.shape(
                [0., h + 5., 0.],
                [86., 15., 67.],
                if h > 80. { 0.91 } else { 0.15 },
                4,
                roof,
            );
            m.cube([20., h + 12., 0.], [8., 13., 8.], wall);
            if name == "temple" {
                m.shape([0., h + 19., 0.], [56., 18., 48.], 0.1, 4, roof);
            }
        });
    }
    k.model("lamp", |m| {
        m.shape([0., 0., 0.], [5., 46., 5.], 0.56, 8, 0x343b4f);
        m.cube([0., 44., 0.], [10., 14., 10.], 0xffd271);
        m.shape([0., 58., 0.], [14., 7., 14.], 0., 4, 0x275164);
    });
    k.model("pyramid", |m| {
        m.shape([0., 0., 0.], [124., 90., 124.], 0.02, 4, 0xe9ac56)
    });
    k.model("fountain", |m| {
        m.shape([0., 0., 0.], [60., 9., 60.], 1.05, 16, 0xf0e6d8);
        m.shape([0., 9., 0.], [54., 2., 54.], 1., 16, 0x48bdd8);
        m.shape([0., 10., 0.], [8., 23., 8.], 0.75, 12, 0xfff7dc);
        m.shape([0., 32., 0.], [17., 4., 17.], 1.6, 16, 0xffefd1);
    });
    k.model("tent", |m| {
        m.shape([0., 0., 0.], [61., 29., 61.], 1., 10, 0xffe1ae);
        m.shape([0., 29., 0.], [77., 38., 77.], 0., 10, 0xc53866);
    });
    k.model("bench", |m| {
        for x in [-15., 15.] {
            m.cube([x, 0., 0.], [3., 10., 9.], 0x473633);
        }
        for y in [0., 5., 10.] {
            m.cube([0., 10., y - 5.], [40., 2., 4.], 0xcd8053);
            m.cube([0., 13. + y, -6.], [40., 4., 2.], 0xcb7956);
        }
    });
    k.model("cactus", |m| {
        for x in [-11., 0., 11.] {
            m.shape(
                [x, if x == 0. { 0. } else { 18. }, 0.],
                [9., if x == 0. { 48. } else { 14. }, 9.],
                0.78,
                8,
                0x468359,
            );
        }
        m.cube([0., 16., 0.], [27., 6., 7.], 0x49805a);
    });
    k.model("wheel", |m| {
        for i in 0..20 {
            let a = i as f32 * std::f32::consts::PI / 10.;
            m.cube(
                [a.cos() * 46., 55. + a.sin() * 46., 0.],
                [14., 13., 8.],
                if i % 2 == 0 { 0xf86381 } else { 0xffcc47 },
            );
        }
        m.cube([0., 0., 0.], [7., 55., 8.], 0x395b90);
    });
    k.model("rock", |m| {
        m.shape([0., 0., 0.], [36., 23., 32.], 0.64, 7, 0xac8462)
    });
    k.model("flowers", |m| {
        for x in [-9., -3., 4., 9.] {
            m.shape([x, 0., 0.], [8., 8., 8.], 0.8, 6, 0x438353);
            m.shape(
                [x, 8., 0.],
                [7., 4., 7.],
                1.,
                6,
                if x < 0. { 0xffad41 } else { 0xff7585 },
            )
        }
    });
    k.model("books", |m| {
        for (i, color) in [0x3f9c88, 0xc45350, 0x38537a].into_iter().enumerate() {
            let y = i as f32 * 10.;
            let x = (i % 2) as f32 * 4.;
            m.cube([x, y, 0.], [48., 10., 34.], color);
            m.cube([x + 1., y + 2., 1.], [46., 6., 34.], 0xffebbc);
            m.cube([x + 8., y + 8., 19.], [6., 1., 14.], 0xffb346);
        }
    });
    k.model("prize", |m| {
        m.cube([0., 0., 0.], [34., 9., 24.], 0x713734);
        m.shape([0., 9., 0.], [18., 16., 18.], 0.45, 12, 0xffc14d);
        m.shape([0., 23., 0.], [15., 24., 15.], 2.4, 16, 0xeea534);
        m.shape([0., 46., 0.], [38., 3., 38.], 1., 16, 0xffed8b);
        for sign in [-1., 1.] {
            m.cube([sign * 20., 32., 0.], [10., 3., 4.], 0xffc34c);
            m.cube([sign * 24., 32., 0.], [3., 11., 4.], 0xffce58);
            m.cube([sign * 20., 42., 0.], [10., 3., 4.], 0xffce58);
        }
    });
    k.model("case", |m| {
        m.cube([0., 0., 0.], [45., 28., 18.], 0xfff5de);
        for x in [-9., 9.] {
            m.cube([x, 28., 0.], [4., 8., 5.], 0x865b44);
        }
        m.cube([0., 35., 0.], [21., 3., 5.], 0x865b44);
        m.cube([0., 5., 10.], [6., 18., 2.], 0xde4036);
        m.cube([0., 11., 10.], [18., 6., 2.], 0xde4036);
    });
    k.model("laptop", |m| {
        m.cube([0., 0., 0.], [48., 4., 30.], 0xc4c9d0);
        m.cube([0., 3., -13.], [48., 32., 3.], 0x303849);
        m.cube([0., 6., -11.], [43., 25., 2.], 0x5bc1d6);
        for i in 0..3 {
            m.cube([0., 4., i as f32 * 5. - 6.], [40., 1., 3.], 0x525768);
        }
    });
    k.model("cup", |m| {
        m.shape([0., 0., 0.], [54., 5., 54.], 1.08, 16, 0xffedb7);
        m.shape([0., 4., 0.], [24., 28., 24.], 1.5, 16, 0xd4edff);
        m.shape([0., 32., 0.], [32., 1., 32.], 1., 16, 0x743820);
        m.cube([23., 12., 0.], [4., 15., 5.], 0xd4edff);
        for y in [12., 24.] {
            m.cube([19., y, 0.], [9., 4., 5.], 0xd4edff);
        }
    });
    k.model("gift", |m| {
        m.cube([0., 0., 0.], [39., 32., 39.], 0xcc474c);
        m.cube([0., 28., 0.], [42., 7., 42.], 0xdf5059);
        m.cube([0., 0., 0.], [6., 36., 43.], 0xffcc4b);
        m.cube([0., 0., 0.], [43., 36., 6.], 0xffcc4b);
        for x in [-7., 7.] {
            m.shape([x, 35., 0.], [14., 7., 11.], 0.7, 8, 0xffdf66);
        }
    });
    k.model("easel", |m| {
        for x in [-14., 14.] {
            m.cube([x, 0., 0.], [4., 56., 4.], 0x944e31);
        }
        m.cube([0., 13., 2.], [42., 35., 3.], 0xffe5a3);
        m.cube([0., 13., 4.], [42., 12., 2.], 0x36a186);
        m.cube([8., 34., 4.], [9., 9., 2.], 0xff8636);
    });
    k.model("globe", |m| {
        m.shape([0., 0., 0.], [29., 4., 29.], 0.8, 12, 0x935836);
        m.cube([0., 3., 0.], [5., 12., 5.], 0xffc243);
        for i in 0..8 {
            let radius = |j: f32| 42. * (1. - ((j - 4.) / 4.).powi(2)).max(0.0001).sqrt();
            let r = radius(i as f32);
            m.shape(
                [0., 14. + i as f32 * 5., 0.],
                [r, 5., r],
                radius(i as f32 + 1.) / r,
                14,
                if i == 3 || i == 5 { 0x63bd80 } else { 0x469acf },
            );
        }
    });
    // Interior sets use free-standing wall sections, lit window bays and furniture.
    k.model("window-bay", |m| {
        m.cube([0., 0., 0.], [110., 116., 5.], 0xffebc6);
        m.cube([0., 27., 4.], [85., 79., 5.], 0x825335);
        m.cube([0., 32., 7.], [76., 70., 2.], 0x82bdcd);
        for x in [-40., 0., 40.] {
            m.cube([x, 30., 9.], [4., 74., 3.], 0xffecce);
        }
        for y in [30., 65., 101.] {
            m.cube([0., y, 9.], [83., 4., 3.], 0xffecce);
        }
        m.cube([0., 25., 9.], [94., 6., 12.], 0xad6b45);
        m.cube([0., 0., 4.], [110., 8., 7.], 0x845339);
        for x in [-51., 51.] {
            m.cube([x, 0., 5.], [8., 116., 9.], 0x99694c);
            m.cube([x, 0., 5.], [11., 15., 13.], 0x74513d);
        }
    });
    k.model("bookcase", |m| {
        m.cube([0., 0., 0.], [76., 94., 17.], 0x6c4438);
        for row in 0..4 {
            let y = 6. + row as f32 * 22.;
            for i in 0..11 {
                let shade = [0xc86947, 0x498793, 0xf4bc59, 0x497464, 0xd68f53, 0x955b72]
                    [(row * 17 + i * 5) % 6];
                let x = -30. + i as f32 * 6.;
                m.cube(
                    [x, y, 8.],
                    [5., 12. + ((i + row * 9) % 7) as f32, 10.],
                    shade,
                );
                m.cube([x, y + 3., 13.], [5., 1., 1.], 0xffdfaa);
            }
            m.cube([0., y - 3., 8.], [76., 3., 16.], 0xab6738);
        }
        m.cube([0., 94., 2.], [80., 5., 25.], 0xe9af6d);
    });
    k.model("desk", |m| {
        for x in [-34., 34.] {
            for z in [-15., 15.] {
                m.cube([x, 0., z], [5., 34., 5.], 0x76432c);
            }
        }
        m.cube([0., 24., 0.], [72., 9., 34.], 0x8f4b38);
        m.cube([0., 33., 0.], [84., 5., 44.], 0xd59958);
        m.cube([-16., 38., 4.], [29., 1., 20.], 0xffefcf);
        for z in [-1., 3., 7., 11.] {
            m.cube([-16., 39., z], [20., 0.5, 1.], 0x8484ac);
        }
        m.shape([23., 38., -7.], [6., 23., 6.], 0.72, 8, 0x5d5950);
        m.shape([23., 56., -7.], [20., 12., 20.], 0.58, 10, 0xffbf54);
    });
    k.model("awning", |m| {
        for x in [-40., 40.] {
            m.cube([x, 0., 0.], [4., 73., 4.], 0x814c37);
        }
        m.cube([0., 0., 4.], [92., 28., 41.], 0xae5938);
        for i in 0..9 {
            let x = -40. + i as f32 * 10.;
            let color = if i % 2 == 0 { 0xfc664c } else { 0xffe0a4 };
            m.cube([x, 66., 0.], [10., 4., 58.], color);
            m.cube([x, 58., 27.], [10., 11., 4.], color);
            m.shape(
                [x, 28., 5.],
                [9., 10., 12.],
                0.75,
                8,
                if i % 3 == 0 { 0x9ec351 } else { 0xf8b637 },
            );
        }
    });
    k.export()
}
fn read(p: &str) -> Value {
    serde_json::from_slice(&fs::read(p).unwrap()).unwrap()
}
fn theme(id: &str) -> (&'static str, &'static str, &'static str) {
    match id {
        "park" => (
            "#93c964",
            "#5e984e",
            "tree flowers bench fountain tree blossom lamp tent maple",
        ),
        "study" => (
            "#92bd74",
            "#68895d",
            "school blossom tree lamp bench flowers",
        ),
        "social" => ("#b8ae96", "#8c8292", "shop tree tower highrise lamp clinic"),
        "business" => ("#525079", "#292343", "tower lamp lamp highrise shop"),
        "acient" => ("#95ba80", "#527967", "temple blossom maple lamp"),
        "lost" => ("#dfb278", "#a67849", "cottage maple tree studio rock"),
        "desert" => ("#e5af63", "#b77042", "pyramid palm cactus rock"),
        "play" => ("#725f83", "#513560", "wheel tent flowers lamp shop"),
        _ => (
            "#96bc70",
            "#59825b",
            "tree school bench shop blossom flowers",
        ),
    }
}
fn map_layout(m: &Value, disc: &Value, objects: &std::collections::HashMap<&str, &Value>) -> Value {
    let id = m["id"].as_str().unwrap();
    let (light, dark, models) = theme(id);
    let models: Vec<_> = models.split_whitespace().collect();
    let n = |v: &Value| v.as_i64().unwrap() as i32;
    let width = n(&m["dimensions"]["width"]);
    let height = n(&m["dimensions"]["height"]);
    let mut mask = vec![vec![b' '; width as usize / 8]; height as usize / 8];
    for tile in m["backgroundTiles"].as_array().unwrap() {
        let resource = tile["resourceId"].as_str().unwrap();
        let obj = objects[disc["resources"][resource]["sha256"].as_str().unwrap()];
        let image =
            virtual_life_core::bmp::decode(&fs::read(obj["path"].as_str().unwrap()).unwrap())
                .unwrap();
        let left = n(&tile["x"]) as usize;
        let top = n(&tile["y"]) as usize;
        for y in (0..image.height as usize).step_by(8) {
            for x in (0..image.width as usize).step_by(8) {
                let mut votes = [0; 4];
                for j in (1..8).step_by(2) {
                    for i in (1..8).step_by(2) {
                        let a = ((y + j) * image.width as usize + x + i) * 4;
                        let [r, g, b] = std::array::from_fn(|k| image.rgba[a + k] as i32);
                        if matches!(id, "acient" | "desert")
                            && b > 170
                            && b - r >= 70
                            && g > 98
                            && b > g + 20
                        {
                            votes[1] += 1
                        } else if (id == "park" && r > 30 && r < 95 && g > r + 6 && b > g + 5)
                            || (matches!(id, "study" | "lost" | "social")
                                && r > 122
                                && r < 210
                                && (r - g).abs() < 17
                                && (b - g).abs() < 17)
                        {
                            votes[2] += 1
                        } else if g > r + 18 && g > b + 18 {
                            votes[3] += 1
                        }
                    }
                }
                mask[(top + y) / 8][(left + x) / 8] =
                    b" ~.#"[votes.iter().position(|v| *v >= 9).unwrap_or_default()];
            }
        }
    }
    let ground: Vec<_> = mask
        .into_iter()
        .map(|row| String::from_utf8(row).unwrap())
        .collect();
    let chip = &m["chipSize"];
    let origin = &m["chipOrigin"];
    let cells = m["chips"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            let [x, y] = virtual_life_core::chip_center(
                [n(&origin["x"]), n(&origin["y"])],
                [n(&chip["width"]), n(&chip["height"])],
                n(&c["column"]),
                n(&c["row"]),
            );
            [x, y, n(&c["eventId"])]
        })
        .collect::<Vec<_>>();
    let mut props = vec![];
    for y in (0..height).step_by(82) {
        for x in (0..width).step_by(113) {
            let seed = (x as u32).wrapping_mul(2654435761) ^ (y as u32).wrapping_mul(1597334677);
            let px = x + (seed % 46) as i32;
            let py = y + ((seed >> 10) % 36) as i32;
            if px >= width || py >= height || seed % 10 < 2 {
                continue;
            }
            let kind = models[seed as usize % models.len()];
            let small = matches!(kind, "lamp" | "flowers" | "bench" | "cactus");
            let size = if small { 40 } else { 100 };
            if cells
                .iter()
                .any(|[a, b, _]| (a - px).abs() < size && *b > py - size && *b < py + 39)
            {
                continue;
            }
            if matches!(
                ground[(py / 8) as usize].as_bytes()[(px / 8) as usize],
                b'~' | b'.'
            ) {
                continue;
            }
            props.push(json!([
                kind,
                px,
                py,
                0.75 + (seed % 43) as f32 / 100.,
                if seed & 16 == 0 { 0.58 } else { -0.64 }
            ]));
        }
    }
    if id == "park" {
        for (name, x, y, s) in [
            ("tree", 1145, 569, 1.05),
            ("flowers", 1119, 633, 1.4),
            ("lamp", 1107, 691, 0.89),
            ("flowers", 1071, 788, 1.26),
            ("blossom", 1419, 885, 1.16),
            ("tent", 1335, 1008, 1.63),
            ("maple", 1135, 1054, 1.2),
            ("bench", 892, 580, 0.74),
            ("lamp", 953, 589, 0.73),
        ] {
            props.push(json!([name, x, y, s, 0.61]));
        }
    }
    json!({"id":id,"width":width,"height":height,"light":light,"dark":dark,"ground":ground,"props":props,"cells":cells,"chip":chip})
}
fn backdrop(id: &str, variant: usize, place: usize) -> Value {
    let sets = [
        ("#cba278", "#7d5334", "school", "bench"),
        ("#b18b66", "#5b4236", "studio", "lamp"),
        ("#88ba70", "#426242", "school", "blossom"),
        ("#ebba7c", "#806045", "cottage", "tree"),
        ("#92cbd0", "#527492", "clinic", "lamp"),
        ("#cea26e", "#8b4849", "shop", "flowers"),
        ("#575681", "#211e41", "highrise", "lamp"),
        ("#e4cba5", "#937962", "shop", "maple"),
        ("#ffda94", "#bb6750", "studio", "blossom"),
        ("#86bb69", "#5f8e45", "tree", "fountain"),
        ("#626494", "#302347", "tower", "shop"),
        ("#e9b26f", "#8a693d", "palm", "rock"),
        ("#6175ad", "#332553", "temple", "lamp"),
        ("#58bbc6", "#276aa2", "palm", "flowers"),
        ("#ab7c66", "#613537", "tent", "lamp"),
        ("#75589f", "#302446", "wheel", "tent"),
    ];
    let (light, dark, big, small) = sets[place];
    let mut props = vec![];
    let indoor = matches!(place, 0 | 1 | 3 | 4 | 5 | 6 | 7 | 8) && id.contains('/');
    if indoor {
        for i in 0..6 {
            let x = 45 + 110 * i;
            props.push(json!(["window-bay", x, 86, 1.02, 0.]));
            if (i + variant).is_multiple_of(3) || place == 1 && i % 2 == 1 {
                props.push(json!(["bookcase", x, 117, 1.06, 0.]));
            }
        }
        let focus = [
            "books", "books", "globe", "gift", "case", "cup", "laptop", "awning", "easel",
        ][place];
        for i in 0..3 {
            let x = 95 + 218 * i + (variant + i * 5) % 29;
            props.push(json!([
                if i == 1 { focus } else { "desk" },
                x,
                180 + (variant + i) % 4 * 12,
                1.18,
                if i == 0 { -0.46 } else { 0.46 }
            ]));
        }
        for (i, x) in [43, 592].into_iter().enumerate() {
            for (row, item) in ["lamp", "desk", focus].into_iter().enumerate() {
                props.push(json!([
                    item,
                    x,
                    206 + row * 71,
                    1.19,
                    if i == 0 { -0.62 } else { 0.62 }
                ]));
            }
        }
    } else {
        let companion = [
            "books", "globe", "bench", "shop", "case", "awning", "tower", "awning", "easel",
            "flowers", "lamp", "tent", "maple", "rock", "wheel", "awning",
        ][place];
        for i in 0..7 {
            let x = i * 105 + ((i * 139 + variant * 29) % 35);
            let name = match (i + variant) % 5 {
                0 => companion,
                1 | 4 => small,
                _ => big,
            };
            props.push(json!([
                name,
                x,
                98 + (i * 32 + variant * 11) % 67,
                0.91 + ((i * 7 + variant) % 9) as f32 * 0.09,
                if i % 2 == 0 { 0.5 } else { -0.6 }
            ]));
        }
        for (side, x) in [23, 610].into_iter().enumerate() {
            for (i, y) in [216, 305, 376].into_iter().enumerate() {
                let name = [small, companion, "flowers", "lamp"][(side + i + variant) % 4];
                props.push(json!([name, x, y, 1.08, 0.65]));
            }
        }
        let feature = match id {
            "hammer" => "bench",
            "gas" => "palm",
            "fist" => "prize",
            "tracking" => "gift",
            "fire" => "rock",
            "firebee" => "wheel",
            "final" => "highrise",
            "spiritSlots" => "tent",
            _ => companion,
        };
        props.push(json!([
            feature,
            80 + variant * 71 % 480,
            164 + variant * 17 % 54,
            1.32,
            0.5
        ]));
        if id.contains('/') {
            for i in 0..5 {
                let x = 100 + i * 105;
                props.push(json!([
                    if i % 2 == 0 { "flowers" } else { "bench" },
                    x,
                    433 + (i * variant + 5) % 30,
                    1.04,
                    0.57
                ]));
            }
        }
    }
    let props_by_place = [
        [0, 1, 2],
        [0, 9, 1],
        [9, 2, 10],
        [3, 7, 5],
        [4, 3, 1],
        [5, 3, 7],
        [6, 1, 2],
        [7, 5, 6],
        [8, 2, 11],
        [10, 3, 7],
        [1, 6, 11],
        [9, 5, 10],
        [11, 0, 2],
        [9, 10, 7],
        [3, 7, 11],
        [2, 9, 11],
    ];
    let prop = props_by_place[place][variant % 3];
    if id.contains('/') {
        let model = [
            "books", "lamp", "prize", "blossom", "case", "cup", "laptop", "gift", "easel", "globe",
            "flowers", "prize",
        ][prop];
        props.push(json!([
            model,
            if variant.is_multiple_of(2) { 58 } else { 581 },
            405 + variant % 39,
            1.55,
            if variant.is_multiple_of(2) { -0.4 } else { 0.4 }
        ]));
    }
    json!({"id":id,"light":light,"dark":dark,"props":props,"variant":variant,"place":place,"prop":prop})
}
fn main() {
    let dir = std::env::args().nth(1).expect("output directory");
    let dir = Path::new(&dir);
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("kit.glb"), kit()).unwrap();
    let mut scenes = serde_json::Map::new();
    let disc = read("assets/manifest.json");
    let objects = disc["objects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| (o["sha256"].as_str().unwrap(), o))
        .collect();
    type_atlas(dir, &disc, &objects);
    for m in read("assets/catalog/maps.json")["maps"].as_array().unwrap() {
        let id = m["id"].as_str().unwrap();
        scenes.insert(id.into(), map_layout(m, &disc, &objects));
    }
    let mut stage = |id: &str, v: usize, p: usize| {
        scenes.insert(id.into(), backdrop(id, v, p));
    };
    for (i, p) in [7, 9, 6, 2, 10, 11, 11, 11, 12].into_iter().enumerate() {
        stage(&format!("battle-{i}"), i, p);
    }
    for (i, (id, p)) in [
        ("menu", 2),
        ("profile", 9),
        ("main-options", 2),
        ("options", 9),
        ("choice", 12),
        ("final", 6),
        ("tracking", 15),
        ("gas", 13),
        ("hammer", 9),
        ("fist", 0),
        ("fire", 11),
        ("firebee", 10),
        ("spiritSlots", 14),
    ]
    .into_iter()
    .enumerate()
    {
        stage(id, i, p);
    }
    let themes = read("artwork/themes.json");
    for (i, rec) in read("assets/catalog/events.json")["backgrounds"]["records"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let name = rec["text"].as_str().unwrap().to_lowercase();
        stage(
            &format!("event/{name}"),
            i,
            themes["events"][i].as_u64().unwrap() as usize,
        );
    }
    for (i, rec) in read("assets/catalog/rules.json")["endingSummary"]["backgrounds"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|a| a.as_array().unwrap())
        .enumerate()
    {
        let name = rec.as_str().unwrap().rsplit('/').next().unwrap();
        stage(
            &format!("summary/{name}"),
            i,
            themes["careers"][i % 26].as_u64().unwrap() as usize,
        );
    }
    fs::write(
        dir.join("scenes.json"),
        serde_json::to_vec(&scenes).unwrap(),
    )
    .unwrap();
}

// Fit the original disc's outline font to fixed cells. Keep logical advances in the game.
fn type_atlas(dir: &Path, disc: &Value, objects: &std::collections::HashMap<&str, &Value>) {
    use swash::{
        FontRef,
        scale::{Render, ScaleContext, Source},
    };
    let obj = objects[disc["resources"]["cd/data/evaluate/evaluate.ttf"]["sha256"]
        .as_str()
        .unwrap()];
    let bytes = fs::read(obj["path"].as_str().unwrap()).unwrap();
    let font = FontRef::from_index(&bytes, 0).unwrap();
    let mut ctx = ScaleContext::new();
    let mut scaler = ctx.builder(font).size(37.).build();
    let mut atlas = vec![0u8; 4000 * 3040];
    let mut rendered = 0;
    for (index, c) in read("assets/catalog/glyphs.json")["characters"]
        .as_str()
        .unwrap()
        .chars()
        .enumerate()
    {
        if c.is_whitespace() {
            continue;
        }
        let id = legacy_glyph(&bytes, c).unwrap_or(0);
        if id == 0 {
            continue;
        }
        if let Some(img) = Render::new(&[Source::Outline]).render(&mut scaler, id) {
            rendered += 1;
            let w = img.placement.width as usize;
            let h = img.placement.height as usize;
            let x0 = index % 100 * 40 + 40usize.saturating_sub(w) / 2;
            let y0 = index / 100 * 40
                + if c.is_ascii() {
                    (32 - img.placement.top).clamp(0, 39) as usize
                } else {
                    40usize.saturating_sub(h) / 2
                };
            for y in 0..h.min(index / 100 * 40 + 40 - y0) {
                for x in 0..w.min(40) {
                    atlas[(y + y0) * 4000 + x + x0] = img.data[y * w + x];
                }
            }
        }
    }
    assert!(rendered > 7000, "only {rendered} glyphs rendered");
    fs::write(dir.join("glyphs.mask"), atlas).unwrap();
} // The disc's font only provides Microsoft PRC (GBK), cmap format 2.
// Each lead byte points at a subheader, which addresses glyph IDs by trail byte.
fn legacy_glyph(font: &[u8], ch: char) -> Option<u16> {
    let word = |i: usize| u16::from_be_bytes(font[i..i + 2].try_into().unwrap()) as usize;
    let long = |i: usize| word(i) * 65536 + word(i + 2);
    let table = (12..12 + word(4) * 16)
        .step_by(16)
        .find(|&i| &font[i..i + 4] == b"cmap")?;
    let cmap = long(table + 8);
    let sub = cmap + long(cmap + 8);
    assert_eq!(word(sub), 2);
    let mut utf8 = [0; 4];
    let (bytes, _, invalid) = encoding_rs::GBK.encode(ch.encode_utf8(&mut utf8));
    if invalid {
        return None;
    }
    let (lead, trail) = match bytes.as_ref() {
        [a, b] => (*a as usize, *b as usize),
        [b] => (0, *b as usize),
        _ => return None,
    };
    let at = sub + 6 + 512 + word(sub + 6 + lead * 2);
    let index = trail.checked_sub(word(at))?;
    if index >= word(at + 2) {
        return None;
    }
    let id = word(at + 6 + word(at + 6) + index * 2);
    (id != 0).then_some((id + word(at + 4)) as u16)
}
