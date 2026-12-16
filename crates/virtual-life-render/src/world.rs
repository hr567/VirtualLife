//! Orthographic projection of Blender models into the same aperture as the 2D layers.
use super::*;
use bevy::math::Mat4;
use wgpu::{self as w, util::DeviceExt};
mod hd;
pub(super) use hd::{HdPass, portrait};

struct Cached {
    source: Arc<Model>,
    geometry: w::Buffer,
    indices: w::Buffer,
}
pub struct WorldPass {
    color: w::Texture,
    depth: w::Texture,
    pipe: w::RenderPipeline,
    sunlight: w::RenderPipeline,
    shadows: w::Texture,
    comparison: w::Sampler,
    cache: HashMap<String, Cached>,
    grain: Option<w::Buffer>,
}
struct Draw {
    key: String,
    placement: [f32; 4],
    yaw: f32,
    pose: usize,
    actor: bool,
    slot: Option<u8>,
    scissor: Option<Box2>,
}

fn actor(d: &Layer, f: &RenderFrame) -> Option<Draw> {
    let name = d.actor()?;
    let image = d.image.as_ref()?;
    let [x, y, w, h] = d.destination.map(|v| v as f32);
    let [sx, sy, sw, sh] = d.source;
    if sw < 1 || sh < 1 {
        return None;
    }
    let mut bounds = [sw, sh, 0, 0];
    let key = d.key?;
    let indices = image.indices.as_ref()?;
    // Screen-aligned sprites in the legacy battle files include a variable
    // transparent border. Anchor the rig to the feet inside that border.
    for row in 0..sh {
        let start = ((row + sy) * image.width as i32 + sx) as usize;
        let pixels = indices.get(start..start + sw as usize)?;
        let solid = |&i: &u8| d.mapping.as_ref().map_or(i, |m| m[i as usize]) != key;
        if let Some(first) = pixels.iter().position(solid) {
            bounds[0] = bounds[0].min(first as i32);
            bounds[1] = bounds[1].min(row);
            bounds[2] = bounds[2].max(pixels.iter().rposition(solid)? as i32 + 1);
            bounds[3] = row + 1;
        }
    }
    if bounds[3] <= bounds[1] {
        return None;
    }
    let [l, t, r, b] = bounds.map(|v| v as f32);
    let mut center = x + w * (l + r) * 0.5 / sw as f32;
    let mut base = y + h * b / sh as f32;
    let mut size = h * (b - t) / sh as f32 / 90.;
    let mut yaw = if d.asset.contains("/n222/character/") {
        -0.72
    } else {
        0.38
    };
    let mut pose = d.frame as usize % 24;
    if d.asset.contains("/charani/") {
        let file = d.asset.rsplit('/').next()?.strip_suffix(".flc")?.as_bytes();
        let angle = |ch: u8| match ch {
            b'a' => -0.8f32,
            b'b' => -2.34,
            b'c' => 2.34,
            _ => 0.8,
        };
        yaw = angle(*file.last()?);
        if file.get(3) == Some(&b't') {
            let start = angle(*file.get(4)?);
            let turn = (yaw - start).sin().atan2((yaw - start).cos());
            yaw = start + turn * (d.frame as f32 / 9.).min(1.);
            pose = 0;
        }
        center = x + w * 0.5;
        let child = name.ends_with("27");
        base = y + h * if child { 0.712 } else { 0.752 };
        size = h * if child { 0.00345 } else { 0.00476 };
    } else if d.name.starts_with("profile-actor-") {
        size *= 0.89;
        base -= h * 0.04;
        yaw = -0.38;
    } else if d.asset.contains("/n222/") {
        let attack = d.asset.contains("/character/") && !d.asset.ends_with("s.flc")
            || d.asset.ends_with("b.flc");
        if attack {
            pose = 24 + pose;
        }
    } else if name == "tinder" {
        yaw = -1.18;
        pose = ((sy / 102) * 5) as usize % 24;
        size = h / 95.;
    } else if name == "mallet" {
        yaw = if sy > 0 { 1.03 } else { 0. };
        size = w / 100.;
    } else if name == "comet" {
        yaw = if d.asset.ends_with("1.bmp") {
            -0.31
        } else if d.asset.ends_with("2.bmp") {
            0.31
        } else {
            0.
        };
    } else if name == "cub" {
        size = size.min(w / 82.);
        if !d.asset.ends_with("gau01.flc") {
            pose += 24;
        }
    } else if name == "fish" && d.name == "gas-target" {
        yaw = std::f32::consts::PI;
        size = w / 98.;
        base -= h * 0.12;
    } else if name.starts_with("mouse") {
        size = size.min(w / 114.);
    }
    Some(Draw {
        key: f.model_key(name),
        placement: [center, base, size, size],
        yaw,
        pose,
        actor: true,
        slot: None,
        scissor: None,
    })
}

fn scenery(f: &RenderFrame, art: &Art, layers: &[Layer]) -> Option<(usize, Draw, Box2)> {
    let cam = &f.camera;
    let v = &cam.view;
    let layout = art.layouts.get(&cam.scene)?;
    let hd = art.selected == GraphicsStyle::Hd;
    let mut name = if hd {
        layout.hd.as_ref()?.model.as_str()
    } else {
        layout.stage()?
    };
    let mut resident = None;
    if name == "reels"
        && v.page == viewport::Page::Map
        && let Some((i, l)) = layers
            .iter()
            .enumerate()
            .find(|(_, l)| l.role == Role::Terrain)
        && let Some((id, x, y)) = l.board_tile()
    {
        name = id;
        resident = Some((
            i,
            [
                (l.destination[0] - x) as f32,
                (l.destination[1] - y) as f32,
                1.,
                1.,
            ],
        ));
    }
    let [w, h] = v.extent();
    let mut clip = [0, 0, w, h];
    let (i, placement) = if let Some(board) = resident {
        clip = v.world?.dst;
        board
    } else if hd && name.starts_with("set-") {
        let index = layers
            .iter()
            .position(|l| matches!(l.role, Role::Event | Role::Summary))?;
        let l = &layers[index];
        let mut rect = l.destination;
        if l.role == Role::Event {
            if v.page == viewport::Page::Story {
                rect = v.parts[0].dst;
            } else if v.page == viewport::Page::Reference {
                rect = [70, 31, 500, 268];
            }
        } else if v.page == viewport::Page::Summary && v.portrait() {
            rect = v.parts[0].dst;
        }
        clip = rect;
        let [x, y, w, h] = rect.map(|x| x as f32);
        let scale = (w / 640.).max(h / 480.);
        let center = if l.role == Role::Summary && !v.portrait() {
            0.73
        } else {
            0.5
        };
        (
            index,
            [
                x + w * center - 320. * scale,
                y + h * 0.5 - 240. * scale,
                scale,
                scale,
            ],
        )
    } else if name == "reels" || name == "gallery" || name == "folio" {
        let idx = layers.iter().position(|l| match name {
            "reels" => l.group == "spirit-panel" || l.name == "spirit-panel",
            "folio" => l.role == Role::Summary,
            _ => l.role == Role::Event,
        })?;
        let [x, y, w, h] = layers[idx].destination.map(|p| p as f32);
        (idx, [x, y, w / 640., h / 480.])
    } else if name.starts_with("arcade-") {
        let idx = layers.iter().position(|l| l.role == Role::Board)?;
        let layer = &layers[idx];
        let [x, y, w, h] = layer.destination.map(|p| p as f32);
        clip = layer.clip;
        let [_, _, sw, sh] = layer.source;
        let factor = if layer.refined { 2. } else { 1. };
        (
            idx + 1,
            [
                x,
                y,
                w * factor / sw.max(1) as f32,
                h * factor / sh.max(1) as f32,
            ],
        )
    } else if let Some(i) = layers.iter().position(|d| d.role == Role::Terrain) {
        let (mut x, mut y, mut sx, mut sy) = (0., 0., 1., 1.);
        if let Some(world) = v.world {
            clip = world.dst;
            x = (world.dst[0] - world.src[0]) as f32;
            y = (world.dst[1] - world.src[1]) as f32;
        } else if v.page == viewport::Page::Overview {
            clip = v.base.dst;
            x = clip[0] as f32;
            y = clip[1] as f32;
            sx = clip[2] as f32 / 640.;
            sy = clip[3] as f32 / 480.;
        }
        sx /= cam.columns.max(1) as f32;
        sy /= cam.rows.max(1) as f32;
        (i, [x - sx * cam.x as f32, y - sy * cam.y as f32, sx, sy])
    } else {
        let i = layers
            .iter()
            .position(|d| matches!(d.role, Role::Backdrop | Role::MenuArt))?;
        let d = &layers[i];
        let [x, y, w, h] = d.destination.map(|n| n as f32);
        clip = d.clip;
        if name == "studio" {
            let s = h / 480.;
            (
                i + 1,
                [
                    x + w * 0.5 - s * if v.portrait() { 184. } else { 320. },
                    y,
                    s,
                    s,
                ],
            )
        } else if name == "wardrobe" {
            let [x, y, w, h] = clip.map(|v| v as f32);
            (i + 1, [x, y, w / 275., h / 435.])
        } else {
            (i + 1, [x, y, w / 640., h / 480.])
        }
    };
    Some((
        i,
        Draw {
            key: if hd {
                f.model_key(&format!("hd2d/{name}"))
            } else {
                f.model_key(name)
            },
            placement,
            yaw: 0.,
            pose: 0,
            actor: false,
            slot: None,
            scissor: None,
        },
        clip,
    ))
}

impl WorldPass {
    pub fn new(d: &w::Device) -> Self {
        Self {
            color: gpu::target(d, 1, 1, w::TextureFormat::Rgba8Unorm),
            depth: gpu::target(d, 1, 1, w::TextureFormat::Depth32Float),
            pipe: gpu::pipeline(
                d,
                include_str!("world.wgsl"),
                w::TextureFormat::Rgba8Unorm,
                true,
                false,
            ),
            sunlight: gpu::pipeline(
                d,
                include_str!("world.wgsl"),
                w::TextureFormat::Depth32Float,
                true,
                false,
            ),
            shadows: gpu::target(d, 1, 1, w::TextureFormat::Depth32Float),
            comparison: d.create_sampler(&w::SamplerDescriptor {
                compare: Some(w::CompareFunction::LessEqual),
                min_filter: w::FilterMode::Linear,
                mag_filter: w::FilterMode::Linear,
                ..Default::default()
            }),
            cache: HashMap::new(),
            grain: None,
        }
    }
    pub fn render(
        &mut self,
        d: &w::Device,
        e: &mut w::CommandEncoder,
        f: &RenderFrame,
        art: &Art,
        scale: u32,
        layers: &mut Vec<Layer>,
    ) -> (w::TextureView, w::TextureView) {
        let [w, h] = f.camera.view.extent();
        let mut draws = Vec::new();
        let mut at = layers.len();
        let mut clip = [0, 0, w, h];
        self.cache.retain(|id, c| {
            art.models
                .get(id)
                .is_some_and(|m| Arc::ptr_eq(m, &c.source))
        });
        if art.selected == GraphicsStyle::Diorama
            && f.style == GraphicsStyle::Diorama
            && let Some(satin) = art
                .images
                .get("art/satin")
                .filter(|im| im.width == 128 && im.height == 128)
        {
            self.grain
                .get_or_insert_with(|| gpu::buffer(d, &satin.rgba));
            if let Some((i, stage, b)) = scenery(f, art, layers)
                && art.models.contains_key(&stage.key)
            {
                at = i;
                clip = b;
                let [x, y, sx, sy] = stage.placement;
                draws.push(stage);
                let hero = f.model_key("m27");
                if f.camera.scene == "menu" && art.models.contains_key(&hero) {
                    draws.push(Draw {
                        key: hero,
                        placement: [x + 134. * sx, y + 374. * sy, 1.95 * sx, 1.95 * sy],
                        yaw: -0.42,
                        pose: 4,
                        actor: true,
                        slot: None,
                        scissor: None,
                    });
                }
            }
            let board = !draws.is_empty() && layers.iter().any(|l| l.role == Role::Terrain);
            let portrait = layers
                .iter()
                .find(|l| l.name == "map-player")
                .and_then(Layer::actor)
                .map(|s| f.model_key(s));
            let arcade = !draws.is_empty() && f.camera.view.page == viewport::Page::Arcade;
            let mut kept = 0;
            layers.retain(|layer| {
                if arcade && matches!(layer.name.as_str(), "gas-front" | "fist-front") {
                    return false;
                }
                if board
                    && matches!(
                        layer.role,
                        Role::Terrain | Role::Decoration | Role::Foreground
                    )
                {
                    return false;
                }
                if let Some(draw) = actor(layer, f)
                    && art.models.contains_key(&draw.key)
                {
                    if draws.is_empty() || draws[0].actor {
                        at = at.min(kept);
                    }
                    draws.push(draw);
                    false
                } else {
                    kept += 1;
                    true
                }
            });
            if board && f.camera.view.page == viewport::Page::Map {
                // The board, portrait and each HUD icon share the depth and colour
                // targets but occupy disjoint scissors. Composite at the old layer
                // positions so popups and tooltips still cover the controls.
                if f.camera.scene == "spiritSlots"
                    && let Some(panel) = layers.iter().find(|d| d.name == "spirit-panel")
                    && art.models.contains_key(&f.model_key("reels"))
                {
                    let [x, y, w, h] = panel.destination.map(|v| v as f32);
                    draws.push(Draw {
                        key: f.model_key("reels"),
                        placement: [x, y, w / 640., h / 480.],
                        yaw: 0.,
                        pose: 0,
                        actor: true,
                        slot: None,
                        scissor: None,
                    });
                }
                for draw in &mut draws {
                    draw.scissor = Some(clip);
                }
                for l in layers.iter_mut() {
                    let slot = match l.name.as_str() {
                        "hud-0" => Some(0),
                        "hud-1" => Some(1),
                        "hud-2" => Some(2),
                        "hud-3" => Some(3),
                        "dice-cannon" => Some(4),
                        "hud-help" => Some(5),
                        "portrait" => None,
                        _ => continue,
                    };
                    let [x, y, width, height] = l.destination.map(|v| v as f32);
                    let [cx, cy] = [x + width * 0.5, y + height * 0.5];
                    let (key, placement, yaw) = if let Some(n) = slot {
                        let mut size = if n < 4 {
                            (width / 97.).min(height / 61.)
                        } else {
                            width.min(height) / 90.
                        };
                        let yaw = if n == 4 {
                            (l.frame as f32 * 0.22).sin() * 0.23
                        } else {
                            0.
                        };
                        if n != 4 && l.frame == 2 {
                            size *= 0.9;
                        }
                        let offset = n as f32 * 120. * size;
                        (
                            f.model_key("toolbar"),
                            [
                                cx - offset * yaw.cos(),
                                cy + offset * yaw.sin() * 0.56,
                                size,
                                size,
                            ],
                            yaw,
                        )
                    } else if let Some(key) = &portrait {
                        let size = (width / 68.).min(height / 69.);
                        (key.clone(), [cx, cy + size * 55., size, size], -0.18)
                    } else {
                        continue;
                    };
                    if !art.models.contains_key(&key) {
                        continue;
                    }
                    draws.push(Draw {
                        key,
                        slot,
                        placement,
                        yaw,
                        pose: 0,
                        actor: true,
                        scissor: Some(l.clip),
                    });
                    *l = Layer {
                        role: Role::World,
                        clip: l.clip,
                        ..Layer::fill([0, 0, w, h], [255; 4])
                    };
                }
            }
        }
        let (width, height) = if draws.is_empty() {
            (1, 1)
        } else {
            (w as u32 * scale, h as u32 * scale)
        };
        if self.color.width() != width || self.color.height() != height {
            self.color = gpu::target(d, width, height, w::TextureFormat::Rgba8Unorm);
            self.depth = gpu::target(d, width, height, w::TextureFormat::Depth32Float);
        }
        let color = self.color.create_view(&Default::default());
        let z = self.depth.create_view(&Default::default());
        if draws.is_empty() {
            return (color, z);
        }
        let bounds = [0, 0, w, h];

        layers.insert(
            at.min(layers.len()),
            Layer {
                role: Role::World,
                clip,
                ..Layer::fill(bounds, [255; 4])
            },
        );
        // Keep the depth atlas at logical resolution on large displays.
        let sw = width.min(w as u32 * 2).min(3072);
        let sh = height.min(h as u32 * 2).min(3072);
        if self.shadows.width() != sw || self.shadows.height() != sh {
            self.shadows = gpu::target(d, sw, sh, w::TextureFormat::Depth32Float);
        }
        let shadow = self.shadows.create_view(&Default::default());
        let light = gpu::bind(
            d,
            &self.pipe,
            1,
            &[
                w::BindingResource::TextureView(&shadow),
                w::BindingResource::Sampler(&self.comparison),
            ],
        );
        let mut prepared = Vec::new();
        for draw in draws {
            let model = &art.models[&draw.key];
            let cached = self.cache.entry(draw.key).or_insert_with(|| Cached {
                source: model.clone(),
                geometry: gpu::buffer(d, bytemuck::cast_slice(&model.vertices)),
                indices: d.create_buffer_init(&w::util::BufferInitDescriptor {
                    label: Some("glTF indices"),
                    contents: bytemuck::cast_slice(&model.indices),
                    usage: w::BufferUsages::INDEX,
                }),
            });
            let pose = &model.poses[draw.pose.min(model.poses.len() - 1)];
            let joints: Vec<_> = pose.iter().map(Mat4::to_cols_array).collect();
            let bones = gpu::buffer(d, bytemuck::cast_slice(&joints));
            let mut transforms = Vec::<f32>::new();
            let mut batches = vec![];
            for part in &model.parts {
                if part.slot != draw.slot {
                    continue;
                }
                let first = transforms.len() as u32 / 40;
                for &local in &part.instances {
                    let m = Mat4::from_rotation_y(draw.yaw) * local;
                    if !draw.actor {
                        // Conservative sphere in both camera and light projections.
                        let [x, y, sx, sy] = draw.placement;
                        let p = m.transform_point3(part.center);
                        let r = part.radius
                            * m.x_axis
                                .length()
                                .max(m.y_axis.length())
                                .max(m.z_axis.length());
                        let pad = (r * 1.8 + p.y.abs()) * sx.max(sy) + 6.;
                        let u = x + p.x * sx;
                        let v = y + (p.z * 0.56 - p.y * 0.8284926) * sy;
                        if u + pad < 0. || v + pad < 0. || u - pad > w as f32 || v - pad > h as f32
                        {
                            continue;
                        }
                    }
                    let kind = if draw.actor { 2. } else { part.surface as f32 };
                    transforms.extend(m.to_cols_array());
                    transforms.extend(m.inverse().transpose().to_cols_array());
                    transforms.extend(draw.placement);
                    transforms.extend([w as f32, h as f32, kind, 0.]);
                }
                let end = transforms.len() as u32 / 40;
                if end > first {
                    batches.push((part.indices.clone(), first..end));
                }
            }
            if batches.is_empty() {
                continue;
            }
            let instances = gpu::buffer(d, bytemuck::cast_slice(&transforms));
            let data = [
                cached.geometry.as_entire_binding(),
                instances.as_entire_binding(),
                bones.as_entire_binding(),
                self.grain.as_ref().unwrap().as_entire_binding(),
            ];
            let groups = [
                gpu::bind(d, &self.sunlight, 0, &data[..3]),
                gpu::bind(d, &self.pipe, 0, &data),
            ];
            let scissor = viewport::intersection(bounds, draw.scissor.unwrap_or(bounds));
            if scissor[2] > 0 && scissor[3] > 0 {
                prepared.push((cached.indices.clone(), groups, batches, scissor));
            }
        }
        for (step, (pipeline, depth)) in [(&self.sunlight, &shadow), (&self.pipe, &z)]
            .into_iter()
            .enumerate()
        {
            let attachments = [gpu::attachment(&color)];
            let mut pass = e.begin_render_pass(&w::RenderPassDescriptor {
                color_attachments: if step == 0 { &[] } else { &attachments },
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
            pass.set_pipeline(pipeline);
            if step == 1 {
                pass.set_bind_group(1, &light, &[]);
            }
            for (index, groups, batches, area) in &prepared {
                if step == 1 {
                    let [x, y, w, h] = area.map(|v| v as u32 * scale);
                    pass.set_scissor_rect(x, y, w, h);
                }
                pass.set_bind_group(0, &groups[step], &[]);
                pass.set_index_buffer(index.slice(..), w::IndexFormat::Uint32);
                for (indices, instances) in batches {
                    pass.draw_indexed(indices.clone(), 0, instances.clone());
                }
            }
        }
        (color, z)
    }
}
