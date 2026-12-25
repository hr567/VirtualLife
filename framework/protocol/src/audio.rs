use super::*;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SceneSound {
    pub id: String,
    pub resource_id: String,
    pub looped: bool,
    /// Keep the same playback cursor while an original Stop/Play pair waits.
    #[serde(default)]
    pub paused: bool,
    /// Position an initial/restored buffer, then keep its native playback cursor.
    /// Timeline-owned sounds retain the default continuous synchronization.
    #[serde(default)]
    pub preserve_cursor: bool,
    pub position_ms: Option<u64>,
    pub restart_serial: u64,
}

/// Device feedback is valid for exactly one playback in a single restore epoch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaybackFeedback<'a> {
    pub resource: &'a str,
    pub serial: u64,
    pub epoch: u64,
    /// A restored cursor at EOF has no new device position.
    pub position_ms: Option<u64>,
    pub finished: bool,
}
