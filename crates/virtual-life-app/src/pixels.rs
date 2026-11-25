//! Byte-exact original image composition for the 640×480 Canvas2D display.
//! Byte-space palette arithmetic preserves the original color and rounding rules.
pub use crate::font::GlyphAtlas;
use crate::scene::*;
use bevy::prelude::Resource;
use encoding_rs::GBK;
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, OnceLock},
};
use virtual_life_core::{bmp, flic};

pub const WIDTH: u32 = 640;
pub const HEIGHT: u32 = 480;
const PALETTE_FADE_WRITES: u8 = 83;

#[derive(serde::Deserialize)]
struct MissionPaperSampling {
    width: u32,
    height: u32,
    x: Vec<u16>,
    y: Vec<u16>,
}

fn mission_paper_sampling(width: u32, height: u32) -> Option<&'static MissionPaperSampling> {
    static SAMPLES: OnceLock<Vec<MissionPaperSampling>> = OnceLock::new();
    let samples = SAMPLES.get_or_init(|| {
        serde_json::from_str(include_str!("../../../assets/catalog/native-mission-paper-sampling.json"))
            .expect("Valid DirectDraw mission paper samples")
    });
    samples.iter().find(|row| (row.width, row.height) == (width, height))
}

/// Build the byte-channel program once per composition, not once per pixel.
/// Each composition starts from the immutable source colours, so cache misses
/// cannot accumulate another native update.
struct NativePaletteLookup {
    indexed: [[u8; 256]; 3],
    unindexed: Option<[u8; 256]>,
}
impl NativePaletteLookup {
    fn new(operations: &[NativePaletteOp]) -> Self {
        let indexed = std::array::from_fn(|channel| std::array::from_fn(|source| {
            operations.iter().fold(source as u8, |value, op| {
                let (target, steps) = match *op {
                    NativePaletteOp::Toward { target, steps } => (target[channel], steps),
                    NativePaletteOp::Darken => (0, PALETTE_FADE_WRITES),
                    NativePaletteOp::Restore => (source as u8, PALETTE_FADE_WRITES),
                };
                palette_channel(value, target, steps)
            })
        }));
        // Some rendered GDI text is represented only by its RGBA colour.
        // Its foreground belongs to the same front during the dark/restore batch.
        let affects_unindexed = operations.iter().any(|op| {
            matches!(op, NativePaletteOp::Darken | NativePaletteOp::Restore)
        });
        let unindexed = affects_unindexed.then(|| std::array::from_fn(|source| {
            operations.iter().fold(source as u8, |value, op| match op {
                NativePaletteOp::Darken => palette_channel(value, 0, PALETTE_FADE_WRITES),
                NativePaletteOp::Restore => palette_channel(value, source as u8, PALETTE_FADE_WRITES),
                NativePaletteOp::Toward { .. } => value,
            })
        }));
        Self { indexed, unindexed }
    }
}

fn palette_channel(value: u8, target: u8, steps: u8) -> u8 {
    let mut current = i16::from(value);
    let target = i16::from(target);
    for _ in 0..steps {
        current = if current > target + 5 {
            current - 3
        } else if current < target - 5 {
            current + 3
        } else {
            return target as u8;
        };
    }
    current as u8
}

fn indexed_palette_color(
    mut color: [u8; 4],
    destination_index: Option<u8>,
    lookup: Option<&NativePaletteLookup>,
) -> [u8; 4] {
    if let Some(lookup) = lookup.filter(|_| destination_index != Some(0)) {
        for (channel, value) in color[..3].iter_mut().enumerate() {
            *value = if destination_index.is_some() {
                lookup.indexed[channel][usize::from(*value)]
            } else if let Some(unindexed) = &lookup.unindexed {
                unindexed[usize::from(*value)]
            } else {
                *value
            };
        }
    }
    color
}

#[derive(Clone, Debug)]
pub struct PixelImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub indices: Option<Vec<u8>>,
}
impl From<bmp::Image> for PixelImage {
    fn from(image: bmp::Image) -> Self {
        Self {
            width: image.width,
            height: image.height,
            rgba: image.rgba,
            indices: image.indices,
        }
    }
}
enum Decoded {
    Bitmap(Arc<PixelImage>),
    Animation {
        decoder: flic::Decoder,
        frame: u32,
        image: Arc<PixelImage>,
        first_frame_pixel: Option<u8>,
    },
}
#[derive(Resource, Default)]
pub struct ImageBank {
    pub revision: u64,
    raw: HashMap<String, Arc<[u8]>>,
    decoded: HashMap<String, Decoded>,
    rgb_indexed: HashMap<String, (Vec<[u32; 2]>, Arc<PixelImage>)>,
    bitmap_indexed: HashMap<String, Vec<(BitmapPalette, Arc<PixelImage>)>>,
    palettes: HashMap<String, [[u8; 4]; 256]>,
    pub failures: HashMap<String, String>,
    pub requested: HashSet<String>,
    pub video: Option<(String, u64, Arc<PixelImage>)>,
    pub glyphs: Option<GlyphAtlas>,
    remaps: HashMap<Vec<[u8; 3]>, Arc<Vec<[u8; 256]>>>,
}
impl ImageBank {
    pub fn insert(&mut self, id: String, bytes: Vec<u8>) {
        self.revision = self.revision.wrapping_add(1);
        self.requested.remove(&id);
        self.failures.remove(&id);
        self.decoded.remove(&id);
        self.palettes.remove(&id);
        self.rgb_indexed.remove(&id);
        self.bitmap_indexed.clear();
        self.raw.insert(id, bytes.into());
    }
    pub fn bytes(&self, id: &str) -> Option<Arc<[u8]>> {
        self.raw.get(id).cloned()
    }
    pub fn has(&self, id: &str) -> bool {
        self.raw.contains_key(id)
    }
    pub fn frame_count(&self, id: &str) -> Option<u32> {
        let bytes = self.raw.get(id)?;
        if bytes.len() > 8 && matches!(u16::from_le_bytes([bytes[4], bytes[5]]), 0xaf11 | 0xaf12) {
            Some(u16::from_le_bytes([bytes[6], bytes[7]]) as u32)
        } else {
            Some(1)
        }
    }
    pub fn delay(&self, id: &str) -> u32 {
        self.raw
            .get(id)
            .and_then(|bytes| {
                if bytes.len() < 20 {
                    return None;
                }
                let kind = u16::from_le_bytes([bytes[4], bytes[5]]);
                match kind {
                    0xaf11 => Some(
                        (u32::from(u16::from_le_bytes([bytes[16], bytes[17]])) * 1000).div_ceil(70),
                    ),
                    0xaf12 => Some(u32::from_le_bytes(bytes[16..20].try_into().unwrap())),
                    _ => None,
                }
            })
            .unwrap_or(100)
            .max(1)
    }
    pub fn image(&mut self, id: &str, target: u32) -> Option<Arc<PixelImage>> {
        if !self.decoded.contains_key(id) {
            let bytes = self.raw.get(id)?;
            let decoded = if bytes.len() > 6
                && matches!(u16::from_le_bytes([bytes[4], bytes[5]]), 0xaf11 | 0xaf12)
            {
                flic::Decoder::new(bytes).and_then(|mut decoder| {
                    let rgba = decoder.next_frame()?;
                    let indices = decoder.indices();
                    let first_frame_pixel = indices.first().copied();
                    let image = Arc::new(PixelImage {
                        width: decoder.width as u32,
                        height: decoder.height as u32,
                        rgba,
                        indices: Some(indices),
                    });
                    Ok(Decoded::Animation {
                        decoder,
                        frame: 0,
                        image,
                        first_frame_pixel,
                    })
                })
            } else {
                bmp::decode(bytes).map(|image| Decoded::Bitmap(Arc::new(image.into())))
            };
            match decoded {
                Ok(decoded) => {
                    self.decoded.insert(id.into(), decoded);
                }
                Err(error) => {
                    self.failures.insert(id.into(), error);
                    return None;
                }
            }
        }
        match self.decoded.get_mut(id)? {
            Decoded::Bitmap(image) => Some(image.clone()),
            Decoded::Animation {
                decoder,
                frame,
                image,
                ..
            } => {
                let target = target % decoder.frame_count as u32;
                if target < *frame {
                    decoder.reset();
                    *frame = u32::MAX;
                }
                while *frame != target {
                    let rgba = match decoder.next_frame() {
                        Ok(rgba) => rgba,
                        Err(error) => {
                            self.failures.insert(id.into(), error);
                            return None;
                        }
                    };
                    *frame = if *frame == u32::MAX { 0 } else { *frame + 1 };
                    *image = Arc::new(PixelImage {
                        width: decoder.width as u32,
                        height: decoder.height as u32,
                        rgba,
                        indices: Some(decoder.indices()),
                    });
                }
                Some(image.clone())
            }
        }
    }
    pub fn palette(&mut self, id: &str) -> Option<[[u8; 4]; 256]> {
        if let Some(palette) = self.palettes.get(id) {
            return Some(*palette);
        }
        let image = self.image(id, 0)?;
        let mut palette = [[0, 0, 0, 255]; 256];
        if let Some(indices) = &image.indices {
            for (i, index) in indices.iter().enumerate() {
                palette[*index as usize].copy_from_slice(&image.rgba[i * 4..i * 4 + 4]);
            }
        }
        let raw = self.raw.get(id)?;
        if raw.starts_with(b"BM") && raw.len() >= 54 {
            let offset = 14 + u32::from_le_bytes(raw[14..18].try_into().ok()?) as usize;
            let depth = u16::from_le_bytes(raw[28..30].try_into().ok()?);
            if depth <= 8 {
                let count = u32::from_le_bytes(raw[46..50].try_into().ok()?);
                let count = if count == 0 {
                    1usize << depth
                } else {
                    count as usize
                };
                for (i, color) in palette.iter_mut().take(count.min(256)).enumerate() {
                    let p = offset + i * 4;
                    if p + 4 <= raw.len() {
                        *color = [raw[p + 2], raw[p + 1], raw[p], 255]
                    }
                }
            }
        }
        if raw.first() == Some(&10) && raw.len() >= 769 && raw[raw.len() - 769] == 12 {
            for (index, color) in raw[raw.len() - 768..].chunks_exact(3).enumerate() {
                palette[index] = [color[0], color[1], color[2], 255];
            }
        }
        // Decoder::palette includes unused entries and all original palette packets.
        if let Some(Decoded::Animation { decoder, .. }) = self.decoded.get(id) {
            palette = decoder.palette();
        }
        self.palettes.insert(id.into(), palette);
        Some(palette)
    }
    fn apply_palette_sections(
        &mut self,
        palette: &mut Option<[[u8; 4]; 256]>,
        sections: &[(String, u8, u8)],
    ) {
        for (id, first, last) in sections {
            if let Some(source) = self.palette(id) {
                let target = palette.get_or_insert([[0; 4]; 256]);
                for index in usize::from(*first)..=usize::from(*last) {
                    target[index] = source[index];
                }
            }
        }
    }

    fn apply_palette_overrides(&mut self, palette: &mut Option<[[u8; 4]; 256]>, overrides: &[PaletteOverride]) {
        for over in overrides {
            if let Some(source) = self.palette(&over.resource_id) {
                palette.get_or_insert([[0; 4]; 256])[over.index as usize] = source[over.source_index as usize];
            }
        }
    }
    fn sprite_image(&mut self, sp: &SceneSprite) -> Option<Arc<PixelImage>> {
        let image = self.image(&sp.resource_id, sp.frame)?;
        if let Some(spec) = &sp.bitmap_palette
            && let Some(indices) = &image.indices
        {
            if let Some((_, cached)) = self.bitmap_indexed.get(&sp.resource_id)
                .and_then(|variants| variants.iter().find(|(palette, _)| palette == spec))
            {
                return Some(cached.clone());
            }
            let mut destination = Some(self.palette(&spec.base)?);
            self.apply_palette_sections(&mut destination, &spec.sections);
            self.apply_palette_overrides(&mut destination, &spec.overrides);
            let mut destination = destination?;
            if let Some(effect) = &spec.effect {
                apply_palette_effect(&mut destination, effect);
            }
            let rgb = destination.map(|[r, g, b, _]| [r, g, b]);
            let remap = self.palette(&sp.resource_id)?.map(|[r, g, b, _]| {
                nearest_palette_index([i32::from(r), i32::from(g), i32::from(b)], &rgb)
            });
            // The destination indices survive changes to the primary palette.
            // The ordinary blitter applies the destination color key to them.
            let image = Arc::new(PixelImage {
                indices: Some(indices.iter().map(|&i| remap[usize::from(i)]).collect()),
                ..(*image).clone()
            });
            let variants = self.bitmap_indexed.entry(sp.resource_id.clone()).or_default();
            if variants.len() == 2 {
                variants.remove(0);
            }
            variants.push((spec.clone(), image.clone()));
            return Some(image);
        }
        if sp.rgb_index_map.is_empty() || image.indices.is_some() {
            return Some(image);
        }
        if let Some((mapping, converted)) = self.rgb_indexed.get(&sp.resource_id) {
            if mapping == &sp.rgb_index_map {
                return Some(converted.clone());
            }
        }
        // LoadImage/StretchBlt constructs an indexed destination even for a
        // 24-bit BMP. Preserve that index for both colour-keying and later
        // shared-palette changes. The original source RGBA remains untouched.
        let mapping: HashMap<u32, u8> = sp.rgb_index_map.iter()
            .filter_map(|[rgb, index]| u8::try_from(*index).ok().map(|index| (*rgb, index)))
            .collect();
        let indices: Option<Vec<_>> = image.rgba.chunks_exact(4).map(|pixel| {
            let rgb = u32::from(pixel[0]) << 16 | u32::from(pixel[1]) << 8 | u32::from(pixel[2]);
            mapping.get(&rgb).copied()
        }).collect();
        let Some(indices) = indices else {
            self.failures.insert(sp.resource_id.clone(), "BMP colour is absent from its fixed GDI observation".into());
            return None;
        };
        let converted = Arc::new(PixelImage { indices: Some(indices), ..(*image).clone() });
        self.rgb_indexed.insert(sp.resource_id.clone(), (sp.rgb_index_map.clone(), converted.clone()));
        Some(converted)
    }
    pub fn retain_scene(&mut self, used: &HashSet<String>) {
        self.decoded.retain(|id, _| used.contains(id));
        self.rgb_indexed.retain(|id, _| used.contains(id));
        self.bitmap_indexed.retain(|id, _| used.contains(id));
        self.palettes.retain(|id, _| used.contains(id));
        self.raw
            .retain(|id, _| used.contains(id) || id.contains("/font/"));
        self.failures.retain(|id, _| used.contains(id));
    }
}

fn nearest_palette_index(target: [i32; 3], palette: &[[u8; 3]]) -> u8 {
    let mut best = 0;
    let mut distance = i32::MAX;
    for (index, candidate) in palette.iter().enumerate() {
        let square = (0..3).map(|channel| (i32::from(candidate[channel]) - target[channel]).pow(2)).sum();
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
            let gray = ((u16::from(color[0]) + u16::from(color[1]) + u16::from(color[2])) / 3) as u8;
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
pub enum CanvasSubmission {
    Full(Vec<u8>),
    Palette {
        bounds: Rect,
        indices: Vec<u8>,
        /// Consecutive tables of 256 RGBA entries for the same front surface.
        palettes: Vec<u8>,
    },
    Darken {
        rgba: Vec<u8>,
        protected_pixels: Vec<u8>,
        writes: u8,
    },
}

#[derive(Resource)]
pub struct PixelCanvas {
    pub rgba: Vec<u8>,
    pub revision: u64,
    /// Ordered native front-surface writes before the final RGBA submission.
    pub prior_submissions: Vec<CanvasSubmission>,
    pub mosaic_tiles: Vec<u16>,
    layers: Vec<(i32, usize, Layer)>,
}
impl Default for PixelCanvas {
    fn default() -> Self {
        Self {
            rgba: vec![0; WIDTH as usize * HEIGHT as usize * 4],
            revision: 0,
            prior_submissions: Vec::new(),
            mosaic_tiles: Vec::new(),
            layers: Vec::new(),
        }
    }
}

impl CanvasSubmission {
    pub(crate) fn darken_front(bank: &mut ImageBank, scene: &SceneFrame) -> Self {
        let mut surface = PixelCanvas::default();
        surface.compose(scene, bank);
        let rgba = std::mem::take(&mut surface.rgba);
        surface.rgba.resize(rgba.len(), 0);
        let mut dark = scene.clone();
        dark.palette_ops.push(NativePaletteOp::Darken);
        surface.compose(&dark, bank);

        // Compare the two composites to preserve protected pixels even when
        // index zero has the same RGB as an entry that darkens.
        let protected_pixels = rgba.chunks_exact(4).zip(surface.rgba.chunks_exact(4))
            .map(|(original, dark)| u8::from(original == dark))
            .collect();
        Self::Darken { rgba, protected_pixels, writes: PALETTE_FADE_WRITES }
    }

    pub(crate) fn end_image_palette(
        bank: &mut ImageBank,
        scene: &SceneFrame,
        restore: bool,
    ) -> Option<Self> {
        let sprite = scene.sprites.iter().find(|sprite| sprite.id == "ending-end-image")?;
        let image = bank.image(&sprite.resource_id, sprite.frame)?;
        let indices = image.indices.as_ref()?;
        let original = bank.palette(&sprite.resource_id)?;
        let mut active = original;
        if restore {
            for color in &mut active[1..] {
                for channel in &mut color[..3] {
                    *channel = palette_channel(*channel, 0, PALETTE_FADE_WRITES);
                }
            }
        }
        // The ordinary final composition supplies the last restored frame.
        let writes = PALETTE_FADE_WRITES - u8::from(restore);
        let mut palettes = Vec::with_capacity(usize::from(writes) * 1024);
        for _ in 0..writes {
            for (color, source) in active[1..].iter_mut().zip(&original[1..]) {
                for (channel, original) in color[..3].iter_mut().zip(&source[..3]) {
                    *channel = palette_channel(*channel, if restore { *original } else { 0 }, 1);
                }
            }
            palettes.extend(active.iter().flatten().copied());
        }
        Some(Self::Palette {
            bounds: Rect::new(sprite.x, sprite.y, image.width, image.height),
            indices: indices.clone(),
            palettes,
        })
    }
}

impl PixelCanvas {
    pub fn compose(&mut self, scene: &SceneFrame, bank: &mut ImageBank) {
        self.mosaic_tiles.clone_from(&scene.mosaic_tiles);
        let native_palette = (!scene.palette_ops.is_empty())
            .then(|| NativePaletteLookup::new(&scene.palette_ops));
        for pixel in self.rgba.chunks_exact_mut(4) {
            pixel.copy_from_slice(&[0, 0, 0, 255]);
        }
        let mut palette = scene.palette.as_deref().and_then(|id| bank.palette(id));
        bank.apply_palette_sections(&mut palette, &scene.palette_sections);
        if let Some(colors) = &scene.palette_rgba {
            if colors.len() == 1024 {
                let p = palette.get_or_insert([[0; 4]; 256]);
                for (i, color) in colors.chunks_exact(4).enumerate() {
                    p[i].copy_from_slice(color);
                }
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
                        own_palette = own_palette.or(palette).or_else(|| bank.palette(&sp.resource_id));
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
                        Some(Decoded::Animation { first_frame_pixel, .. }) => (None, *first_frame_pixel),
                        _ => (sp.frame_count, None),
                    };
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
                    self.fill(fill.bounds, color, scene.offset);
                }
                Layer::Text(index) => {
                    self.text(
                        &scene.texts[index], bank, palette.as_ref(), scene.offset,
                        native_palette.as_ref(), &mut n1_glyph,
                    )
                }
                Layer::Video => {
                    let video = scene.video.as_ref().unwrap();
                    if let Some((id, _, image)) = &bank.video {
                        if *id == video.resource_id {
                            let sp = SceneSprite {
                                x: video.bounds.x,
                                y: video.bounds.y,
                                width: Some(video.bounds.width),
                                height: Some(video.bounds.height),
                                transparent: Transparency::Opaque,
                                ..Default::default()
                            };
                            self.blit_sprite(
                                &sp, image, None, None, scene.offset, None, None, native_palette.as_ref(),
                            );
                            if video.scanlines {
                                for row in (1..video.bounds.height).step_by(2) {
                                    self.fill(
                                        Rect::new(
                                            video.bounds.x,
                                            video.bounds.y + row as i32,
                                            video.bounds.width,
                                            1,
                                        ),
                                        [0, 0, 0, 255],
                                        scene.offset,
                                    );
                                }
                            }
                        }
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
        if let Some(transform) = &scene.transform {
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
            if transform.direct_draw_sampling
                && transform.destination == Rect::new(0, 0, WIDTH, HEIGHT)
                && source.x >= 0 && source.y >= 0
                && i64::from(source.x) + i64::from(source.width) <= i64::from(WIDTH)
                && i64::from(source.y) + i64::from(source.height) <= i64::from(HEIGHT)
            {
                self.stretch_event_frame(source, &frozen.rgba);
            } else if source.width > 0 && source.height > 0 {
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
            }
        }
        self.revision = self.revision.wrapping_add(1);
    }
    fn stretch_event_frame(&mut self, source: Rect, front: &[u8]) {
        if source.width == 0 || source.height == 0 {
            return;
        }
        // Original event rectangles use 16.16 half-step sampling. The
        // measured DirectDraw horizontal increment floors, the vertical ceils.
        let step_x = (source.width << 16) / WIDTH;
        let step_y = (source.height << 16).div_ceil(HEIGHT);
        let columns: [usize; WIDTH as usize] = std::array::from_fn(|x| {
            (source.x as usize + ((step_x / 2 + x as u32 * step_x) >> 16) as usize) * 4
        });
        for y in 0..HEIGHT {
            let row_offset = ((step_y / 2 + y * step_y) >> 16).min(source.height - 1);
            let sy = source.y as u32 + row_offset;
            let start = (sy * WIDTH * 4) as usize;
            let row = &front[start..start + WIDTH as usize * 4];
            let destination = (y * WIDTH * 4) as usize;
            for (pixel, sx) in self.rgba[destination..destination + WIDTH as usize * 4]
                .chunks_exact_mut(4).zip(columns)
            {
                pixel.copy_from_slice(&row[sx..sx + 4]);
            }
        }
    }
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
    fn sprite(
        &mut self,
        sp: &SceneSprite,
        image: &PixelImage,
        palette: Option<&[[u8; 4]; 256]>,
        scale: Option<([u8; 2], [f32; 3])>,
        offset: (i32, i32),
    ) {
        self.blit_sprite(sp, image, palette, scale, offset, sp.frame_count, None, None);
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
        let clip = sp
            .clip
            .unwrap_or(Rect::new(-offset.0, -offset.1, WIDTH, HEIGHT));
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
                let current = || image.indices.as_ref().and_then(|indices| indices.first().copied());
                let index = if sp.transparent == Transparency::FirstFramePixel {
                    first_frame_pixel.or_else(current)
                } else {
                    current()
                };
                index.map(|index| remap.as_ref().map_or(index, |table| table[index as usize]))
            }
        };
        let x_start = 0_i64
            .max(-i64::from(x))
            .max(i64::from(clip.x) + i64::from(offset.0) - i64::from(x))
            .min(i64::from(width)) as u32;
        let x_end = i64::from(width)
            .min(i64::from(WIDTH) - i64::from(x))
            .min(i64::from(clip.x) + i64::from(offset.0) + i64::from(clip.width) - i64::from(x))
            .max(0) as u32;
        let y_start = 0_i64
            .max(-i64::from(y))
            .max(i64::from(clip.y) + i64::from(offset.1) - i64::from(y))
            .min(i64::from(height)) as u32;
        let y_end = i64::from(height)
            .min(i64::from(HEIGHT) - i64::from(y))
            .min(i64::from(clip.y) + i64::from(offset.1) + i64::from(clip.height) - i64::from(y))
            .max(0) as u32;
        if x_start >= x_end || y_start >= y_end {
            return;
        }
        let apply_scale = |mut color: [u8; 4], index: u8| {
            if let Some((range, factor)) = scale {
                if index >= range[0] && index <= range[1] {
                    for channel in 0..3 {
                        color[channel] = (color[channel] as f32 * factor[channel] + 0.0001)
                            .floor()
                            .clamp(0.0, 255.0) as u8;
                    }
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
        let row_copy = palette.is_none()
            && scale.is_none()
            && native_palette.is_none_or(|lookup| {
                image.indices.is_none() && lookup.unindexed.is_none()
            })
            && sp.index_map.is_empty()
            && sp.transparent == Transparency::Opaque
            && !sp.repeat
            && source.width == width
            && source.height == height;
        // Offscreen DirectDraw observations for all four original overview
        // sizes match a truncated 16.16 step starting at half a source step.
        // In particular, 640 -> 213 samples source 319 at destination 106.
        // Keep this measured policy local to overview terrain.
        let direct_draw = sp.direct_draw_sampling
            && source == Rect::new(0, 0, 640, 480)
            && matches!((width, height), (213, 160) | (160, 120) | (128, 96) | (160, 96));
        // The thirteen original paper rectangles have separate measured axes.
        // At several sizes they differ from the overview's half-step formula.
        let paper = (sp.direct_draw_sampling && source == Rect::new(0, 0, 256, 171))
            .then(|| mission_paper_sampling(width, height)).flatten();
        let sample = |position: u32, source: u32, destination: u32, observed: Option<&[u16]>| -> u32 {
            if let Some(observed) = observed {
                u32::from(observed[position as usize])
            } else if direct_draw {
                let step = (u64::from(source) << 16) / u64::from(destination);
                ((step / 2 + u64::from(position) * step) >> 16) as u32
            } else {
                (u64::from(position) * u64::from(source) / u64::from(destination)) as u32
            }
        };
        for dy in y_start..y_end {
            let yy = y + dy as i32;
            let sy = source.y
                + if sp.repeat {
                    dy % source.height
                } else {
                    sample(dy, source.height, height, paper.map(|row| row.y.as_slice()))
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
                        let to = (yy as usize * WIDTH as usize + (x + x_start as i32) as usize) * 4;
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
                        sample(dx, source.width, width, paper.map(|row| row.x.as_slice()))
                    } as i32;
                if sx < 0 || sx >= image.width as i32 {
                    continue;
                }
                let i = sy as usize * image.width as usize + sx as usize;
                let raw_index = image.indices.as_ref().map(|v| v[i]);
                let mut index = image.indices.as_ref().map(|v| v[i]);
                if let Some(index) = index.as_mut() {
                    if let Some(table) = &remap {
                        *index = table[*index as usize];
                    }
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
        let ascii = bank.bytes("install/font/ascfont.16");
        let chinese = bank.bytes("install/font/stdfont.16");
        if let TextFont::N1Bytes(bytes) = &text.font {
            let mut bytes = bytes.iter().copied();
            let mut x = text.bounds.x;
            while let Some(lead) = bytes.next().filter(|&byte| byte != 0) {
                let (glyph, row_bytes) = if lead < 0xa1 {
                    let byte = if (0x20..=0x7f).contains(&lead) { lead } else { b' ' };
                    let start = usize::from(byte) * 16;
                    (ascii.as_deref().and_then(|font| font.get(start..start + 16)), 1)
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
                                            p[index as usize], Some(index), native_palette,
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
            self.pixel(x + offset.0, y + offset.1, color)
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
                                remap[color] = nearest_palette_index(target, &summary.original_palette);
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
        self.blit_sprite(&sprite, &composite, palette, None, offset, None, None, native_palette);
    }
}

#[cfg(test)]
#[path = "pixels_palette_ops_tests.rs"]
mod palette_ops_tests;

#[cfg(test)]
mod tests {
    use super::*;
    include!("../tests/support/reference_sprite.rs");

    #[test]
    fn overview_shrink_matches_observed_direct_draw_coordinates() {
        let evidence: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/original-overview-sampling.json"
        ))
        .unwrap();
        let image = PixelImage {
            width: 640,
            height: 480,
            rgba: (0..480_u32)
                .flat_map(|y| {
                    (0..640_u32).flat_map(move |x| {
                        [x as u8, y as u8, ((x >> 8) | ((y >> 8) << 2)) as u8, 255]
                    })
                })
                .collect(),
            indices: None,
        };
        let cases = evidence["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 8);
        for case in cases {
            assert_eq!(case["separabilityErrors"], 0);
            assert_eq!(case["outsideNonzero"], 0);
            let width = case["destination"][0].as_u64().unwrap() as u32;
            let height = case["destination"][1].as_u64().unwrap() as u32;
            let origin_x = case["destinationOrigin"][0].as_i64().unwrap() as i32;
            let origin_y = case["destinationOrigin"][1].as_i64().unwrap() as i32;
            let xs = case["sourceX"].as_array().unwrap();
            let ys = case["sourceY"].as_array().unwrap();
            assert_eq!(xs.len(), width as usize);
            assert_eq!(ys.len(), height as usize);
            for clipped in [false, true] {
                let sp = SceneSprite {
                    x: origin_x,
                    y: origin_y,
                    width: Some(width),
                    height: Some(height),
                    direct_draw_sampling: true,
                    transparent: Transparency::Opaque,
                    clip: clipped.then(|| {
                        Rect::new(origin_x + 7, origin_y + 11, width - 16, height - 23)
                    }),
                    ..Default::default()
                };
                let mut actual = PixelCanvas::default();
                let mut expected = PixelCanvas::default();
                actual.sprite(&sp, &image, None, None, (0, 0));
                for (dy, sy) in ys.iter().enumerate() {
                    for (dx, sx) in xs.iter().enumerate() {
                        if clipped
                            && (dx < 7 || dx >= width as usize - 9
                                || dy < 11 || dy >= height as usize - 12)
                        {
                            continue;
                        }
                        let source = (sy.as_u64().unwrap() as usize * 640
                            + sx.as_u64().unwrap() as usize) * 4;
                        let target = ((origin_y as usize + dy) * WIDTH as usize
                            + origin_x as usize + dx) * 4;
                        expected.rgba[target..target + 4]
                            .copy_from_slice(&image.rgba[source..source + 4]);
                    }
                }
                assert!(actual.rgba == expected.rgba, "{width}x{height}, clipped={clipped}: {:?}",
                    actual.rgba.iter().zip(&expected.rgba).position(|(a, b)| a != b));

                // This observation must distinguish the old top-left sampler.
                let mut old = PixelCanvas::default();
                scalar_reference_sprite(&mut old, &sp, &image, None, None, (0, 0));
                assert!(actual.rgba != old.rgba);
            }
        }
    }

    #[test]
    fn mission_paper_uses_the_measured_axes_and_original_color_key() {
        let image = PixelImage {
            width: 256,
            height: 171,
            rgba: (0..256 * 171)
                .flat_map(|i| [(i % 256) as u8, (i / 256) as u8, 245, 255])
                .collect(),
            indices: Some((0..256 * 171).map(|i| if i == 4 * 256 + 31 { 1 } else { 2 }).collect()),
        };
        for (width, height, pixel, source) in [
            (28, 18, (0, 0), [4, 4, 245, 255]),
            (28, 18, (3, 0), [0, 0, 0, 0]),
            (112, 72, (2, 2), [6, 6, 245, 255]),
            (140, 90, (4, 8), [7, 15, 245, 255]),
            (256, 171, (3, 2), [3, 2, 245, 255]),
        ] {
            let sprite = SceneSprite {
                width: Some(width),
                height: Some(height),
                direct_draw_sampling: true,
                transparent: Transparency::Index(1),
                ..Default::default()
            };
            let mut canvas = PixelCanvas::default();
            canvas.sprite(&sprite, &image, None, None, (0, 0));
            let offset = (pixel.1 * WIDTH as usize + pixel.0) * 4;
            assert_eq!(canvas.rgba[offset..offset + 4], source, "{width}x{height} at {pixel:?}");
        }
    }

    #[test]
    fn overview_sampling_does_not_change_repeats_cropped_sources_or_other_sizes() {
        let image = PixelImage {
            width: 640,
            height: 480,
            rgba: (0..640 * 480_u32)
                .flat_map(|i| [i as u8, (i / 641) as u8, (i / 256) as u8, 255])
                .collect(),
            indices: None,
        };
        for (repeat, source, width, height) in [
            (true, None, 213, 160),
            (false, Some(Rect::new(1, 2, 639, 478)), 213, 160),
            (false, None, 127, 95),
            (false, None, 640, 480),
        ] {
            let sp = SceneSprite {
                x: -3,
                y: 2,
                width: Some(width),
                height: Some(height),
                clip: Some(Rect::new(7, 13, 600, 450)),
                source,
                repeat,
                direct_draw_sampling: true,
                transparent: Transparency::Opaque,
                ..Default::default()
            };
            let mut actual = PixelCanvas::default();
            let mut expected = PixelCanvas::default();
            actual.sprite(&sp, &image, None, None, (0, 0));
            scalar_reference_sprite(&mut expected, &sp, &image, None, None, (0, 0));
            assert!(actual.rgba == expected.rgba);
        }
    }

    #[test]
    fn optimized_blits_match_the_scalar_renderer_for_clipping_palette_and_alpha() {
        let mut palette = [[0, 0, 0, 255]; 256];
        for (index, color) in palette.iter_mut().enumerate() {
            *color = [
                index as u8,
                (index as u8).wrapping_mul(17),
                255 - index as u8,
                if index % 11 == 0 {
                    0
                } else if index % 7 == 0 {
                    128
                } else {
                    255
                },
            ];
        }
        for case in 0..256_u32 {
            let image = PixelImage {
                width: 13,
                height: 12,
                rgba: (0..156_u32)
                    .flat_map(|pixel| {
                        [
                            pixel as u8,
                            (pixel * 19) as u8,
                            (pixel * 47) as u8,
                            if case & 128 == 0 {
                                255
                            } else {
                                [0, 65, 128, 254, 255][pixel as usize % 5]
                            },
                        ]
                    })
                    .collect(),
                indices: (case & 64 != 0)
                    .then(|| (0..156_u32).map(|pixel| (pixel * 37) as u8).collect()),
            };
            let sp = SceneSprite {
                x: [-8, 3, 635, -25][case as usize % 4],
                y: [-4, 4, 475, 19][case as usize / 4 % 4],
                width: Some([3, 13, 27, 13][case as usize / 16 % 4]),
                height: Some([2, 12, 23, 12][case as usize / 64 % 4]),
                transparent: match case % 4 {
                    0 => Transparency::Opaque,
                    1 => Transparency::FirstPixel,
                    2 => Transparency::Index(1),
                    _ => Transparency::Index(33),
                },
                source: (case % 5 == 0).then(|| Rect::new(-2, 1, 8, 9)),
                frame_count: (case % 5 == 1).then_some(3),
                frame: case % 7,
                clip: (case % 3 == 0).then(|| Rect::new(2, 1, 636, 477)),
                repeat: case & 32 != 0,
                index_map: if case & 8 != 0 {
                    vec![[0, 33], [37, 1], [74, 33], [74, 127]]
                } else {
                    Vec::new()
                },
                ..Default::default()
            };
            let offset = if case % 2 == 0 { (-3, 2) } else { (1, -1) };
            let colors = (case & 4 != 0).then_some(&palette);
            let scale = (case & 16 != 0).then_some(([12, 180], [0.25, 0.999, 1.2]));
            let mut actual = PixelCanvas::default();
            for pixel in actual.rgba.chunks_exact_mut(4) {
                pixel.copy_from_slice(&[73, 24, 155, 37]);
            }
            let mut expected = PixelCanvas::default();
            expected.rgba.clone_from(&actual.rgba);
            actual.sprite(&sp, &image, colors, scale, offset);
            scalar_reference_sprite(&mut expected, &sp, &image, colors, scale, offset);
            if let Some(index) = actual
                .rgba
                .iter()
                .zip(&expected.rgba)
                .position(|(a, b)| a != b)
            {
                panic!(
                    "case {case}, pixel ({}, {}), channel {}: actual {}, expected {}",
                    index / 4 % WIDTH as usize,
                    index / 4 / WIDTH as usize,
                    index % 4,
                    actual.rgba[index],
                    expected.rgba[index]
                );
            }
        }
    }

    #[test]
    fn reusable_layer_order_keeps_cross_type_ties_and_drops_removed_layers() {
        let mut bank = ImageBank::default();
        bank.decoded.insert(
            "red".into(),
            Decoded::Bitmap(Arc::new(PixelImage {
                width: 2,
                height: 1,
                rgba: vec![255, 0, 0, 255, 255, 0, 0, 255],
                indices: None,
            })),
        );
        let mut scene = SceneFrame {
            sprites: vec![SceneSprite {
                resource_id: "red".into(),
                z: 4,
                transparent: Transparency::Opaque,
                ..Default::default()
            }],
            fills: vec![
                SceneFill {
                    bounds: Rect::new(0, 0, 1, 1),
                    color: [0, 255, 0, 255],
                    z: 4,
                    ..Default::default()
                },
                SceneFill {
                    bounds: Rect::new(1, 0, 1, 1),
                    color: [0, 0, 255, 255],
                    z: 4,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let mut canvas = PixelCanvas::default();
        canvas.compose(&scene, &mut bank);
        assert_eq!(&canvas.rgba[..8], &[0, 255, 0, 255, 0, 0, 255, 255]);
        scene.fills.pop();
        canvas.compose(&scene, &mut bank);
        assert_eq!(&canvas.rgba[..8], &[0, 255, 0, 255, 255, 0, 0, 255]);
        canvas.compose(&SceneFrame::default(), &mut bank);
        assert!(
            canvas
                .rgba
                .chunks_exact(4)
                .all(|pixel| pixel == [0, 0, 0, 255])
        );
    }
    #[test]
    fn bitmap_gdi_remapping_precedes_the_destination_colorkey() {
        let image = PixelImage {
            width: 3,
            height: 1,
            rgba: vec![0; 12],
            indices: Some(vec![1, 2, 3]),
        };
        let mut palette = [[0, 0, 0, 255]; 256];
        palette[5] = [100, 200, 50, 255];
        palette[1] = [70, 80, 90, 255];
        let mut sp = SceneSprite {
            transparent: Transparency::Index(1),
            index_map: vec![[1, 5], [2, 1], [3, 5]],
            ..Default::default()
        };
        let mut canvas = PixelCanvas::default();
        canvas.sprite(&sp, &image, Some(&palette), None, (0, 0));
        assert_eq!(
            &canvas.rgba[..12],
            &[100, 200, 50, 255, 0, 0, 0, 0, 100, 200, 50, 255]
        );
        sp.transparent = Transparency::FirstPixel;
        let mut canvas = PixelCanvas::default();
        canvas.sprite(&sp, &image, Some(&palette), None, (0, 0));
        assert_eq!(
            &canvas.rgba[..12],
            &[0, 0, 0, 0, 70, 80, 90, 255, 0, 0, 0, 0]
        );
    }
    #[test]
    fn pcx_palette_keeps_entries_not_used_by_the_background_pixels() {
        let mut bytes = vec![0u8; 128];
        bytes[0] = 10;
        bytes[2] = 1;
        bytes[3] = 8;
        bytes[65] = 1;
        bytes[66] = 2;
        bytes.extend_from_slice(&[1, 0, 12]);
        let mut colors = vec![0; 768];
        colors[3..6].copy_from_slice(&[12, 34, 56]);
        colors[9..12].copy_from_slice(&[91, 82, 73]);
        bytes.extend(colors);
        let mut bank = ImageBank::default();
        bank.insert("pcx".into(), bytes);
        assert_eq!(bank.palette("pcx").unwrap()[3], [91, 82, 73, 255]);
    }
    #[test]
    fn flic_animation_counts_do_not_crop_an_already_decoded_frame() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let manifest: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(root.join("assets/manifest.json")).unwrap(),
        )
        .unwrap();
        let id = "install/ani/oka6.flc";
        let hash = &manifest["resources"][id]["sha256"];
        let object = manifest["objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["sha256"] == *hash)
            .unwrap();
        let mut bank = ImageBank::default();
        bank.insert(
            id.into(),
            std::fs::read(root.join(object["path"].as_str().unwrap())).unwrap(),
        );
        let decoded = bank.image(id, 2).unwrap();
        let scene = SceneFrame {
            sprites: vec![SceneSprite {
                resource_id: id.into(),
                width: Some(decoded.width),
                height: Some(decoded.height),
                frame: 2,
                frame_count: Some(5),
                transparent: Transparency::Opaque,
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut canvas = PixelCanvas::default();
        canvas.compose(&scene, &mut bank);
        for y in 0..decoded.height as usize {
            assert_eq!(
                &canvas.rgba
                    [y * WIDTH as usize * 4..y * WIDTH as usize * 4 + decoded.width as usize * 4],
                &decoded.rgba[y * decoded.width as usize * 4..(y + 1) * decoded.width as usize * 4]
            );
        }
    }

    #[test]
    fn animation_first_frame_key_survives_seeking_and_asset_replacement() {
        fn animation(first_pixels: [u8; 2]) -> Vec<u8> {
            let mut bytes = vec![0u8; 128];
            bytes[..4].copy_from_slice(&176u32.to_le_bytes());
            bytes[4..6].copy_from_slice(&0xaf12u16.to_le_bytes());
            bytes[6..8].copy_from_slice(&2u16.to_le_bytes());
            bytes[8..10].copy_from_slice(&2u16.to_le_bytes());
            bytes[10..12].copy_from_slice(&1u16.to_le_bytes());
            for indices in [first_pixels, [6, 1]] {
                bytes.extend_from_slice(&24u32.to_le_bytes());
                bytes.extend_from_slice(&0xf1fau16.to_le_bytes());
                bytes.extend_from_slice(&1u16.to_le_bytes());
                bytes.extend_from_slice(&[0; 8]);
                bytes.extend_from_slice(&8u32.to_le_bytes());
                bytes.extend_from_slice(&16u16.to_le_bytes());
                bytes.extend_from_slice(&indices);
            }
            bytes
        }

        let mut bank = ImageBank::default();
        bank.insert("animation".into(), animation([1, 6]));
        let mut scene = SceneFrame { palette_rgba: Some(vec![0; 1024]), ..Default::default() };
        let palette = scene.palette_rgba.as_mut().unwrap();
        palette[4..8].copy_from_slice(&[124, 0, 0, 255]);
        palette[24..28].copy_from_slice(&[0, 132, 0, 255]);
        scene.sprites.push(SceneSprite {
            resource_id: "animation".into(),
            frame: 1,
            transparent: Transparency::FirstFramePixel,
            ..Default::default()
        });
        let mut canvas = PixelCanvas::default();
        canvas.compose(&scene, &mut bank);
        assert_eq!(&canvas.rgba[..8], &[0, 132, 0, 255, 0, 0, 0, 255]);

        scene.sprites[0].frame = 0;
        canvas.compose(&scene, &mut bank);
        assert_eq!(&canvas.rgba[..8], &[0, 0, 0, 255, 0, 132, 0, 255]);

        bank.insert("animation".into(), animation([6, 1]));
        scene.sprites[0].frame = 1;
        canvas.compose(&scene, &mut bank);
        assert_eq!(&canvas.rgba[..8], &[0, 0, 0, 255, 124, 0, 0, 255]);
    }
    #[test]
    fn transparency_palette_and_integer_scale_are_exact() {
        let image = PixelImage {
            width: 2,
            height: 1,
            rgba: vec![255, 0, 0, 255, 0, 0, 255, 255],
            indices: Some(vec![1, 2]),
        };
        let mut canvas = PixelCanvas::default();
        let mut palette = [[0, 0, 0, 255]; 256];
        palette[2] = [101, 51, 255, 255];
        let sp = SceneSprite {
            transparent: Transparency::Index(1),
            ..Default::default()
        };
        canvas.sprite(
            &sp,
            &image,
            Some(&palette),
            Some(([2, 2], [0.5, 0.5, 0.5])),
            (0, 0),
        );
        assert_eq!(&canvas.rgba[0..4], &[0, 0, 0, 0]);
        assert_eq!(&canvas.rgba[4..8], &[50, 25, 127, 255]);
    }

    #[test]
    fn n1_palette_effects_use_integer_channels_and_leave_other_indices_unchanged() {
        let mut bank = ImageBank::default();
        let mut palette = [[0, 0, 0, 255]; 256];
        palette[22] = [120, 60, 0, 255];
        palette[100] = [1, 2, 3, 255];
        bank.palettes.insert("effect".into(), palette);
        bank.decoded.insert(
            "effect".into(),
            Decoded::Bitmap(Arc::new(PixelImage {
                width: 2,
                height: 1,
                rgba: vec![120, 60, 0, 255, 1, 2, 3, 255],
                indices: Some(vec![22, 100]),
            })),
        );
        for (effect, expected) in [
            (
                PaletteEffect {
                    grayscale: true,
                    subtract: 0,
                    ceiling: 255,
                },
                [60, 60, 60, 255],
            ),
            (
                PaletteEffect {
                    grayscale: false,
                    subtract: 6,
                    ceiling: 255,
                },
                [114, 54, 1, 255],
            ),
            (
                PaletteEffect {
                    grayscale: false,
                    subtract: 0,
                    ceiling: 12,
                },
                [12, 12, 0, 255],
            ),
        ] {
            let frame = SceneFrame {
                sprites: vec![SceneSprite {
                    resource_id: "effect".into(),
                    transparent: Transparency::Opaque,
                    palette_effect: Some(effect),
                    ..Default::default()
                }],
                ..Default::default()
            };
            let mut canvas = PixelCanvas::default();
            canvas.compose(&frame, &mut bank);
            assert_eq!(&canvas.rgba[..4], &expected);
            assert_eq!(&canvas.rgba[4..8], &[1, 2, 3, 255]);
        }
    }
    #[test]
    fn source_strip_clip_and_repeat_preserve_original_pixels() {
        let image = PixelImage {
            width: 2,
            height: 2,
            rgba: vec![10, 0, 0, 255, 20, 0, 0, 255, 30, 0, 0, 255, 40, 0, 0, 255],
            indices: None,
        };
        let mut canvas = PixelCanvas::default();
        let sp = SceneSprite {
            width: Some(5),
            height: Some(1),
            frame_count: Some(2),
            frame: 1,
            repeat: true,
            clip: Some(Rect::new(1, 0, 3, 1)),
            ..Default::default()
        };
        canvas.sprite(&sp, &image, None, None, (0, 0));
        assert_eq!(
            (0..5).map(|x| canvas.rgba[x * 4]).collect::<Vec<_>>(),
            [0, 40, 30, 40, 0]
        );
    }
}
#[test]
fn whole_frame_crop_scales_final_fill_layers_and_blackens_zero_source() {
    let mut bank = ImageBank::default();
    let mut canvas = PixelCanvas::default();
    let mut scene = SceneFrame::default();
    scene.fills.push(SceneFill {
        bounds: Rect::new(320, 240, 160, 120),
        color: [9, 19, 29, 255],
        ..Default::default()
    });
    scene.transform = Some(FrameTransform {
        source: Rect::new(320, 240, 320, 240),
        destination: Rect::new(0, 0, 640, 480),
        direct_draw_sampling: true,
    });
    canvas.compose(&scene, &mut bank);
    let at = |x: usize, y: usize| &canvas.rgba[(y * 640 + x) * 4..(y * 640 + x) * 4 + 4];
    assert_eq!(at(0, 0), [9, 19, 29, 255]);
    assert_eq!(at(319, 239), [9, 19, 29, 255]);
    assert_eq!(at(320, 240), [0, 0, 0, 255]);
    scene.transform.as_mut().unwrap().source = Rect::new(320, 240, 0, 0);
    canvas.compose(&scene, &mut bank);
    assert!(canvas.rgba.chunks_exact(4).all(|p| p == [0, 0, 0, 255]));
}

#[test]
fn event_stretch_uses_the_measured_horizontal_and_vertical_half_steps() {
    let mut canvas = PixelCanvas::default();
    let front: Vec<u8> = (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).flat_map(move |x| [x as u8, y as u8, 0, 255]))
        .collect();
    for (source, at, expected) in [
        (Rect::new(8, 6, 624, 468), (43, 192), [50, 193, 0, 255]),
        (Rect::new(64, 48, 512, 384), (2, 2), [65, 50, 0, 255]),
        (Rect::new(639, 479, 1, 1), (639, 479), [127, 223, 0, 255]),
    ] {
        canvas.stretch_event_frame(source, &front);
        let offset = (at.1 * WIDTH + at.0) as usize * 4;
        assert_eq!(canvas.rgba[offset..offset + 4], expected);
    }
}
