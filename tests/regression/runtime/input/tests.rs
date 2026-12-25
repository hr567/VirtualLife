use super::*;
use crate::scene::{NativeSaveMode, PresentationState, SceneContent, Screen};
#[test]
fn n1_choice_applies_cyclic_keys_and_clamped_mouse_motion_in_original_order() {
    assert_eq!(n1_choice_step(0, 3, Some("ArrowUp"), 0), 2);
    assert_eq!(n1_choice_step(2, 3, Some("ArrowDown"), 0), 0);
    assert_eq!(n1_choice_step(0, 3, None, -300), 0);
    assert_eq!(n1_choice_step(2, 3, None, 300), 2);
    assert_eq!(n1_choice_step(0, 3, None, 300), 1);
    assert_eq!(n1_choice_step(2, 3, Some("ArrowDown"), -1), 0);
    assert_eq!(n1_choice_step(0, 3, Some("ArrowUp"), 1), 2);
    assert_eq!(n1_choice_step(1, 3, Some("ArrowUp"), -1), 2);
    assert_eq!(n1_choice_step(2, 3, Some("ArrowDown"), 1), 1);
}

#[test]
fn relationship_last_key_event_overrides_earlier_answers_without_sticking_released_keys() {
    let sample = |key: &str, down| KeySample {
        key: key.into(),
        down,
        repeat: false,
    };
    for last in [
        sample("KeyB", true),
        sample("KeyA", false),
        sample("KeyZ", true),
        sample("ArrowDown", true),
    ] {
        let mut inputs = ActiveInputs::default();
        let old_key = Source::Key("KeyC".into());
        assert!(inputs.begin(old_key.clone(), control("held-c"), ""));
        assert!(inputs.begin(Source::Mouse, control("held-mouse"), ""));
        inputs.last_mouse_release = Some(777);
        let selected = last_native_key_sample(
            &mut inputs,
            [sample("KeyC", false), sample("KeyA", true), last.clone()],
        );
        assert_eq!(selected, Some(last));
        assert!(
            inputs.begin(old_key, control("new-c"), ""),
            "an overwritten key-up must still unlock its next press"
        );
        assert!(
            !inputs.captures.contains_key(&Source::Key("KeyA".into())),
            "an overwritten key-down must not capture a control"
        );
        assert!(inputs.captures.contains_key(&Source::Mouse));
        assert_eq!(
            inputs.last_mouse_release,
            Some(777),
            "keyboard sampling must preserve pointer click timing"
        );
    }
}
fn control(id: &str) -> SceneControl {
    SceneControl {
        id: id.into(),
        label: id.into(),
        bounds: Rect::new(0, 0, 640, 480),
        action: Action::Game(
            json!({"type":"minigameAction","action":"input","left":false,"right":false,"fire":false}),
        ),
        enabled: true,
        hover_when_disabled: false,
        z: 0,
        keys: vec![],
        on_press: None,
        on_release: None,
        on_hover: None,
        on_leave: None,
        native_mouse: true,
        native_held: false,
        touch_only: false,
        double_click_bounds: None,
        on_double_click: None,
        native_scroll: None,
    }
}
fn shell_scene(ui: &PresentationState) -> SceneFrame {
    let rules: Value = serde_json::from_str(include_str!(
        "../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    let content = SceneContent {
        manifest: &Value::Null,
        maps: &Value::Null,
        rules: &rules,
    };
    crate::presentation::compose(&content, &Value::Null, ui)
}
#[test]
fn dice_release_captures_the_edge_coordinate_in_the_action_for_mouse_and_touch() {
    let mut choice = control("dice-0");
    choice.bounds = Rect::new(120, 407, 51, 63);
    choice.action = Action::Ui(UiAction::ChooseDie {
        value: 1,
        release: None,
    });
    let mut scene = SceneFrame::default();
    scene.controls.push(choice.clone());
    for source in [Source::Mouse, Source::Touch(1)] {
        let mut inputs = ActiveInputs::default();
        assert!(inputs.begin(source.clone(), choice.clone(), ""));
        let edge = inputs.release_pointer(&source, (145, 438), false, &scene, "", 100);
        assert_eq!(
            edge.control.unwrap().action,
            Action::Ui(UiAction::ChooseDie {
                value: 1,
                release: Some((145, 438)),
            })
        );
    }
    // A held/moving pointer never produces a release command of its own.
    assert_eq!(
        scene.controls[0].action,
        Action::Ui(UiAction::ChooseDie {
            value: 1,
            release: None
        })
    );
}
fn save_scene(main: bool, saving: bool, valid: bool) -> SceneFrame {
    let mut ui = PresentationState {
        screen: Screen::Saves,
        ..Default::default()
    };
    ui.saves.parent_return = if main { Screen::Menu } else { Screen::Options };
    ui.saves.mode = if saving {
        NativeSaveMode::Save
    } else {
        NativeSaveMode::Load
    };
    ui.saves.list = crate::scene::SaveListState::Ready;
    ui.saves.can_save = true;
    ui.saves.slots = json!(
        (0..8)
            .map(|_| json!({"valid":valid,"occupied":valid,"title":"原版存档"}))
            .collect::<Vec<_>>()
    );
    shell_scene(&ui)
}
#[test]
fn volume_held_entry_preserves_pixels_and_touch_ownership_in_both_panels() {
    let evidence: Value = serde_json::from_str(include_str!(
        "../../../fixtures/original-map-lifecycle.json"
    ))
    .unwrap();
    assert!(
        evidence["volumeSlider"]["updateHeldPixel"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["address"] == "0045A72A" && row["bytes"] == "89460c")
    );
    for (screen, origin, top, travel) in [
        (Screen::Options, 233, 218, 145),
        (Screen::MainOptions, 247, 315, 144),
    ] {
        let mut ui = PresentationState {
            screen,
            ..Default::default()
        };
        ui.profile["_optionsPage"] = json!("volume");
        let scene = shell_scene(&ui);
        let mut inputs = ActiveInputs::default();
        let point = (origin + 110, top + 12);
        let expected = Action::Ui(UiAction::SetVolumeAt {
            level: 110 * 100 / travel,
            pixel: 110,
        });
        assert_eq!(
            inputs.volume_action(&Source::Mouse, point, &scene),
            Some(expected.clone())
        );
        for edge in [
            (origin - 1, point.1),
            (origin + travel + 10, point.1),
            (point.0, top),
            (point.0, top + 24),
        ] {
            assert!(inputs.volume_action(&Source::Mouse, edge, &scene).is_none());
        }
        let first = Source::Touch(7);
        let second = Source::Touch(8);
        assert!(inputs.volume_action(&first, point, &scene).is_none());
        let target = hit(&scene, (origin + 25, top + 12), HitMode::Touch).unwrap();
        inputs.begin(first.clone(), target, "");
        assert_eq!(inputs.volume_action(&first, point, &scene), Some(expected));
        assert!(inputs.volume_action(&second, point, &scene).is_none());
        inputs.release_pointer(&first, point, true, &scene, "", 1);
        assert!(inputs.volume_action(&first, point, &scene).is_none());
    }
}
fn released_id(release: &PointerRelease) -> Option<&str> {
    release.control.as_ref().map(|control| control.id.as_str())
}
fn career_scroll_scene() -> SceneFrame {
    let mut track = control("native-career-scroll-track");
    track.bounds = Rect::new(150, 90, 14, 152);
    track.action = Action::Ui(UiAction::SetField {
        field: "_nativePanel".into(),
        value: json!({"phase":"menu","scroll":0,"scrollPercent":0,"selection":7}),
    });
    track.native_scroll = Some(crate::scene::NativeScroll {
        item_count: 24,
        visible_items: 10,
        top_button_height: 14,
        pixel_step: None,
    });
    SceneFrame {
        controls: vec![track],
        ..Default::default()
    }
}
#[test]
fn status_scrollbars_follow_native_pixel_steps_and_touch_capture_without_release_commands() {
    for (bounds, rows, visible, step) in [
        (Rect::new(454, 128, 14, 222), 12, 10, 85),
        (Rect::new(508, 132, 15, 221), 26, 4, 9),
    ] {
        let mut track = control("parameters-scroll-track");
        track.bounds = bounds;
        track.action = Action::Game(json!({"type":"statusAction","action":"scroll","index":0}));
        track.native_scroll = Some(crate::scene::NativeScroll {
            item_count: rows,
            visible_items: visible,
            top_button_height: 0,
            pixel_step: Some(step),
        });
        let mut scene = SceneFrame {
            controls: vec![track.clone()],
            ..Default::default()
        };
        let mut inputs = ActiveInputs::default();
        let point = (bounds.x + 5, bounds.y + step as i32 + 1);
        let expected = Action::Game(json!({"type":"statusAction","action":"scroll","index":1}));
        assert_eq!(
            inputs.scroll_action(&Source::Mouse, point, &scene),
            Some(expected.clone())
        );
        assert!(
            inputs
                .scroll_action(&Source::Touch(7), point, &scene)
                .is_none()
        );
        assert!(inputs.begin(Source::Touch(7), track, ""));
        assert_eq!(
            inputs.scroll_action(&Source::Touch(7), point, &scene),
            Some(expected.clone())
        );
        // Both moves can arrive before composition updates the old row=0.
        // The second move must not vanish merely because it returns there.
        assert_eq!(
            inputs.scroll_action(&Source::Touch(7), (point.0, bounds.y + 1), &scene),
            Some(Action::Game(
                json!({"type":"statusAction","action":"scroll","index":0})
            ))
        );
        for edge in [
            (bounds.x, point.1),
            (bounds.x + bounds.width as i32, point.1),
            (point.0, bounds.y),
            (point.0, bounds.y + bounds.height as i32),
        ] {
            assert!(inputs.scroll_action(&Source::Mouse, edge, &scene).is_none());
        }
        scene.controls[0].action = expected;
        assert!(
            inputs
                .scroll_action(&Source::Mouse, point, &scene)
                .is_none()
        );
        assert!(
            inputs
                .release_pointer(&Source::Touch(7), point, false, &scene, "", 1000)
                .control
                .is_none()
        );
    }
}
#[test]
fn original_career_track_uses_held_position_percentage_and_strict_mouse_edges() {
    let mut scene = career_scroll_scene();
    let inputs = ActiveInputs::default();
    // Native 0045c140 observations: full 152px track, 14px arrow, 24 entries.
    // No capture: like the original, a held mouse may enter from elsewhere.
    for (y, percent, row) in [(99, 5, 0), (219, 84, 14), (228, 90, 14), (229, 100, 14)] {
        let action = inputs
            .scroll_action(&Source::Mouse, (157, y), &scene)
            .unwrap();
        let Action::Ui(UiAction::SetField { field, value }) = action else {
            panic!("scroll action")
        };
        assert_eq!(field, "_nativePanel");
        assert_eq!(value["scrollPercent"], percent);
        assert_eq!(value["scroll"], row);
        assert_eq!(value["selection"], 7);
    }
    for point in [(150, 200), (164, 200), (157, 90), (157, 242), (-1, 200)] {
        assert!(
            inputs
                .scroll_action(&Source::Mouse, point, &scene)
                .is_none(),
            "{point:?}"
        );
    }
    let mut down = control("scroll-down");
    down.action = Action::Ui(UiAction::Back);
    down.bounds = Rect::new(150, 242, 14, 14);
    scene.controls.insert(0, down);
    let mut releasing = ActiveInputs::default();
    assert_eq!(
        released_id(&releasing.release_pointer(
            &Source::Mouse,
            (157, 242),
            false,
            &scene,
            "",
            1000
        )),
        Some("scroll-down"),
        "the held track cannot consume the arrow's closed top edge"
    );
    scene.controls[1].enabled = false;
    assert!(
        inputs
            .scroll_action(&Source::Mouse, (157, 219), &scene)
            .is_none()
    );
}
#[test]
fn career_scroll_touch_has_one_owner_and_release_cancel_or_clear_cannot_scroll() {
    let scene = career_scroll_scene();
    let mut inputs = ActiveInputs::default();
    let first = Source::Touch(7);
    let second = Source::Touch(8);
    let point = (157, 219);
    assert!(inputs.scroll_action(&first, point, &scene).is_none());
    assert!(inputs.begin(first.clone(), scene.controls[0].clone(), ""));
    assert!(!inputs.begin(second.clone(), scene.controls[0].clone(), ""));
    assert!(inputs.scroll_action(&first, point, &scene).is_some());
    assert!(inputs.scroll_action(&second, point, &scene).is_none());
    for cancelled in [false, true] {
        let released = inputs.release_pointer(&first, point, cancelled, &scene, "", 1000);
        assert!(released.control.is_none() && released.edge.is_none());
        assert!(inputs.scroll_action(&first, point, &scene).is_none());
        assert!(inputs.scroll_action(&second, point, &scene).is_none());
        inputs.begin(first.clone(), scene.controls[0].clone(), "");
    }
    inputs.clear();
    assert!(inputs.scroll_action(&first, point, &scene).is_none());
    inputs.begin(Source::Mouse, scene.controls[0].clone(), "");
    let released = inputs.release_pointer(&Source::Mouse, point, false, &scene, "", 2000);
    assert!(released.control.is_none() && released.edge.is_none());
}
#[test]
fn old_scene_controls_deserialize_without_scroll_metadata() {
    let value = serde_json::to_value(control("old")).unwrap();
    assert!(value.get("native_scroll").is_none());
    let restored: SceneControl = serde_json::from_value(value).unwrap();
    assert!(restored.native_scroll.is_none());
}
#[test]
fn original_mouse_release_vectors_preserve_closed_edges_and_distinct_save_regions() {
    let vectors: Value =
        serde_json::from_str(include_str!("../../../fixtures/original-shell-input.json")).unwrap();
    let menu = shell_scene(&PresentationState::default());
    let main = save_scene(true, false, true);
    let saving = save_scene(false, true, true);
    let loading = save_scene(false, false, true);
    for vector in vectors["vectors"].as_array().unwrap() {
        let scene = match vector["screen"].as_str().unwrap() {
            "menu" => &menu,
            "mainLoad" => &main,
            "save" => &saving,
            "load" => &loading,
            _ => unreachable!(),
        };
        let mode = if vector["kind"] == "doubleClick" {
            HitMode::DoubleClick
        } else {
            HitMode::MouseRelease
        };
        let point = (
            vector["point"][0].as_i64().unwrap() as i32,
            vector["point"][1].as_i64().unwrap() as i32,
        );
        let selected = hit(scene, point, mode);
        let native = vector["accepted"].as_bool().unwrap();
        assert_eq!(
            selected
                .as_ref()
                .is_some_and(|c| c.id == vector["control"].as_str().unwrap()),
            native,
            "{vector}"
        );
    }
    let button = menu.controls.iter().find(|c| c.id == "menu-0").unwrap();
    for point in [(237, 143), (392, 168), (237, 150), (300, 168)] {
        assert!(contains(button.bounds, point, HitMode::MouseRelease, true));
        assert!(!contains(button.bounds, point, HitMode::MouseHover, true));
    }
    assert!(hit(&menu, (300, 150), HitMode::MouseHover).is_some());
    assert!(
        hit(&main, (0, 0), HitMode::MouseRelease).is_none(),
        "keyboard-only controls stay offscreen"
    );
    assert!(
        hit(
            &save_scene(true, false, false),
            (450, 125),
            HitMode::DoubleClick
        )
        .is_none(),
        "empty load slots cannot activate"
    );
}
#[test]
fn native_mouse_release_uses_current_button_but_touch_and_browser_controls_keep_ownership() {
    let scene = shell_scene(&PresentationState::default());
    let start = scene
        .controls
        .iter()
        .find(|c| c.id == "menu-0")
        .unwrap()
        .clone();
    let options = scene
        .controls
        .iter()
        .find(|c| c.id == "menu-2")
        .unwrap()
        .clone();
    let mut inputs = ActiveInputs::default();
    let fresh = inputs.release_pointer(&Source::Mouse, (300, 150), false, &scene, "", 1000);
    assert_eq!(
        released_id(&fresh),
        Some("menu-0"),
        "pressing outside then dragging in activates the release target"
    );
    inputs.begin(Source::Mouse, options.clone(), "");
    let moved = inputs.release_pointer(&Source::Mouse, (300, 150), false, &scene, "", 2000);
    assert_eq!(
        released_id(&moved),
        Some("menu-0"),
        "release does not reuse the pressed control"
    );
    inputs.begin(Source::Mouse, start.clone(), "");
    assert!(
        inputs
            .release_pointer(&Source::Mouse, (100, 100), false, &scene, "", 3000)
            .control
            .is_none()
    );
    inputs.begin(Source::Touch(1), options, "");
    assert!(
        inputs
            .release_pointer(&Source::Touch(1), (300, 150), false, &scene, "", 4000)
            .control
            .is_none()
    );
    inputs.begin(Source::Touch(2), start.clone(), "");
    assert!(
        inputs
            .release_pointer(&Source::Touch(3), (300, 150), false, &scene, "", 5000)
            .control
            .is_none()
    );
    assert!(inputs.captures.contains_key(&Source::Touch(2)));
    assert!(
        inputs
            .release_pointer(&Source::Touch(2), (300, 150), true, &scene, "", 5100)
            .control
            .is_none()
    );
    inputs.begin(Source::Touch(4), start, "");
    assert_eq!(
        released_id(&inputs.release_pointer(
            &Source::Touch(4),
            (300, 150),
            false,
            &scene,
            "",
            6000
        )),
        Some("menu-0")
    );
    let bridge_scene = save_scene(true, false, true);
    assert!(
        inputs
            .release_pointer(&Source::Mouse, (40, 460), false, &bridge_scene, "", 7000)
            .control
            .is_none()
    );
    let bridge = bridge_scene
        .controls
        .iter()
        .find(|c| c.id == "save-import")
        .unwrap()
        .clone();
    inputs.begin(Source::Mouse, bridge, "");
    assert_eq!(
        released_id(&inputs.release_pointer(
            &Source::Mouse,
            (40, 460),
            false,
            &bridge_scene,
            "",
            8000
        )),
        Some("save-import")
    );
}
#[test]
fn native_held_controls_poll_existing_mouse_state_with_strict_edges_only() {
    let mut intro = control("school-intro-next");
    intro.bounds = Rect::new(0, 0, 640, 480);
    intro.action = Action::Ui(UiAction::SetField {
        field: "_intro".into(),
        value: json!("finished"),
    });
    intro.on_press = Some(intro.action.clone());
    let mut scene = SceneFrame {
        controls: vec![intro.clone()],
        ..Default::default()
    };
    assert!(
        held_action(&scene, (320, 200)).is_none(),
        "ordinary press controls do not repeat while held"
    );
    scene.controls[0].native_held = true;
    assert_eq!(
        held_action(&scene, (320, 200)),
        Some(intro.action.clone()),
        "a prior scene's press needs no capture here"
    );
    for point in [(0, 200), (639, 0), (640, 200), (320, 480), (-1, -1)] {
        assert!(
            held_action(&scene, point).is_none(),
            "native strict boundary {point:?}"
        );
    }
    assert_eq!(held_action(&scene, (639, 479)), Some(intro.action));
    let mut inputs = ActiveInputs::default();
    assert!(
        inputs
            .release_pointer(&Source::Mouse, (320, 200), false, &scene, "", 1000)
            .control
            .is_none(),
        "the held action is not also a release action"
    );
    scene.controls[0].enabled = false;
    assert!(held_action(&scene, (320, 200)).is_none());
}
#[test]
fn end_image_polls_held_mouse_buttons_and_retains_touch_tap() {
    let mut end = control("ending-end-continue");
    end.action = Action::Game(json!({"type":"endingAction","action":"continue"}));
    end.native_held = true;
    end.keys = vec!["MouseLeft".into(), "MouseRight".into()];
    let scene = SceneFrame {
        controls: vec![end.clone()],
        ..Default::default()
    };
    let mut inputs = ActiveInputs::default();
    let point = (167, 124);
    assert!(
        inputs
            .release_pointer(&Source::Mouse, point, false, &scene, "", 1000)
            .control
            .is_none()
    );
    assert!(inputs.begin(Source::Mouse, end.clone(), ""));
    assert!(
        inputs
            .release_pointer(&Source::Mouse, point, false, &scene, "", 1600)
            .control
            .is_none()
    );
    for right in [false, true] {
        assert_eq!(
            held_button_action(&scene, point, right),
            Some(end.action.clone())
        );
    }
    let touch = Source::Touch(1);
    assert!(inputs.begin(touch.clone(), end.clone(), ""));
    let tap = inputs
        .release_pointer(&touch, point, false, &scene, "", 2200)
        .control
        .unwrap();
    assert_eq!(tap.action, end.action);
}

#[test]
fn only_declared_help_buttons_poll_both_held_flags_without_a_native_rectangle() {
    let mut help = control("fire-start");
    help.bounds = Rect::new(0, 0, 640, 480);
    help.native_held = true;
    help.on_press = Some(help.action.clone());
    help.keys = vec!["MouseLeft".into(), "MouseRight".into()];
    let action = help.action.clone();
    let mut scene = SceneFrame {
        controls: vec![help],
        ..Default::default()
    };
    for right in [false, true] {
        for point in [(0, 0), (639, 0), (0, 479), (639, 479), (320, 200)] {
            assert_eq!(
                held_button_action(&scene, point, right),
                Some(action.clone())
            );
        }
        assert!(held_button_action(&scene, (-1, -1), right).is_none());
    }
    scene.controls[0].keys.retain(|key| key != "MouseRight");
    assert!(held_button_action(&scene, (320, 200), true).is_none());
    scene.controls[0].enabled = false;
    assert!(held_action(&scene, (320, 200)).is_none());
}
#[test]
fn quiz_mouse_and_keyboard_keep_original_release_and_double_click_semantics() {
    let rules: Value = serde_json::from_str(include_str!(
        "../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    let content = SceneContent {
        rules: &rules,
        manifest: &Value::Null,
        maps: &Value::Null,
    };
    let snapshot = json!({"pending":{"kind":"competition","state":{"phase":"quizQuestion","exam":{"answered":0,"score":0,"current":{"question":"问题","options":["甲","乙","丙","丁"]}}}}});
    let mut ui = PresentationState::default();
    ui.screen = Screen::Game;
    ui.profile["_competitionAnswer"] = json!(0);
    let scene = crate::presentation::compose(&content, &snapshot, &ui);
    let answer = scene
        .controls
        .iter()
        .find(|c| c.id == "competition-answer-1")
        .unwrap();
    let point = (answer.bounds.x + 10, answer.bounds.y + 8);
    let mut inputs = ActiveInputs::default();
    let first = inputs.release_pointer(&Source::Mouse, point, false, &scene, "", 1000);
    assert!(!first.double_click);
    assert_eq!(
        first.control.unwrap().action,
        Action::Ui(UiAction::SetField {
            field: "_competitionAnswer".into(),
            value: json!(1)
        })
    );
    let down = KeySample {
        key: "ArrowDown".into(),
        down: false,
        repeat: false,
    };
    let enter = KeySample {
        key: "Enter".into(),
        down: false,
        repeat: false,
    };
    let unrelated = KeySample {
        key: "KeyQ".into(),
        down: true,
        repeat: false,
    };
    use crate::presentation::{choose_answer, submit_answer};
    assert_eq!(
        poll_quiz_answer(&scene, 0, point, true, false, Some(&down)),
        [Some(choose_answer(1)), Some(choose_answer(2))]
    );
    assert_eq!(
        poll_quiz_answer(&scene, 0, point, true, false, Some(&enter)),
        [Some(choose_answer(1)), Some(submit_answer(1))]
    );
    assert_eq!(
        poll_quiz_answer(&scene, 1, point, true, false, Some(&down)),
        [None, Some(submit_answer(1))]
    );
    let last = last_native_key_sample(&mut inputs, [enter, unrelated]);
    assert_eq!(
        poll_quiz_answer(&scene, 1, point, false, false, last.as_ref()),
        [None, None]
    );
    assert_eq!(
        poll_quiz_answer(&scene, 0, point, false, true, Some(&down)),
        [None, Some(submit_answer(1))]
    );
    assert_eq!(
        poll_quiz_answer(&scene, 2, (615, 345), false, true, None),
        [None, None]
    );
    ui.profile["_competitionAnswer"] = json!(1);
    let selected = crate::presentation::compose(&content, &snapshot, &ui);
    let later = inputs.release_pointer(&Source::Mouse, point, false, &selected, "", 2000);
    assert!(!later.double_click);
    assert_eq!(
        later.control.unwrap().action,
        Action::Game(json!({"type":"competitionAction","action":"answer","index":1}))
    );
    for (key, value) in [("A", 0), ("B", 1), ("C", 2), ("D", 3)] {
        assert!(key_control(&scene, &key_names(key), false).is_none());
        assert_eq!(
            key_control(&scene, &key_names(key), true).unwrap().action,
            Action::Ui(UiAction::SetField {
                field: "_competitionAnswer".into(),
                value: json!(value)
            })
        );
    }
    for key in ["ArrowUp", "ArrowDown", "Enter"] {
        let down = key_control(&scene, &key_names(key), false).unwrap();
        assert!(
            matches!(down.action, Action::Ui(UiAction::SetField { ref field, .. }) if field == "_nativeQuizKeySound")
        );
        let up = key_control(&scene, &key_names(key), true).unwrap();
        assert_ne!(down.action, up.action);
    }
}
#[test]
fn save_double_click_is_available_to_the_poll_after_the_second_release() {
    let scene = save_scene(false, true, true);
    let slot = scene
        .controls
        .iter()
        .find(|c| c.id == "save-slot-6")
        .unwrap()
        .clone();
    let mut inputs = ActiveInputs::default();
    // Slot 7 overlaps the confirmation's Yes button at y=301..308.
    let point = (270, 305);
    assert!(!inputs.poll_mouse_double_click(true, 10_000));
    let first = inputs.release_pointer(&Source::Mouse, point, false, &scene, "", 10_000);
    assert_eq!(released_id(&first), Some("save-slot-6"));
    assert!(!first.double_click);
    inputs.begin(Source::Mouse, slot, "");
    assert!(!inputs.poll_mouse_double_click(true, 10_080));
    let second = inputs.release_pointer(&Source::Mouse, point, false, &scene, "", 10_080);
    assert!(!second.double_click);
    assert_eq!(released_id(&second), Some("save-slot-6"));
    assert!(second.edge.is_none());
    assert!(
        inputs.captures.is_empty(),
        "the second release is consumed before confirmation"
    );
    assert!(inputs.poll_mouse_double_click(false, 10_081));
    assert!(!inputs.poll_mouse_double_click(false, 10_082));
    // The wider rectangle activates, but cannot select on its first release.
    let main = save_scene(true, false, true);
    assert!(hit(&main, (450, 125), HitMode::MouseRelease).is_none());
    assert_eq!(
        hit(&main, (450, 125), HitMode::DoubleClick).unwrap().id,
        "save-slot-0"
    );
    assert!(hit(&main, (470, 20), HitMode::DoubleClick).is_none());
    for (gap, detected) in [(499, true), (500, false)] {
        inputs.clear();
        assert!(!inputs.poll_mouse_double_click(true, 2000));
        assert!(!inputs.poll_mouse_double_click(false, 2016));
        assert!(!inputs.poll_mouse_double_click(true, 2016 + gap - 1));
        assert_eq!(inputs.poll_mouse_double_click(false, 2016 + gap), detected);
    }
}
#[test]
#[cfg(feature = "device-input")]
fn save_enter_and_delayed_double_click_use_the_original_row_order() {
    use crate::runtime::{Actions, CurrentScene, GameHost};
    use bevy::{
        input::{
            ButtonState,
            keyboard::{Key, KeyboardInput},
        },
        prelude::*,
        window::{PrimaryWindow, WindowFocused, WindowResolution},
    };

    for (selected, pointed, expected) in [
        (1, 0, UiAction::ActivateSaveSlot(0)),
        (0, 0, UiAction::ActivateSaveSlot(0)),
        (0, 1, UiAction::Load),
    ] {
        let mut host = GameHost::default();
        host.loading = false;
        host.test_clock = true;
        host.ui.time_ms = 10_081;
        host.ui.screen = Screen::Saves;
        host.ui.saves.selected = selected;
        host.ui.saves.parent_return = Screen::Menu;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(bevy::input::InputPlugin)
            .add_message::<WindowFocused>()
            .init_resource::<Actions>()
            .insert_resource(CurrentScene(save_scene(true, false, true)))
            .insert_resource(host)
            .add_plugins(InputPlugin);
        let mut window = Window {
            resolution: WindowResolution::new(640, 480),
            focused: true,
            ..Default::default()
        };
        window.set_cursor_position(Some(Vec2::new(426.0, 125.0 + 36.0 * pointed as f32)));
        let window = app.world_mut().spawn((window, PrimaryWindow)).id();
        app.update();

        let mut input = app.world_mut().resource_mut::<ActiveInputs>();
        input.previous_poll_ended_with_release = true;
        input.last_mouse_release = Some(10_001);
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::Enter,
            logical_key: Key::Enter,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window,
        });
        app.update();
        let actions = &app.world().resource::<Actions>().0;
        assert_eq!(actions.len(), 1);
        assert_eq!(actions.front(), Some(&Action::Ui(expected)));
    }
}

#[test]
fn save_touch_double_taps_require_sequential_completed_contacts() {
    let scene = save_scene(true, false, true);
    let slot = scene
        .controls
        .iter()
        .find(|c| c.id == "save-slot-0")
        .unwrap()
        .clone();
    let point = (450, 125);
    let mut inputs = ActiveInputs::default();
    inputs.begin(Source::Touch(1), slot.clone(), "");
    assert!(
        inputs
            .release_pointer(&Source::Touch(1), point, false, &scene, "", 1000)
            .control
            .is_none()
    );
    inputs.begin(Source::Touch(2), slot.clone(), "");
    assert!(
        inputs
            .release_pointer(&Source::Touch(2), point, false, &scene, "", 1200)
            .double_click
    );
    inputs.clear();
    inputs.begin(Source::Touch(3), slot.clone(), "");
    assert!(
        !inputs
            .release_pointer(&Source::Touch(3), point, true, &scene, "", 2000)
            .double_click
    );
    inputs.begin(Source::Touch(4), slot.clone(), "");
    assert!(
        !inputs
            .release_pointer(&Source::Touch(4), point, false, &scene, "", 2100)
            .double_click
    );
    inputs.clear();
    inputs.begin(Source::Touch(5), slot.clone(), "");
    inputs.begin(Source::Touch(6), slot, "");
    assert!(
        !inputs
            .release_pointer(&Source::Touch(5), point, false, &scene, "", 3000)
            .double_click
    );
    assert!(
        !inputs
            .release_pointer(&Source::Touch(6), point, false, &scene, "", 3100)
            .double_click
    );
}
#[test]
fn releasing_or_canceling_a_short_touch_retires_its_right_click_timer() {
    let mut inputs = ActiveInputs::default();
    inputs.start_touch_hold(1, (200, 200), 1000);
    assert_eq!(inputs.take_long_touch(1100), None);
    // TouchPhase::Ended and TouchPhase::Canceled share this retirement path.
    assert!(!inputs.finish_touch_hold(1));
    assert_eq!(inputs.take_long_touch(2000), None);
    assert!(inputs.touch_hold.is_none());

    inputs.start_touch_hold(2, (200, 200), 3000);
    inputs.clear(); // Focus, visibility and scene changes also cancel a hold.
    assert_eq!(inputs.take_long_touch(4000), None);
}
#[test]
fn only_the_owning_touch_can_move_cancel_or_finish_a_hold() {
    let mut inputs = ActiveInputs::default();
    inputs.start_touch_hold(7, (200, 200), 1000);
    inputs.start_touch_hold(8, (400, 400), 1200);
    inputs.move_touch_hold(8, (600, 400));
    assert!(!inputs.finish_touch_hold(8));
    inputs.move_touch_hold(7, (205, 195));
    assert_eq!(inputs.take_long_touch(1499), None);
    assert_eq!(inputs.take_long_touch(1500), Some(7));
    assert!(inputs.finish_touch_hold(7));

    for point in [(206, 200), (200, 194)] {
        inputs.start_touch_hold(7, (200, 200), 2000);
        inputs.move_touch_hold(7, point);
        inputs.move_touch_hold(7, (200, 200));
        assert_eq!(inputs.take_long_touch(3000), None);
        assert!(!inputs.finish_touch_hold(7));
    }
}
#[test]
fn a_long_touch_fires_once_and_its_release_cannot_become_a_click() {
    let mut inputs = ActiveInputs::default();
    inputs.start_touch_hold(4, (200, 200), 1000);
    assert_eq!(inputs.take_long_touch(1499), None);
    assert_eq!(inputs.take_long_touch(1500), Some(4));
    inputs.move_touch_hold(4, (500, 400));
    assert_eq!(inputs.take_long_touch(2000), None);
    assert!(
        inputs.finish_touch_hold(4),
        "the fired hold consumes its release"
    );
    assert_eq!(inputs.take_long_touch(3000), None);

    inputs.start_touch_hold(4, (200, 200), 4000);
    assert_eq!(inputs.take_long_touch(4500), Some(4));
    assert_eq!(inputs.take_long_touch(5000), None);
    assert!(inputs.finish_touch_hold(4));
}
#[test]
fn map_overview_closes_by_right_click_or_escape_without_a_left_click_target() {
    use crate::scene::{PresentationState, SceneContent, Screen, UiAction};
    let content = SceneContent {
        manifest: &Value::Null,
        maps: &Value::Null,
        rules: &Value::Null,
    };
    let ui = PresentationState {
        screen: Screen::MapOverview,
        ..Default::default()
    };
    let scene = crate::presentation::compose(&content, &Value::Null, &ui);
    for point in [(0, 0), (320, 240), (639, 479)] {
        assert!(
            hit(&scene, point, HitMode::Touch).is_none(),
            "short touch/left click at {point:?}"
        );
    }
    for key in ["Escape", "MouseRight"] {
        let close = key_control(&scene, &[key.into()], false).unwrap();
        assert_eq!(close.action, Action::Ui(UiAction::Back));
    }
    let escape = KeySample {
        key: "Escape".into(),
        down: true,
        repeat: false,
    };
    let q = KeySample {
        key: "KeyQ".into(),
        down: true,
        repeat: false,
    };
    let mut inputs = ActiveInputs::default();
    let latest = last_native_key_sample(&mut inputs, [escape.clone(), q.clone()]);
    assert!(!overview_exit(latest.as_ref(), (320, 240), false));
    assert!(overview_exit(latest.as_ref(), (320, 240), true));
    let latest = last_native_key_sample(&mut inputs, [q, escape]);
    assert!(overview_exit(latest.as_ref(), (320, 240), false));
    assert!(overview_exit(None, (0, 0), true));
    assert!(!overview_exit(None, (-1, -1), true));
}
#[test]
fn simultaneous_keys_and_multiple_touches_merge_without_overwriting_or_early_release() {
    let mut inputs = ActiveInputs::default();
    let left = Source::Key("ArrowLeft".into());
    let right = Source::Touch(2);
    let fire = Source::Key("Space".into());
    inputs.begin(left.clone(), control("firebee-left"), "firebee");
    inputs.begin(right.clone(), control("firebee-right"), "firebee");
    inputs.begin(fire.clone(), control("firebee-fire"), "firebee");
    assert_eq!(
        inputs.packet("firebee").unwrap(),
        Held {
            left: true,
            right: true,
            fire: true
        }
        .packet()
    );
    assert_eq!(
        inputs.packet("firebee").unwrap(),
        Held {
            left: true,
            right: true,
            fire: false
        }
        .packet()
    );
    inputs.begin(Source::Touch(3), control("firebee-left"), "firebee");
    inputs.captures.remove(&left);
    assert!(inputs.packet("firebee").is_none());
    inputs.captures.remove(&right);
    assert_eq!(
        inputs.packet("firebee").unwrap(),
        Held {
            left: true,
            right: false,
            fire: false
        }
        .packet()
    );
    inputs.captures.remove(&fire);
    assert!(inputs.packet("firebee").is_none());
    inputs.clear();
    assert!(inputs.captures.is_empty());
    assert_eq!(inputs.held("firebee"), Held::default());
}
#[test]
fn fist_fire_is_one_press_pulse_while_held_direction_changes_remain_independent() {
    let mut inputs = ActiveInputs::default();
    inputs.begin(Source::Key("Space".into()), control("fist-fire"), "fist");
    assert!(inputs.packet("fist").unwrap()["fire"].as_bool().unwrap());
    inputs.begin(
        Source::Key("ArrowRight".into()),
        control("fist-right"),
        "fist",
    );
    let next = inputs.packet("fist").unwrap();
    assert_eq!(next["right"], true);
    assert_eq!(next["fire"], false);
    assert!(!inputs.begin(Source::Key("Space".into()), control("fist-fire"), "fist"));
    assert!(inputs.packet("fist").is_none());
}
#[test]
fn hammer_mouse_uses_current_point_and_clamps_without_reusing_composed_coordinates() {
    let mut hit = control("hammer-hole-2");
    hit.action =
        Action::Game(json!({"type":"minigameAction","action":"strikeIndex","index":2,"x":0,"y":0}));
    assert_eq!(
        hammer_action(&hit, (700, 20), true),
        Action::Game(json!({"type":"minigameAction","action":"strike","x":467,"y":59}))
    );
    assert_eq!(hammer_action(&hit, (700, 20), false), hit.action);
}
#[test]
fn letterboxing_uses_original_logical_pixels() {
    assert_eq!(logical(1280.0, 960.0, (204.0, 118.0)), (102, 59));
    assert_eq!(logical(640.0, 800.0, (100.0, 150.0)), (100, -10));
    assert_eq!(logical(0.0, 0.0, (10.0, 10.0)), (-1, -1));
    // Observed Chromium CSS geometry at a 640×480 viewport. Both visible
    // outer pixels and interior integer coordinates must keep their rows.
    for point in [(0.0, 0.0), (100.0, 100.0), (639.0, 479.0)] {
        assert_eq!(
            logical(639.984375, 480.0, point),
            (point.0 as i32, point.1 as i32)
        );
        assert_eq!(
            logical(640.0, 479.984375, point),
            (point.0 as i32, point.1 as i32)
        );
    }
    assert_eq!(logical(640.0, 800.0, (100.0, 159.0)), (100, -1));
    assert_eq!(logical(640.0, 800.0, (100.0, 160.0)), (100, 0));
}
#[test]
fn release_key_bindings_and_topmost_hit_remain_distinct() {
    let mut down = control("down");
    down.keys = vec!["S".into()];
    let mut up = control("up");
    up.keys = vec!["S:up".into()];
    up.z = 5;
    let scene = SceneFrame {
        controls: vec![down, up],
        ..Default::default()
    };
    let names = key_names("KeyS");
    assert_eq!(key_control(&scene, &names, false).unwrap().id, "down");
    assert_eq!(key_control(&scene, &names, true).unwrap().id, "up");
    assert_eq!(
        hit(&scene, (10, 10), HitMode::MouseRelease).unwrap().id,
        "up"
    );
    assert!(hit(&scene, (-1, 10), HitMode::MouseRelease).is_none());
}
