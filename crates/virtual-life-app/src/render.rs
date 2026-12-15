//! The visual projection is independent from input, audio and domain clocks.
//! Bevy's Local cache avoids allocating a JSON render signature on stable frames.
use crate::{pixels::*, runtime::CurrentScene, scene::*};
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
pub fn compose_pixels(
    current: Res<CurrentScene>,
    mut pixels: ResMut<PixelCanvas>,
    mut images: ResMut<ImageBank>,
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
    if let Some(host) = host.as_mut() {
        if host.error.is_some() || !images.failures.is_empty() {
            cache.hold_on_exit = false;
        } else if let Some(phase) = host.native_load_front {
            compose_native_load_front(host, phase, scene, &mut pixels, &mut images, &mut cache);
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
    if drew || style != pixels.style {
        pixels.style = style;
        // Retain the submitted layer list while the visual projection is stable.
        pixels.compose(scene, &mut images);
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

fn compose_native_load_front(
    host: &mut crate::runtime::GameHost,
    phase: crate::runtime::NativeLoadFront,
    scene: &SceneFrame,
    pixels: &mut PixelCanvas,
    images: &mut ImageBank,
    cache: &mut CanvasRenderCache,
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
        // Decode on a separate surface so a failure keeps the previous canvas.
        let mut front = PixelCanvas::default();
        front.style = host.ui.graphics_style;
        front.compose(scene, images);
        if !images.failures.is_empty() {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            pixels.rgba = front.rgba;
        }
        pixels.style = front.style;
        pixels.frame = front.frame;
        pixels.revision = pixels.revision.wrapping_add(1);
    }
    cache.changed(scene, images.revision);
    cache.hold_on_exit = scene.hold_on_exit;
    host.native_load_front = next;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visual_projection_ignores_nonpixel_work_and_invalidates_every_visual_input() {
        let mut scene = SceneFrame::default();
        let mut cache = CanvasRenderCache::default();
        assert!(cache.changed(&scene, 0));
        scene.description = "new diagnostic".into();
        scene.sounds.push(SceneSound::default());
        scene.tick = Some(serde_json::json!({"type":"endingTick","elapsedMs":1}));
        scene.hold_on_exit = true;
        assert!(!cache.changed(&scene, 0));
        macro_rules! change {
            ($edit:expr) => {{
                $edit;
                assert!(cache.changed(&scene, 0));
                assert!(!cache.changed(&scene, 0));
            }};
        }
        change!(scene.sprites.push(SceneSprite::default()));
        change!(scene.sprites[0].index_map.push([2, 7]));
        change!(scene.texts.push(SceneText::default()));
        change!(scene.texts[0].color[0] = 42);
        change!(scene.offset.0 = 1);
        change!(scene.submission = Some(1));
        change!(scene.palette = Some("palette".into()));
        change!(scene.palette_sections.push(("other".into(), 1, 8)));
        change!(scene.palette_rgba = Some(vec![128; 1024]));
        change!(scene.palette_overrides.push(PaletteOverride::default()));
        change!(scene.palette_ops.push(NativePaletteOp::Toward {
            target: [255, 0, 0],
            steps: 1,
        }));
        change!(
            scene.palette_ops[0] = NativePaletteOp::Toward {
                target: [255, 0, 0],
                steps: 2,
            }
        );
        change!(scene.palette_ops.push(NativePaletteOp::Toward {
            target: [0, 0, 0],
            steps: 83,
        }));
        change!(scene.palette_ops.reverse());
        change!(scene.fills.push(SceneFill::default()));
        change!(scene.color_scale = Some(([0, 255], [0.5; 3])));
        change!(scene.summary = Some(SceneSummary::default()));
        change!(
            scene.transform = Some(FrameTransform {
                source: crate::scene::Rect::new(8, 6, 624, 468),
                destination: crate::scene::Rect::new(0, 0, 640, 480),
            })
        );
        assert!(cache.changed(&scene, 1));
    }
    #[test]
    fn video_uses_decoded_asset_arrival_not_the_clock_between_frames() {
        let mut scene = SceneFrame {
            video: Some(SceneVideo {
                resource_id: "film".into(),
                fps: 24,
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut cache = CanvasRenderCache::default();
        assert!(cache.changed(&scene, 1));
        scene.video.as_mut().unwrap().time_ms = 16;
        assert!(!cache.changed(&scene, 1));
        assert!(cache.changed(&scene, 2));
        scene.video.as_mut().unwrap().bounds.x = 1;
        assert!(cache.changed(&scene, 2));
        scene.video.as_mut().unwrap().resource_id = "outro".into();
        assert!(cache.changed(&scene, 2));
    }
    #[test]
    fn a_static_frame_does_not_mark_the_bevy_canvas_as_changed() {
        #[derive(Resource, Default)]
        struct Changes(Vec<bool>);
        fn observe(canvas: Res<PixelCanvas>, mut changes: ResMut<Changes>) {
            changes.0.push(canvas.is_changed());
        }
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<CurrentScene>()
            .init_resource::<PixelCanvas>()
            .init_resource::<ImageBank>()
            .init_resource::<Changes>()
            .add_systems(Update, (compose_pixels, observe).chain());
        app.update();
        app.update();
        app.update();
        assert_eq!(app.world().resource::<Changes>().0, [true, false, false]);
        assert_eq!(app.world().resource::<PixelCanvas>().revision, 1);
    }

    #[test]
    fn frame_can_keep_the_submitted_canvas_until_its_layers_are_ready() {
        use crate::runtime::GameHost;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<GameHost>()
            .init_resource::<CurrentScene>()
            .init_resource::<PixelCanvas>()
            .init_resource::<ImageBank>()
            .add_systems(Update, compose_pixels);
        app.world_mut().resource_mut::<GameHost>().loading = false;
        app.update();

        app.world_mut().resource_mut::<CurrentScene>().0 = SceneFrame {
            hold_while_loading: true,
            fills: vec![SceneFill {
                bounds: crate::scene::Rect::new(0, 0, 1, 1),
                color: [25, 40, 50, 255],
                ..Default::default()
            }],
            ..Default::default()
        };
        app.world_mut().resource_mut::<GameHost>().loading = true;
        app.update();
        let pixels = app.world().resource::<PixelCanvas>();
        assert_eq!(pixels.revision, 1);
        assert_eq!(&pixels.rgba[..4], &[0, 0, 0, 255]);

        app.world_mut().resource_mut::<GameHost>().loading = false;
        app.update();
        let pixels = app.world().resource::<PixelCanvas>();
        assert_eq!(pixels.revision, 2);
        assert_eq!(&pixels.rgba[..4], &[25, 40, 50, 255]);
    }

    #[test]
    fn end_image_retains_complete_pixels_during_both_loads() {
        use crate::runtime::GameHost;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<GameHost>()
            .init_resource::<CurrentScene>()
            .init_resource::<PixelCanvas>()
            .init_resource::<ImageBank>()
            .add_systems(Update, compose_pixels);
        app.world_mut().resource_mut::<GameHost>().loading = false;
        app.world_mut()
            .resource_mut::<CurrentScene>()
            .0
            .fills
            .push(SceneFill {
                bounds: crate::scene::Rect::new(0, 0, 2, 1),
                color: [143, 143, 143, 255],
                ..Default::default()
            });
        app.update();
        assert_eq!(
            &app.world().resource::<PixelCanvas>().rgba[..4],
            &[143, 143, 143, 255]
        );

        let mut palette = vec![0; 1024];
        palette[..8].copy_from_slice(&[20, 30, 40, 255, 255, 255, 255, 255]);
        app.world_mut().resource_mut::<CurrentScene>().0 = SceneFrame {
            hold_while_loading: true,
            hold_on_exit: true,
            palette_rgba: Some(palette),
            fills: vec![SceneFill {
                bounds: crate::scene::Rect::new(0, 0, 1, 1),
                palette_index: Some(1),
                ..Default::default()
            }],
            ..Default::default()
        };
        app.world_mut().resource_mut::<GameHost>().loading = true;
        app.update();
        let pixels = app.world().resource::<PixelCanvas>();
        assert_eq!(&pixels.rgba[..4], &[143, 143, 143, 255]);
        assert_eq!(pixels.revision, 1);
        let revision = pixels.revision;
        app.update();
        assert_eq!(app.world().resource::<PixelCanvas>().revision, revision);

        app.world_mut().resource_mut::<GameHost>().loading = false;
        app.update();
        let pixels = app.world().resource::<PixelCanvas>();
        assert_eq!(&pixels.rgba[..4], &[255, 255, 255, 255]);

        app.world_mut().resource_mut::<GameHost>().loading = true;
        app.world_mut().resource_mut::<CurrentScene>().0 = SceneFrame {
            fills: vec![SceneFill {
                bounds: crate::scene::Rect::new(0, 0, 1, 1),
                color: [29, 44, 78, 255],
                ..Default::default()
            }],
            ..Default::default()
        };
        app.update();
        let pixels = app.world().resource::<PixelCanvas>();
        assert_eq!(&pixels.rgba[..4], &[255, 255, 255, 255]);
        assert_eq!(pixels.revision, 2);
        let revision = pixels.revision;
        app.update();
        assert_eq!(app.world().resource::<PixelCanvas>().revision, revision);

        app.world_mut().resource_mut::<GameHost>().loading = false;
        app.update();
        let pixels = app.world().resource::<PixelCanvas>();
        assert_eq!(&pixels.rgba[..4], &[29, 44, 78, 255]);
    }

    #[test]
    fn exit_holds_the_last_submitted_front_while_loading_then_draws_the_next_scene() {
        use crate::runtime::GameHost;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<GameHost>()
            .init_resource::<CurrentScene>()
            .init_resource::<PixelCanvas>()
            .init_resource::<ImageBank>()
            .add_systems(Update, compose_pixels);
        app.world_mut().resource_mut::<GameHost>().loading = false;
        let mut palette = vec![0; 1024];
        palette[..8].copy_from_slice(&[25, 40, 50, 255, 252, 254, 255, 255]);
        app.world_mut().resource_mut::<CurrentScene>().0 = SceneFrame {
            palette_rgba: Some(palette),
            hold_on_exit: true,
            fills: vec![SceneFill {
                bounds: crate::scene::Rect::new(0, 0, 2, 1),
                palette_index: Some(1),
                ..Default::default()
            }],
            palette_ops: vec![NativePaletteOp::Toward {
                target: [255, 0, 0],
                steps: 83,
            }],
            ..Default::default()
        };
        app.update();
        assert_eq!(
            &app.world().resource::<PixelCanvas>().rgba[..4],
            &[255, 5, 6, 255]
        );

        app.world_mut().resource_mut::<GameHost>().loading = true;
        app.world_mut().resource_mut::<CurrentScene>().0 = SceneFrame::default();
        app.update();
        assert_eq!(app.world().resource::<PixelCanvas>().revision, 1);

        app.world_mut().resource_mut::<GameHost>().loading = false;
        app.update();
        let pixels = app.world().resource::<PixelCanvas>();
        assert_eq!(&pixels.rgba[..4], &[0, 0, 0, 255]);
        app.update();
        assert_eq!(app.world().resource::<PixelCanvas>().revision, 2);
    }
}
