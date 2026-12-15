//! Orthographic projection of Blender models into the same aperture as the 2D layers.
use super::*;
use bevy::math::Mat4;
use wgpu::{self as w, util::DeviceExt};

struct Cached {
    source: Arc<Model>,
    geometry: w::Buffer,
    indices: w::Buffer,
}
pub struct WorldPass {
    color: w::Texture,
    depth: w::Texture,
    pipe: w::RenderPipeline,
    cache: HashMap<String, Cached>,
    grain: Option<w::Buffer>,
}
struct Draw {
    key: String,
    placement: [f32; 4],
    yaw: f32,
    pose: usize,
    actor: bool,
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
    } else if name == "mouse" {
        size = size.min(w / 114.);
    }
    Some(Draw {
        key: f.model_key(name),
        placement: [center, base, size, size],
        yaw,
        pose,
        actor: true,
    })
}

fn scenery(f: &RenderFrame, art: &Art, layers: &[Layer]) -> Option<(usize, Draw, Box2)> {
    let cam = &f.camera;
    let v = &cam.view;
    let name = art.layouts.get(&cam.scene)?.model.as_deref()?;
    let [w, h] = v.extent();
    let mut clip = [0, 0, w, h];
    let (i, placement) = if let Some(i) = layers.iter().rposition(|d| d.role == Role::Terrain) {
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
            if v.portrait() {
                return None;
            }
            let s = h / 480.;
            let menu = cam.scene == "menu";
            (
                i,
                [
                    x + w * 0.5 + s * if menu { 277. } else { 283. },
                    y + s * if menu { 65. } else { 30. },
                    s,
                    s,
                ],
            )
        } else if name.starts_with("battle-") {
            (i, [x, y, w / 640., h / 480.])
        } else {
            return None;
        }
    };
    Some((
        i + 1,
        Draw {
            key: f.model_key(name),
            placement,
            yaw: 0.,
            pose: 0,
            actor: false,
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
                draws.push(stage);
            }
            let mut kept = 0;
            layers.retain(|layer| {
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
        let projected = layers.iter().any(|d| d.role == Role::Terrain && d.refined);
        layers.insert(
            at.min(layers.len()),
            Layer {
                role: Role::World,
                frame: u32::from(projected),
                clip,
                ..Layer::fill(bounds, [255; 4])
            },
        );
        let mut pass = e.begin_render_pass(&w::RenderPassDescriptor {
            color_attachments: &[gpu::attachment(&color)],
            depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                view: &z,
                depth_ops: Some(w::Operations {
                    load: w::LoadOp::Clear(1.),
                    store: w::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&self.pipe);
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
                let first = transforms.len() as u32 / 40;
                for &local in &part.instances {
                    let m = Mat4::from_rotation_y(draw.yaw) * local;
                    let kinds: &[f32] = if draw.actor {
                        &[3., 2.]
                    } else if part.tile {
                        &[1.]
                    } else {
                        if projected { &[0.] } else { &[4.] }
                    };
                    for &kind in kinds {
                        transforms.extend(m.to_cols_array());
                        transforms.extend(m.inverse().transpose().to_cols_array());
                        transforms.extend(draw.placement);
                        transforms.extend([w as f32, h as f32, kind, 0.]);
                    }
                }
                batches.push((part.indices.clone(), first..transforms.len() as u32 / 40));
            }
            let instances = gpu::buffer(d, bytemuck::cast_slice(&transforms));
            let group = gpu::bind(
                d,
                &self.pipe,
                0,
                &[
                    cached.geometry.as_entire_binding(),
                    instances.as_entire_binding(),
                    bones.as_entire_binding(),
                    self.grain.as_ref().unwrap().as_entire_binding(),
                ],
            );
            pass.set_bind_group(0, &group, &[]);
            pass.set_index_buffer(cached.indices.slice(..), w::IndexFormat::Uint32);
            for (indices, instances) in batches {
                pass.draw_indexed(indices, 0, instances);
            }
        }
        drop(pass);
        (color, z)
    }
}
