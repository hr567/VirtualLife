use super::*;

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
    Surround,
    MenuArt,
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
    pub view: viewport::View,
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}
impl Rect {
    pub const fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}
