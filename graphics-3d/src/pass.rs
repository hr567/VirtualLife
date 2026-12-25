//! Orthographic projection of Blender models into the same aperture as the 2D layers.
use bevy::math::Mat4;
use std::{collections::HashMap, sync::Arc};
use virtual_life_render_common::{gpu::Cached, *};
use wgpu::{self as w, util::DeviceExt};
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
use virtual_life_render_common::placement::*;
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
