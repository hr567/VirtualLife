use virtual_life_2d::pixels::PixelCanvas;
// Real ordered Update systems, including the original-asset pixel compositor.
use super::*;
use std::{path::PathBuf, sync::OnceLock};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn catalogs() -> Value {
    static CATALOGS: OnceLock<Value> = OnceLock::new();
    CATALOGS
        .get_or_init(|| {
            let read = |path: &str| {
                serde_json::from_slice::<Value>(
                    &virtual_life_integration::read(root().join(path)).unwrap(),
                )
                .unwrap()
            };
            let mut manifest = read("assets/manifest.json");
            manifest["_objects"] = Value::Object(
                manifest["objects"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|object| (object["sha256"].as_str().unwrap().into(), object.clone()))
                    .collect(),
            );
            manifest["_nativeProfile"] = read("assets/catalog/native-profile.json");
            json!({"manifest":manifest,"maps":read("assets/catalog/maps.json"),
            "rules":read("assets/catalog/rules.json"),"events":read("assets/catalog/events.json"),
            "questionnaires":read("assets/catalog/questionnaires.json")})
        })
        .clone()
}
fn service_assets(app: &mut App) {
    let requests = app
        .world_mut()
        .resource_mut::<PlatformRequests>()
        .0
        .drain(..)
        .collect::<Vec<_>>();
    for request in requests
        .iter()
        .filter(|request| request.operation == "asset")
    {
        let id = request.payload["resourceId"].as_str().unwrap();
        let path = {
            let host = app.world().resource::<GameHost>();
            let hash = host.catalogs["manifest"]["resources"][id]["sha256"]
                .as_str()
                .unwrap();
            host.catalogs["manifest"]["_objects"][hash]["path"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        app.world_mut().resource_mut::<AssetStore>().insert(
            id.into(),
            virtual_life_integration::read(root().join(path)).unwrap(),
        );
    }
}
fn app() -> App {
    let catalogs = catalogs();
    let mut content = catalogs["maps"].clone();
    for key in ["rules", "events", "questionnaires"] {
        content[key] = catalogs[key].clone();
    }
    let mut session = GameSession::from_content(content).unwrap();
    for command in [
        json!({"type":"newGame","seq":0,"profile":{"name":"骰子回归","sex":"male","birthMonth":1,"birthDay":1,"bloodType":"A"},"seed":1}),
        json!({"type":"cheat","seq":0,"code":"workstar"}),
    ] {
        let response = session.send(serde_json::from_value(command).unwrap());
        assert!(response.ok, "{:?}", response.error);
    }
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<PlatformEvents>()
        .init_resource::<PlatformRequests>()
        .add_plugins(GamePlugin::<PixelCanvas>::default());
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        host.init_sent = true;
        host.catalogs = catalogs;
        host.snapshot = serde_json::to_value(session.snapshot()).unwrap();
        host.session = Some(session);
        host.ui.screen = Screen::Game;
        host.ui.pointer = (-1, -1);
        host.test_clock = true;
        host.notice.clear();
    }
    for _ in 0..5 {
        app.update();
        if !app.world().resource::<GameHost>().loading {
            return app;
        }
        service_assets(&mut app);
    }
    panic!("original map assets did not become ready");
}
fn domain(app: &App) -> String {
    app.world()
        .resource::<GameHost>()
        .session
        .as_ref()
        .unwrap()
        .save()
}
fn release(app: &mut App, value: u8, point: (i32, i32)) {
    app.world_mut().resource_mut::<GameHost>().ui.pointer = point;
    app.world_mut()
        .resource_mut::<Actions>()
        .0
        .push_back(Action::Ui(UiAction::ChooseDie {
            value,
            release: Some(point),
        }));
}

#[test]
fn dice_release_same_frame_enter_yields_to_the_valid_chosen_button() {
    for invalid_first in [false, true] {
        let mut app = app();
        let before = domain(&app);
        let sequence = app.world().resource::<GameHost>().snapshot["lastSeq"]
            .as_u64()
            .unwrap();
        // InputPlugin runs keyboard_input before pointer_input in one PreUpdate.
        // Original 00414fda handles the chosen button before 00415048's Enter.
        app.world_mut()
            .resource_mut::<Actions>()
            .0
            .push_back(Action::Game(json!({"type":"rollDice"})));
        if invalid_first {
            app.world_mut()
                .resource_mut::<Actions>()
                .0
                .push_back(Action::Ui(UiAction::ChooseDie {
                    value: 1,
                    release: None,
                }));
        }
        release(&mut app, 8, (502, 438));
        app.update();
        let host = app.world().resource::<GameHost>();
        assert_eq!(
            host.snapshot["lastSeq"], sequence,
            "same-frame Enter must not run before the explicit release"
        );
        assert_eq!(domain(&app), before);
        assert!(
            host.pending_die_choice
                .as_ref()
                .is_some_and(|pending| pending.value == 8 && pending.rendered)
        );
        assert_eq!(
            app.world()
                .resource::<CurrentScene>()
                .0
                .sprites
                .iter()
                .find(|sprite| sprite.id == "dice-7")
                .unwrap()
                .frame,
            2
        );
        app.update();
        let host = app.world().resource::<GameHost>();
        assert_eq!(host.snapshot["lastSeq"], sequence + 1);
        let die = host
            .ui
            .runtime
            .sequence
            .as_ref()
            .unwrap()
            .cues
            .iter()
            .filter_map(|cue| cue.motion.as_ref())
            .flat_map(|motion| &motion.frames)
            .find_map(|pose| pose.die.as_ref())
            .unwrap();
        assert_eq!(die.0, "install/ani/pm06a22.flc");
        let after = domain(&app);
        app.update();
        assert_eq!(domain(&app), after);
    }
}

#[test]
fn dice_release_missing_or_invalid_choices_preserve_the_same_frame_random_enter() {
    for (choice, disable) in [
        (None, false),
        (Some((1, None)), false),
        (Some((1, Some((502, 438)))), false),
        (Some((9, Some((553, 438)))), false),
        (Some((1, Some((145, 438)))), true),
    ] {
        let mut app = app();
        if disable {
            app.world_mut()
                .resource_mut::<GameHost>()
                .send(json!({"type":"cheat","code":"dollarok"}));
            assert_eq!(
                app.world().resource::<GameHost>().snapshot["canChooseDie"],
                false
            );
        }
        let before: Value = serde_json::from_str(&domain(&app)).unwrap();
        let sequence = before["state"]["lastSeq"].as_u64().unwrap();
        let seed = before["state"]["rng"]["state"].as_u64().unwrap() as u32;
        let rolled = ((seed.wrapping_mul(0x343fd).wrapping_add(0x269ec3) >> 16) & 0x7fff) % 8 + 1;
        app.world_mut()
            .resource_mut::<Actions>()
            .0
            .push_back(Action::Game(json!({"type":"rollDice"})));
        if let Some((value, release)) = choice {
            app.world_mut()
                .resource_mut::<Actions>()
                .0
                .push_back(Action::Ui(UiAction::ChooseDie { value, release }));
        }
        app.update();
        let host = app.world().resource::<GameHost>();
        assert!(!host.die_choice_pending());
        assert_eq!(host.snapshot["lastSeq"], sequence + 1);
        let die = host
            .ui
            .runtime
            .sequence
            .as_ref()
            .unwrap()
            .cues
            .iter()
            .filter_map(|cue| cue.motion.as_ref())
            .flat_map(|motion| &motion.frames)
            .find_map(|pose| pose.die.as_ref())
            .unwrap();
        assert_eq!(die.0, format!("install/ani/pm06a{}.flc", rolled + 14));
        let after = domain(&app);
        app.update();
        assert_eq!(domain(&app), after);
    }
}

#[test]
fn dice_release_priority_does_not_cross_other_ui_or_explicit_roll_commands() {
    for options_first in [false, true] {
        let mut app = app();
        let host = app.world().resource::<GameHost>();
        let sequence = host.snapshot["lastSeq"].as_u64().unwrap();
        let map_resources = host.map_parent_resources.clone();
        assert!(!map_resources.is_empty());
        let random = Action::Game(json!({"type":"rollDice"}));
        let options = Action::Ui(UiAction::Options);
        app.world_mut()
            .resource_mut::<Actions>()
            .0
            .extend(if options_first {
                [options, random]
            } else {
                [random, options]
            });
        release(&mut app, 8, (502, 438));
        app.update();
        let host = app.world().resource::<GameHost>();
        assert_eq!(host.ui.screen, Screen::Options);
        assert!(!host.die_choice_pending());
        assert_eq!(
            host.snapshot["lastSeq"],
            sequence + u64::from(!options_first)
        );
        let images = app.world().resource::<AssetStore>();
        assert!(map_resources.iter().all(|id| images.has(id)));
    }
    for explicit_first in [false, true] {
        let mut app = app();
        let before: Value = serde_json::from_str(&domain(&app)).unwrap();
        let sequence = before["state"]["lastSeq"].as_u64().unwrap();
        let seed = before["state"]["rng"]["state"].as_u64().unwrap() as u32;
        let rolled = ((seed.wrapping_mul(0x343fd).wrapping_add(0x269ec3) >> 16) & 0x7fff) % 8 + 1;
        let explicit = if rolled == 3 { 4 } else { 3 };
        let forced = Action::Game(json!({"type":"rollDice","value":explicit}));
        let random = Action::Game(json!({"type":"rollDice"}));
        app.world_mut()
            .resource_mut::<Actions>()
            .0
            .extend(if explicit_first {
                [forced, random]
            } else {
                [random, forced]
            });
        release(&mut app, 8, (502, 438));
        app.update();
        let host = app.world().resource::<GameHost>();
        assert_eq!(host.snapshot["lastSeq"], sequence + 1);
        assert!(!host.die_choice_pending());
        let die = host
            .ui
            .runtime
            .sequence
            .as_ref()
            .unwrap()
            .cues
            .iter()
            .filter_map(|cue| cue.motion.as_ref())
            .flat_map(|motion| &motion.frames)
            .find_map(|pose| pose.die.as_ref())
            .unwrap();
        assert_eq!(
            die.0,
            format!(
                "install/ani/pm06a{}.flc",
                if explicit_first { explicit } else { rolled } + 14
            )
        );
    }
}

#[test]
fn dice_release_renders_both_closed_edge_buttons_before_exactly_one_domain_command() {
    for value in [1, 7] {
        let mut app = app();
        let before = domain(&app);
        let sequence = app.world().resource::<GameHost>().snapshot["lastSeq"]
            .as_u64()
            .unwrap();
        let pixels = app.world().resource::<PixelCanvas>().rgba.clone();
        let revision = app.world().resource::<PixelCanvas>().revision;
        release(&mut app, value, (120 + i32::from(value) * 51, 438));
        app.update();
        assert_eq!(
            domain(&app),
            before,
            "rendering the release must not consume RNG or a turn"
        );
        let host = app.world().resource::<GameHost>();
        assert!(host.pending_die_choice.as_ref().unwrap().rendered);
        // No pending release or deferred command is serialized into presentation.
        assert!(
            !serde_json::to_string(&host.ui)
                .unwrap()
                .contains("ChooseDie")
        );
        let frame = &app.world().resource::<CurrentScene>().0;
        assert!(frame.controls.iter().all(|control| !control.enabled));
        for index in 0..8 {
            let sprite = frame
                .sprites
                .iter()
                .find(|sprite| sprite.id == format!("dice-{index}"))
                .unwrap();
            assert_eq!(
                sprite.frame,
                if index == value - 1 || index == value {
                    2
                } else {
                    0
                }
            );
        }
        let rendered = app.world().resource::<PixelCanvas>();
        assert!(rendered.revision > revision);
        for index in [value - 1, value] {
            let left = 120 + usize::from(index) * 51;
            assert!(
                (407..470).any(|y| {
                    let start = (y * 640 + left) * 4;
                    rendered.rgba[start..start + 51 * 4] != pixels[start..start + 51 * 4]
                }),
                "button {index} must actually render its third source strip"
            );
        }
        // Further queued input during the release frame cannot produce a
        // second command when the pending choice commits on the next Update.
        app.world_mut()
            .resource_mut::<Actions>()
            .0
            .push_back(Action::Game(json!({"type":"rollDice"})));
        app.update();
        let host = app.world().resource::<GameHost>();
        assert!(!host.die_choice_pending());
        assert_eq!(host.snapshot["lastSeq"], sequence + 1);
        let die = host
            .ui
            .runtime
            .sequence
            .as_ref()
            .unwrap()
            .cues
            .iter()
            .filter_map(|cue| cue.motion.as_ref())
            .flat_map(|motion| &motion.frames)
            .find_map(|pose| pose.die.as_ref())
            .unwrap();
        assert_eq!(die.0, format!("install/ani/pm06a{}.flc", value + 14));
        let after = domain(&app);
        app.update();
        assert_eq!(domain(&app), after);
    }
}

#[test]
fn dice_release_waits_for_missing_resources_and_only_commits_after_the_complete_frame() {
    let mut app = app();
    let before = domain(&app);
    app.world_mut()
        .resource_mut::<AssetStore>()
        .retain_scene(&HashSet::new());
    release(&mut app, 1, (171, 438));
    app.update();
    assert!(app.world().resource::<GameHost>().loading);
    assert!(
        !app.world()
            .resource::<GameHost>()
            .pending_die_choice
            .as_ref()
            .unwrap()
            .rendered
    );
    assert_eq!(domain(&app), before);
    app.update();
    assert_eq!(domain(&app), before);
    service_assets(&mut app);
    app.update();
    assert!(!app.world().resource::<GameHost>().loading);
    assert!(
        app.world()
            .resource::<GameHost>()
            .pending_die_choice
            .as_ref()
            .unwrap()
            .rendered
    );
    assert_eq!(domain(&app), before);
    app.update();
    assert_ne!(domain(&app), before);
}

#[test]
fn dice_release_keeps_its_captured_point_when_a_later_input_moves_the_shared_pointer() {
    let mut app = app();
    let before = domain(&app);
    release(&mut app, 1, (145, 438));
    app.world_mut().resource_mut::<GameHost>().ui.pointer = (502, 438);
    app.update();
    assert_eq!(domain(&app), before);
    let pending = app
        .world()
        .resource::<GameHost>()
        .pending_die_choice
        .as_ref()
        .unwrap();
    assert_eq!(pending.point, (145, 438));
    assert!(pending.rendered);
    let frame = &app.world().resource::<CurrentScene>().0;
    assert_eq!(
        frame
            .sprites
            .iter()
            .find(|sprite| sprite.id == "dice-0")
            .unwrap()
            .frame,
        2
    );
    assert_eq!(
        frame
            .sprites
            .iter()
            .find(|sprite| sprite.id == "dice-7")
            .unwrap()
            .frame,
        0
    );
    app.update();
    assert_ne!(domain(&app), before);
}

#[test]
fn dice_release_never_commits_a_frame_with_a_new_bitmap_decode_failure() {
    let mut app = app();
    let before = domain(&app);
    let bad = "install/bmp/zhan01.bmp";
    let keep = app.world().resource::<GameHost>().catalogs["manifest"]["resources"]
        .as_object()
        .unwrap()
        .keys()
        .filter(|id| *id != bad)
        .cloned()
        .collect::<HashSet<_>>();
    {
        let mut images = app.world_mut().resource_mut::<AssetStore>();
        images.retain_scene(&keep);
        images.insert(bad.into(), b"invalid bitmap".to_vec());
    }
    release(&mut app, 1, (171, 438));
    app.update();
    assert!(
        app.world()
            .resource::<AssetStore>()
            .failures
            .contains_key(bad)
    );
    assert!(!app.world().resource::<GameHost>().die_choice_pending());
    assert_eq!(domain(&app), before);
    app.update();
    assert!(app.world().resource::<GameHost>().error.is_some());
    assert_eq!(domain(&app), before);
}

#[test]
fn dice_release_ignores_unrelated_late_storage_responses() {
    for waiting_request in [None, Some((99, 0))] {
        let mut app = app();
        release(&mut app, 1, (145, 438));
        app.update();
        let sequence = app.world().resource::<GameHost>().snapshot["lastSeq"]
            .as_u64()
            .unwrap();
        app.world_mut().resource_mut::<GameHost>().storage_request = waiting_request;
        app.world_mut()
            .resource_mut::<PlatformEvents>()
            .0
            .push_back(PlatformEvent {
                id: 98,
                operation: "listSaves".into(),
                value: json!({"slots":[]}),
                ..Default::default()
            });
        app.update();
        assert_eq!(
            app.world().resource::<GameHost>().snapshot["lastSeq"],
            sequence + 1
        );
        assert!(!app.world().resource::<GameHost>().die_choice_pending());
    }
}

#[test]
fn dice_release_is_discarded_when_hidden_or_when_its_page_or_domain_is_replaced() {
    for cancellation in ["hidden", "page", "domain", "generation", "error", "focus"] {
        let mut app = app();
        release(&mut app, 7, (477, 438));
        app.update();
        assert!(app.world().resource::<GameHost>().die_choice_pending());
        match cancellation {
            "hidden" => app
                .world_mut()
                .resource_mut::<PlatformEvents>()
                .0
                .push_back(PlatformEvent {
                    operation: "visibility".into(),
                    value: json!({"hidden":true}),
                    ..Default::default()
                }),
            "page" => app
                .world_mut()
                .resource_mut::<GameHost>()
                .set_screen(Screen::Options),
            "domain" => app
                .world_mut()
                .resource_mut::<GameHost>()
                .send(json!({"type":"cheat","code":"dollarok"})),
            "generation" => app.world_mut().resource_mut::<GameHost>().generation += 1,
            "error" => {
                app.world_mut().resource_mut::<GameHost>().error = Some("source unavailable".into())
            }
            // This is the same nonserialized cancellation entrypoint used by
            // the physical WindowFocused/KeyboardFocusLost input lifecycle.
            "focus" => app
                .world_mut()
                .resource_mut::<GameHost>()
                .cancel_die_choice(),
            _ => unreachable!(),
        }
        let before = domain(&app);
        app.update();
        assert!(
            !app.world().resource::<GameHost>().die_choice_pending(),
            "{cancellation}"
        );
        assert_eq!(domain(&app), before, "{cancellation}");
    }
}
