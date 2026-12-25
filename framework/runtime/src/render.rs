//! The visual projection is independent from input, audio and domain clocks.
//! Bevy's Local cache avoids allocating a JSON render signature on stable frames.
use crate::{assets::AssetStore, runtime::CurrentScene, scene::*};
use bevy::prelude::*;

#[derive(Clone, PartialEq)]
struct VideoPixels {
    resource: String,
    bounds: crate::scene::Rect,
}
impl VideoPixels {
    fn matches(&self, video: &SceneVideo) -> bool {
        self.resource == video.resource_id && self.bounds == video.bounds
    }
}
struct VisualScene {
    camera: CameraState,
    sprites: Vec<SceneSprite>,
    texts: Vec<SceneText>,
    video: Option<VideoPixels>,
    summary: Option<SceneSummary>,
    offset: (i32, i32),
    submission: Option<u32>,
    palette: Option<String>,
    fills: Vec<SceneFill>,
    color_scale: Option<([u8; 2], [f32; 3])>,
    palette_sections: Vec<(String, u8, u8)>,
    palette_rgba: Option<Vec<u8>>,
    palette_overrides: Vec<PaletteOverride>,
    palette_ops: Vec<NativePaletteOp>,
    transform: Option<FrameTransform>,
}
impl VisualScene {
    fn new(scene: &SceneFrame) -> Self {
        Self {
            camera: scene.camera.clone(),
            sprites: scene.sprites.clone(),
            texts: scene.texts.clone(),
            video: scene.video.as_ref().map(|video| VideoPixels {
                resource: video.resource_id.clone(),
                bounds: video.bounds,
            }),
            summary: scene.summary.clone(),
            offset: scene.offset,
            submission: scene.submission,
            palette: scene.palette.clone(),
            fills: scene.fills.clone(),
            color_scale: scene.color_scale,
            palette_sections: scene.palette_sections.clone(),
            palette_rgba: scene.palette_rgba.clone(),
            palette_overrides: scene.palette_overrides.clone(),
            palette_ops: scene.palette_ops.clone(),
            transform: scene.transform.clone(),
        }
    }
    fn matches(&self, scene: &SceneFrame) -> bool {
        self.camera == scene.camera
            && self.sprites == scene.sprites
            && self.texts == scene.texts
            && match (&self.video, &scene.video) {
                (Some(before), Some(now)) => before.matches(now),
                (None, None) => true,
                _ => false,
            }
            && self.summary == scene.summary
            && self.offset == scene.offset
            && self.submission == scene.submission
            && self.palette == scene.palette
            && self.fills == scene.fills
            && self.color_scale == scene.color_scale
            && self.palette_sections == scene.palette_sections
            && self.palette_rgba == scene.palette_rgba
            && self.palette_overrides == scene.palette_overrides
            && self.palette_ops == scene.palette_ops
            && self.transform == scene.transform
    }
}
#[derive(Default)]
pub struct CanvasRenderCache {
    asset_revision: u64,
    visual: Option<VisualScene>,
    hold_on_exit: bool,
    style: GraphicsStyle,
    sequence: u64,
}
impl CanvasRenderCache {
    fn changed(&mut self, scene: &SceneFrame, asset_revision: u64) -> bool {
        if self.asset_revision == asset_revision
            && self
                .visual
                .as_ref()
                .is_some_and(|visual| visual.matches(scene))
        {
            return false;
        }
        self.asset_revision = asset_revision;
        self.visual = Some(VisualScene::new(scene));
        true
    }
}
use bevy::ecs::component::Mutable;
pub use virtual_life_protocol::{FrameTarget, MediaPolicy};

#[derive(Resource)]
pub struct AdapterMedia(pub MediaPolicy);

pub trait BevyFrameTarget:
    FrameTarget<Cache: Resource + Component<Mutability = Mutable>>
    + Resource
    + Component<Mutability = Mutable>
{
}
impl<T> BevyFrameTarget for T where
    T: FrameTarget<Cache: Resource + Component<Mutability = Mutable>>
        + Resource
        + Component<Mutability = Mutable>
{
}

#[derive(Resource, Default)]
pub struct Headless {
    pub last: Option<FrameId>,
}
#[derive(Resource, Default)]
pub struct NoCache;
impl FrameTarget for Headless {
    const MEDIA: MediaPolicy = MediaPolicy::MetadataOnly;
    type Cache = NoCache;
    fn submit(
        &mut self,
        request: FrameRequest<'_>,
        assets: &mut virtual_life_protocol::assets::AssetStore,
        _: &mut NoCache,
    ) -> FrameReceipt {
        assets.changes().for_each(drop);
        self.last = Some(request.id);
        FrameReceipt {
            id: request.id,
            status: FrameStatus::Submitted,
        }
    }
}
impl CanvasRenderCache {
    fn submit<T: FrameTarget>(
        &mut self,
        target: &mut T,
        assets: &mut virtual_life_protocol::assets::AssetStore,
        decoded: &mut T::Cache,
        request: FrameRequest<'_>,
    ) -> bool {
        let id = request.id;
        let result = target.submit(request, assets, decoded);
        if result.id != id || result.status != FrameStatus::Submitted {
            self.visual = None;
            return false;
        }
        true
    }
}
pub fn submit_frame<T: BevyFrameTarget>(
    current: Res<CurrentScene>,
    mut pixels: ResMut<T>,
    mut decoded: ResMut<T::Cache>,
    mut images: ResMut<AssetStore>,
    mut cache: Local<CanvasRenderCache>,
    mut host: Option<ResMut<crate::runtime::GameHost>>,
) {
    use crate::presentation::{
        BEAUTY_PODIUM_END_SUBMISSION, CLEAR_RANK_ENTRY_SUBMISSION, CLEAR_RETURN_SUBMISSION,
        MONEY_END_SUBMISSION, OPENING_END_SUBMISSION, QUIZ_EXIT_SUBMISSION, QUIZ_SUBMISSION,
        RANK_END_SUBMISSION, RETURN_MAP_SUBMISSION, RUNNING_PODIUM_END_SUBMISSION,
    };
    use crate::runtime::{STATUS_HOUSE_MOSAIC, STATUS_INVESTMENT_MOSAIC, SaveCompletion};

    let scene = &current.0;
    cache.sequence = cache.sequence.wrapping_add(1);
    let id = FrameId {
        generation: host.as_ref().map_or(0, |h| h.generation),
        sequence: cache.sequence,
    };
    if let Some(host) = host.as_mut() {
        if host.error.is_some() || !images.failures.is_empty() {
            cache.hold_on_exit = false;
        } else if let Some(phase) = host.native_load_front {
            compose_native_load_front::<T>(
                host,
                phase,
                scene,
                &mut pixels,
                &mut images,
                &mut cache,
                &mut decoded,
                id,
            );
            return;
        } else if host.hidden
            && matches!(
                scene.submission,
                Some(
                    OPENING_END_SUBMISSION
                        | BEAUTY_PODIUM_END_SUBMISSION
                        | RUNNING_PODIUM_END_SUBMISSION
                        | QUIZ_SUBMISSION
                        | QUIZ_EXIT_SUBMISSION
                        | RANK_END_SUBMISSION
                        | MONEY_END_SUBMISSION
                        | CLEAR_RETURN_SUBMISSION
                        | RETURN_MAP_SUBMISSION
                        | CLEAR_RANK_ENTRY_SUBMISSION
                        | crate::presentation::MISSION_PAPER_END
                        | crate::presentation::MISSION_MAP_RETURN
                        | crate::presentation::PAYROLL_LANDED_MAP
                        | crate::presentation::PAYROLL_PASSED_MAP
                        | crate::runtime::MISSION_MAP_POLL
                        | STATUS_INVESTMENT_MOSAIC
                        | STATUS_HOUSE_MOSAIC
                        | N1_DIALOGUE_FIRST_FRONT
                        | N1_CHOICE_FIRST_FRONT
                        | crate::presentation::NEW_GAME_MAP_FRONT
                        | crate::presentation::NEW_GAME_GUIDE_END
                )
            )
        {
            return;
        } else if match host.save_completion {
            Some(SaveCompletion::AwaitingFrame) => host.loading || host.hidden,
            Some(_) => true,
            None => false,
        } {
            // Keep the confirmation visible until the write and refresh complete.
            // After that, hold the updated list for the success feedback.
            return;
        } else if host.loading
            && (cfg!(target_arch = "wasm32") || scene.hold_while_loading || cache.hold_on_exit)
        {
            // Keep the last complete web frame even for scenes that normally clear on entry.
            return;
        }
    }
    let blank = SceneFrame::default();
    let (scene, revision) = if scene.blank_while_loading
        && host
            .as_ref()
            .is_some_and(|host| host.loading && host.error.is_none())
    {
        (&blank, 0)
    } else {
        (scene, images.revision)
    };
    let saved_list_frame = host
        .as_ref()
        .is_some_and(|host| host.save_completion == Some(SaveCompletion::AwaitingFrame));
    let style = host
        .as_ref()
        .map_or(GraphicsStyle::Original, |h| h.ui.graphics_style);
    let drew = cache.changed(scene, revision);
    if drew || style != cache.style {
        cache.style = style;
        // Retain the submitted layer list while the visual projection is stable.
        if !cache.submit::<T>(
            &mut pixels,
            &mut images,
            &mut decoded,
            FrameRequest {
                id,
                scene,
                style,
                preserve_on_failure: false,
            },
        ) {
            if !images.failures.is_empty()
                && let Some(host) = host.as_mut()
                && host.die_choice_pending()
            {
                host.cancel_die_choice();
            }
            return;
        }
    }
    if let Some(mut host) = host {
        if !host.loading && host.error.is_none() && images.failures.is_empty() {
            cache.hold_on_exit = scene.hold_on_exit;
            if !host.hidden
                && host.reincarnation_active()
                && let Some(cursor) = scene
                    .sprites
                    .iter()
                    .find(|sprite| sprite.id == REINCARNATION_CURSOR)
            {
                // The first complete choice screen establishes the cursor's clock.
                host.ui
                    .runtime
                    .animations
                    .entry(REINCARNATION_CURSOR.into())
                    .or_insert_with(|| AnimationClock {
                        resource: cursor.resource_id.clone(),
                        ..Default::default()
                    });
            }
            if saved_list_frame {
                // 00403B88 flips the updated list before 00403BAB calls Sleep(1000).
                host.save_completion = Some(SaveCompletion::Holding(1000));
                host.notice = "进度已保存。".into();
            }
            let host = &mut *host;
            if !host.hidden {
                if drew {
                    host.mark_frame_submitted(scene);
                }
                host.finish_native_panel_frame(scene);
            }
            crate::presentation::capture_final_front(&current.0, &host.snapshot, &mut host.ui);
        }
        if host.die_choice_pending() && images.failures.is_empty() {
            host.mark_die_choice_rendered(&current.0);
        } else if host.die_choice_pending() {
            // Decoding can fail inside compose, after prepare_scene checked
            // the raw assets. Such a partial frame must never commit a roll.
            host.cancel_die_choice();
        }
    }
}

fn compose_native_load_front<T: FrameTarget>(
    host: &mut crate::runtime::GameHost,
    phase: crate::runtime::NativeLoadFront,
    scene: &SceneFrame,
    pixels: &mut T,
    images: &mut AssetStore,
    cache: &mut CanvasRenderCache,
    decoded: &mut T::Cache,
    id: FrameId,
) {
    use crate::runtime::NativeLoadFront;

    if host.hidden || host.loading {
        return;
    }
    let next = match phase {
        NativeLoadFront::AwaitingMap => Some(NativeLoadFront::AwaitingLight),
        NativeLoadFront::AwaitingLight => None,
        NativeLoadFront::Reading => return,
    };
    // New light/audio assets do not change the already displayed map.
    if !cache
        .visual
        .as_ref()
        .is_some_and(|visual| visual.matches(scene))
    {
        cache.style = host.ui.graphics_style;
        if !cache.submit(
            pixels,
            images,
            decoded,
            FrameRequest {
                id,
                scene,
                style: cache.style,
                preserve_on_failure: true,
            },
        ) {
            return;
        }
    }
    cache.changed(scene, images.revision);
    cache.hold_on_exit = scene.hold_on_exit;
    host.native_load_front = next;
}

#[cfg(all(test, not(framework_regression)))]
mod contract_tests {
    use super::*;
    #[derive(Default, Resource)]
    struct Delayed;
    impl FrameTarget for Delayed {
        type Cache = NoCache;
        fn submit(
            &mut self,
            mut request: FrameRequest<'_>,
            _: &mut virtual_life_protocol::assets::AssetStore,
            _: &mut NoCache,
        ) -> FrameReceipt {
            request.id.generation -= 1;
            FrameReceipt {
                id: request.id,
                status: FrameStatus::Submitted,
            }
        }
    }
    #[test]
    fn old_scene_cannot_acknowledge_a_new_submission() {
        let mut cache = CanvasRenderCache::default();
        let scene = SceneFrame::default();
        assert!(cache.changed(&scene, 0));
        assert!(!cache.submit(
            &mut Delayed,
            &mut AssetStore::default(),
            &mut NoCache,
            FrameRequest {
                id: FrameId {
                    generation: 2,
                    sequence: 1
                },
                scene: &scene,
                style: GraphicsStyle::Original,
                preserve_on_failure: false
            }
        ));
        assert!(cache.changed(&scene, 0));
    }
}

#[cfg(all(test, framework_regression))]
crate::regression!("render");
