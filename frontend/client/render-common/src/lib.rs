//! Device-independent layers and assets, plus the GPU primitives shared by style passes.
use bevy::prelude::Resource;
use serde::Deserialize;
use std::{collections::HashMap, sync::Arc};
pub use virtual_life_protocol::{Box2, CameraState, GraphicsStyle, PixelImage, Role, viewport};
#[cfg(feature = "gpu")]
pub mod gpu;
#[cfg(feature = "gpu")]
pub mod placement;
pub type Palette = [[u8; 4]; 256];
#[derive(Clone, Debug, Default)]
pub struct Layer {
    pub group: String,
    pub role: Role,
    pub name: String,
    pub asset: String,
    pub frame: u32,
    pub image: Option<Arc<PixelImage>>,
    pub destination: Box2,
    pub clip: Box2,
    pub source: Box2,
    pub diamond: Box2,
    pub repeat: bool,
    pub live_palette: bool,
    pub refined: bool,
    pub color: [u8; 4],
    pub palette: Option<Arc<Palette>>,
    pub key: Option<u8>,
    pub mapping: Option<Arc<[u8; 256]>>,
    pub glyphs: Vec<(char, i32, i32, i32)>,
    pub size: u32,
}
impl Layer {
    pub fn fill(bounds: Box2, color: [u8; 4]) -> Self {
        Self {
            role: Role::Fill,
            destination: bounds,
            clip: bounds,
            color,
            ..Default::default()
        }
    }
    pub fn raster(role: Role, destination: Box2, image: Arc<PixelImage>) -> Self {
        Self {
            role,
            destination,
            clip: destination,
            source: [0, 0, image.width as i32, image.height as i32],
            image: Some(image),
            ..Default::default()
        }
    }
}
#[derive(Default, Clone)]
pub struct RenderFrame {
    pub review_ms: Option<u32>,
    pub revision: u64,
    pub submission: Option<u32>,
    pub style: GraphicsStyle,
    pub camera: CameraState,
    pub layers: Vec<Layer>,
    pub transform: Option<(Box2, Box2)>,
}
#[derive(Default, Resource, Clone)]
pub struct DisplayFrame(pub Arc<RenderFrame>);
#[derive(Default, Resource, Clone)]
pub struct Art {
    pub hd_ms: u32,
    pub generation: u64,
    pub images: HashMap<String, Arc<PixelImage>>,
    pub models: HashMap<String, Arc<Model>>,
    pub layouts: HashMap<String, Arc<Layout>>,
    pub selected: GraphicsStyle,
    pub fallback: bool,
}
#[derive(Deserialize, Default, Debug)]
pub struct Layout {
    pub id: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub hd: Option<Shot>,
}
#[derive(Deserialize, Default, Debug)]
pub struct Shot {
    pub model: String,
    #[serde(default)]
    pub prop: u32,
    pub actor: String,
    pub partner: String,
    pub action: String,
    pub light: u32,
    pub title: String,
    pub variant: u32,
    pub keys: Vec<[f32; 6]>,
}
impl Shot {
    pub fn camera(&self, ms: u32) -> [f32; 6] {
        let t = ms as f32;
        for pair in self.keys.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if t <= b[0] {
                let p = ((t - a[0]) / (b[0] - a[0]).max(1.)).clamp(0., 1.);
                return std::array::from_fn(|i| a[i] + (b[i] - a[i]) * p * p * (3. - 2. * p));
            }
        }
        self.keys
            .last()
            .copied()
            .unwrap_or([0., 1., 0., 0., 240., 1.])
    }
}
mod model;
pub use model::Model;
mod assets;

#[derive(Resource, Default, Clone)]
pub struct Receipt(pub Arc<std::sync::Mutex<[u64; 4]>>);
impl Receipt {
    pub fn record(&self, revision: u64, generation: u64, bytes: usize, sequence: u64) {
        *self.0.lock().unwrap() = [revision, generation, bytes as u64, sequence];
    }
}

#[derive(Default, Resource, Clone, Copy, PartialEq, Eq)]
pub struct SurfaceSize(pub u32, pub u32);
