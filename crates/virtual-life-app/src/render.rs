//! The visual projection is independent from input, audio and domain clocks.
//! Bevy's Local cache avoids allocating a JSON render signature on stable frames.
use crate::{pixels::*, runtime::CurrentScene, scene::*};
use bevy::prelude::*;

#[derive(Clone, PartialEq)]
struct VideoPixels {
    resource: String,
    bounds: crate::scene::Rect,
    scanlines: bool,
}
impl VideoPixels {
    fn matches(&self, video: &SceneVideo) -> bool {
        self.resource == video.resource_id
            && self.bounds == video.bounds
            && self.scanlines == video.scanlines
    }
}
struct VisualScene {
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
    palette_exit: Option<NativePaletteExit>,
    credits_before_rotation: Option<Vec<SceneText>>,
    transform: Option<FrameTransform>,
}
impl VisualScene {
    fn new(scene: &SceneFrame) -> Self {
        Self {
            sprites: scene.sprites.clone(),
            texts: scene.texts.clone(),
            video: scene.video.as_ref().map(|video| VideoPixels {
                resource: video.resource_id.clone(),
                bounds: video.bounds,
                scanlines: video.scanlines,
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
            palette_exit: scene.palette_exit,
            credits_before_rotation: scene.credits_before_rotation.clone(),
            transform: scene.transform.clone(),
        }
    }
    fn matches(&self, scene: &SceneFrame) -> bool {
        self.sprites == scene.sprites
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
            && self.palette_exit == scene.palette_exit
            && self.credits_before_rotation == scene.credits_before_rotation
            && self.transform == scene.transform
    }
}
#[derive(Default)]
pub struct CanvasRenderCache {
    asset_revision: u64,
    visual: Option<VisualScene>,
    ending_front_cleared: bool,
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
    use crate::presentation::{BEAUTY_PODIUM_END_SUBMISSION, CLEAR_RANK_ENTRY_SUBMISSION, CLEAR_RETURN_SUBMISSION, MONEY_END_SUBMISSION, OPENING_END_SUBMISSION, QUIZ_EXIT_SUBMISSION, QUIZ_SUBMISSION, RANK_END_SUBMISSION, RETURN_MAP_SUBMISSION, RUNNING_PODIUM_END_SUBMISSION};
    use crate::runtime::{
        STATUS_CLEAR_FRONT, STATUS_CURSOR_FRONT, STATUS_HOUSE_MOSAIC, STATUS_INVESTMENT_MOSAIC,
        INVENTORY_CONFIRM_RETURN_FRONT, INVENTORY_DEPARTURE_FRONT, RELATIONSHIP_CLOSE_FRONT,
        RELATIONSHIP_POLL_FRONT, STATUS_SCROLL_FRONT, SaveCompletion,
    };

    let scene = &current.0;
    if let Some(host) = host.as_mut() {
        if host.error.is_some() || !images.failures.is_empty() {
            host.palette_front = None;
        } else if let Some(phase) = host.native_load_front {
            compose_native_load_front(host, phase, scene, &mut pixels, &mut images, &mut cache);
            return;
        } else if host.hidden && (host.exit_dialog_frame.is_some() || host.shell_departure.is_some()) {
            // A pending flip can only be acknowledged when the tab is visible.
            return;
        } else if host.hidden && matches!(
            scene.submission,
            Some(HOUSING_SELECTION_FRONT | INVENTORY_CONFIRM_RETURN_FRONT | INVENTORY_DEPARTURE_FRONT | OPENING_END_SUBMISSION
                | BEAUTY_PODIUM_END_SUBMISSION | RUNNING_PODIUM_END_SUBMISSION | QUIZ_SUBMISSION | QUIZ_EXIT_SUBMISSION
                | RANK_END_SUBMISSION | MONEY_END_SUBMISSION | CLEAR_RETURN_SUBMISSION | RETURN_MAP_SUBMISSION
                | CLEAR_RANK_ENTRY_SUBMISSION
                | crate::presentation::MISSION_PAPER_END | crate::presentation::MISSION_MAP_RETURN
                | crate::presentation::PAYROLL_LANDED_MAP | crate::presentation::PAYROLL_PASSED_MAP
                | crate::runtime::MISSION_MAP_POLL
                | STATUS_CLEAR_FRONT | STATUS_CURSOR_FRONT | STATUS_SCROLL_FRONT
                | STATUS_INVESTMENT_MOSAIC | STATUS_HOUSE_MOSAIC | crate::runtime::MAIN_OPTIONS_FLIP
                | N1_DIALOGUE_FIRST_FRONT | N1_DIALOGUE_CONFIRM_FRONT | N1_CHOICE_FIRST_FRONT
                | crate::presentation::NEW_GAME_MAP_FRONT | crate::presentation::NEW_GAME_GUIDE_END)
        ) {
            return;
        } else if match host.save_completion {
            Some(SaveCompletion::AwaitingFrame) => host.loading || host.hidden,
            Some(_) => true,
            None => false,
        } {
            // Keep the release frame through the asynchronous write and refresh.
            // After the refreshed list is submitted, keep that front during Sleep.
            return;
        } else if host.loading {
            if cache.ending_front_cleared {
                return;
            }
            let entering_end_image = scene.palette_exit == Some(END_IMAGE_PALETTE_EXIT);
            let departing = host.palette_front.take_if(|front| {
                !entering_end_image && front.palette_exit != scene.palette_exit
                    && matches!(front.palette_exit, Some(END_IMAGE_PALETTE_EXIT | REINCARNATION_PALETTE_EXIT | ITEM_SHOP_PALETTE_EXIT
                        | RELATIONSHIP_PALETTE_EXIT | COMPETITION_AWARD_PALETTE_EXIT | COMPETITION_RANK_PALETTE_EXIT))
            });
            if entering_end_image || departing.is_some() {
                // The original clears the front before each caller loads its successor.
                pixels.prior_submissions.clear();
                let black = if let Some(front) = departing {
                    darken_front(&mut pixels, &mut images, &front);
                    cleared_front(&front)
                } else {
                    submit_retained_credits(&mut pixels, &mut images, scene);
                    SceneFrame::default()
                };
                pixels.compose(&black, &mut images);
                cache.visual = None;
                cache.ending_front_cleared = true;
                return;
            }
            if scene.hold_while_loading || host.palette_front.is_some() {
                // Keep the submitted front intact until its successor is ready.
                return;
            }
        }
    }
    let end_image_front_cleared = std::mem::take(&mut cache.ending_front_cleared)
        && scene.palette_exit == Some(END_IMAGE_PALETTE_EXIT);
    let first_map_fps = host.as_ref().filter(|host| {
        host.ui.runtime.reincarnation_map_fps && !host.hidden && !host.loading
            && host.error.is_none() && images.failures.is_empty()
            && scene.key == "Game:::" && host.snapshot["pending"].is_null()
            && !crate::presentation::sequence_active(&host.ui)
    }).map(|host| {
        // 00416C41 counts the first returning map only when it can be drawn.
        let mut sample = host.ui.profile.clone();
        crate::presentation::sample_map_fps(&mut sample);
        let mut frame = scene.clone();
        crate::presentation::paint_map_fps(&mut frame, &sample, crate::presentation::map_fps_visible(&host.ui));
        (frame, sample)
    });
    let scene = first_map_fps.as_ref().map_or(scene, |(frame, _)| frame);
    let blank = SceneFrame::default();
    let (scene, revision) = if scene.blank_while_loading
        && host.as_ref().is_some_and(|host| host.loading && host.error.is_none())
    {
        (&blank, 0)
    } else {
        (scene, images.revision)
    };
    let save_exit_frame = host.as_ref().is_some_and(|host| {
        host.pending_save_exit.as_ref().is_some_and(|pending| !pending.rendered)
    });
    let saved_list_frame = host.as_ref().is_some_and(|host| {
        host.save_completion == Some(SaveCompletion::AwaitingFrame)
    });
    let retained_text_changed = cache.visual.as_ref().is_none_or(|front|
        front.credits_before_rotation != scene.credits_before_rotation
    );
    let submit_prior_frames = !scene.prior_frames.is_empty()
        && (scene.submission == Some(HOUSING_SELECTION_FRONT)
            || cache.visual.as_ref().is_none_or(|front| front.submission != scene.submission));
    // Even a byte-identical held button is submitted once more on release.
    let drew = cache.changed(scene, revision) || save_exit_frame || saved_list_frame || first_map_fps.is_some()
        || matches!(scene.submission, Some(HOUSING_SELECTION_FRONT | STATUS_SCROLL_FRONT | RELATIONSHIP_POLL_FRONT | RELATIONSHIP_CLOSE_FRONT));
    if drew {
        // Dereference ResMut only on a real redraw so the browser can skip
        // presenting the unchanged CPU canvas.
        pixels.prior_submissions.clear();
        if !end_image_front_cleared && retained_text_changed {
            submit_retained_credits(&mut pixels, &mut images, scene);
        }
        if let Some(host) = host.as_mut().filter(|host| !host.loading && host.error.is_none()) {
            let prior = host.palette_front.take();
            if prior.as_ref().and_then(|front| front.palette_exit) != scene.palette_exit {
                prepare_palette_submissions(&mut pixels, &mut images, prior, scene, end_image_front_cleared);
            }
            if submit_prior_frames {
                for prior in &scene.prior_frames {
                    submit_before_next(&mut pixels, &mut images, prior);
                }
            }
            pixels.compose(scene, &mut images);
            if scene.palette_exit.is_some() && images.failures.is_empty() {
                let mut front = scene.clone();
                front.prior_frames.clear();
                host.palette_front = Some(front);
            }
        } else {
            pixels.compose(scene, &mut images);
        }
    }
    if let Some(mut host) = host {
        if save_exit_frame {
            if !images.failures.is_empty() || host.error.is_some() {
                host.pending_save_exit = None;
            } else if !host.loading
                && let Some(pending) = &mut host.pending_save_exit
            {
                let control = if pending.action == crate::scene::UiAction::Back { "save-back" } else { "native-confirm-yes" };
                pending.rendered = scene.controls.iter().any(|entry| entry.id == control);
            }
        }
        if !host.loading && host.error.is_none() && images.failures.is_empty() {
            if let Some((_, sample)) = &first_map_fps {
                for key in ["_fps", "_fpsFrames", "_fpsTime"] {
                    host.ui.profile[key] = sample[key].clone();
                }
                host.ui.runtime.reincarnation_map_fps = false;
            }
            if !host.hidden && host.reincarnation_active()
                && scene.palette_exit == Some(REINCARNATION_PALETTE_EXIT)
            {
                if let Some(cursor) = scene.sprites.iter().find(|sprite| sprite.id == REINCARNATION_CURSOR) {
                    // The 004598BA poll selects frame zero and records the time
                    // for the first complete choice screen.
                    host.ui.runtime.animations.entry(REINCARNATION_CURSOR.into()).or_insert_with(|| AnimationClock {
                        resource: cursor.resource_id.clone(),
                        ..Default::default()
                    });
                }
                if scene.submission == Some(1) && let Some(poll) = &mut host.reincarnation_poll {
                    poll.rendered = true;
                }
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
                    crate::presentation::finish_allocation_submission(scene, &host.snapshot, &mut host.ui);
                }
                crate::presentation::finish_native_panel_submission(&current.0, &host.snapshot, &mut host.ui);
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
    use crate::{runtime::NativeLoadFront, scene::Screen};

    if host.hidden {
        return;
    }
    let next = match phase {
        NativeLoadFront::SlotList if host.return_screen == Screen::Options => Some(NativeLoadFront::ClearSystemMenu),
        NativeLoadFront::SlotList | NativeLoadFront::ClearSystemMenu => Some(NativeLoadFront::Reading),
        NativeLoadFront::ClearMap => Some(NativeLoadFront::AwaitingMap),
        NativeLoadFront::AwaitingMap => Some(NativeLoadFront::AwaitingLight),
        NativeLoadFront::AwaitingLight => None,
        NativeLoadFront::Reading => return,
    };
    if matches!(phase, NativeLoadFront::ClearSystemMenu | NativeLoadFront::ClearMap) {
        // 004031F6 clears the system menu; the loader flips its separate black front.
        let black = SceneFrame::default();
        pixels.prior_submissions.clear();
        pixels.compose(&black, images);
        cache.changed(&black, 0);
    } else {
        if host.loading {
            return;
        }
        // New light/audio assets do not change the already displayed bare map.
        if phase != NativeLoadFront::AwaitingLight
            || !cache.visual.as_ref().is_some_and(|visual| visual.matches(scene))
        {
            // Decode on a separate surface so even an asset decode failure
            // cannot submit a partly drawn map over the black front.
            let mut front = PixelCanvas::default();
            front.compose(scene, images);
            if !images.failures.is_empty() {
                return;
            }
            pixels.prior_submissions.clear();
            pixels.rgba = front.rgba;
            pixels.mosaic_tiles.clear();
            pixels.revision = pixels.revision.wrapping_add(1);
        }
        cache.changed(scene, images.revision);
    }
    host.native_load_front = next;
}

fn prepare_palette_submissions(
    canvas: &mut PixelCanvas,
    images: &mut ImageBank,
    prior: Option<SceneFrame>,
    next: &SceneFrame,
    end_image_front_cleared: bool,
) {
    if let Some(front) = prior {
        darken_front(canvas, images, &front);
        if front.palette_exit.is_some_and(|exit| exit.clears_front) {
            submit_before_next(canvas, images, &cleared_front(&front));
        }
    }
    if next.palette_exit == Some(END_IMAGE_PALETTE_EXIT) {
        // 00452BAA..00452D40 clears the front, installs and darkens the BMP
        // palette, blits the centered image, and restores its palette.
        if !end_image_front_cleared {
            submit_before_next(canvas, images, &cleared_front(next));
        }
        let mut dark_image = next.clone();
        dark_image.palette_ops = vec![NativePaletteOp::Darken];
        submit_before_next(canvas, images, &dark_image);
        canvas.prior_submissions.extend(CanvasSubmission::end_image_palette(images, next, true));
    }
}

fn darken_front(canvas: &mut PixelCanvas, images: &mut ImageBank, front: &SceneFrame) {
    if matches!(front.palette_exit, Some(REINCARNATION_PALETTE_EXIT | COMPETITION_RANK_PALETTE_EXIT)) {
        return;
    }
    if matches!(front.palette_exit, Some(ITEM_SHOP_PALETTE_EXIT | RELATIONSHIP_PALETTE_EXIT | COMPETITION_AWARD_PALETTE_EXIT)) {
        canvas.prior_submissions.push(CanvasSubmission::darken_front(images, front));
        return;
    }
    if front.palette_exit == Some(END_IMAGE_PALETTE_EXIT)
        && let Some(fade) = CanvasSubmission::end_image_palette(images, front, false)
    {
        canvas.prior_submissions.push(fade);
    } else {
        let mut dark = front.clone();
        dark.palette_ops.push(NativePaletteOp::Darken);
        submit_before_next(canvas, images, &dark);
    }
}

fn submit_retained_credits(canvas: &mut PixelCanvas, images: &mut ImageBank, scene: &SceneFrame) {
    if let Some(texts) = &scene.credits_before_rotation {
        submit_before_next(canvas, images, &SceneFrame {
            texts: texts.clone(),
            ..Default::default()
        });
    }
}

fn cleared_front(source: &SceneFrame) -> SceneFrame {
    SceneFrame {
        palette: source.palette.clone(),
        palette_rgba: source.palette_rgba.clone(),
        palette_sections: source.palette_sections.clone(),
        palette_overrides: source.palette_overrides.clone(),
        fills: vec![SceneFill {
            bounds: crate::scene::Rect::new(0, 0, WIDTH, HEIGHT),
            color: [0, 0, 0, 255],
            palette_index: Some(0),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn submit_before_next(canvas: &mut PixelCanvas, images: &mut ImageBank, scene: &SceneFrame) {
    let mut front = PixelCanvas::default();
    front.compose(scene, images);
    canvas.prior_submissions.push(CanvasSubmission::Full(front.rgba));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full(submission: &CanvasSubmission) -> &[u8] {
        let CanvasSubmission::Full(rgba) = submission else {
            panic!("Expected a full canvas submission");
        };
        rgba
    }
    #[test]
    fn visual_projection_ignores_nonpixel_work_and_invalidates_every_visual_input() {
        let mut scene = SceneFrame::default();
        let mut cache = CanvasRenderCache::default();
        assert!(cache.changed(&scene, 0));
        scene.description = "new diagnostic".into();
        scene.sounds.push(SceneSound::default());
        scene.tick = Some(serde_json::json!({"type":"endingTick","elapsedMs":1}));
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
            target: [255, 0, 0], steps: 1,
        }));
        change!(scene.palette_ops[0] = NativePaletteOp::Toward {
            target: [255, 0, 0], steps: 2,
        });
        change!(scene.palette_ops.push(NativePaletteOp::Toward {
            target: [0, 0, 0], steps: 83,
        }));
        change!(scene.palette_ops.reverse());
        change!(scene.fills.push(SceneFill::default()));
        change!(scene.color_scale = Some(([0, 255], [0.5; 3])));
        change!(scene.summary = Some(SceneSummary::default()));
        change!(
            scene.transform = Some(FrameTransform {
                source: crate::scene::Rect::new(8, 6, 624, 468),
                destination: crate::scene::Rect::new(0, 0, 640, 480),
                direct_draw_sampling: true,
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
        scene.video.as_mut().unwrap().scanlines = true;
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
    fn end_image_clears_before_loading_in_both_directions() {
        use crate::runtime::GameHost;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<GameHost>()
            .init_resource::<CurrentScene>()
            .init_resource::<PixelCanvas>()
            .init_resource::<ImageBank>()
            .add_systems(Update, compose_pixels);
        app.world_mut().resource_mut::<GameHost>().loading = false;
        app.world_mut().resource_mut::<CurrentScene>().0.fills.push(SceneFill {
            bounds: crate::scene::Rect::new(0, 0, 2, 1),
            color: [143, 143, 143, 255],
            ..Default::default()
        });
        app.update();
        assert_eq!(&app.world().resource::<PixelCanvas>().rgba[..4], &[143, 143, 143, 255]);

        let mut palette = vec![0; 1024];
        palette[4..8].copy_from_slice(&[255, 255, 255, 255]);
        app.world_mut().resource_mut::<CurrentScene>().0 = SceneFrame {
            palette_exit: Some(END_IMAGE_PALETTE_EXIT),
            palette_rgba: Some(palette),
            palette_ops: vec![NativePaletteOp::Darken, NativePaletteOp::Restore],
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
        assert!(pixels.rgba.chunks_exact(4).all(|pixel| pixel == [0, 0, 0, 255]));
        assert!(pixels.prior_submissions.is_empty());
        let revision = pixels.revision;
        app.update();
        assert_eq!(app.world().resource::<PixelCanvas>().revision, revision);

        app.world_mut().resource_mut::<GameHost>().loading = false;
        app.update();
        let pixels = app.world().resource::<PixelCanvas>();
        assert_eq!(pixels.prior_submissions.len(), 1);
        assert_eq!(&full(&pixels.prior_submissions[0])[..4], &[6, 6, 6, 255]);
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
        assert_eq!(pixels.prior_submissions.len(), 1);
        assert_eq!(&full(&pixels.prior_submissions[0])[..4], &[6, 6, 6, 255]);
        assert!(pixels.rgba.chunks_exact(4).all(|pixel| pixel == [0, 0, 0, 255]));
        let revision = pixels.revision;
        app.update();
        assert_eq!(app.world().resource::<PixelCanvas>().revision, revision);

        app.world_mut().resource_mut::<GameHost>().loading = false;
        app.update();
        let pixels = app.world().resource::<PixelCanvas>();
        assert!(pixels.prior_submissions.is_empty());
        assert_eq!(&pixels.rgba[..4], &[29, 44, 78, 255]);
    }

    #[test]
    fn exit_recolors_the_last_submitted_front_before_the_index_zero_clear() {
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
            palette_exit: Some(NativePaletteExit { call: 0x00445355, clears_front: true }),
            fills: vec![SceneFill {
                bounds: crate::scene::Rect::new(0, 0, 2, 1),
                palette_index: Some(1),
                ..Default::default()
            }],
            palette_ops: vec![NativePaletteOp::Toward { target: [255, 0, 0], steps: 83 }],
            ..Default::default()
        };
        app.update();
        assert_eq!(&app.world().resource::<PixelCanvas>().rgba[..4], &[255, 5, 6, 255]);

        app.world_mut().resource_mut::<GameHost>().loading = true;
        app.world_mut().resource_mut::<CurrentScene>().0 = SceneFrame::default();
        app.update();
        assert_eq!(app.world().resource::<PixelCanvas>().revision, 1);

        app.world_mut().resource_mut::<GameHost>().loading = false;
        app.update();
        let pixels = app.world().resource::<PixelCanvas>();
        assert_eq!(pixels.prior_submissions.len(), 2);
        assert_eq!(&full(&pixels.prior_submissions[0])[..4], &[6, 0, 0, 255]);
        assert!(full(&pixels.prior_submissions[1]).chunks_exact(4).all(|pixel| pixel == [25, 40, 50, 255]));
        assert_eq!(&pixels.rgba[..4], &[0, 0, 0, 255]);
        app.update();
        assert_eq!(app.world().resource::<PixelCanvas>().revision, 2);
    }
}
