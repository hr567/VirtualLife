//! Resolve decoded assets and palette programs once. Native builds also run the reference rasterizer.
pub use virtual_life_render_common::PixelImage;
use virtual_life_render_common::{Box2, Layer as Draw, RenderFrame};
fn bounds(r: Rect) -> Box2 {
    [r.x, r.y, r.width as i32, r.height as i32]
}
pub use crate::font::GlyphAtlas;
use crate::{bmp, flic};
use bevy::prelude::Resource;
use encoding_rs::GBK;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
use virtual_life_protocol::*;

pub const WIDTH: u32 = 640;
pub const HEIGHT: u32 = 480;
/// Build the byte-channel program once per composition, not once per pixel.
/// Each composition starts from the immutable source colours, so cache misses
/// cannot accumulate another native update.
struct NativePaletteLookup {
    indexed: [[u8; 256]; 3],
}
impl NativePaletteLookup {
    fn new(operations: &[NativePaletteOp]) -> Self {
        let indexed = std::array::from_fn(|channel| {
            std::array::from_fn(|source| {
                operations.iter().fold(source as u8, |value, op| match *op {
                    NativePaletteOp::Toward { target, steps } => {
                        palette_channel(value, target[channel], steps)
                    }
                    NativePaletteOp::Darken | NativePaletteOp::Restore => value,
                })
            })
        });
        Self { indexed }
    }
}

fn palette_channel(value: u8, target: u8, steps: u8) -> u8 {
    let distance = i16::from(target) - i16::from(value);
    let approach_steps = distance.unsigned_abs().saturating_sub(5).div_ceil(3);
    if u16::from(steps) > approach_steps {
        target
    } else {
        (i16::from(value) + distance.signum() * i16::from(steps) * 3) as u8
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn nearest(position: u32, source: u32, destination: u32) -> u32 {
    (u64::from(position) * u64::from(source) / u64::from(destination)) as u32
}

fn indexed_palette_color(
    mut color: [u8; 4],
    destination_index: Option<u8>,
    lookup: Option<&NativePaletteLookup>,
) -> [u8; 4] {
    if let Some(lookup) = lookup.filter(|_| destination_index.is_some_and(|index| index != 0)) {
        for (channel, value) in color[..3].iter_mut().enumerate() {
            *value = lookup.indexed[channel][usize::from(*value)];
        }
    }
    color
}

mod images;
pub use images::*;

fn nearest_palette_index(target: [i32; 3], palette: &[[u8; 3]]) -> u8 {
    let mut best = 0;
    let mut distance = i32::MAX;
    for (index, candidate) in palette.iter().enumerate() {
        let square = (0..3)
            .map(|channel| (i32::from(candidate[channel]) - target[channel]).pow(2))
            .sum();
        if square < distance {
            distance = square;
            best = index as u8;
            if distance == 0 {
                break;
            }
        }
    }
    best
}

fn apply_palette_effect(palette: &mut [[u8; 4]; 256], effect: &PaletteEffect) {
    for color in &mut palette[22..62] {
        if effect.grayscale {
            let gray =
                ((u16::from(color[0]) + u16::from(color[1]) + u16::from(color[2])) / 3) as u8;
            color[..3].fill(gray);
        }
        for component in &mut color[..3] {
            if effect.subtract != 0 {
                *component = component.saturating_sub(effect.subtract).max(1);
            }
            *component = (*component).min(effect.ceiling);
        }
    }
}

#[derive(Clone, Copy)]
enum Layer {
    Sprite(usize),
    Text(usize),
    Fill(usize),
    Video,
    Summary,
}
#[derive(Resource)]
pub struct PixelCanvas {
    #[cfg(not(target_arch = "wasm32"))]
    pub rgba: Vec<u8>,
    pub revision: u64,
    pub style: GraphicsStyle,
    pub frame: RenderFrame,
    layers: Vec<(i32, usize, Layer)>,
    original: Option<Arc<PixelImage>>,
    glyph_layer: Option<Draw>,
}
impl Default for PixelCanvas {
    fn default() -> Self {
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            rgba: vec![0; WIDTH as usize * HEIGHT as usize * 4],
            revision: 0,
            style: GraphicsStyle::Original,
            frame: Default::default(),
            original: None,
            glyph_layer: None,
            layers: Vec::new(),
        }
    }
}

impl FrameTarget for PixelCanvas {
    type Cache = ImageBank;
    fn submit(
        &mut self,
        request: FrameRequest<'_>,
        assets: &mut virtual_life_protocol::assets::AssetStore,
        bank: &mut ImageBank,
    ) -> FrameReceipt {
        use crate::font::UI_FONT_RESOURCE;
        let id = request.id;
        if let Some(value) = assets.glyphs.take() {
            match serde_json::from_value(value) {
                Ok(atlas) => bank.glyphs = Some(atlas),
                Err(error) => {
                    assets.failures.insert(
                        UI_FONT_RESOURCE.into(),
                        format!("点阵字体目录无效：{error}"),
                    );
                }
            }
        }
        bank.failures.clear();
        for (key, bytes) in assets.changes() {
            if key == UI_FONT_RESOURCE
                && let (Some(font), Some(data)) = (&mut bank.glyphs, &bytes)
                && let Err(error) = font.set_pixels(data.to_vec())
            {
                bank.failures.insert(key, error);
                continue;
            }
            bank.replace_bytes(key, bytes);
        }
        bank.video = assets.video.clone();
        if request.preserve_on_failure {
            let mut front = Self {
                style: request.style,
                ..Default::default()
            };
            front.compose(request.scene, bank);
            if bank.failures.is_empty() {
                front.revision = self.revision.wrapping_add(1);
                *self = front;
            }
        } else {
            self.style = request.style;
            self.compose(request.scene, bank);
        }
        let status = if bank.failures.is_empty() {
            FrameStatus::Submitted
        } else {
            FrameStatus::Failed
        };
        assets.failures.extend(bank.failures.drain());
        FrameReceipt { id, status }
    }
}
impl PixelCanvas {
    pub fn compose(&mut self, scene: &SceneFrame, bank: &mut ImageBank) {
        let mut camera = scene.camera.clone();
        camera.x -= scene.offset.0;
        camera.y -= scene.offset.1;
        self.frame = RenderFrame {
            review_ms: None,
            revision: self.revision.wrapping_add(1),
            submission: scene.submission,
            style: if scene.video.is_some()
                || (scene.transform.is_some() && self.style != GraphicsStyle::Hd)
            {
                GraphicsStyle::Original
            } else {
                self.style
            },
            camera,
            transform: scene
                .transform
                .as_ref()
                .map(|t| (bounds(t.source), bounds(t.destination))),
            layers: Vec::with_capacity(scene.sprites.len() + scene.texts.len() + scene.fills.len()),
        };
        let native_palette =
            (!scene.palette_ops.is_empty()).then(|| NativePaletteLookup::new(&scene.palette_ops));
        #[cfg(not(target_arch = "wasm32"))]
        for pixel in self.rgba.chunks_exact_mut(4) {
            pixel.copy_from_slice(&[0, 0, 0, 255]);
        }
        let mut palette = scene.palette.as_deref().and_then(|id| bank.palette(id));
        bank.apply_palette_sections(&mut palette, &scene.palette_sections);
        if let Some(colors) = &scene.palette_rgba
            && colors.len() == 1024
        {
            let p = palette.get_or_insert([[0; 4]; 256]);
            for (i, color) in colors.chunks_exact(4).enumerate() {
                p[i].copy_from_slice(color);
            }
        }
        bank.apply_palette_overrides(&mut palette, &scene.palette_overrides);
        self.layers.clear();
        for (i, sp) in scene.sprites.iter().enumerate() {
            self.layers.push((sp.z, i, Layer::Sprite(i)))
        }
        for (i, text) in scene.texts.iter().enumerate() {
            self.layers
                .push((text.z, scene.sprites.len() + i, Layer::Text(i)))
        }
        for (i, fill) in scene.fills.iter().enumerate() {
            self.layers.push((
                fill.z,
                scene.sprites.len() + scene.texts.len() + i,
                Layer::Fill(i),
            ))
        }
        if scene.video.is_some() {
            self.layers.push((1, usize::MAX - 1, Layer::Video))
        }
        if scene.summary.is_some() {
            self.layers.push((2, usize::MAX, Layer::Summary))
        }
        // Insertion indices are unique across all layer kinds. The complete
        // (z, insertion) key therefore preserves the original stable order.
        self.layers.sort_unstable_by_key(|(z, i, _)| (*z, *i));
        let mut n1_glyph = None;
        for layer_index in 0..self.layers.len() {
            let layer = self.layers[layer_index].2;
            match layer {
                Layer::Sprite(index) => {
                    let sp = &scene.sprites[index];
                    let Some(image) = bank.sprite_image(sp) else {
                        continue;
                    };
                    let mut own_palette = sp.palette.as_deref().and_then(|id| bank.palette(id));
                    if !sp.palette_sections.is_empty() {
                        own_palette = own_palette
                            .or(palette)
                            .or_else(|| bank.palette(&sp.resource_id));
                        bank.apply_palette_sections(&mut own_palette, &sp.palette_sections);
                    }
                    let chosen = own_palette.as_ref().or(palette.as_ref());
                    let adjusted = sp.palette_effect.as_ref().and_then(|effect| {
                        let mut colors =
                            chosen.copied().or_else(|| bank.palette(&sp.resource_id))?;
                        apply_palette_effect(&mut colors, effect);
                        Some(colors)
                    });
                    let chosen = adjusted.as_ref().or(chosen);
                    // FLIC decoding already selected a complete frame. Only
                    // indexed bitmap button strips need vertical frame slicing.
                    let (frame_count, first_frame_pixel) = match bank.decoded.get(&sp.resource_id) {
                        Some(Decoded::Animation {
                            first_frame_pixel, ..
                        }) => (None, *first_frame_pixel),
                        _ => (sp.frame_count, None),
                    };
                    self.original = Some(image.clone());
                    self.blit_sprite(
                        sp,
                        &image,
                        chosen,
                        sp.color_scale.or(scene.color_scale),
                        scene.offset,
                        frame_count,
                        first_frame_pixel,
                        native_palette.as_ref(),
                    );
                }
                Layer::Fill(index) => {
                    let fill = &scene.fills[index];
                    let p = fill.palette.as_deref().and_then(|id| bank.palette(id));
                    let color = fill
                        .palette_index
                        .and_then(|i| p.as_ref().or(palette.as_ref()).map(|p| p[i as usize]))
                        .unwrap_or(fill.color);
                    let color =
                        indexed_palette_color(color, fill.palette_index, native_palette.as_ref());
                    #[cfg(not(target_arch = "wasm32"))]
                    self.fill(fill.bounds, color, scene.offset);
                    let mut rect = fill.bounds;
                    rect.x += scene.offset.0;
                    rect.y += scene.offset.1;
                    self.frame.layers.push(Draw {
                        name: fill.id.clone(),
                        ..Draw::fill(bounds(rect), color)
                    });
                }
                Layer::Text(index) => {
                    self.text(
                        &scene.texts[index],
                        bank,
                        palette.as_ref(),
                        scene.offset,
                        native_palette.as_ref(),
                        &mut n1_glyph,
                    );
                    if let Some(layer) = self.glyph_layer.take() {
                        self.frame.layers.push(layer);
                    }
                }
                Layer::Video => {
                    let video = scene.video.as_ref().unwrap();
                    if let Some((id, _, image)) = &bank.video
                        && *id == video.resource_id
                    {
                        let sp = SceneSprite {
                            x: video.bounds.x,
                            y: video.bounds.y,
                            width: Some(video.bounds.width),
                            height: Some(video.bounds.height),
                            transparent: Transparency::Opaque,
                            ..Default::default()
                        };
                        self.original = Some(image.clone());
                        self.blit_sprite(
                            &sp,
                            image,
                            None,
                            None,
                            scene.offset,
                            None,
                            None,
                            native_palette.as_ref(),
                        );
                    }
                }
                Layer::Summary => self.summary(
                    scene.summary.as_ref().unwrap(),
                    bank,
                    palette.as_ref(),
                    scene.offset,
                    native_palette.as_ref(),
                ),
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(transform) = &scene.transform {
            let keep = self.frame.layers.len();
            let frozen = PixelImage {
                width: WIDTH,
                height: HEIGHT,
                rgba: self.rgba.clone(),
                indices: None,
            };
            for p in self.rgba.chunks_exact_mut(4) {
                p.copy_from_slice(&[0, 0, 0, 255]);
            }
            let source = transform.source;
            if source.width > 0 && source.height > 0 {
                let sp = SceneSprite {
                    x: transform.destination.x,
                    y: transform.destination.y,
                    width: Some(transform.destination.width),
                    height: Some(transform.destination.height),
                    source: Some(transform.source),
                    transparent: Transparency::Opaque,
                    ..Default::default()
                };
                self.sprite(&sp, &frozen, None, None, (0, 0));
                self.frame.layers.truncate(keep);
            }
        }
        self.revision = self.revision.wrapping_add(1);
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn pixel(&mut self, x: i32, y: i32, color: [u8; 4]) {
        if x < 0 || y < 0 || x >= WIDTH as i32 || y >= HEIGHT as i32 || color[3] == 0 {
            return;
        }
        let i = ((y as usize * WIDTH as usize) + x as usize) * 4;
        if color[3] == 255 {
            self.rgba[i..i + 4].copy_from_slice(&color);
            return;
        }
        let alpha = color[3] as u32;
        for channel in 0..3 {
            self.rgba[i + channel] = ((color[channel] as u32 * alpha
                + self.rgba[i + channel] as u32 * (255 - alpha)
                + 127)
                / 255) as u8;
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn fill(&mut self, rect: Rect, color: [u8; 4], offset: (i32, i32)) {
        for y in
            (rect.y + offset.1).max(0)..(rect.y + offset.1 + rect.height as i32).min(HEIGHT as i32)
        {
            for x in (rect.x + offset.0).max(0)
                ..(rect.x + offset.0 + rect.width as i32).min(WIDTH as i32)
            {
                self.pixel(x, y, color)
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn sprite(
        &mut self,
        sp: &SceneSprite,
        image: &PixelImage,
        palette: Option<&[[u8; 4]; 256]>,
        scale: Option<([u8; 2], [f32; 3])>,
        offset: (i32, i32),
    ) {
        self.blit_sprite(
            sp,
            image,
            palette,
            scale,
            offset,
            sp.frame_count,
            None,
            None,
        );
    }
    fn blit_sprite(
        &mut self,
        sp: &SceneSprite,
        image: &PixelImage,
        palette: Option<&[[u8; 4]; 256]>,
        scale: Option<([u8; 2], [f32; 3])>,
        offset: (i32, i32),
        frame_count: Option<u32>,
        first_frame_pixel: Option<u8>,
        native_palette: Option<&NativePaletteLookup>,
    ) {
        let original = self.original.take();
        let count = frame_count.unwrap_or(1).max(1);
        let mut source = sp
            .source
            .unwrap_or(Rect::new(0, 0, image.width, image.height / count));
        if frame_count.is_some() {
            source.y += (sp.frame % count) as i32 * (image.height / count) as i32;
        }
        let width = sp.width.unwrap_or(source.width);
        let height = sp.height.unwrap_or(source.height);
        if width == 0 || height == 0 || source.width == 0 || source.height == 0 {
            return;
        }
        let x = sp.x + offset.0;
        let y = sp.y + offset.1;
        let [left, top, w, h] = self.frame.camera.view.clip(&sp.role, &sp.id);
        let clip = sp.clip.unwrap_or(Rect::new(
            left - offset.0,
            top - offset.1,
            w as u32,
            h as u32,
        ));
        let remap = if sp.index_map.is_empty() {
            None
        } else {
            let mut table = std::array::from_fn::<_, 256, _>(|index| index as u8);
            for [source, target] in &sp.index_map {
                table[*source as usize] = *target;
            }
            Some(table)
        };
        let key = match sp.transparent {
            Transparency::Opaque => None,
            Transparency::Index(key) => Some(key),
            Transparency::FirstPixel | Transparency::FirstFramePixel => {
                let current = || {
                    image
                        .indices
                        .as_ref()
                        .and_then(|indices| indices.first().copied())
                };
                let index = if sp.transparent == Transparency::FirstFramePixel {
                    first_frame_pixel.or_else(current)
                } else {
                    current()
                };
                index.map(|index| remap.as_ref().map_or(index, |table| table[index as usize]))
            }
        };
        let x_start = 0_i64
            .max(i64::from(left) - i64::from(x))
            .max(i64::from(clip.x) + i64::from(offset.0) - i64::from(x))
            .min(i64::from(width)) as u32;
        let x_end = i64::from(width)
            .min(i64::from(left + w) - i64::from(x))
            .min(i64::from(clip.x) + i64::from(offset.0) + i64::from(clip.width) - i64::from(x))
            .max(0) as u32;
        let y_start = 0_i64
            .max(i64::from(top) - i64::from(y))
            .max(i64::from(clip.y) + i64::from(offset.1) - i64::from(y))
            .min(i64::from(height)) as u32;
        let y_end = i64::from(height)
            .min(i64::from(top + h) - i64::from(y))
            .min(i64::from(clip.y) + i64::from(offset.1) + i64::from(clip.height) - i64::from(y))
            .max(0) as u32;
        if x_start >= x_end || y_start >= y_end {
            return;
        }
        let apply_scale = |mut color: [u8; 4], index: u8| {
            if let Some((range, factor)) = scale
                && index >= range[0]
                && index <= range[1]
            {
                for channel in 0..3 {
                    color[channel] = (color[channel] as f32 * factor[channel] + 0.0001)
                        .floor()
                        .clamp(0.0, 255.0) as u8;
                }
            }
            color
        };
        // Palette conversion and its exact f32 rounding depend on the index,
        // not the destination pixel. Preserve source-RGBA fallback for holes.
        let colors = palette.filter(|_| image.indices.is_some()).map(|palette| {
            std::array::from_fn::<_, 256, _>(|raw| {
                let index = remap.as_ref().map_or(raw as u8, |table| table[raw]);
                let color = palette[index as usize];
                (color[3] != 0).then(|| {
                    indexed_palette_color(apply_scale(color, index), Some(index), native_palette)
                })
            })
        });
        let table = if let Some(entries) = colors {
            let mut result = entries.map(|entry| entry.unwrap_or_default());
            if entries.iter().any(Option::is_none) {
                if let Some(indices) = &image.indices {
                    for (&raw, pixel) in indices.iter().zip(image.rgba.chunks_exact(4)) {
                        if entries[raw as usize].is_none() {
                            let index = remap.as_ref().map_or(raw, |m| m[raw as usize]);
                            result[raw as usize] = indexed_palette_color(
                                apply_scale(pixel.try_into().unwrap(), index),
                                Some(index),
                                native_palette,
                            );
                        }
                    }
                }
            }
            Some(Arc::new(result))
        } else if image.indices.is_some() && (scale.is_some() || native_palette.is_some()) {
            let mut result = [[0; 4]; 256];
            for (&raw, pixel) in image
                .indices
                .as_ref()
                .unwrap()
                .iter()
                .zip(image.rgba.chunks_exact(4))
            {
                let index = remap.as_ref().map_or(raw, |m| m[raw as usize]);
                result[raw as usize] = indexed_palette_color(
                    apply_scale(pixel.try_into().unwrap(), index),
                    Some(index),
                    native_palette,
                );
            }
            Some(Arc::new(result))
        } else {
            None
        };
        self.frame.layers.push(Draw {
            name: sp.id.clone(),
            role: sp.role.clone(),
            asset: sp.resource_id.clone(),
            frame: sp.frame,
            destination: [x, y, width as i32, height as i32],
            source: bounds(source),
            clip: [
                x + x_start as i32,
                y + y_start as i32,
                (x_end - x_start) as i32,
                (y_end - y_start) as i32,
            ],
            image: Some(original.unwrap_or_else(|| Arc::new(image.clone()))),
            palette: table,
            repeat: sp.repeat,
            live_palette: scale.is_some() || sp.palette_effect.is_some(),
            key,
            mapping: remap.map(Arc::new),
            ..Default::default()
        });
        #[cfg(not(target_arch = "wasm32"))]
        {
            // The native reference raster remains 640x480.
            let x_start = x_start.max((-x).max(0) as u32);
            let y_start = y_start.max((-y).max(0) as u32);
            let x_end = x_end.min((WIDTH as i32 - x).max(0) as u32);
            let y_end = y_end.min((HEIGHT as i32 - y).max(0) as u32);
            if x_start >= x_end || y_start >= y_end {
                return;
            }
            let row_copy = palette.is_none()
                && scale.is_none()
                && (native_palette.is_none() || image.indices.is_none())
                && sp.index_map.is_empty()
                && sp.transparent == Transparency::Opaque
                && !sp.repeat
                && source.width == width
                && source.height == height;
            for dy in y_start..y_end {
                let yy = y + dy as i32;
                let sy = source.y
                    + if sp.repeat {
                        dy % source.height
                    } else {
                        nearest(dy, source.height, height)
                    } as i32;
                if sy < 0 || sy >= image.height as i32 {
                    continue;
                }
                if row_copy {
                    let first = i64::from(source.x) + i64::from(x_start);
                    let last = i64::from(source.x) + i64::from(x_end);
                    if first >= 0 && last <= i64::from(image.width) {
                        let from = (sy as usize * image.width as usize + first as usize) * 4;
                        let count = (x_end - x_start) as usize * 4;
                        let source_row = &image.rgba[from..from + count];
                        if source_row.chunks_exact(4).all(|pixel| pixel[3] == 255) {
                            let to =
                                (yy as usize * WIDTH as usize + (x + x_start as i32) as usize) * 4;
                            self.rgba[to..to + count].copy_from_slice(source_row);
                            continue;
                        }
                    }
                }
                for dx in x_start..x_end {
                    let xx = x + dx as i32;
                    let sx = source.x
                        + if sp.repeat {
                            dx % source.width
                        } else {
                            nearest(dx, source.width, width)
                        } as i32;
                    if sx < 0 || sx >= image.width as i32 {
                        continue;
                    }
                    let i = sy as usize * image.width as usize + sx as usize;
                    let raw_index = image.indices.as_ref().map(|v| v[i]);
                    let mut index = image.indices.as_ref().map(|v| v[i]);
                    if let Some(index) = index.as_mut()
                        && let Some(table) = &remap
                    {
                        *index = table[*index as usize];
                    }
                    // SetColorKey receives a destination index after the original
                    // GDI bitmap conversion, not an index from the source BMP.
                    if index.is_some() && index == key {
                        continue;
                    }
                    let color = raw_index
                        .and_then(|raw| colors.as_ref().and_then(|table| table[raw as usize]))
                        .unwrap_or_else(|| {
                            let color = image.rgba[i * 4..i * 4 + 4].try_into().unwrap();
                            let color = index.map_or(color, |index| apply_scale(color, index));
                            indexed_palette_color(color, index, native_palette)
                        });
                    self.pixel(xx, yy, color);
                }
            }
        }
    }
    fn text(
        &mut self,
        text: &SceneText,
        bank: &mut ImageBank,
        default_palette: Option<&[[u8; 4]; 256]>,
        offset: (i32, i32),
        native_palette: Option<&NativePaletteLookup>,
        n1_glyph: &mut Option<usize>,
    ) {
        let own_palette = text.palette.as_deref().and_then(|id| bank.palette(id));
        let color = text
            .palette_index
            .and_then(|i| {
                own_palette
                    .as_ref()
                    .or(default_palette)
                    .map(|p| p[i as usize])
            })
            .unwrap_or(text.color);
        let color = indexed_palette_color(color, text.palette_index, native_palette);
        {
            let clip = text.clip.unwrap_or(text.bounds);
            let left = (clip.x + offset.0).clamp(0, WIDTH as i32);
            let top = (clip.y + offset.1).clamp(0, HEIGHT as i32);
            let right = (clip.x + offset.0 + clip.width as i32).clamp(left, WIDTH as i32);
            let bottom = (clip.y + offset.1 + clip.height as i32).clamp(top, HEIGHT as i32);
            let (width, height) = ((right - left) as u32, (bottom - top) as u32);
            let (size, bold) = match text.font {
                TextFont::Gdi { size, bold } => (size, bold),
                _ => (16, false),
            };
            let mut d = Draw::raster(
                Role::Text,
                [left, top, width as i32, height as i32],
                Arc::new(PixelImage {
                    width,
                    height,
                    rgba: vec![0; width as usize * height as usize * 4],
                    indices: None,
                }),
            );
            d.name = text.id.clone();
            d.color = color;
            d.size = size;
            d.frame = u32::from(bold);
            self.glyph_layer = Some(d);
        }
        let ascii = bank.bytes("install/font/ascfont.16");
        let chinese = bank.bytes("install/font/stdfont.16");
        if let TextFont::N1Bytes(bytes) = &text.font {
            let mut bytes = bytes.iter().copied();
            let mut x = text.bounds.x;
            while let Some(lead) = bytes.next().filter(|&byte| byte != 0) {
                let (glyph, row_bytes) = if lead < 0xa1 {
                    let byte = if (0x20..=0x7f).contains(&lead) {
                        lead
                    } else {
                        b' '
                    };
                    let start = usize::from(byte) * 16;
                    (
                        ascii
                            .as_deref()
                            .and_then(|font| font.get(start..start + 16)),
                        1,
                    )
                } else {
                    // 0040E420/0040E440 seek with the low word of the index.
                    // 00409D70 zero-fills the row buffer before text output.
                    let trail = bytes.next().unwrap_or(0);
                    let index = (i32::from(lead) * 94 + i32::from(trail) - 0x3bbf) as u16;
                    let start = usize::from(index) * 32;
                    let glyph = chinese.as_deref().and_then(|font| {
                        // An EOF read leaves the previous glyph in DAT_004A5408.
                        if start + 32 <= font.len() {
                            *n1_glyph = Some(start);
                        }
                        n1_glyph.and_then(|start| font.get(start..start + 32))
                    });
                    (glyph, 2)
                };
                if let Some(glyph) = glyph {
                    self.bitmap_glyph(text, glyph, row_bytes, (x, text.bounds.y), color, offset);
                }
                x += (row_bytes * 8) as i32;
            }
            return;
        }
        let style = match text.font {
            TextFont::Gdi { size, bold } => bank.glyphs.as_ref().map(|atlas| (atlas, size, bold)),
            _ => None,
        };
        let width_of = |ch: char| -> i32 {
            if let Some((atlas, size, bold)) = style {
                atlas
                    .glyph(ch, size, bold)
                    .map(|g| g.advance())
                    .unwrap_or(0)
            } else if ch.is_ascii() {
                8
            } else {
                16
            }
        };
        let line_height = text.line_height.max(1) as i32;
        let mut y = text.bounds.y;
        for line in text.text.split('\n') {
            let line_width = line
                .chars()
                .map(|ch| width_of(ch) + text.spacing)
                .sum::<i32>()
                .saturating_sub(text.spacing);
            let mut x = text.bounds.x
                + if text.centered {
                    (text.bounds.width as i32 - line_width) / 2
                } else {
                    0
                };
            for ch in line.chars() {
                let advance = width_of(ch);
                if x + advance > text.bounds.x + text.bounds.width as i32 && !text.centered {
                    x = text.bounds.x;
                    y += line_height;
                }
                if !text.edge_palette
                    && advance > 0
                    && let Some(d) = self.glyph_layer.as_mut()
                {
                    d.glyphs.push((ch, x + offset.0, y + offset.1, advance));
                }
                if let Some((atlas, size, bold)) = style {
                    if let Some(glyph) = atlas.glyph(ch, size, bold) {
                        for gy in 0..glyph.height {
                            for gx in 0..glyph.width() {
                                let alpha = glyph.alpha(gx, gy);
                                let mut c = color;
                                if text.edge_palette {
                                    let row = y + gy as i32 - text.clip.unwrap_or(text.bounds).y;
                                    let slot = if row < 70 {
                                        246 + (row.max(0) * 9 / 69)
                                    } else if row >= 354 {
                                        246 + ((424 - row).max(0) * 9 / 69)
                                    } else {
                                        255
                                    };
                                    if let Some(p) = default_palette {
                                        let index = slot.clamp(0, 255) as u8;
                                        c = indexed_palette_color(
                                            p[index as usize],
                                            Some(index),
                                            native_palette,
                                        );
                                    }
                                    c[3] = if alpha >= 128 { 255 } else { 0 };
                                } else {
                                    c[3] = (alpha as u32 * c[3] as u32 / 255) as u8;
                                }
                                self.text_pixel(text, x + gx as i32, y + gy as i32, c, offset);
                            }
                        }
                    }
                } else {
                    let (font, start, row_bytes) = if ch.is_ascii() {
                        (ascii.as_deref(), (ch as usize).clamp(32, 127) * 16, 1)
                    } else {
                        let mut encoded = [0u8; 4];
                        let encoded = ch.encode_utf8(&mut encoded);
                        let (encoded, _, bad) = GBK.encode(encoded);
                        if bad || encoded.len() != 2 || encoded[0] < 0xa1 || encoded[1] < 0xa1 {
                            (None, 0, 2)
                        } else {
                            (
                                chinese.as_deref(),
                                ((encoded[0] as usize - 0xa1) * 94 + encoded[1] as usize - 0xa1)
                                    * 32,
                                2,
                            )
                        }
                    };
                    if let Some(glyph) = font.and_then(|font| font.get(start..)) {
                        self.bitmap_glyph(text, glyph, row_bytes, (x, y), color, offset);
                    }
                }
                x += advance + text.spacing;
            }
            y += line_height;
        }
    }
    fn bitmap_glyph(
        &mut self,
        text: &SceneText,
        glyph: &[u8],
        row_bytes: usize,
        (x, y): (i32, i32),
        color: [u8; 4],
        offset: (i32, i32),
    ) {
        for (i, &byte) in glyph.iter().take(16 * row_bytes).enumerate() {
            let gx = ((i % row_bytes) * 8) as i32;
            let gy = (i / row_bytes) as i32;
            for bit in 0..8 {
                if byte & (128 >> bit) != 0 {
                    self.text_pixel(text, x + gx + bit, y + gy, color, offset);
                }
            }
        }
    }
    fn text_pixel(&mut self, text: &SceneText, x: i32, y: i32, color: [u8; 4], offset: (i32, i32)) {
        let clip = text.clip.unwrap_or(text.bounds);
        if x >= clip.x
            && y >= clip.y
            && x < clip.x + clip.width as i32
            && y < clip.y + clip.height as i32
        {
            let (xx, yy) = (x + offset.0, y + offset.1);
            if let Some(d) = self.glyph_layer.as_mut()
                && (0..WIDTH as i32).contains(&xx)
                && (0..HEIGHT as i32).contains(&yy)
            {
                let [left, top, w, _] = d.clip;
                let i = (((yy - top) * w + (xx - left)) * 4) as usize;
                Arc::get_mut(d.image.as_mut().unwrap()).unwrap().rgba[i..i + 4]
                    .copy_from_slice(&color);
            }
            #[cfg(not(target_arch = "wasm32"))]
            self.pixel(xx, yy, color)
        }
    }
    fn summary(
        &mut self,
        summary: &SceneSummary,
        bank: &mut ImageBank,
        palette: Option<&[[u8; 4]; 256]>,
        offset: (i32, i32),
        native_palette: Option<&NativePaletteLookup>,
    ) {
        let Some(actor) = bank.image(&summary.actor_resource, summary.actor_frame) else {
            return;
        };
        let Some(portrait) = bank.image(&summary.portrait_resource, 0) else {
            return;
        };
        let (Some(actor_indices), Some(portrait_indices)) = (&actor.indices, &portrait.indices)
        else {
            return;
        };
        if summary.original_palette.len() != 256 {
            return;
        }
        let remaps = bank
            .remaps
            .entry(summary.original_palette.clone())
            .or_insert_with(|| {
                Arc::new(
                    (0..70)
                        .map(|row| {
                            let mut remap = [0u8; 256];
                            for (color, value) in
                                summary.original_palette.iter().enumerate().skip(1)
                            {
                                let target = value.map(|v| i32::from(v) * row / 70);
                                remap[color] =
                                    nearest_palette_index(target, &summary.original_palette);
                            }
                            remap
                        })
                        .collect(),
                )
            })
            .clone();
        let mut indices = actor_indices.clone();
        let mut rgba = vec![0; indices.len() * 4];
        for y in 0..actor.height {
            let row = summary.actor_y + y as i32 - summary.clip.y;
            let remap_row = if row < 70 {
                row
            } else if row >= 354 {
                424 - row
            } else {
                70
            };
            for x in 0..actor.width {
                let i = (y * actor.width + x) as usize;
                let mut color = actor_indices[i];
                if x < portrait.width && y < portrait.height {
                    let p = (y * portrait.width + x) as usize;
                    if portrait_indices[p] != 1 {
                        color = portrait_indices[p];
                    }
                }
                if color != 0 && (0..70).contains(&remap_row) {
                    color = remaps[remap_row as usize][color as usize];
                }
                indices[i] = color;
                rgba[i * 4 + 3] = 255;
            }
        }
        let composite = PixelImage {
            width: actor.width,
            height: actor.height,
            rgba,
            indices: Some(indices),
        };
        let sprite = SceneSprite {
            x: 110,
            y: summary.actor_y,
            clip: Some(summary.clip),
            transparent: Transparency::Opaque,
            ..Default::default()
        };
        self.blit_sprite(
            &sprite,
            &composite,
            palette,
            None,
            offset,
            None,
            None,
            native_palette,
        );
    }
}

#[cfg(test)]
mod palette_ops_tests;
#[cfg(test)]
mod tests;
