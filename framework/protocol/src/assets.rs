//! Resources needed by ordered game systems. No decoded sprite or GPU state.
use crate::PixelImage;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
pub const UI_FONT_RESOURCE: &str = "derived/font/wqy-bitmaps.bin";

#[derive(Default)]
pub struct AssetStore {
    pub revision: u64,
    raw: HashMap<String, Arc<[u8]>>,
    changed: HashSet<String>,
    pub failures: HashMap<String, String>,
    pub requested: HashSet<String>,
    pub video: Option<(String, u64, Arc<PixelImage>)>,
    pub glyphs: Option<serde_json::Value>,
    pub has_glyphs: bool,
}
impl AssetStore {
    pub fn insert(&mut self, id: String, bytes: Vec<u8>) {
        self.revision = self.revision.wrapping_add(1);
        self.requested.remove(&id);
        self.failures.remove(&id);
        self.changed.insert(id.clone());
        self.raw.insert(id, bytes.into());
    }
    pub fn changes(&mut self) -> impl Iterator<Item = (String, Option<Arc<[u8]>>)> + '_ {
        self.changed.drain().map(|id| {
            let bytes = self.raw.get(&id).cloned();
            (id, bytes)
        })
    }
    pub fn retain_scene(&mut self, used: &HashSet<String>) {
        self.raw.retain(|id, _| {
            if used.contains(id) || id.contains("/font/") {
                return true;
            }
            self.changed.insert(id.clone());
            false
        });
        self.failures.retain(|id, _| used.contains(id));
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
}
