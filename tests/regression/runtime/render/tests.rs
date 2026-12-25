use super::*;
use virtual_life_2d::pixels::{ImageBank, PixelCanvas};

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
        .init_resource::<ImageBank>()
        .init_resource::<PixelCanvas>()
        .init_resource::<AssetStore>()
        .init_resource::<Changes>()
        .add_systems(Update, (submit_frame::<PixelCanvas>, observe).chain());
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
        .init_resource::<ImageBank>()
        .init_resource::<PixelCanvas>()
        .init_resource::<AssetStore>()
        .add_systems(Update, submit_frame::<PixelCanvas>);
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
        .init_resource::<ImageBank>()
        .init_resource::<PixelCanvas>()
        .init_resource::<AssetStore>()
        .add_systems(Update, submit_frame::<PixelCanvas>);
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
        .init_resource::<ImageBank>()
        .init_resource::<PixelCanvas>()
        .init_resource::<AssetStore>()
        .add_systems(Update, submit_frame::<PixelCanvas>);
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
