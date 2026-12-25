use super::*;

#[test]
fn original_volume_travel_press_controls_and_system_cursor_are_preserved() {
    let rules: Value = serde_json::from_str(include_str!(
        "../../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    let c = SceneContent {
        manifest: &Value::Null,
        maps: &Value::Null,
        rules: &rules,
    };
    let mut ui = PresentationState {
        screen: Screen::Options,
        pointer: (310, 226),
        ..Default::default()
    };
    ui.profile["_optionsPage"] = json!("volume");
    for (volume, expected_x) in [(0, 233), (50, 305), (100, 378)] {
        ui.volume = volume;
        let mut frame = SceneFrame::default();
        options(&mut frame, &c, &ui);
        let thumb = frame
            .sprites
            .iter()
            .find(|sprite| sprite.id == "volume-thumb")
            .unwrap();
        assert_eq!(thumb.x, expected_x);
        assert_eq!(thumb.y, 218);
        let segments: Vec<_> = frame
            .controls
            .iter()
            .filter(|control| control.id.starts_with("volume-"))
            .collect();
        assert_eq!(segments.len(), 155);
        for (pixel, expected_value) in [(0, 0), (72, 49), (144, 99), (145, 100), (154, 100)] {
            let segment = segments[pixel];
            assert_eq!(segment.bounds, Rect::new(233 + pixel as i32, 219, 1, 23));
            assert_eq!(
                segment.action,
                Action::Ui(UiAction::SetVolumeAt {
                    level: expected_value,
                    pixel: (pixel as i32).min(145)
                })
            );
            assert_eq!(segment.on_press, Some(segment.action.clone()));
        }
        let cursor = frame
            .sprites
            .iter()
            .find(|sprite| sprite.id == "options-cursor")
            .unwrap();
        assert_eq!(cursor.resource_id, "install/bmp/mpm06e01.bmp");
        assert_eq!(
            (cursor.x, cursor.y, cursor.width, cursor.height),
            (310, 226, Some(24), Some(24))
        );
        assert_eq!(cursor.frame_count, Some(2));
        assert_eq!(cursor.transparent, Transparency::Index(1));
        assert_eq!(cursor.playback.as_ref().unwrap().interval_ms, 250);
        assert!(
            frame
                .requests
                .iter()
                .any(|request| matches!(request, SceneRequest::CursorHidden(true)))
        );
    }
    // 0045A6D0 stores raw X; 0045A6A0 derives a truncated percentage for
    // the mixer without rounding the visible thumb back to that percentage.
    ui.volume = 75;
    ui.runtime.volume_thumb_pixel = Some(110);
    let mut frame = SceneFrame::default();
    options(&mut frame, &c, &ui);
    assert_eq!(
        frame
            .sprites
            .iter()
            .find(|sprite| sprite.id == "volume-thumb")
            .unwrap()
            .x,
        343
    );
    ui.pointer = (-1000, -1000);
    for page in ["menu", "volume", "exit"] {
        ui.profile["_optionsPage"] = json!(page);
        let mut frame = SceneFrame::default();
        options(&mut frame, &c, &ui);
        assert!(
            frame
                .required_resources
                .contains(&"install/bmp/mpm06e01.bmp".into())
        );
        let cursor = frame
            .sprites
            .iter()
            .find(|sprite| sprite.id == "options-cursor")
            .unwrap();
        assert_eq!((cursor.x, cursor.y), (-1000, -1000));
    }
    ui.profile["_optionsPage"] = json!("exit");
    let mut frame = SceneFrame::default();
    options(&mut frame, &c, &ui);
    assert!(
        frame
            .controls
            .iter()
            .find(|control| control.id == "exit-yes")
            .unwrap()
            .keys
            .contains(&"KeyY".into())
    );
    assert!(
        frame
            .controls
            .iter()
            .find(|control| control.id == "exit-no")
            .unwrap()
            .keys
            .contains(&"KeyN".into())
    );
}
