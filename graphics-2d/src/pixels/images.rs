use super::*;

pub(super) enum Decoded {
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
    pub(super) raw: HashMap<String, Arc<[u8]>>,
    pub(super) decoded: HashMap<String, Decoded>,
    pub(super) rgb_indexed: HashMap<String, (Vec<[u32; 2]>, Arc<PixelImage>)>,
    pub(super) bitmap_indexed: HashMap<String, Vec<(BitmapPalette, Arc<PixelImage>)>>,
    pub(super) palettes: HashMap<String, [[u8; 4]; 256]>,
    pub failures: HashMap<String, String>,
    pub requested: HashSet<String>,
    pub video: Option<(String, u64, Arc<PixelImage>)>,
    pub glyphs: Option<GlyphAtlas>,
    pub(super) remaps: HashMap<Vec<[u8; 3]>, Arc<Vec<[u8; 256]>>>,
}
impl ImageBank {
    pub fn insert(&mut self, id: String, bytes: Vec<u8>) {
        self.replace_bytes(id, Some(bytes.into()));
    }
    pub(super) fn replace_bytes(&mut self, id: String, bytes: Option<Arc<[u8]>>) {
        self.revision = self.revision.wrapping_add(1);
        self.requested.remove(&id);
        self.failures.remove(&id);
        self.decoded.remove(&id);
        self.palettes.remove(&id);
        self.rgb_indexed.remove(&id);
        self.bitmap_indexed.clear();
        if let Some(bytes) = bytes {
            self.raw.insert(id, bytes);
        } else {
            self.raw.remove(&id);
        }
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
                bmp::decode(bytes).map(|image| {
                    Decoded::Bitmap(Arc::new(PixelImage {
                        width: image.width,
                        height: image.height,
                        rgba: image.rgba,
                        indices: image.indices,
                    }))
                })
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
    pub(super) fn apply_palette_sections(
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

    pub(super) fn apply_palette_overrides(
        &mut self,
        palette: &mut Option<[[u8; 4]; 256]>,
        overrides: &[PaletteOverride],
    ) {
        for over in overrides {
            if let Some(source) = self.palette(&over.resource_id) {
                palette.get_or_insert([[0; 4]; 256])[over.index as usize] =
                    source[over.source_index as usize];
            }
        }
    }
    pub(super) fn sprite_image(&mut self, sp: &SceneSprite) -> Option<Arc<PixelImage>> {
        let image = self.image(&sp.resource_id, sp.frame)?;
        if let Some(spec) = &sp.bitmap_palette
            && let Some(indices) = &image.indices
        {
            if let Some((_, cached)) = self
                .bitmap_indexed
                .get(&sp.resource_id)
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
            let variants = self
                .bitmap_indexed
                .entry(sp.resource_id.clone())
                .or_default();
            if variants.len() == 2 {
                variants.remove(0);
            }
            variants.push((spec.clone(), image.clone()));
            return Some(image);
        }
        if sp.rgb_index_map.is_empty() || image.indices.is_some() {
            return Some(image);
        }
        if let Some((mapping, converted)) = self.rgb_indexed.get(&sp.resource_id)
            && mapping == &sp.rgb_index_map
        {
            return Some(converted.clone());
        }
        // LoadImage/StretchBlt constructs an indexed destination even for a
        // 24-bit BMP. Preserve that index for both colour-keying and later
        // shared-palette changes. The original source RGBA remains untouched.
        let mapping: HashMap<u32, u8> = sp
            .rgb_index_map
            .iter()
            .filter_map(|[rgb, index]| u8::try_from(*index).ok().map(|index| (*rgb, index)))
            .collect();
        let indices: Option<Vec<_>> = image
            .rgba
            .chunks_exact(4)
            .map(|pixel| {
                let rgb =
                    u32::from(pixel[0]) << 16 | u32::from(pixel[1]) << 8 | u32::from(pixel[2]);
                mapping.get(&rgb).copied()
            })
            .collect();
        let Some(indices) = indices else {
            self.failures.insert(
                sp.resource_id.clone(),
                "BMP colour is absent from its fixed GDI observation".into(),
            );
            return None;
        };
        let converted = Arc::new(PixelImage {
            indices: Some(indices),
            ..(*image).clone()
        });
        self.rgb_indexed.insert(
            sp.resource_id.clone(),
            (sp.rgb_index_map.clone(), converted.clone()),
        );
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
