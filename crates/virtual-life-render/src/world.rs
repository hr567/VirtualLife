use super::*;
use std::collections::BTreeMap;
use std::ops::Range;
use wgpu as w;

type Models = BTreeMap<String, Range<u32>>;
fn parse(bytes: &[u8]) -> Option<(Models, &[u8])> {
    let word =
        |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize);
    if bytes.get(..4)? != b"glTF" || word(4)? != 2 || word(8)? != bytes.len() {
        return None;
    }
    let end = word(12)?.checked_add(20)?;
    let meta: serde_json::Value = serde_json::from_slice(bytes.get(20..end)?).ok()?;
    let bin = bytes.get(end.checked_add(8)?..)?;
    if bin.len() != word(end)? || !bin.len().is_multiple_of(48) {
        return None;
    }
    let mut models = Models::new();
    for node in meta["nodes"].as_array()? {
        let mesh = node["mesh"].as_u64()? as usize;
        let accessor = &meta["accessors"][mesh.checked_mul(3)?];
        let first = u32::try_from(accessor["byteOffset"].as_u64()?).ok()? / 48;
        let last = first.checked_add(u32::try_from(accessor["count"].as_u64()?).ok()?)?;
        if last as usize > bin.len() / 48 || last == first {
            return None;
        }
        models.insert(node["name"].as_str()?.to_owned(), first..last);
    }
    models.contains_key("paving").then_some((models, bin))
}
pub fn validate_kit(bytes: &[u8]) -> bool {
    parse(bytes).is_some()
}

struct Kit {
    source: Arc<Vec<u8>>,
    models: Models,
    vertices: w::Buffer,
    pipeline: w::RenderPipeline,
}
pub struct WorldPass {
    color: w::Texture,
    depth: w::Texture,
    kit: Option<Kit>,
    last: Option<(CameraState, u32, u64)>,
}
fn rgb(hex: &str) -> [f32; 4] {
    let n = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or_default();
    [
        (n >> 16) as f32 / 255.,
        ((n >> 8) & 255) as f32 / 255.,
        (n & 255) as f32 / 255.,
        1.,
    ]
}
impl WorldPass {
    pub fn new(d: &w::Device) -> Self {
        Self {
            color: gpu::target(d, 1, 1, w::TextureFormat::Rgba8Unorm),
            depth: gpu::target(d, 1, 1, w::TextureFormat::Depth32Float),
            kit: None,
            last: None,
        }
    }
    pub fn render(
        &mut self,
        d: &w::Device,
        e: &mut w::CommandEncoder,
        f: &RenderFrame,
        a: &Art,
        scale: u32,
    ) -> (w::TextureView, w::TextureView) {
        let cam = &f.camera;
        let key = (cam.clone(), scale, a.generation);
        if a.selected == GraphicsStyle::Diorama
            && f.style != GraphicsStyle::Original
            && let (Some(bytes), Some(layout)) = (&a.kit, a.layouts.get(&cam.scene))
        {
            if self.last.as_ref() != Some(&key) {
                if self
                    .kit
                    .as_ref()
                    .is_none_or(|k| !Arc::ptr_eq(bytes, &k.source))
                    && let Some((models, bin)) = parse(bytes)
                {
                    self.kit = Some(Kit {
                        source: bytes.clone(),
                        models,
                        vertices: gpu::buffer(d, bin),
                        pipeline: gpu::pipeline(
                            d,
                            include_str!("world.wgsl"),
                            w::TextureFormat::Rgba8Unorm,
                            true,
                            false,
                        ),
                    });
                }
                if self.color.width() != 640 * scale {
                    self.color =
                        gpu::target(d, 640 * scale, 480 * scale, w::TextureFormat::Rgba8Unorm);
                    self.depth =
                        gpu::target(d, 640 * scale, 480 * scale, w::TextureFormat::Depth32Float);
                }
                if let Some(kit) = &self.kit {
                    stage(d, e, kit, cam, layout, &self.color, &self.depth);
                    self.last = Some(key);
                }
            }
        } else if self.kit.is_some() {
            *self = Self::new(d);
        }
        (
            self.color.create_view(&Default::default()),
            self.depth.create_view(&Default::default()),
        )
    }
}
fn stage(
    d: &w::Device,
    e: &mut w::CommandEncoder,
    kit: &Kit,
    c: &CameraState,
    l: &Layout,
    color: &w::Texture,
    depth: &w::Texture,
) {
    let extent = [640. * c.columns.max(1) as f32, 480. * c.rows.max(1) as f32];
    let visible = |x: f32, y: f32| {
        x >= c.x as f32 - 190.
            && x <= c.x as f32 + extent[0] + 190.
            && y >= c.y as f32 - 150.
            && y <= c.y as f32 + extent[1] + 360.
    };
    let mut groups = BTreeMap::<&str, Vec<[f32; 4]>>::new();
    for (name, x, y, size, turn) in &l.props {
        if visible(*x, *y) {
            groups.entry(name).or_default().push([*x, *y, *size, *turn]);
        }
    }
    for xy in &l.cells {
        if let [x, y, ..] = xy[..]
            && visible(x as f32, y as f32)
        {
            groups.entry("paving").or_default().push([
                x as f32,
                y as f32,
                l.chip.width as f32 / 181.,
                std::f32::consts::FRAC_PI_4,
            ]);
        }
    }
    let mut poses = vec![[0f32; 4]];
    let mut draws = vec![];
    for (name, batch) in groups {
        if let Some(range) = kit.models.get(name) {
            let start = poses.len() as u32;
            poses.extend(batch);
            draws.push((range.clone(), start..poses.len() as u32));
        }
    }
    let mut view = vec![
        [c.x as f32, c.y as f32, extent[0], extent[1]],
        rgb(&l.light),
        rgb(&l.dark),
        [
            l.variant as f32,
            l.ground.first().map_or(0, String::len) as f32,
            l.ground.len() as f32,
            if l.id.starts_with("event/") { 1. } else { 0. },
        ],
    ];
    for row in &l.ground {
        for chunk in row.as_bytes().chunks(4) {
            let mut codes = [0.; 4];
            for (i, v) in chunk.iter().enumerate() {
                codes[i] = *v as f32;
            }
            view.push(codes);
        }
    }
    let transform = gpu::buffer(d, bytemuck::cast_slice(&poses));
    let scene = gpu::buffer(d, bytemuck::cast_slice(&view));
    let binding = gpu::bind(
        d,
        &kit.pipeline,
        0,
        &[
            kit.vertices.as_entire_binding(),
            transform.as_entire_binding(),
            scene.as_entire_binding(),
        ],
    );
    let surface = color.create_view(&Default::default());
    let z = depth.create_view(&Default::default());
    let mut pass = e.begin_render_pass(&w::RenderPassDescriptor {
        color_attachments: &[gpu::attachment(&surface)],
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
    pass.set_pipeline(&kit.pipeline);
    pass.set_bind_group(0, &binding, &[]);
    pass.draw(0..6, 0..1);
    for (geometry, instances) in &draws {
        pass.draw(
            (geometry.start + 1000000)..(geometry.end + 1000000),
            instances.clone(),
        );
    }
    for (geometry, instances) in draws {
        pass.draw(geometry, instances);
    }
}
