use super::*;

#[test]
fn overview_marker_waits_for_first_draw_and_reads_legacy_border_fields() {
    let c = SceneContent {
        manifest: &Value::Null,
        maps: &Value::Null,
        rules: &Value::Null,
    };
    let mut ui = PresentationState {
        screen: Screen::MapOverview,
        ..Default::default()
    };
    crate::presentation::reset_overview_clock(&mut ui);
    for (elapsed, frame) in [(5000, 0), (0, 0), (100, 0), (1, 1), (0, 1), (5000, 2)] {
        update_presentation(&c, &Value::Null, &mut ui, elapsed);
        assert_eq!(ui.runtime.overview_frame, frame);
        crate::presentation::finish_overview_submission(&mut ui);
        let mut restored: PresentationState = serde_json::from_value(json!(&ui)).unwrap();
        update_presentation(&c, &Value::Null, &mut restored, 1);
        let mut uninterrupted = ui.clone();
        update_presentation(&c, &Value::Null, &mut uninterrupted, 1);
        assert_eq!(
            json!(restored),
            json!(uninterrupted),
            "the marker clock survives a presentation round trip"
        );
    }
    ui.screen = Screen::Game;
    update_presentation(&c, &Value::Null, &mut ui, 1);
    ui.screen = Screen::MapOverview;
    crate::presentation::reset_overview_clock(&mut ui);
    update_presentation(&c, &Value::Null, &mut ui, 1000);
    assert_eq!(ui.runtime.overview_frame, 0);
    let mut legacy = json!(&ui);
    legacy["runtime"]
        .as_object_mut()
        .unwrap()
        .remove("overview_first");
    legacy["runtime"]["overview_color"] = json!(4);
    legacy["runtime"]["overview_pending_color"] = json!(0);
    assert!(serde_json::from_value::<PresentationState>(legacy).is_ok());
}

#[test]
fn native_options_back_decodes_zero_on_first_visible_call_then_waits_one_interval() {
    let c = SceneContent {
        manifest: &Value::Null,
        maps: &Value::Null,
        rules: &Value::Null,
    };
    for screen in [Screen::Options, Screen::Saves, Screen::MainOptions] {
        let mut ui = PresentationState {
            screen,
            ..Default::default()
        };
        update_presentation(&c, &Value::Null, &mut ui, 500);
        assert_eq!(ui.runtime.options_frames, [0, 0]);
        assert!(!ui.runtime.options_first);
        update_presentation(&c, &Value::Null, &mut ui, 114);
        assert_eq!(ui.runtime.options_frames, [0, 0]);
        update_presentation(&c, &Value::Null, &mut ui, 1);
        assert_eq!(ui.runtime.options_frames, [1, 1]);
        update_presentation(&c, &Value::Null, &mut ui, 500);
        assert_eq!(
            ui.runtime.options_frames,
            [2, 2],
            "a delayed frame still advances only once"
        );
    }
}

#[test]
fn previous_snapshot_preserves_nested_signed_zero_without_a_sequence_change() {
    let c = SceneContent {
        manifest: &Value::Null,
        maps: &Value::Null,
        rules: &Value::Null,
    };
    let mut ui = PresentationState::default();
    let mut snapshot = json!({
        "lastSeq":7,"revision":3,
        "pending":{"state":{"values":[{"value":0.0}]}}
    });
    update_presentation(&c, &snapshot, &mut ui, 16);
    snapshot["pending"]["state"]["values"][0]["value"] = json!(-0.0);
    assert_eq!(ui.runtime.previous_snapshot, snapshot);
    assert_ne!(
        ui.runtime.previous_snapshot.to_string(),
        snapshot.to_string()
    );
    update_presentation(&c, &snapshot, &mut ui, 16);
    assert_eq!(
        serde_json::to_vec(&ui.runtime.previous_snapshot).unwrap(),
        serde_json::to_vec(&snapshot).unwrap()
    );
    assert_eq!(ui.runtime.previous_snapshot["lastSeq"], 7);
    assert_eq!(ui.runtime.previous_snapshot["revision"], 3);
}

#[test]
fn map_animation_continues_during_dice_and_uses_the_walk_viewport() {
    use super::super::update_presentation;
    let manifest = json!({"resources":{"cd/data/map/test/art.flc":{"sha256":"a"}},"objects":[{"sha256":"a","media":{"frames":5,"width":20,"height":20,"speedRaw":100}}]});
    let maps = json!({"maps":[{"id":"test","sourceResource":"cd/data/map/test/test.mmi","chips":[{"row":0,"column":0}],"chipOrigin":{"x":320,"y":245},"chipSize":{"width":0,"height":0},"legacySections":{"Spirit_0":{"File":"art.flc","Pos":{"signed":[10,10]},"Speed":{"signed":[10]},"Repeat":{"signed":[1]}}}}]});
    let c = SceneContent {
        manifest: &manifest,
        maps: &maps,
        rules: &Value::Null,
    };
    let snapshot = json!({"mapId":"test","tileId":0,"phase":"playing","pending":null,"mapDecorations":{"loadSerial":1,"delaysMs":[5000]},
        "spirits":{"active":0,"positions":[{"row":0,"column":0}]}});
    let original = snapshot.clone();
    let cannon_frame = |ui: &PresentationState| {
        let mut frame = crate::scene::SceneFrame::default();
        super::super::map::compose(&mut frame, &c, &snapshot, ui);
        frame
            .sprites
            .iter()
            .find(|sprite| sprite.id == "dice-cannon")
            .map(|sprite| sprite.frame)
    };
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    update_presentation(&c, &snapshot, &mut ui, 16);
    update_presentation(&c, &snapshot, &mut ui, 101);
    assert_eq!(ui.runtime.map.decorations[0].displayed_frame, 1);
    assert_eq!(ui.runtime.map.spirit_frame(0, 0), 1);
    assert_eq!(cannon_frame(&ui), Some(0));
    ui.runtime.map.cannon_frame = 6;
    ui.runtime.map.cannon_animating = true;

    ui.runtime.motion = Some(MotionSequence {
        snapshot: snapshot.clone(),
        frames: vec![
            MotionPose {
                die: Some(("install/ani/pm06a17.flc".into(), 0)),
                ..Default::default()
            },
            MotionPose {
                actor_position: Some((2000, 2000)),
                walking: true,
                ..Default::default()
            },
            MotionPose {
                actor_position: Some((320, 245)),
                walking: true,
                ..Default::default()
            },
        ],
        next_pending: true,
        ..Default::default()
    });
    update_presentation(&c, &snapshot, &mut ui, 101);
    assert_eq!(ui.runtime.map.decorations[0].displayed_frame, 2);
    assert_eq!(ui.runtime.map.spirit_frame(0, 0), 2);
    assert_eq!(cannon_frame(&ui), None);
    update_presentation(&c, &snapshot, &mut ui, 101);
    assert_eq!(ui.runtime.map.decorations[0].displayed_frame, 2);
    assert_eq!(ui.runtime.map.spirit_frame(0, 0), 3);
    assert_eq!(cannon_frame(&ui), Some(6));
    update_presentation(&c, &snapshot, &mut ui, 101);
    assert_eq!(ui.runtime.map.decorations[0].displayed_frame, 3);
    assert_eq!(ui.runtime.map.spirit_frame(0, 0), 4);
    assert_eq!(super::super::motion(&ui).unwrap().snapshot, original);
    update_presentation(&c, &snapshot, &mut ui, 101);
    assert!(!super::super::motion_active(&ui));
    assert_eq!(cannon_frame(&ui), Some(0));
    assert_eq!(ui.runtime.map.decorations[0].displayed_frame, 4);
    assert_eq!(ui.runtime.map.spirit_frame(0, 0), 5);
    assert_eq!(snapshot, original);
    assert_eq!(ui.runtime.previous_snapshot, original);
}
