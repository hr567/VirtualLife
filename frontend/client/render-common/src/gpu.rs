use crate::Model;
use std::sync::Arc;
use wgpu::{self as w, util::DeviceExt};
pub struct Cached {
    pub source: Arc<Model>,
    pub geometry: w::Buffer,
    pub indices: w::Buffer,
}
pub fn pipeline(
    device: &w::Device,
    source: &str,
    format: w::TextureFormat,
    depth: bool,
    blend: bool,
) -> w::RenderPipeline {
    let fragment = (format != w::TextureFormat::Depth32Float).then_some("fs");
    make_pipeline(device, source, format, depth, blend, fragment)
}
pub fn cutout_shadow(d: &w::Device, source: &str) -> w::RenderPipeline {
    make_pipeline(
        d,
        source,
        w::TextureFormat::Depth32Float,
        true,
        false,
        Some("sun_fs"),
    )
}
pub fn make_pipeline(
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
pub fn buffer(device: &w::Device, data: &[u8]) -> w::Buffer {
    device.create_buffer_init(&w::util::BufferInitDescriptor {
        label: Some("scene"),
        contents: data,
        usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_DST,
    })
}
pub fn bind(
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
pub fn target(d: &w::Device, width: u32, height: u32, format: w::TextureFormat) -> w::Texture {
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
pub fn attachment(view: &w::TextureView) -> Option<w::RenderPassColorAttachment<'_>> {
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
