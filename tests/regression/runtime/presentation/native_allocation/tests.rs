use super::*;
fn catalog() -> Value {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |path: &str| {
        serde_json::from_str::<Value>(
            &virtual_life_integration::read_to_string(root.join(path)).unwrap(),
        )
        .unwrap()
    };
    let mut manifest = read("assets/manifest.json");
    manifest["_nativeAllocation"] = read("assets/catalog/native-allocation.json");
    manifest
}
fn snapshot() -> Value {
    json!({"revision":4,"turn":1,"pending":{"kind":"allocation","points":1000,"money":4000,"defaults":{"intelligence":250,"morality":250,"charm":250,"stamina":250}},"nativeView":{"kind":"allocation","battles":7,"winPercent":85,"stageTurn":9}})
}
#[test]
fn original_reward_panels_and_all_nine_controls_match_executable_coordinates() {
    let manifest = catalog();
    let c = SceneContent {
        manifest: &manifest,
        maps: &Value::Null,
        rules: &Value::Null,
    };
    let snapshot = snapshot();
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    update(&c, &snapshot, &mut ui, 0);
    let mut frame = SceneFrame::default();
    compose(&mut frame, &c, &snapshot, &ui);
    assert_eq!((frame.sprites[0].x, frame.sprites[0].y), (186, 73));
    assert_eq!(frame.texts[0].text, "7");
    assert!(matches!(frame.texts[0].font, TextFont::Original));
    assert_eq!(frame.texts[0].palette_index, Some(0));
    update(&c, &snapshot, &mut ui, 5001);
    let mut frame = SceneFrame::default();
    compose(&mut frame, &c, &snapshot, &ui);
    assert_eq!((frame.sprites[0].x, frame.sprites[0].y), (167, 74));
    assert_eq!(frame.controls.len(), 10);
    assert_eq!(
        frame
            .controls
            .iter()
            .find(|c| c.id == "allocation-auto")
            .unwrap()
            .bounds,
        Rect::new(212, 300, 82, 26)
    );
    assert_eq!(
        frame
            .controls
            .iter()
            .find(|c| c.id == "allocation-intelligence-1")
            .unwrap()
            .bounds,
        Rect::new(238, 136, 21, 21)
    );
    assert_eq!(
        frame
            .controls
            .iter()
            .find(|c| c.id == "allocation-stamina--1")
            .unwrap()
            .bounds,
        Rect::new(358, 250, 21, 21)
    );
    assert!(
        !frame
            .controls
            .iter()
            .find(|c| c.id == "allocation-confirm")
            .unwrap()
            .enabled
    );
    for control in &frame.controls {
        assert!(
            control.bounds.x >= 0
                && control.bounds.y >= 0
                && control.bounds.x + control.bounds.width as i32 <= 640
                && control.bounds.y + control.bounds.height as i32 <= 480
        );
    }
}
#[test]
fn allocation_confirmation_keeps_both_clocks_and_resources_and_recreates_them_for_the_next_panel() {
    let manifest = catalog();
    let c = SceneContent {
        manifest: &manifest,
        maps: &Value::Null,
        rules: &Value::Null,
    };
    let snapshot = snapshot();
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    update(&c, &snapshot, &mut ui, 0);
    for phase in ["preview", "allocate"] {
        ui.profile["_allocation"]["phase"] = json!(phase);
        if phase == "allocate" {
            ui.allocations = snapshot["pending"]["defaults"].clone();
        }
        // A long first display delta still decodes frame zero. The native
        // player starts its next deadline at this first visible call.
        super::super::clocks::update_animations(&c, &snapshot, &mut ui, 500);
        for index in 0..2 {
            assert_eq!(
                ui.runtime.animations[&format!("allocation-confirm-{phase}-{index}")].frame,
                0
            );
        }
        for (step, hovered) in [false, true, false, true].into_iter().enumerate() {
            ui.hover = hovered.then(|| "allocation-confirm".into());
            super::super::clocks::update_animations(&c, &snapshot, &mut ui, 115);
            let mut frame = SceneFrame::default();
            compose(&mut frame, &c, &snapshot, &ui);
            for (index, resource) in ["install/ani/oka6.flc", "install/ani/okb6.flc"]
                .into_iter()
                .enumerate()
            {
                assert_eq!(
                    frame
                        .required_resources
                        .iter()
                        .filter(|id| id.as_str() == resource)
                        .count(),
                    1
                );
                let id = format!("allocation-confirm-{phase}-{index}");
                let clock = &ui.runtime.animations[&id];
                assert_eq!(clock.resource, resource);
                assert_eq!(clock.frame, step as u32 + 1);
                let sprite = frame.sprites.iter().find(|sprite| sprite.id == id).unwrap();
                assert_eq!(sprite.x >= 0, index == usize::from(hovered));
                assert_eq!(sprite.playback.as_ref().unwrap().interval_ms, 114);
            }
        }
    }
    assert!(
        !ui.runtime
            .animations
            .keys()
            .any(|id| id.starts_with("allocation-confirm-preview-"))
    );
}
#[test]
fn preview_pause_and_held_arrows_keep_native_frame_semantics() {
    let manifest = catalog();
    let c = SceneContent {
        manifest: &manifest,
        maps: &Value::Null,
        rules: &Value::Null,
    };
    let snapshot = snapshot();
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    update(&c, &snapshot, &mut ui, 2345);
    ui.screen = Screen::Saves;
    update(&c, &snapshot, &mut ui, 60000);
    assert_eq!(ui.profile["_allocation"]["elapsed"], 2345);
    ui = serde_json::from_value(serde_json::to_value(ui).unwrap()).unwrap();
    ui.screen = Screen::Game;
    update(&c, &snapshot, &mut ui, 2656);
    assert_eq!(ui.profile["_allocation"]["phase"], "allocate");
    ui.pressed = Some("allocation-intelligence-1".into());
    update(&c, &snapshot, &mut ui, 16);
    update(&c, &snapshot, &mut ui, 16);
    assert_eq!(ui.allocations["intelligence"], 2);
}

#[test]
fn confirming_the_preview_opens_an_empty_allocation_before_any_commit() {
    let snapshot = snapshot();
    let mut ui = PresentationState {
        screen: Screen::Game,
        allocations: snapshot["pending"]["defaults"].clone(),
        ..Default::default()
    };
    assert!(!confirm_allocation(&snapshot, &mut ui));
    assert_eq!(ui.profile["_allocation"]["phase"], "allocate");
    assert_eq!(remaining(&snapshot, &ui), 1000);
    assert!(!confirm_allocation(&snapshot, &mut ui));
    ui.allocations = snapshot["pending"]["defaults"].clone();
    assert!(confirm_allocation(&snapshot, &mut ui));
}
