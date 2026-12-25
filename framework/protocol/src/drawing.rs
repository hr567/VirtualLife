use super::*;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Transparency {
    Opaque,
    Index(u8),
    FirstPixel,
    /// The top-left index of the animation's first decoded frame.
    FirstFramePixel,
}
impl Default for Transparency {
    fn default() -> Self {
        Self::Index(1)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SceneSprite {
    #[serde(skip)]
    pub role: Role,
    pub id: String,
    pub resource_id: String,
    pub x: i32,
    pub y: i32,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub frame: u32,
    /// Vertical BMP strip; FLIC frames use the decoder's frame index directly.
    pub frame_count: Option<u32>,
    pub source: Option<Rect>,
    pub clip: Option<Rect>,
    pub transparent: Transparency,
    pub z: i32,
    pub palette: Option<String>,
    /// Inclusive ranges copied into this sprite's palette before drawing it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub palette_sections: Vec<(String, u8, u8)>,
    pub color_scale: Option<([u8; 2], [f32; 3])>,
    /// N1 background palette effects affect only entries 22..61.
    #[serde(default)]
    pub palette_effect: Option<PaletteEffect>,
    pub repeat: bool,
    /// Original GDI DIB-to-display-palette index mapping, if present.
    pub index_map: Vec<[u8; 2]>,
    /// Indexed destination palette when the bitmap was constructed by GDI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitmap_palette: Option<BitmapPalette>,
    /// Fixed GDI RGB888-to-index observations for true-colour source BMPs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rgb_index_map: Vec<[u32; 2]>,
    /// Presentation-only clock, advanced at most once per visible Bevy frame.
    pub playback: Option<Playback>,
    /// Keep the displayed frame while elapsed time continues from the last update.
    #[serde(skip)]
    pub playback_paused: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PaletteEffect {
    pub grayscale: bool,
    pub subtract: u8,
    pub ceiling: u8,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BitmapPalette {
    pub base: String,
    pub sections: Vec<(String, u8, u8)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<PaletteOverride>,
    pub effect: Option<PaletteEffect>,
}
/// Absolute native palette updates on destination indices 1..255. Index zero
/// and alpha are retained; successive operations use the preceding result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NativePaletteOp {
    Toward { target: [u8; 3], steps: u8 },
    // Accepted in older presentation snapshots. Both decorative operations
    // are ignored by the current renderer.
    Darken,
    Restore,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Playback {
    pub interval_ms: u32,
    pub once: bool,
    pub max_advances: u32,
    pub immediate: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SceneFill {
    pub id: String,
    pub bounds: Rect,
    pub color: [u8; 4],
    pub z: i32,
    pub palette: Option<String>,
    pub palette_index: Option<u8>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PaletteOverride {
    pub resource_id: String,
    pub index: u8,
    pub source_index: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub enum TextFont {
    #[default]
    Original,
    N1Bytes(Vec<u8>),
    Ascii,
    Gdi {
        size: u32,
        bold: bool,
    },
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SceneText {
    pub id: String,
    pub text: String,
    pub bounds: Rect,
    pub color: [u8; 4],
    pub z: i32,
    pub font: TextFont,
    pub palette: Option<String>,
    pub palette_index: Option<u8>,
    pub centered: bool,
    pub line_height: u32,
    pub spacing: i32,
    pub clip: Option<Rect>,
    pub edge_palette: bool,
}
