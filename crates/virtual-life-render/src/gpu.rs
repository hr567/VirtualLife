//! WebGPU passes run in Bevy's render graph and share its device, surface and queue.
use super::*;
use crate::compose::compose;
use crate::world::{HdPass, WorldPass};
use bevy::{
    prelude::*,
    render::{
        Extract, ExtractSchedule, RenderApp, RenderStartup,
        renderer::{RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue},
        view::ExtractedWindow,
    },
};
use wgpu::{self as w, util::DeviceExt};
#[derive(Clone, Debug, PartialEq, Eq, Hash, bevy::ecs::schedule::ScheduleLabel)]
struct GameView;
pub struct GameRenderPlugin;
impl Plugin for GameRenderPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SurfaceSize>()
            .init_resource::<DisplayFrame>()
            .init_resource::<Art>()
            .init_resource::<Receipt>();
        app.add_systems(Startup, |mut commands: Commands| {
            commands.spawn((
                Camera2d,
                bevy::render::camera::CameraRenderGraph::new(GameView),
                bevy::render::view::Msaa::Off,
            ));
        });
        let render = app.sub_app_mut(RenderApp);
        render.init_schedule(GameView);
        render
            .add_systems(ExtractSchedule, extract)
            .add_systems(
                bevy::render::Render,
                size_surface
                    .before(bevy::render::view::create_surfaces)
                    .before(bevy::render::view::prepare_windows),
            )
            .add_systems(RenderStartup, initialize)
            .add_systems(RenderGraph, draw.in_set(RenderGraphSystems::Finish));
    }
}
fn extract(
    mut commands: Commands,
    size: Extract<Res<SurfaceSize>>,
    frame: Extract<Res<DisplayFrame>>,
    art: Extract<Res<Art>>,
    receipt: Extract<Res<Receipt>>,
) {
    if size.is_changed() {
        commands.insert_resource(**size);
    }
    if frame.is_changed() {
        commands.insert_resource(frame.clone());
    }
    if art.is_changed() {
        commands.insert_resource(art.clone());
    }
    if receipt.is_added() {
        commands.insert_resource(receipt.clone());
    }
}
fn initialize(mut commands: Commands, device: Res<RenderDevice>) {
    commands.insert_resource(Renderer::new(device.wgpu_device()));
}
fn draw(
    mut renderer: ResMut<Renderer>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    frame: Option<Res<DisplayFrame>>,
    art: Option<Res<Art>>,
    receipt: Option<Res<Receipt>>,
    mut windows: Query<&mut ExtractedWindow>,
) {
    let (Some(frame), Some(art), Some(receipt)) = (frame, art, receipt) else {
        return;
    };
    for mut window in &mut windows {
        let Some(surface) = window.swap_chain_texture.as_ref() else {
            continue;
        };
        let surface = &surface.texture;
        renderer.draw(
            device.wgpu_device(),
            &queue,
            &frame.0,
            &art,
            surface,
            &receipt,
        );
        window.present(&queue);
    }
}
pub(crate) fn pipeline(
    device: &w::Device,
    source: &str,
    format: w::TextureFormat,
    depth: bool,
    blend: bool,
) -> w::RenderPipeline {
    let fragment = (format != w::TextureFormat::Depth32Float).then_some("fs");
    make_pipeline(device, source, format, depth, blend, fragment)
}
pub(crate) fn cutout_shadow(d: &w::Device, source: &str) -> w::RenderPipeline {
    make_pipeline(
        d,
        source,
        w::TextureFormat::Depth32Float,
        true,
        false,
        Some("sun_fs"),
    )
}
fn make_pipeline(
    device: &w::Device,
    source: &str,
    format: w::TextureFormat,
    depth: bool,
    blend: bool,
    fragment: Option<&str>,
) -> w::RenderPipeline {
    let shader = device.create_shader_module(w::ShaderModuleDescriptor {
        label: Some("Virtual Life"),
        source: w::ShaderSource::Wgsl(source.into()),
    });
    let shadow = format == w::TextureFormat::Depth32Float;
    let targets = [Some(w::ColorTargetState {
        format,
        blend: blend.then_some(w::BlendState::ALPHA_BLENDING),
        write_mask: w::ColorWrites::ALL,
    })];
    device.create_render_pipeline(&w::RenderPipelineDescriptor {
        label: Some("Virtual Life"),
        layout: None,
        vertex: w::VertexState {
            module: &shader,
            entry_point: Some(if shadow { "sun_vs" } else { "vs" }),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: fragment.map(|entry| w::FragmentState {
            module: &shader,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            targets: if shadow { &[] } else { &targets },
        }),
        primitive: Default::default(),
        depth_stencil: depth.then_some(w::DepthStencilState {
            format: w::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(w::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}
pub(crate) fn buffer(device: &w::Device, data: &[u8]) -> w::Buffer {
    device.create_buffer_init(&w::util::BufferInitDescriptor {
        label: Some("scene"),
        contents: data,
        usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_DST,
    })
}
pub(crate) fn bind(
    device: &w::Device,
    pipeline: &w::RenderPipeline,
    group: u32,
    resources: &[w::BindingResource],
) -> w::BindGroup {
    let entries: Vec<_> = resources
        .iter()
        .enumerate()
        .map(|(i, r)| w::BindGroupEntry {
            binding: i as u32,
            resource: r.clone(),
        })
        .collect();
    device.create_bind_group(&w::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(group),
        entries: &entries,
    })
}
pub(crate) fn target(
    d: &w::Device,
    width: u32,
    height: u32,
    format: w::TextureFormat,
) -> w::Texture {
    d.create_texture(&w::TextureDescriptor {
        label: Some("retained"),
        size: w::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: w::TextureDimension::D2,
        format,
        usage: w::TextureUsages::RENDER_ATTACHMENT
            | w::TextureUsages::TEXTURE_BINDING
            | w::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}
pub(crate) fn attachment(view: &w::TextureView) -> Option<w::RenderPassColorAttachment<'_>> {
    Some(w::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: w::Operations {
            load: w::LoadOp::Clear(w::Color::BLACK),
            store: w::StoreOp::Store,
        },
    })
}
const LAYER_SHADERS: [&str; 3] = ["fs", "original", "unscaled"];

struct Cached {
    image: Arc<PixelImage>,
    binding: [w::BindGroup; LAYER_SHADERS.len()],
    palette: Option<Box<Palette>>,
    bytes: usize,
    used: u64,
}
#[derive(Resource)]
struct Renderer {
    layers: [w::RenderPipeline; LAYER_SHADERS.len()],
    present: Option<(w::TextureFormat, w::RenderPipeline)>,
    textures: HashMap<usize, Cached>,
    blank: Arc<PixelImage>,
    sequence: u64,
    last: Option<(u64, u64, u32, [i32; 2], u32)>,
    output: w::Texture,
    world: WorldPass,
    hd: Option<HdPass>,
    draws: Option<w::Buffer>,
    palettes: Option<w::Buffer>,
    blit: Option<([[i32; 4]; 3], w::BindGroup)>,
}
impl Renderer {
    fn new(d: &w::Device) -> Self {
        Self {
            layers: LAYER_SHADERS.map(|entry| {
                make_pipeline(
                    d,
                    include_str!("layers.wgsl"),
                    w::TextureFormat::Rgba8Unorm,
                    false,
                    true,
                    Some(entry),
                )
            }),
            present: None,
            textures: HashMap::new(),
            blank: Arc::new(PixelImage {
                width: 1,
                height: 1,
                rgba: vec![255; 4],
                indices: None,
            }),
            last: None,
            sequence: 0,
            output: target(d, 640, 480, w::TextureFormat::Rgba8Unorm),
            world: WorldPass::new(d),
            hd: None,
            draws: None,
            palettes: None,
            blit: None,
        }
    }
    fn cache(&mut self, d: &w::Device, q: &w::Queue, image: &Arc<PixelImage>) -> usize {
        let id = Arc::as_ptr(image) as usize;
        let entry = self.textures.entry(id).or_insert_with(|| {
            let indexed = image.indices.is_some();
            let (format, bytes, stride) = if let Some(indices) = image.indices.as_ref() {
                (w::TextureFormat::R8Uint, indices, image.width)
            } else {
                (w::TextureFormat::Rgba8Uint, &image.rgba, image.width * 4)
            };
            let size = w::Extent3d {
                width: image.width,
                height: image.height,
                depth_or_array_layers: 1,
            };
            let texture = d.create_texture(&w::TextureDescriptor {
                label: Some("art"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: w::TextureDimension::D2,
                format,
                usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            q.write_texture(
                texture.as_image_copy(),
                bytes,
                w::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
                size,
            );
            let palette = (indexed && !image.rgba.is_empty()).then(|| {
                let mut colors = Box::new([[0; 4]; 256]);
                for (&index, pixel) in bytes.iter().zip(image.rgba.as_chunks::<4>().0) {
                    colors[index as usize] = *pixel;
                }
                colors
            });
            // WebGPU's inferred bind group layouts are pipeline-specific.
            let view = texture.create_view(&Default::default());
            let binding = self
                .layers
                .each_ref()
                .map(|pipeline| bind(d, pipeline, 1, &[w::BindingResource::TextureView(&view)]));
            Cached {
                image: image.clone(),
                binding,
                palette,
                bytes: bytes.len(),
                used: self.sequence,
            }
        });
        entry.used = self.sequence;
        id
    }
    fn draw(
        &mut self,
        d: &w::Device,
        q: &w::Queue,
        f: &RenderFrame,
        art: &Art,
        surface: &w::Texture,
        receipt: &Receipt,
    ) {
        let [w, h] = f.camera.view.extent();
        let (width, height) = (w as u32, h as u32);
        let original =
            f.style == GraphicsStyle::Original || art.selected == GraphicsStyle::Original;
        let scale = if original {
            1
        } else if surface.width() > width * 2 && surface.height() > height * 2 {
            4
        } else {
            2
        };
        let cap = (d.limits().max_texture_dimension_2d / width.max(height)).max(1);
        let mut scale = scale.min(cap);
        while scale > 1 && width * height * scale * scale > 12_000_000 {
            scale -= 1;
        }
        let hd = art.selected == GraphicsStyle::Hd && f.style != GraphicsStyle::Original;
        let phase = if hd && !f.camera.scene.is_empty() {
            art.hd_ms
        } else {
            0
        };
        let key = (f.revision, art.generation, scale, [w, h], phase);
        let mut encoder = d.create_command_encoder(&Default::default());
        let redraw = self.last != Some(key);
        if redraw {
            self.sequence += 1;
            if self.output.width() != width * scale || self.output.height() != height * scale {
                self.blit = None;
                self.output = target(
                    d,
                    width * scale,
                    height * scale,
                    w::TextureFormat::Rgba8Unorm,
                );
            }
            let mut layers = compose(f, art);
            let world = if hd {
                self.hd.get_or_insert_with(|| HdPass::new(d)).render(
                    d,
                    &mut encoder,
                    f,
                    art,
                    scale,
                    &mut layers,
                )
            } else {
                // Keep compiled pipelines across a temporary loading frame.
                if f.style != GraphicsStyle::Hd || art.fallback {
                    self.hd = None;
                }
                self.world
                    .render(d, &mut encoder, f, art, scale, &mut layers)
            };
            let mut commands = Vec::<i32>::with_capacity(layers.len() * 28);
            let mut palettes = Vec::<i32>::new();
            let mut ids = vec![];
            for layer in &layers {
                let blank = self.blank.clone();
                let image = layer.image.as_ref().unwrap_or(&blank);
                if image.width == 0
                    || image.height == 0
                    || layer.clip[2] <= 0
                    || layer.clip[3] <= 0
                    || layer.destination[2] <= 0
                    || layer.destination[3] <= 0
                {
                    continue;
                }
                let id = self.cache(d, q, image);
                let kind = match layer.role {
                    Role::Fill => 1,
                    Role::Panel => 2,
                    Role::World => 3,
                    Role::Shadow => 4,
                    Role::Light => 5,
                    Role::Glyph => 6,
                    Role::Decal => 8,
                    Role::Surround => 9,
                    Role::MenuArt => 10,
                    Role::Art => 7,
                    _ if layer.refined => 7,
                    _ => 0,
                };
                let modern =
                    f.style == GraphicsStyle::Diorama && art.selected == GraphicsStyle::Diorama;
                let label = if layer.group.is_empty() {
                    layer.name.as_str()
                } else {
                    layer.group.as_str()
                };
                let panel = match label {
                    "pixel-portrait" if hd => 4,
                    "dice-cannon" if hd => 5,
                    "hud-help" if hd => 6,
                    "spirit-description" | "spirit-die-help" if hd => 7,
                    _ if hd && (label.ends_with("-goal") || label.ends_with("-help")) => 6,
                    _ if hd
                        && (label.contains("background")
                            || label.contains("panel")
                            || label.contains("button")
                            || matches!(
                                layer.role,
                                Role::Control(_) | Role::Hud | Role::Status | Role::Backdrop
                            )) =>
                    {
                        3
                    }
                    "pm06a012" | "pm06a010" | "hud-faceback" => 1,
                    _ => 0,
                };
                commands.extend([w, h, if hd { 2 } else { i32::from(modern) }, panel]);
                commands.extend(layer.destination);
                commands.extend(layer.clip);
                commands.extend(layer.source);
                commands.extend(layer.diamond);
                commands.extend([
                    kind,
                    i32::from_le_bytes(layer.color),
                    i32::from(layer.repeat),
                    scale as i32,
                ]);
                commands.extend([
                    i32::from(image.indices.is_some() && layer.role != Role::Glyph),
                    i32::from(!original),
                    layer.frame as i32,
                    palettes.len() as i32,
                ]);
                let cached = &self.textures[&id];
                if let Some(table) = layer.palette.as_deref().or(cached.palette.as_deref()) {
                    for (i, c) in table.iter().enumerate() {
                        let index = layer.mapping.as_ref().map_or(i as u8, |m| m[i]);
                        palettes.push(if Some(index) == layer.key {
                            0
                        } else {
                            i32::from_le_bytes(*c)
                        });
                    }
                }
                // Keep the common original layers independent of the expensive
                // filtering and panel shaders, especially on software adapters.
                let shader = match kind {
                    _ if !original => 0,
                    0 if !layer.repeat && layer.source[2..] == layer.destination[2..] => 2,
                    1 | 3 => 2,
                    0 | 9 => 1,
                    _ => 0,
                };
                ids.push((id, shader));
            }
            if !ids.is_empty() {
                if palettes.is_empty() {
                    palettes.push(0);
                }
                for (target, data) in [
                    (&mut self.draws, &commands),
                    (&mut self.palettes, &palettes),
                ] {
                    let bytes = bytemuck::cast_slice(data);
                    if target
                        .as_ref()
                        .is_none_or(|b| b.size() < bytes.len() as u64)
                    {
                        *target = Some(d.create_buffer(&w::BufferDescriptor {
                            label: Some("layer data"),
                            usage: w::BufferUsages::COPY_DST | w::BufferUsages::STORAGE,
                            size: bytes.len().next_power_of_two() as u64,
                            mapped_at_creation: false,
                        }));
                    }
                    q.write_buffer(target.as_ref().unwrap(), 0, bytes);
                }
            }
            let view = self.output.create_view(&Default::default());
            let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
                color_attachments: &[attachment(&view)],
                ..Default::default()
            });
            if !ids.is_empty() {
                let headers = self.layers.each_ref().map(|pipeline| {
                    bind(
                        d,
                        pipeline,
                        0,
                        &[
                            self.draws.as_ref().unwrap().as_entire_binding(),
                            w::BindingResource::TextureView(&world.0),
                            w::BindingResource::TextureView(&world.1),
                            self.palettes.as_ref().unwrap().as_entire_binding(),
                        ],
                    )
                });
                let mut active = None;
                let mut i = 0;
                while i < ids.len() {
                    let end = i + ids[i..].iter().take_while(|id| **id == ids[i]).count();
                    let (id, pipeline) = ids[i];
                    if active != Some(pipeline) {
                        pass.set_pipeline(&self.layers[pipeline]);
                        pass.set_bind_group(0, &headers[pipeline], &[]);
                        active = Some(pipeline);
                    }
                    pass.set_bind_group(1, &self.textures[&id].binding[pipeline], &[]);
                    pass.draw(0..6, i as u32..end as u32);
                    i = end;
                }
            }
            drop(pass);
            let mut total: usize = self.textures.values().map(|v| v.bytes).sum();
            self.textures.retain(|_, v| {
                let active = v.used == self.sequence;
                let keep = active
                    || (Arc::strong_count(&v.image) > 1
                        && self.sequence - v.used < 30
                        && total < 96 * 1024 * 1024);
                if !keep {
                    total -= v.bytes;
                }
                keep
            });
            self.last = Some(key);
        }
        let format = surface.format();
        if self.present.as_ref().is_none_or(|(fmt, _)| *fmt != format) {
            self.blit = None;
            self.present = Some((
                format,
                pipeline(d, include_str!("present.wgsl"), format, false, false),
            ));
        }
        let pipe = &self.present.as_ref().unwrap().1;
        let view = surface.create_view(&Default::default());

        let (src, dst) = f
            .transform
            .map(|(s, t)| {
                let base = f.camera.view.base;
                if base.src[2] > 0 {
                    (base.project(s), base.project(t))
                } else {
                    (s, t)
                }
            })
            .unwrap_or(([0, 0, w, h], [0, 0, w, h]));
        let params = [
            src,
            dst,
            [
                surface.width() as i32,
                surface.height() as i32,
                scale as i32,
                i32::from(format.is_srgb()),
            ],
        ];
        if self
            .blit
            .as_ref()
            .is_none_or(|(previous, _)| previous != &params)
        {
            let source = self.output.create_view(&Default::default());
            let info = buffer(d, bytemuck::cast_slice(&params));
            let group = bind(
                d,
                pipe,
                0,
                &[
                    w::BindingResource::TextureView(&source),
                    info.as_entire_binding(),
                ],
            );
            self.blit = Some((params, group));
        }
        {
            let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
                color_attachments: &[attachment(&view)],
                ..Default::default()
            });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &self.blit.as_ref().unwrap().1, &[]);
            pass.draw(0..3, 0..1);
        }
        q.submit([encoder.finish()]);
        receipt.record(
            f.revision,
            art.generation,
            self.textures.values().map(|v| v.bytes).sum(),
            self.sequence,
        );
    }
}

// winit reports CSS dimensions on some web targets. Only override the render
// world's swap chain extent, leaving pointer coordinates and layout in CSS px.
fn size_surface(
    extent: Res<SurfaceSize>,
    mut windows: Query<&mut ExtractedWindow>,
    mut previous: Local<Option<SurfaceSize>>,
) {
    if extent.0 == 0 || extent.1 == 0 {
        return;
    }
    for mut w in &mut windows {
        w.physical_width = extent.0;
        w.physical_height = extent.1;
        w.size_changed = previous.as_ref() != Some(&*extent);
        *previous = Some(*extent);
    }
}
