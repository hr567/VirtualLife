use super::*;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SceneVideo {
    pub resource_id: String,
    pub time_ms: u64,
    pub fps: u32,
    pub bounds: Rect,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SceneSummary {
    pub actor_resource: String,
    pub actor_frame: u32,
    pub portrait_resource: String,
    pub actor_y: i32,
    pub clip: Rect,
    pub original_palette: Vec<[u8; 3]>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SceneRequest {
    AfterDelay {
        elapsed_ms: u64,
        delay_ms: u64,
        action: Action,
    },
    Prefetch(Vec<String>),
    AfterAnimation {
        resource_id: String,
        elapsed_ms: u64,
        action: Action,
    },
    CursorHidden(bool),
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SceneFrame {
    #[serde(skip)]
    pub camera: CameraState,
    pub key: String,
    pub sprites: Vec<SceneSprite>,
    pub texts: Vec<SceneText>,
    pub controls: Vec<SceneControl>,
    pub sounds: Vec<SceneSound>,
    pub stopped_sounds: Vec<String>,
    /// Assets loaded before this scene accepts input, even before playback.
    #[serde(default)]
    pub required_resources: Vec<String>,
    /// Keep the canvas blank until the layers of this frame are ready to draw together.
    #[serde(skip)]
    pub blank_while_loading: bool,
    /// Keep the last submitted frame visible until this frame's layers are ready.
    #[serde(skip)]
    pub hold_while_loading: bool,
    /// The scene checks the latest mouse record for a left-button release.
    #[serde(skip)]
    pub sampled_mouse_release: bool,
    /// Double clicks are calculated from the previous mouse poll.
    #[serde(skip)]
    pub sampled_mouse_double_click: bool,
    pub video: Option<SceneVideo>,
    pub requests: Vec<SceneRequest>,
    pub tick: Option<Value>,
    pub offset: (i32, i32),
    /// Distinguish consecutive display submissions with identical pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub submission: Option<u32>,
    pub palette: Option<String>,
    pub fills: Vec<SceneFill>,
    pub color_scale: Option<([u8; 2], [f32; 3])>,
    pub description: String,
    pub palette_sections: Vec<(String, u8, u8)>,
    pub palette_rgba: Option<Vec<u8>>,
    pub summary: Option<SceneSummary>,
    pub palette_overrides: Vec<PaletteOverride>,
    /// Ordered native updates, applied to resolved indexed colours before blending.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub palette_ops: Vec<NativePaletteOp>,
    /// Keeps these pixels visible while loading the next complete scene.
    #[serde(skip)]
    pub hold_on_exit: bool,
    /// Stretch the completed frame, including text and fills.
    #[serde(default)]
    pub transform: Option<FrameTransform>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameTransform {
    pub source: Rect,
    pub destination: Rect,
}
