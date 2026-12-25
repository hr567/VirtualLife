use super::*;

/// Identifies a synchronous submission, including the scene that requested it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameId {
    pub generation: u32,
    pub sequence: u64,
}

pub struct FrameRequest<'a> {
    pub id: FrameId,
    pub scene: &'a SceneFrame,
    pub style: GraphicsStyle,
    pub preserve_on_failure: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameStatus {
    Submitted,
    Held,
    Failed,
}
pub struct FrameReceipt {
    pub id: FrameId,
    pub status: FrameStatus,
}

use assets::AssetStore;
/// Application media requirements are fixed when the adapter is installed.
#[derive(Default, Copy, Clone, Eq, PartialEq, Debug)]
pub enum MediaPolicy {
    #[default]
    LoadResources,
    MetadataOnly,
}

/// One adapter per application. Completion is synchronous so a command cannot
/// overtake its confirmation frame, even when the GPU presents it later.
pub trait FrameTarget: Default {
    const MEDIA: MediaPolicy = MediaPolicy::LoadResources;
    type Cache: Default;
    fn submit(
        &mut self,
        request: FrameRequest<'_>,
        assets: &mut AssetStore,
        cache: &mut Self::Cache,
    ) -> FrameReceipt;
}
