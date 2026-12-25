//! HD-2D shares the original projection, but owns its materials, depth and HDR passes.
use bevy::math::Mat4;
use std::{collections::HashMap, sync::Arc};
use viewport::Page;
use virtual_life_render_common::placement::{actor, scenery};
use virtual_life_render_common::{gpu::Cached, *};
use wgpu::{self as w, util::DeviceExt};
const SCENE: &str = include_str!("hd.wgsl");
struct Targets {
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
pub struct HdPass {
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

mod animation;
pub use animation::*;

impl HdPass {
    pub fn new(d: &w::Device) -> Self {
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
    pub fn render(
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
