//! HD-2D shares the original projection, but owns its materials, depth and HDR passes.
use super::*;
use crate::viewport::Page;
const SCENE: &str = include_str!("hd.wgsl");
pub(in crate::world) struct Targets {
    color: w::Texture,
    depth: w::Texture,
    hdr: w::Texture,
    shadow: w::Texture,
}
impl Targets {
    fn new(d: &w::Device, w: u32, h: u32, shadow: u32) -> Self {
        let depth = w::TextureFormat::Depth32Float;
        Self {
            color: gpu::target(d, w, h, w::TextureFormat::Rgba8Unorm),
            depth: gpu::target(d, w, h, depth),
            hdr: gpu::target(d, w, h, w::TextureFormat::Rgba16Float),
            shadow: gpu::target(d, shadow, shadow, depth),
        }
    }
    fn views(&self) -> (w::TextureView, w::TextureView) {
        (
            self.color.create_view(&Default::default()),
            self.depth.create_view(&Default::default()),
        )
    }
}
pub(crate) struct HdPass {
    scene: w::RenderPipeline,
    sun: w::RenderPipeline,
    post: w::RenderPipeline,
    comparison: w::Sampler,
    targets: Targets,
    meshes: HashMap<String, Cached>,
    pixels: Option<(Arc<PixelImage>, w::Buffer)>,
    portraits: HashMap<Box2, Arc<PixelImage>>,
    quad: w::Buffer,
    order: w::Buffer,
}

fn cutout(index: u32) -> [f32; 4] {
    [
        (512 + index % 48 * 32) as f32,
        (3744 + index / 48 * 32) as f32,
        32.,
        32.,
    ]
}
fn billboard(person: &str, dir: u32, frame: u32) -> Option<[f32; 4]> {
    if person == "night" {
        return Some([((frame % 12) * 128) as f32, 3872., 128., 128.]);
    }
    if let Some(n) = [
        "mouse",
        "mouse-grey",
        "mouse-pink",
        "fish",
        "comet",
        "cub",
        "ember",
        "mallet",
        "tinder",
        "skater",
    ]
    .iter()
    .position(|&id| id == person)
    {
        return Some(cutout(48 + n as u32 * 8 + frame % 8));
    }
    let unit = if let Some(n) = person.strip_prefix("mos") {
        40 + n.parse::<u32>().ok()?.checked_sub(1)?
    } else if let Some(n) = person
        .strip_prefix('m')
        .or_else(|| person.strip_prefix('w'))
    {
        let job = n.parse::<u32>().ok()?.checked_sub(1)?;
        if job >= 29 {
            return None;
        }
        let id = job + if person.starts_with('w') { 29 } else { 0 };
        if frame >= 96 {
            return None;
        }
        return Some([
            (frame * 40) as f32,
            (id * 48) as f32,
            if dir >= 2 { -40. } else { 40. },
            48.,
        ]);
    } else {
        let first = person.as_bytes().first()?.checked_sub(b'1')?;
        let role = ["dl", "fd", "sa", "xr", "yb"]
            .iter()
            .position(|&n| Some(n) == person.get(1..))?;
        if first >= 8 {
            return None;
        }
        first as u32 * 5 + role as u32
    };
    if unit >= 55 {
        return None;
    }
    let n = unit * 16 + frame % 16;
    Some([(n % 60 * 64) as f32, (2784 + n / 60 * 64) as f32, 64., 64.])
}
pub(crate) fn portrait(id: &str) -> Option<Box2> {
    let [x, y, _, _] = billboard(id, 0, 60)?;
    Some([x as i32 + 6, y as i32, 27, 27])
}
// The world reads a storage buffer. The UI uses sampled textures, so passing
// the atlas through as a HUD sprite would allocate a second 60 MiB GPU copy.
fn crop_portrait(sheet: &PixelImage, [x, y, w, h]: Box2) -> PixelImage {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for row in y..y + h {
        let first = (row as usize * sheet.width as usize + x as usize) * 4;
        rgba.extend_from_slice(&sheet.rgba[first..first + w as usize * 4]);
    }
    PixelImage {
        width: w as u32,
        height: h as u32,
        rgba,
        indices: None,
    }
}
fn append(data: &mut Vec<f32>, transform: Mat4, placement: [f32; 4], cell: [f32; 4], surface: f32) {
    data.extend(transform.to_cols_array());
    data.extend(transform.inverse().transpose().to_cols_array());
    data.extend(placement);
    data.extend(cell);
    data.extend([surface, 0., 0., 0.]);
}

// The source animation clock owns timing, including job-specific turn and skill lengths.
static CLIPS: std::sync::LazyLock<HashMap<String, u32>> = std::sync::LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../artwork/hd2d/clips.json"))
        .expect("pixel clip lengths")
});
fn actor_pose(stem: &str, frame: u32, fight: bool) -> (u32, u32) {
    let len = CLIPS.get(stem).copied().unwrap_or(24).max(1);
    let progress = |count| frame.min(len - 1) * count / len;
    if fight {
        if stem.ends_with('s') {
            return (0, 48 + progress(8));
        }
        let step = progress(12) as usize;
        let key = match stem.as_bytes().last() {
            Some(b'2') => [48, 88, 89, 90, 91, 65, 66, 68, 69, 71, 73, 75][step],
            Some(b'3') => [48, 76, 77, 78, 92, 93, 94, 95, 69, 70, 72, 75][step],
            Some(b'4') => [48, 65, 66, 67, 77, 79, 80, 79, 78, 77, 76, 48][step],
            _ => 64 + step as u32,
        };
        return (0, key);
    }
    let angle = |b: u8| u32::from(b.saturating_sub(b'a').min(3));
    let bytes = stem.as_bytes();
    let end = angle(*bytes.last().unwrap_or(&b'a'));
    let back = |dir| matches!(dir, 1 | 2);
    let stride = |dir| if back(dir) { 24 } else { 0 };
    if bytes.len() < 6 || bytes.get(3) != Some(&b't') {
        return (end, stride(end) + frame % 24);
    }
    let start = angle(bytes[4]);
    let t = progress(10);
    let dir = if t < 5 { start } else { end };
    let key = if t == 0 || t == 9 {
        stride(dir)
    } else if back(start) == back(end) {
        (if back(dir) { 62 } else { 60 }) + u32::from((3..=6).contains(&t))
    } else {
        56 + if back(start) {
            (8 - t) / 2
        } else {
            (t - 1) / 2
        }
    };
    (dir, key)
}

fn idle(ms: u32) -> u32 {
    // Brief blink between two much longer breathing cycles.
    48 + [
        0, 0, 1, 2, 3, 4, 4, 4, 5, 6, 7, 7, 0, 0, 1, 2, 3, 4, 4, 4, 4, 3, 2, 1,
    ][(ms / 110 % 24) as usize]
}

fn performance(action: &str, ms: u32) -> (u32, f32) {
    if ms >= 2800 {
        return (idle(ms - 2800), 0.);
    }
    let beat = (ms / 100) as usize;
    let mut height = 0.;
    let key = match action {
        "walk" => ms * 24 / 1400 % 24,
        "hurry" => ms * 24 / 700 % 24,
        "jump" => {
            let flight = ((ms as f32 - 760.) / 930.).clamp(0., 1.);
            height = 67. * 4. * flight * (1. - flight);
            match ms {
                400..=549 | 1810..=1919 => 76,
                550..=709 | 1690..=1809 => 92,
                710..=879 | 1560..=1689 => 93,
                880..=1029 | 1410..=1559 => 94,
                1030..=1409 => 95,
                _ => 48,
            }
        }
        "kneel" => [
            48, 48, 48, 48, 76, 76, 77, 78, 79, 80, 81, 81, 81, 81, 81, 81, 81, 81, 81, 81, 81, 80,
            79, 78, 77, 76, 48, 48,
        ][beat],
        "greet" => [
            48, 48, 48, 48, 82, 83, 84, 85, 86, 87, 86, 85, 84, 85, 86, 87, 86, 85, 84, 85, 86, 85,
            84, 83, 82, 48, 48, 48,
        ][beat],
        "use" => [
            48, 48, 48, 48, 88, 88, 89, 89, 90, 90, 91, 91, 91, 91, 91, 90, 90, 90, 91, 91, 91, 91,
            90, 89, 88, 48, 48, 48,
        ][beat],
        _ => idle(ms),
    };
    (key, height)
}

// A spell or reaction can have a completely different silhouette from the
// idle cycle. Keep its decoded frame and palette, replacing only the pixel pitch.
// Pack 64-square sprites sequentially in the atlas scratch area for this pass.
fn live_cutout(d: &Layer, out: &mut Vec<u8>) -> Option<[f32; 4]> {
    const BYTES: usize = 64 * 64 * 4;
    let slot = out.len() / BYTES;
    if slot >= 60 {
        return None;
    }
    let image = d.image.as_ref()?;
    let indices = image.indices.as_ref()?;
    let key = d.key?;
    let [sx, sy, w, h] = d.source;
    if sx < 0
        || sy < 0
        || w <= 0
        || h <= 0
        || sx.checked_add(w)? > image.width as i32
        || sy.checked_add(h)? > image.height as i32
    {
        return None;
    }
    let offset = |x: i32, y: i32| (sy + y) as usize * image.width as usize + (sx + x) as usize;
    let visible = |i: u8| d.mapping.as_ref().map_or(i, |m| m[i as usize]) != key;
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
    for y in 0..h {
        let row = indices.get(offset(0, y)..offset(w, y))?;
        if let Some(first) = row.iter().position(|&i| visible(i)) {
            left = left.min(first as i32);
            top = top.min(y);
            right = right.max(row.iter().rposition(|&i| visible(i))? as i32 + 1);
            bottom = y + 1;
        }
    }
    let span = (right - left).max(bottom - top);
    if span <= 0 {
        return None;
    }
    let width = ((right - left) * 60 / span).max(1);
    let height = ((bottom - top) * 60 / span).max(1);
    let mut sprite = [0u8; BYTES];
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0u32; 3];
            let mut count = 0;
            let start = y * span / 60;
            let col = x * span / 60;
            for v in start..((y + 1) * span / 60).max(start + 1).min(bottom - top) {
                for u in col..((x + 1) * span / 60).max(col + 1).min(right - left) {
                    let i = offset(left + u, top + v);
                    let index = indices[i];
                    if !visible(index) {
                        continue;
                    }
                    let pixel = if let Some(palette) = &d.palette {
                        &palette[index as usize][..3]
                    } else {
                        image.rgba.get(i * 4..i * 4 + 3)?
                    };
                    for c in 0..3 {
                        sum[c] += pixel[c] as u32;
                    }
                    count += 1;
                }
            }
            if count == 0 {
                continue;
            }
            let p = (((62 - height + y) * 64 + (64 - width) / 2 + x) * 4) as usize;
            for c in 0..3 {
                sprite[p + c] = (((sum[c] / count + 8) / 16) * 16 + [3, 1, 9][c]).min(255) as u8;
            }
            sprite[p + 3] = 255;
        }
    }
    let placed = out.len();
    out.extend_from_slice(&sprite);
    for y in 1..63 {
        for x in 1..63 {
            let p = (64 * y + x) * 4;
            if sprite[p + 3] == 0
                && [p - 4, p + 4, p - 256, p + 256]
                    .iter()
                    .any(|&j| sprite[j + 3] > 0)
            {
                out[placed + p..placed + p + 4].copy_from_slice(&[33, 28, 48, 255]);
            }
        }
    }
    Some([0., 4000. + slot as f32 * 64., 64., 64.])
}

fn sprite(d: &Layer, f: &RenderFrame, live: &mut Vec<u8>, ms: u32) -> Option<([f32; 4], [f32; 4])> {
    let id = d.actor()?;
    let stem = d.asset.rsplit('/').next()?.trim_end_matches(".flc");
    let fight = d.asset.contains("/n222/character/");
    let (dir, key) = if fight || d.asset.contains("/charani/") {
        actor_pose(stem, d.frame, fight)
    } else if d.name.starts_with("profile-actor") || matches!(id, "m27" | "w27") {
        (0, idle(ms))
    } else {
        (
            0,
            match id {
                "mallet" => u32::from(d.source[1] > 0),
                "tinder" => d.source[1].max(0) as u32 / 102,
                "comet" => u32::from(stem.ends_with('1')) + 2 * u32::from(stem.ends_with('2')),
                "mouse" | "mouse-pink" | "mouse-grey" => ms / 115,
                _ => d.frame,
            },
        )
    };
    let mut cell = billboard(id, dir, key)?;
    if cell[2] == 32. {
        let [x, y, w, h] = d.destination.map(|n| n as f32);
        return Some(([x + w * 0.5, y + h, w, h], cell));
    }
    let [x, y, _, size] = actor(d, f)?.placement;
    if cell[2] == 64.
        && !stem.ends_with('a')
        && let Some(dynamic) = live_cutout(d, live)
    {
        cell = dynamic;
    }
    let h = if id == "night" {
        size * 116.
    } else if d.asset.contains("/charani/") {
        size * 96.
    } else {
        size * 100.
    };
    Some(([x, y, h * cell[2].abs() / cell[3], h], cell))
}

fn perform(shot: &Shot, ms: u32, rect: [f32; 4], cast: &mut Vec<f32>) {
    let [x, y, sx, sy] = rect;
    let t = (ms as f32 / 2800.).min(1.);
    let pulse = (t * std::f32::consts::PI).sin().max(0.);
    let (pose, jump) = performance(&shot.action, ms);
    let staged = shot.model.starts_with("set-") && shot.actor.len() == 3;
    let mut put = |id: &str, cx: f32, cy: f32, h: f32, dir: u32, key: u32| {
        if let Some(cell) = billboard(id, dir, key) {
            append(
                cast,
                Mat4::IDENTITY,
                [
                    x + cx * sx,
                    y + cy * sy,
                    h * sx * cell[2].abs() / cell[3],
                    h * sy,
                ],
                cell,
                2.,
            );
        }
    };
    if shot.model == "studio" {
        put("m29", 135., 370., 148., 3, idle(ms));
    }
    if !staged {
        return;
    }
    let side = if shot.variant % 2 == 0 { 1. } else { -1. };
    let actor_x = if shot.action == "hurry" {
        // A solo runner crosses the stage. With a second actor at ±88,
        // decelerate on approach and leave room for both silhouettes.
        let travel = if shot.partner.is_empty() {
            260. * t
        } else {
            145. * t * (2. - t)
        };
        320. + side * (145. - travel)
    } else if shot.action == "walk" {
        320. + side * (99. - 100. * t)
    } else {
        320. + side * 48.
    };
    put(
        &shot.actor,
        actor_x,
        349. - jump,
        118.,
        if side > 0. { 0 } else { 3 },
        pose,
    );
    put(
        &shot.partner,
        320. - side * 88.,
        351.,
        120.,
        if side > 0. { 3 } else { 0 },
        performance("greet", ms.saturating_sub(710)).0,
    );
    if shot.title == "怪兽" || shot.title == "雷暴来客" {
        put(
            "mos05",
            220.,
            236. - 25. * pulse,
            155.,
            0,
            (ms / 100) % CLIPS["mos05a"],
        );
    }
    if (1..=48).contains(&shot.prop) {
        let carpet = shot.title == "飞毯";
        let floating = shot.title == "飞碟";
        let (ox, oy, w, h) = if carpet {
            (actor_x, 367. - jump, 145., 51.)
        } else if floating {
            (100. + t * 410., 164. - 18. * pulse, 123., 92.)
        } else {
            (
                actor_x - side * 64.,
                228. - jump * 0.5 - 22. * pulse,
                54. + pulse * 26.,
                54. + pulse * 26.,
            )
        };
        append(
            cast,
            Mat4::IDENTITY,
            [x + ox * sx, y + oy * sy, w * sx, h * sy],
            cutout(shot.prop - 1),
            // Story icons are presented in front of the scenery. The
            // character and physical set retain their regular depth tests.
            11.,
        );
    }
}
impl HdPass {
    pub(crate) fn new(d: &w::Device) -> Self {
        let quad = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]].map(|[x, y]| {
            let mut v = [0f32; 24];
            v[0] = x;
            v[1] = y;
            v[3] = 1.;
            v
        });
        Self {
            scene: gpu::pipeline(d, SCENE, w::TextureFormat::Rgba16Float, true, false),
            sun: gpu::cutout_shadow(d, SCENE),
            post: gpu::pipeline(
                d,
                include_str!("post.wgsl"),
                w::TextureFormat::Rgba8Unorm,
                false,
                false,
            ),
            comparison: d.create_sampler(&w::SamplerDescriptor {
                compare: Some(w::CompareFunction::LessEqual),
                min_filter: w::FilterMode::Linear,
                mag_filter: w::FilterMode::Linear,
                ..Default::default()
            }),
            targets: Targets::new(d, 1, 1, 1),
            meshes: HashMap::new(),
            pixels: None,
            portraits: HashMap::new(),
            quad: gpu::buffer(d, bytemuck::cast_slice(&quad)),
            order: d.create_buffer_init(&w::util::BufferInitDescriptor {
                label: Some("pixel cutouts"),
                contents: bytemuck::cast_slice(&[0u32, 1, 2, 0, 2, 3]),
                usage: w::BufferUsages::INDEX,
            }),
        }
    }
    pub(crate) fn render(
        &mut self,
        d: &w::Device,
        e: &mut w::CommandEncoder,
        f: &RenderFrame,
        art: &Art,
        scale: u32,
        layers: &mut Vec<Layer>,
    ) -> (w::TextureView, w::TextureView) {
        self.meshes
            .retain(|k, v| art.models.get(k).is_some_and(|m| Arc::ptr_eq(m, &v.source)));
        let Some(shot) = art.layouts.get(&f.camera.scene).and_then(|l| l.hd.as_ref()) else {
            return self.targets.views();
        };
        let Some((index, stage, clip)) = scenery(f, art, layers) else {
            return self.targets.views();
        };
        let Some(model) = art.models.get(&stage.key) else {
            return self.targets.views();
        };
        let Some(image) = art.images.get("art/hd2d/pixels") else {
            return self.targets.views();
        };
        if self
            .pixels
            .as_ref()
            .is_none_or(|(im, _)| !Arc::ptr_eq(im, image))
        {
            self.portraits.clear();
            self.pixels = Some((image.clone(), gpu::buffer(d, &image.rgba)));
        }
        for layer in layers.iter_mut().filter(|l| l.name == "pixel-portrait") {
            let portrait = self
                .portraits
                .entry(layer.source)
                .or_insert_with(|| Arc::new(crop_portrait(image, layer.source)));
            layer.image = Some(portrait.clone());
            layer.source[0] = 0;
            layer.source[1] = 0;
        }
        let pixels = &self.pixels.as_ref().unwrap().1;
        let page = f.camera.view.page;
        let [w, h] = f.camera.view.extent();
        let clip = viewport::intersection(clip, [0, 0, w, h]);
        if clip[2] <= 0 || clip[3] <= 0 {
            return self.targets.views();
        }
        let mobile = f.camera.view.portrait() || stage.key.ends_with(".mobile");
        // Render at the authored pixel pitch. The separate UI and glyph pass
        // stays at full device resolution on small displays and review frames.
        let resolution = scale.min(if mobile || page == Page::Reference {
            1
        } else {
            2
        });
        let (width, height) = (w as u32 * resolution, h as u32 * resolution);
        let shadows = if mobile {
            512
        } else if page == Page::Reference {
            768
        } else {
            1024
        };
        if self.targets.hdr.width() != width
            || self.targets.hdr.height() != height
            || self.targets.shadow.width() != shadows
        {
            self.targets = Targets::new(d, width, height, shadows);
        }
        let (color, z) = self.targets.views();
        let hdr = self.targets.hdr.create_view(&Default::default());
        let shadow = self.targets.shadow.create_view(&Default::default());
        let [x, y, sx, sy] = stage.placement;
        let board = layers.iter().any(|l| l.role == Role::Terrain);
        let mut cast = vec![];
        let mut hero = [-9999., -9999., 0., 0.];
        perform(shot, art.hd_ms, stage.placement, &mut cast);
        let mut at = 0;
        let mut i = 0;
        let story = shot.model.starts_with("set-");
        let mut shake = 0.;
        let mut wave = 0.;
        let mut attack = false;
        let mut live = vec![];
        layers.retain(|l| {
            let original = i;
            i += 1;
            if story && l.role == Role::Event {
                if l.name.starts_with("event-background-row-") {
                    wave = 1.;
                }
                if l.name == "event-background" && l.destination[3] >= 268 {
                    shake = (l.destination[1] - l.clip[1]) as f32;
                }
                return false;
            }
            if story && l.role == Role::Summary {
                return false;
            }
            if board
                && matches!(
                    l.role,
                    Role::Terrain | Role::Decoration | Role::Foreground | Role::Decal
                )
            {
                return false;
            }
            if let Some((pos, cell)) = sprite(l, f, &mut live, art.hd_ms) {
                if l.name == "map-player" || l.asset.contains("/n222/character/") {
                    hero = pos;
                }
                attack |= l.asset.contains("/n222/character/") && !l.asset.ends_with("s.flc");
                append(&mut cast, Mat4::IDENTITY, pos, cell, 2.);
                return false;
            }
            if original < index {
                at += 1;
            }
            true
        });
        if !live.is_empty() {
            let upload = d.create_buffer_init(&w::util::BufferInitDescriptor {
                label: Some("HD action cels"),
                contents: &live,
                usage: w::BufferUsages::COPY_SRC,
            });
            e.copy_buffer_to_buffer(&upload, 0, pixels, 4000 * 3840 * 4, live.len() as u64);
        }
        if !cast.is_empty() && hero[2] == 0. {
            hero.copy_from_slice(&cast[32..36]);
        }
        layers.insert(
            at.min(layers.len()),
            Layer {
                role: Role::World,
                clip,
                ..Layer::fill([0, 0, w, h], [255; 4])
            },
        );
        let [_, zoom, yaw, pan, focus, exposure] = shot.camera(art.hd_ms);
        let time = art.hd_ms as f32 / 1000.;
        let pulse = if attack { (time * 49.).sin() * 2. } else { 0. };
        let globals = [
            [w as f32, h as f32, time, shot.light as f32],
            [zoom, yaw, pan + pulse, exposure],
            [
                x + 320. * sx,
                y + 240. * sy,
                if board && hero[3] > 0. {
                    hero[1] - hero[3] * 0.4
                } else {
                    y + focus * sy
                },
                if board { 1. } else { 0. },
            ],
            hero,
            clip.map(|v| v as f32),
            [
                if mobile { 1. } else { 0. },
                wave,
                shake,
                if page == Page::Overview { 1. } else { 0. },
            ],
        ];
        let params = gpu::buffer(d, bytemuck::cast_slice(&globals));
        let mut transforms = vec![];
        let mut batches = vec![];
        for part in &model.parts {
            let first = transforms.len() as u32 / 44;
            for &matrix in &part.instances {
                let center = matrix.transform_point3(part.center);
                let radius = part.radius
                    * matrix
                        .x_axis
                        .length()
                        .max(matrix.z_axis.length())
                        .max(matrix.y_axis.length());
                let pad = (radius * 2. + center.y.abs()) * sx.max(sy) + 80.;
                let u = x + sx * center.x;
                let v = y + sy * (center.z * 0.56 - center.y * 0.8284926);
                if u + pad < 0. || u - pad > w as f32 || v + pad < 0. || v - pad > h as f32 {
                    continue;
                }
                append(
                    &mut transforms,
                    matrix,
                    stage.placement,
                    [0.; 4],
                    part.surface as f32,
                );
            }
            let end = transforms.len() as u32 / 44;
            if end > first {
                batches.push((part.indices.clone(), first..end));
            }
        }
        // The spinning cabinet can be opened on a live map. Its frame uses
        // the same projection as the retained board and sits in front of it.
        let mut bezel = Vec::new();
        let reel_key = f.model_key("hd2d/reels");
        let reel_model = art.models.get(&reel_key);
        if board
            && shot.model == "reels"
            && stage.key != reel_key
            && let Some(rim) = reel_model
            && let Some(panel) = layers
                .iter()
                .find(|l| l.name == "spirit-panel" || l.group == "spirit-panel")
        {
            let [x, y, w, h] = panel.destination.map(|v| v as f32);
            for part in &rim.parts {
                let start = transforms.len() as u32 / 44;
                for &matrix in &part.instances {
                    append(
                        &mut transforms,
                        matrix,
                        [x, y, w / 640., h / 480.],
                        [0.; 4],
                        10.,
                    );
                }
                bezel.push((part.indices.clone(), start..transforms.len() as u32 / 44));
            }
        }
        let first = transforms.len() as u32 / 44;
        transforms.extend(cast);
        let end = transforms.len() as u32 / 44;
        if end == 0 {
            return (color, z);
        }
        let instances = gpu::buffer(d, bytemuck::cast_slice(&transforms));
        let cache = |model: &Arc<Model>| Cached {
            source: model.clone(),
            geometry: gpu::buffer(d, bytemuck::cast_slice(&model.vertices)),
            indices: d.create_buffer_init(&w::util::BufferInitDescriptor {
                label: Some("HD-2D indices"),
                contents: bytemuck::cast_slice(&model.indices),
                usage: w::BufferUsages::INDEX,
            }),
        };
        self.meshes
            .entry(stage.key.clone())
            .or_insert_with(|| cache(model));
        if !bezel.is_empty()
            && let Some(rim) = reel_model
        {
            self.meshes
                .entry(reel_key.clone())
                .or_insert_with(|| cache(rim));
        }
        let mesh = &self.meshes[&stage.key];
        for (step, (pipe, depth)) in [(&self.sun, &shadow), (&self.scene, &z)]
            .into_iter()
            .enumerate()
        {
            let group = |v: &w::Buffer| {
                gpu::bind(
                    d,
                    pipe,
                    0,
                    &[
                        v.as_entire_binding(),
                        instances.as_entire_binding(),
                        params.as_entire_binding(),
                        pixels.as_entire_binding(),
                    ],
                )
            };
            let geometry = group(&mesh.geometry);
            let actors = group(&self.quad);
            let attachment = [gpu::attachment(&hdr)];
            let mut pass = e.begin_render_pass(&w::RenderPassDescriptor {
                color_attachments: if step == 0 { &[] } else { &attachment },
                depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(w::Operations {
                        load: w::LoadOp::Clear(1.),
                        store: w::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(pipe);
            if step == 1 {
                let light = gpu::bind(
                    d,
                    pipe,
                    1,
                    &[
                        w::BindingResource::TextureView(&shadow),
                        w::BindingResource::Sampler(&self.comparison),
                    ],
                );
                pass.set_bind_group(1, &light, &[]);
                let [l, t, b, r] = clip.map(|v| v as u32 * resolution);
                pass.set_scissor_rect(l, t, b, r);
            }
            pass.set_bind_group(0, &geometry, &[]);
            pass.set_index_buffer(mesh.indices.slice(..), w::IndexFormat::Uint32);
            for (idx, range) in &batches {
                pass.draw_indexed(idx.clone(), 0, range.clone());
            }
            if step == 1 && !bezel.is_empty() {
                let rim = &self.meshes[&reel_key];
                let binding = group(&rim.geometry);
                pass.set_bind_group(0, &binding, &[]);
                pass.set_index_buffer(rim.indices.slice(..), w::IndexFormat::Uint32);
                for (idx, range) in &bezel {
                    pass.draw_indexed(idx.clone(), 0, range.clone());
                }
            }
            if first < end {
                pass.set_bind_group(0, &actors, &[]);
                pass.set_index_buffer(self.order.slice(..), w::IndexFormat::Uint32);
                pass.draw_indexed(0..6, 0, first..end);
            }
        }
        let post = gpu::bind(
            d,
            &self.post,
            0,
            &[
                w::BindingResource::TextureView(&hdr),
                w::BindingResource::TextureView(&z),
                params.as_entire_binding(),
            ],
        );
        let mut pass = e.begin_render_pass(&w::RenderPassDescriptor {
            color_attachments: &[gpu::attachment(&color)],
            ..Default::default()
        });
        pass.set_pipeline(&self.post);
        pass.set_bind_group(0, &post, &[]);
        let [l, t, b, r] = clip.map(|v| v as u32 * resolution);
        pass.set_scissor_rect(l, t, b, r);
        pass.draw(0..3, 0..1);
        (color, z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn action_clock_tracks_original_lengths() {
        for (stem, &len) in CLIPS.iter().filter(|(name, _)| {
            name.as_bytes().get(3) == Some(&b't') && name.len() == 6 && !name.ends_with('s')
        }) {
            let (dir, key) = actor_pose(stem, len - 1, false);
            assert_eq!(dir, (stem.as_bytes()[5] - b'a') as u32);
            assert_eq!(key, if matches!(dir, 1 | 2) { 24 } else { 0 });
        }
        assert_eq!(actor_pose("m01w1c", 23, false), (2, 47));
        assert_eq!(actor_pose("m01w1d", 23, false), (3, 23));
        assert_eq!(actor_pose("m01dcf3", 59, true), (0, 75));
        assert_eq!(actor_pose("m01dcf3", 30, true), (0, 94));
        assert_eq!(billboard("m01", 3, 23).unwrap()[2], -40.);
        assert_eq!(performance("kneel", 1220), (81, 0.));
        assert_eq!(performance("jump", 1220).0, 95);
        assert!(performance("jump", 1220).1 > 66.);
        for action in ["walk", "hurry", "kneel", "jump", "use", "greet"] {
            assert_eq!(performance(action, 2800), (48, 0.));
        }
    }

    #[test]
    fn hud_crop_preserves_ink_and_transparency() {
        let sheet = PixelImage {
            width: 6,
            height: 5,
            indices: None,
            rgba: (0..120).collect(),
        };
        let cut = crop_portrait(&sheet, [2, 1, 3, 2]);
        assert_eq!((cut.width, cut.height), (3, 2));
        assert_eq!(
            cut.rgba,
            [&sheet.rgba[32..44], &sheet.rgba[56..68]].concat()
        );
    }
    #[test]
    fn live_cels_use_visible_bounds_and_current_palette() {
        let mut colors = [[0u8; 4]; 256];
        colors[5] = [220, 18, 49, 255];
        let d = Layer {
            image: Some(Arc::new(PixelImage {
                width: 3,
                height: 2,
                rgba: vec![],
                indices: Some(vec![0, 0, 0, 0, 5, 0]),
            })),
            palette: Some(Arc::new(colors)),
            key: Some(0),
            source: [0, 0, 3, 2],
            ..Default::default()
        };
        let mut pixels = vec![];
        for row in 0..2 {
            assert_eq!(
                live_cutout(&d, &mut pixels),
                Some([0., 4000. + 64. * row as f32, 64., 64.])
            );
        }
        let p = (32 * 64 + 32) * 4;
        assert_eq!(&pixels[p..p + 4], &[227, 17, 57, 255]);
        assert_eq!(pixels[3], 0);
        assert_eq!(pixels.len(), 2 * 64 * 64 * 4);
    }

    #[test]
    fn every_billboard_fits_the_color_page() {
        for id in ["m01", "w29", "mos15", "1dl", "8yb"] {
            for frame in 0..96 {
                let [x, y, w, h] = billboard(id, frame % 4, frame).unwrap();
                assert!(x + w.abs() <= 3840. && y + h <= 3744.);
            }
        }
        assert!(billboard("m30", 0, 0).is_none());
        assert_eq!(billboard("night", 0, 11), Some([1408., 3872., 128., 128.]));
        for id in [
            "mouse",
            "mouse-grey",
            "mouse-pink",
            "fish",
            "comet",
            "cub",
            "ember",
            "mallet",
            "tinder",
            "skater",
        ] {
            for frame in 0..8 {
                let [x, y, w, h] = billboard(id, 0, frame).unwrap();
                assert!(x >= 512. && y >= 3744. && x + w <= 2048. && y + h <= 3872.);
            }
        }
    }
}
