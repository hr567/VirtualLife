#![cfg(feature = "device-input")]
//! BEFORE regression for the final-combat cursor's raw left-button sample.
//! 00445312 calls 004599E0 over the strict screen interior, independently of
//! card/action eligibility. 00445319..31 then uses source (24,0)-(48,24) while
//! held or (0,0)-(24,24) otherwise. This intentionally retains that original
//! rectangle even though e2mouse.bmp is only24 pixels wide.
//!
//! Real Bevy MouseButtonInput messages populate ButtonInput; the production
//! InputPlugin and presentation composer consume them in schedule order. The
//! final snapshot is a labelled controlled input fixture, not a natural route.
//! No OS window, GPU, game-domain tick or future held-state field is required.
use super::*;
use crate::{
    PlatformRequests,
    runtime::{Actions, CurrentScene, GameHost},
    scene::{PresentationState, Rect, SceneContent, Screen},
};
use bevy::{
    input::{ButtonState, mouse::MouseButtonInput},
    prelude::*,
    window::{PrimaryWindow, WindowFocused, WindowResolution},
};
use std::{path::PathBuf, sync::OnceLock};

fn catalogs() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |path: &str| {
            serde_json::from_slice::<Value>(
                &virtual_life_integration::read(root.join(path)).unwrap(),
            )
            .unwrap()
        };
        let source = read("tests/fixtures/original-final-ending.json");
        assert_eq!(
            source["source"]["sha256"],
            "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
        );
        let rows: Vec<_> = source
            .as_object()
            .unwrap()
            .values()
            .filter_map(Value::as_array)
            .flatten()
            .collect();
        for (address, bytes) in [
            ("00445312", "e8c9460100"),
            ("00445321", "6a18"),
            ("004599E9", "7e23"),
            ("004599EF", "7d1d"),
            ("004599FA", "7e12"),
            ("00459A00", "7d0c"),
            ("00459A02", "8b4114"),
        ] {
            assert!(
                rows.iter()
                    .any(|row| row["address"] == address && row["bytes"] == bytes),
                "frozen original screen/button gate {address}"
            );
        }
        json!({"manifest":read("assets/manifest.json"), "maps":read("assets/catalog/maps.json"),
            "rules":read("assets/catalog/rules.json"),
            "snapshot":read("tests/fixtures/browser-final-combat.json")["state"]})
    })
}

fn draw(host: Res<GameHost>, mut current: ResMut<CurrentScene>) {
    current.0 = crate::presentation::compose(
        &SceneContent {
            manifest: &host.catalogs["manifest"],
            maps: &host.catalogs["maps"],
            rules: &host.catalogs["rules"],
        },
        &host.snapshot,
        &host.ui,
    );
}

fn app(combat_state: u8) -> (App, Entity) {
    let mut host = GameHost::default();
    host.catalogs = catalogs().clone();
    host.snapshot = host.catalogs["snapshot"].clone();
    host.snapshot["pending"]["state"]["combatState"] = json!(combat_state);
    host.snapshot["pending"]["state"]["cardsMoving"] = json!(false);
    host.loading = false;
    host.ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(bevy::input::InputPlugin)
        .add_message::<WindowFocused>()
        .init_resource::<Actions>()
        .init_resource::<CurrentScene>()
        .init_resource::<PlatformRequests>()
        .insert_resource(host)
        .add_plugins(crate::input::InputPlugin)
        .insert_resource(CanvasViewport {
            size: Some((640.0, 480.0)),
            ..Default::default()
        })
        .add_systems(Update, draw);
    // The larger host box lets x640/y480 reach the canvas mapper rather than
    // being discarded first by Bevy's own window-boundary filtering.
    let window = app
        .world_mut()
        .spawn((
            Window {
                resolution: WindowResolution::new(800, 600),
                focused: true,
                ..Default::default()
            },
            PrimaryWindow,
        ))
        .id();
    app.update();
    let card = app
        .world()
        .resource::<CurrentScene>()
        .0
        .controls
        .iter()
        .find(|control| control.id == "final-card-0")
        .unwrap();
    assert_eq!(card.enabled, combat_state == 0);
    assert!(card.hover_when_disabled);
    (app, window)
}

fn sample(app: &mut App, window: Entity, point: Option<(f32, f32)>, held: bool) -> Rect {
    let previous = app
        .world()
        .resource::<ButtonInput<MouseButton>>()
        .pressed(MouseButton::Left);
    app.world_mut()
        .entity_mut(window)
        .get_mut::<Window>()
        .unwrap()
        .set_cursor_position(point.map(|(x, y)| Vec2::new(x, y)));
    if previous != held {
        app.world_mut()
            .write_message(MouseButtonInput {
                button: MouseButton::Left,
                state: if held {
                    ButtonState::Pressed
                } else {
                    ButtonState::Released
                },
                window,
            })
            .unwrap();
    }
    let before = app.world().resource::<GameHost>().snapshot.clone();
    app.update();
    assert_eq!(
        app.world()
            .resource::<ButtonInput<MouseButton>>()
            .pressed(MouseButton::Left),
        held,
        "the native Bevy input resource, not a saved UI flag, owns this sample"
    );
    assert_eq!(app.world().resource::<GameHost>().snapshot, before);
    assert!(
        app.world().resource::<Actions>().0.is_empty(),
        "cursor art must not dispatch a game action"
    );
    let scene = &app.world().resource::<CurrentScene>().0;
    let cursor = scene
        .sprites
        .iter()
        .find(|sprite| sprite.id == "shell-cursor")
        .unwrap();
    assert_eq!(cursor.resource_id, "install/public/e2mouse.bmp");
    cursor.source.unwrap()
}

#[test]
fn final_opening_polls_the_last_escape_record_and_held_right_button() {
    use bevy::input::keyboard::{Key, KeyboardInput};

    let escape_up = (KeyCode::Escape, Key::Escape, ButtonState::Released);
    let other = (
        KeyCode::KeyQ,
        Key::Character("q".into()),
        ButtonState::Pressed,
    );
    for (keys, right, expected) in [
        (vec![escape_up.clone(), other.clone()], false, 0),
        (vec![other, escape_up.clone()], false, 1),
        (
            vec![(KeyCode::Escape, Key::Escape, ButtonState::Pressed)],
            false,
            0,
        ),
        (
            vec![(KeyCode::Enter, Key::Enter, ButtonState::Pressed)],
            false,
            0,
        ),
        (vec![], true, 1),
        (vec![escape_up], true, 1),
    ] {
        let (mut app, window) = app(0);
        app.world_mut().resource_mut::<GameHost>().snapshot["pending"]["state"]["phase"] =
            json!("opening");
        app.update();
        assert!(app.world().resource::<CurrentScene>().0.video.is_some());
        app.world_mut()
            .entity_mut(window)
            .get_mut::<Window>()
            .unwrap()
            .set_cursor_position(Some(Vec2::new(650., 200.)));
        for (key_code, logical_key, state) in keys {
            app.world_mut()
                .write_message(KeyboardInput {
                    key_code,
                    logical_key,
                    state,
                    text: None,
                    repeat: false,
                    window,
                })
                .unwrap();
        }
        if right {
            app.world_mut()
                .write_message(MouseButtonInput {
                    button: MouseButton::Right,
                    state: ButtonState::Pressed,
                    window,
                })
                .unwrap();
        }
        app.update();
        let actions = &app.world().resource::<Actions>().0;
        assert_eq!(actions.len(), expected);
        assert!(
            actions
                .iter()
                .all(|action| matches!(action, crate::scene::Action::Game(value)
            if value["type"] == "battleAction" && value["action"] == "continue"))
        );
    }
}

#[test]
fn final_attack_requires_the_last_mouse_record_to_be_left_release() {
    for right_follows_release in [false, true] {
        let (mut app, window) = app(0);
        app.world_mut()
            .entity_mut(window)
            .get_mut::<Window>()
            .unwrap()
            .set_cursor_position(Some(Vec2::new(400., 414.)));
        app.world_mut()
            .write_message(MouseButtonInput {
                button: MouseButton::Left,
                state: ButtonState::Pressed,
                window,
            })
            .unwrap();
        app.update();

        app.world_mut()
            .write_message(MouseButtonInput {
                button: MouseButton::Left,
                state: ButtonState::Released,
                window,
            })
            .unwrap();
        if right_follows_release {
            app.world_mut()
                .write_message(MouseButtonInput {
                    button: MouseButton::Right,
                    state: ButtonState::Pressed,
                    window,
                })
                .unwrap();
        }
        app.update();

        let attacks = app
            .world()
            .resource::<Actions>()
            .0
            .iter()
            .filter(|action| {
                matches!(action, crate::scene::Action::Game(value)
                if value["type"] == "battleAction" && value["action"] == "attack")
            })
            .count();
        assert_eq!(attacks, usize::from(!right_follows_release));
        let ui = &app.world().resource::<GameHost>().ui;
        assert_eq!(
            ui.runtime.battle_button_release_frame.is_some(),
            !right_follows_release
        );
    }
}

#[test]
fn final_card_selection_uses_the_last_mouse_record_including_wheel() {
    use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
    use bevy::input::touch::TouchPhase;
    use bevy::window::WindowEvent;

    for wheel_last in [false, true] {
        let (mut app, window) = app(0);
        let world = app.world_mut();
        world
            .entity_mut(window)
            .get_mut::<Window>()
            .unwrap()
            .set_cursor_position(Some(Vec2::new(49., 419.)));
        let release = MouseButtonInput {
            button: MouseButton::Left,
            state: ButtonState::Released,
            window,
        };
        let wheel = WindowEvent::MouseWheel(MouseWheel {
            unit: MouseScrollUnit::Pixel,
            x: 0.,
            y: -120.,
            window,
            phase: TouchPhase::Moved,
        });
        let released = WindowEvent::MouseButtonInput(release);
        let batch = if wheel_last {
            [released, wheel]
        } else {
            [wheel, released]
        };
        for record in batch {
            world.write_message(record).unwrap();
        }
        world.write_message(release).unwrap();
        app.update();

        let selects_first_card = app.world().resource::<Actions>().0.iter().any(|action| {
            matches!(action, crate::scene::Action::Game(value)
                if value["type"] == "battleAction" && value["action"] == "selectCard" && value["index"] == 0)
        });
        assert_eq!(selects_first_card, !wheel_last);
    }
}

#[test]
fn final_cursor_raw_left_hold_survives_disabled_card_and_empty_screen_hits() {
    let mut observed = Vec::new();
    let mut expected = Vec::new();
    for state in [11, 12] {
        let (mut app, window) = app(state);
        for (label, point) in [
            ("disabled-card", (40.0, 410.0)),
            ("empty-screen", (320.0, 200.0)),
        ] {
            for held in [false, true, false] {
                let rect = sample(&mut app, window, Some(point), held);
                assert!(
                    app.world().resource::<GameHost>().ui.pressed.is_none(),
                    "{label} cannot acquire an actionable control"
                );
                observed.push((state, label, held, rect));
                expected.push((
                    state,
                    label,
                    held,
                    Rect::new(0, if held { 24 } else { 0 }, 24, 24),
                ));
            }
        }
    }
    // Compare after collecting every real press/release, so a failing BEFORE
    // still exercises both terminal phases and both types of non-actionable hit.
    assert_eq!(
        observed, expected,
        "004599E0 uses the raw held button, not an enabled-control capture"
    );
}

#[test]
fn final_cursor_keeps_the_pressed_cel_at_the_canvas_edges() {
    let (mut app, window) = app(12);
    let points = [
        Some((0.0, 100.0)),
        Some((100.0, 0.0)),
        Some((640.0, 100.0)),
        Some((100.0, 480.0)),
        Some((641.0, 479.0)),
        Some((-1.0, 100.0)),
        None,
    ];
    for point in points {
        assert_eq!(
            sample(&mut app, window, point, true),
            Rect::new(0, 24, 24, 24)
        );
    }
    assert_eq!(
        sample(&mut app, window, Some((40.0, 410.0)), false),
        Rect::new(0, 0, 24, 24),
        "a real release restores the normal source independently of control eligibility"
    );
}
