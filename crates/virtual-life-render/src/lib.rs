//! Immutable, presentation-only records. GPU resources never enter a saved game.
use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::Arc};

#[cfg(feature = "gpu")]
mod gpu;
#[cfg(feature = "gpu")]
pub use gpu::GameRenderPlugin;
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum GraphicsStyle {
    #[default]
    #[serde(rename = "2d")]
    Original,
    #[serde(rename = "2dhd")]
    Hd,
    #[serde(rename = "3d")]
    Diorama,
}
impl GraphicsStyle {
    pub fn name(self) -> &'static str {
        match self {
            Self::Original => "2d",
            Self::Hd => "2dhd",
            Self::Diorama => "3d",
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub enum Role {
    #[default]
    Sprite,
    World,
    Shadow,
    Light,
    Glyph,
    Art,
    Decal,
    Terrain,
    Character,
    Decoration,
    Foreground,
    Backdrop,
    Board,
    Event,
    Summary,
    Control(String),
    Panel,
    Status,
    Hud,
    Video,
    Text,
    Fill,
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CameraState {
    pub scene: String,
    pub x: i32,
    pub y: i32,
    pub columns: u32,
    pub rows: u32,
}
impl CameraState {
    pub fn new(scene: impl Into<String>) -> Self {
        Self {
            scene: scene.into(),
            columns: 1,
            rows: 1,
            ..Default::default()
        }
    }
}
pub type Box2 = [i32; 4];
#[derive(Clone, Default, Debug)]
pub struct PixelImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub indices: Option<Vec<u8>>,
}
pub type Palette = [[u8; 4]; 256];
#[derive(Clone, Debug, Default)]
pub struct Layer {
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
    pub generation: u64,
    pub images: HashMap<String, Arc<PixelImage>>,
    pub kit: Option<Arc<Vec<u8>>>,
    pub layouts: HashMap<String, Arc<Layout>>,
    pub selected: GraphicsStyle,
    pub fallback: bool,
}
#[derive(Deserialize, Default, Debug)]
pub struct Layout {
    pub id: String,
    pub light: String,
    pub dark: String,
    #[serde(default)]
    pub variant: usize,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub prop: usize,
    #[serde(default)]
    pub props: Vec<(String, f32, f32, f32, f32)>,
    #[serde(default)]
    pub cells: Vec<Vec<i32>>,
    #[serde(default)]
    pub chip: Chip,
    #[serde(default)]
    pub ground: Vec<String>,
}
#[derive(Deserialize, Default, Debug)]
pub struct Chip {
    pub width: i32,
    pub height: i32,
}

#[cfg(any(feature = "gpu", test))]
mod compose;
#[cfg(feature = "gpu")]
mod world;
#[cfg(feature = "gpu")]
pub use world::validate_kit;
#[derive(Resource, Default, Clone)]
pub struct Receipt(pub Arc<std::sync::Mutex<[u64; 4]>>);
impl Receipt {
    pub fn record(&self, revision: u64, generation: u64, bytes: usize, sequence: u64) {
        *self.0.lock().unwrap() = [revision, generation, bytes as u64, sequence];
    }
}

#[derive(Default, Resource, Clone, Copy, PartialEq, Eq)]
pub struct SurfaceSize(pub u32, pub u32);
