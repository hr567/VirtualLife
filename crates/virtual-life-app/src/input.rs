//! Ordered browser input, with one physical held-state packet per visible frame.
#![cfg_attr(not(feature = "web-client"), allow(dead_code))]
#[cfg(feature = "web-client")]
use crate::scene::Screen;
use crate::scene::{Action, Rect, SceneControl, SceneFrame, UiAction};
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Source {
    Key(String),
    Mouse,
    Touch(u64),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeldField {
    Left,
    Right,
    Fire,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Held {
    left: bool,
    right: bool,
    fire: bool,
}
impl Held {
    fn packet(self) -> Value {
        json!({"type":"minigameAction","action":"input","left":self.left,"right":self.right,"fire":self.fire})
    }
}
#[derive(Clone)]
struct Capture {
    control: SceneControl,
    held: Option<HeldField>,
    touch_tap: bool,
}
#[derive(Default)]
struct PointerRelease {
    edge: Option<Action>,
    control: Option<SceneControl>,
    double_click: bool,
}
#[derive(Clone, Copy)]
struct TouchHold {
    id: u64,
    origin: (i32, i32),
    started_ms: u64,
    fired: bool,
}
#[derive(bevy::prelude::Resource)]
pub struct ActiveInputs {
    captures: HashMap<Source, Capture>,
    hovered: Option<SceneControl>,
    touch_hold: Option<TouchHold>,
    scope: String,
    last_sent: Held,
    fire_pulse: bool,
    focused: bool,
    last_mouse_point: Option<(i32, i32)>,
    sampled_key: Option<KeySample>,
    reward_key: Option<(u64, bool)>,
    exit_key: Option<KeySample>,
    exit_mouse_release: Option<bool>,
    ending_key: Option<KeySample>,
    ending_speed_during_load: bool,
    reincarnation_mouse_release: Option<bool>,
    n1_mouse_y: Option<(u64, i32)>,
    last_mouse_release: Option<u64>,
    previous_poll_ended_with_release: bool,
    last_touch_tap: Option<(String, u64)>,
}

/// CSS pixels reported by the browser for the actual canvas. Some browsers
/// report a different physical pixel box under DPR emulation or page zoom.
#[derive(bevy::prelude::Resource, Default)]
pub struct CanvasViewport {
    pub size: Option<(f32, f32)>,
    pub margin_pointer: Option<(f32, f32)>,
}
impl Default for ActiveInputs {
    fn default() -> Self {
        Self {
            captures: HashMap::new(),
            hovered: None,
            touch_hold: None,
            scope: String::new(),
            last_sent: Held::default(),
            fire_pulse: false,
            focused: true,
            last_mouse_point: None,
            sampled_key: None,
            reward_key: None,
            exit_key: None,
            exit_mouse_release: None,
            ending_key: None,
            ending_speed_during_load: false,
            reincarnation_mouse_release: None,
            n1_mouse_y: None,
            last_mouse_release: None,
            previous_poll_ended_with_release: false,
            last_touch_tap: None,
        }
    }
}
impl ActiveInputs {
    fn hammer_strike_held(&self) -> bool {
        self.captures.values().any(|capture| {
            capture.control.id == "hammer-field" || capture.control.id.starts_with("hammer-hole-")
        })
    }

    pub(crate) fn take_reward_skip(&mut self, epoch: u64, right_held: bool) -> bool {
        let escape_released = self.reward_key.take().is_some_and(|(owner, released)| owner == epoch && released);
        self.focused && (escape_released || right_held)
    }

    fn begin(&mut self, source: Source, control: SceneControl, game: &str) -> bool {
        if self.captures.contains_key(&source) {
            return false;
        }
        if matches!(source, Source::Touch(_))
            && control.native_scroll.is_some()
            && self.captures.iter().any(|(source, capture)| {
                matches!(source, Source::Touch(_)) && capture.control.id == control.id
            })
        {
            return false;
        }
        let held = held_field(&control, game);
        let mut touch_tap = true;
        if matches!(source, Source::Touch(_)) {
            for (source, capture) in &mut self.captures {
                if matches!(source, Source::Touch(_)) {
                    capture.touch_tap = false;
                    touch_tap = false;
                }
            }
            if !touch_tap {
                self.last_touch_tap = None;
            }
        }
        if held == Some(HeldField::Fire) {
            self.fire_pulse = true;
        }
        self.captures.insert(
            source,
            Capture {
                control,
                held,
                touch_tap,
            },
        );
        true
    }
    fn poll_mouse_double_click(&mut self, last_record_is_release: bool, now: u64) -> bool {
        // 004597A0 samples the end of the previous buffer before filling the
        // current one. Its timestamp is the time of that sample.
        if !std::mem::replace(&mut self.previous_poll_ended_with_release, last_record_is_release) {
            return false;
        }
        self.last_mouse_release.replace(now).is_some_and(|at| now.saturating_sub(at) < 500)
    }
    fn release_pointer(
        &mut self,
        source: &Source,
        point: (i32, i32),
        cancelled: bool,
        scene: &SceneFrame,
        game: &str,
        now: u64,
    ) -> PointerRelease {
        let capture = self.captures.remove(source);
        let mut release = PointerRelease {
            edge: capture
                .as_ref()
                .filter(|capture| capture.held.is_none())
                .and_then(|capture| capture.control.on_release.clone()),
            ..Default::default()
        };
        if cancelled {
            if matches!(source, Source::Touch(_)) {
                self.last_touch_tap = None;
            }
            return release;
        }
        if !(0..640).contains(&point.0) || !(0..480).contains(&point.1) {
            // The original cursor is confined to the game. Browser letterbox
            // releases can end a held input, but are not a first save click.
            self.last_mouse_release = None;
            self.last_touch_tap = None;
            return release;
        }
        let mouse = matches!(source, Source::Mouse);
        let target = hit(
            scene,
            point,
            if mouse {
                HitMode::MouseRelease
            } else {
                HitMode::Touch
            },
        );
        let double_target = hit(scene, point, HitMode::DoubleClick);
        let double_click = if mouse {
            !scene.sampled_mouse_double_click
                && self.last_mouse_release.replace(now).is_some_and(|at| now.saturating_sub(at) < 500)
        } else if matches!(source, Source::Touch(_)) {
            let owned = double_target.as_ref().or(target.as_ref()).filter(|target| {
                capture.as_ref().is_some_and(|capture| {
                    capture.touch_tap
                        && capture.held.is_none()
                        && capture.control.on_press.is_none()
                        && capture.control.id == target.id
                })
            });
            if let Some(target) = owned {
                let previous = self.last_touch_tap.replace((target.id.clone(), now));
                previous.is_some_and(|(id, at)| id == target.id && now.saturating_sub(at) < 500)
            } else {
                self.last_touch_tap = None;
                false
            }
        } else {
            false
        };
        if double_click && double_target.is_some() {
            release.control = double_target;
            release.double_click = true;
            return release;
        }
        release.control = target.filter(|target| {
            !(mouse && target.native_held)
                && target.on_press.is_none()
                && target.native_scroll.is_none()
                && held_field(target, game).is_none()
                && (mouse && native_mouse_button(target)
                    || capture.as_ref().is_some_and(|capture| {
                        capture.held.is_none()
                            && capture.control.on_press.is_none()
                            && capture.control.id == target.id
                    }))
        }).map(|mut control| {
            // Preserve this edge's coordinates: a later touch in the same
            // PreUpdate can already have moved the shared canvas pointer.
            if let Action::Ui(UiAction::ChooseDie { release, .. }) = &mut control.action {
                *release = Some(point);
            }
            control
        });
        release
    }
    fn volume_action(&self, source: &Source, point: (i32, i32), scene: &SceneFrame) -> Option<Action> {
        let mouse = matches!(source, Source::Mouse);
        // 0045A6D0 polls 004599E0 each frame. Mouse presses need not start on
        // the slider; touch adaptation still belongs to the initiating contact.
        if !mouse && !self.captures.get(source).is_some_and(|capture| {
            matches!(capture.control.action, Action::Ui(UiAction::SetVolumeAt { .. }))
        }) { return None; }
        let target = hit(scene, point, if mouse { HitMode::MousePress } else { HitMode::Touch })?;
        matches!(target.action, Action::Ui(UiAction::SetVolumeAt { .. })).then_some(target.action)
    }
    fn scroll_action(
        &self,
        source: &Source,
        point: (i32, i32),
        scene: &SceneFrame,
    ) -> Option<Action> {
        let mouse = matches!(source, Source::Mouse);
        let target = hit(
            scene,
            point,
            if mouse {
                HitMode::MousePress
            } else {
                HitMode::Touch
            },
        )?;
        let scroll = target.native_scroll.as_ref()?;
        if !mouse
            && !self.captures.get(source).is_some_and(|capture| {
                capture.control.id == target.id && capture.control.native_scroll.is_some()
            })
        {
            return None;
        }
        let height = target.bounds.height.max(1);
        // 0045c140 uses the whole track height, then snaps its last arrow-height
        // strip to 100%. It does not subtract the thumb height from this input range.
        let offset = (point.1 - target.bounds.y).max(0) as u32;
        if let Some(step) = scroll.pixel_step {
            let row = (offset / step.max(1)).min(scroll.item_count.saturating_sub(scroll.visible_items));
            let Action::Game(mut value) = target.action else { return None; };
            // Touch events in one frame share the previous scene. Returning to
            // its old row must still override an earlier queued move.
            if mouse && value["index"].as_u64() == Some(u64::from(row)) { return None; }
            value["index"] = json!(row);
            return Some(Action::Game(value));
        }
        let percent = if offset > height.saturating_sub(scroll.top_button_height) {
            100
        } else {
            (offset * 100 / height).min(100)
        };
        let step = (height / scroll.item_count.max(1)).max(1);
        let row = (percent / step).min(scroll.item_count.saturating_sub(scroll.visible_items));
        let Action::Ui(UiAction::SetField { field, mut value }) = target.action else {
            return None;
        };
        if mouse && value["scroll"] == row && value["scrollPercent"] == percent {
            return None;
        }
        value["scroll"] = json!(row);
        value["scrollPercent"] = json!(percent);
        value["elapsed"] = json!(0);
        Some(Action::Ui(UiAction::SetField { field, value }))
    }
    fn held(&self, game: &str) -> Held {
        let mut held = Held::default();
        for capture in self.captures.values() {
            match capture.held {
                Some(HeldField::Left) => held.left = true,
                Some(HeldField::Right) => held.right = true,
                Some(HeldField::Fire) => {}
                _ => {}
            }
        }
        held.fire = self.fire_pulse;
        let _ = game;
        held
    }
    fn packet(&mut self, game: &str) -> Option<Value> {
        let held = self.held(game);
        self.fire_pulse = false;
        self.sampled_key = None;
        self.n1_mouse_y = None;
        if held == self.last_sent && !held.fire {
            return None;
        }
        self.last_sent = held;
        Some(held.packet())
    }
    fn start_touch_hold(&mut self, id: u64, point: (i32, i32), now: u64) {
        self.touch_hold.get_or_insert(TouchHold {
            id,
            origin: point,
            started_ms: now,
            fired: false,
        });
    }
    fn move_touch_hold(&mut self, id: u64, point: (i32, i32)) {
        if self.touch_hold.is_some_and(|hold| {
            hold.id == id
                && !hold.fired
                && ((hold.origin.0 - point.0).abs() > 5 || (hold.origin.1 - point.1).abs() > 5)
        }) {
            self.touch_hold = None;
        }
    }
    /// Both release and browser cancellation must retire this contact's timer.
    fn finish_touch_hold(&mut self, id: u64) -> bool {
        if self.touch_hold.is_some_and(|hold| hold.id == id) {
            return self.touch_hold.take().unwrap().fired;
        }
        false
    }
    fn take_long_touch(&mut self, now: u64) -> Option<u64> {
        let hold = self.touch_hold.as_mut()?;
        if hold.fired || now.saturating_sub(hold.started_ms) < 500 {
            return None;
        }
        hold.fired = true;
        Some(hold.id)
    }
    fn clear(&mut self) {
        self.captures.clear();
        self.hovered = None;
        self.touch_hold = None;
        self.last_sent = Held::default();
        self.fire_pulse = false;
        self.last_mouse_release = None;
        self.previous_poll_ended_with_release = false;
        self.last_touch_tap = None;
    }
}

pub(crate) fn buffered_reward(snapshot: &Value) -> Option<(&Value, &'static str)> {
    let pending = &snapshot["pending"];
    let state = &pending["state"];
    if state["phase"] != "reward" {
        return None;
    }
    match (pending["kind"].as_str(), pending["game"].as_str()) {
        (Some("minigame"), Some("gas" | "tracking" | "fist" | "hammer" | "firebee")) =>
            Some((&state["reward"], "minigameAction")),
        (Some("battle"), Some("ordinary")) => Some((&state["bonus"], "battleAction")),
        _ => None,
    }
}
fn held_field(control: &SceneControl, game: &str) -> Option<HeldField> {
    if !["fist", "firebee"].contains(&game) {
        return None;
    }
    let Action::Game(value) = &control.action else {
        return None;
    };
    if value["type"] != "minigameAction" || value["action"] != "input" {
        return None;
    }
    match control.id.strip_prefix(&format!("{game}-")) {
        Some("left") => Some(HeldField::Left),
        Some("right") => Some(HeldField::Right),
        Some("fire") => Some(HeldField::Fire),
        _ => None,
    }
}
/// Convert a letterboxed window position to the exact original logical pixel grid.
fn logical(width: f32, height: f32, position: (f32, f32)) -> (i32, i32) {
    let scale = (width / 640.0).min(height / 480.0);
    if !scale.is_finite() || scale <= 0.0 {
        return (-1, -1);
    }
    // A nominal 4:3 CSS box can lose one 1/64px layout unit (for example
    // 639.984375 × 480). Its outer painted pixel is still part of the game;
    // a fractional gutter must not turn the top edge into logical row -1.
    let inset = |outer: f32, inner: f32| {
        let value = (outer - inner) / 2.0;
        if value <= 1.0 / 64.0 { 0.0 } else { value }
    };
    let x = (position.0 - inset(width, 640.0 * scale)) / scale;
    let y = (position.1 - inset(height, 480.0 * scale)) / scale;
    (x.floor() as i32, y.floor() as i32)
}
#[derive(Clone, Copy)]
pub(crate) enum HitMode {
    MouseHover,
    MousePress,
    MouseRelease,
    Touch,
    DoubleClick,
}
fn native_mouse_button(control: &SceneControl) -> bool {
    control.native_mouse
        && control.native_scroll.is_none()
        && control.on_press.is_none()
        && control.on_release.is_none()
        && !matches!(&control.action, Action::Game(value)
            if value["type"] == "minigameAction" && value["action"] == "input")
}
pub(crate) fn contains(bounds: Rect, point: (i32, i32), mode: HitMode, native: bool) -> bool {
    if bounds.width == 0 || bounds.height == 0 {
        return false;
    }
    let right = i64::from(bounds.x) + i64::from(bounds.width);
    let bottom = i64::from(bounds.y) + i64::from(bounds.height);
    let (x, y) = (i64::from(point.0), i64::from(point.1));
    match mode {
        // 004599b0/004599e0 use strict interior coordinates for hover/held art.
        HitMode::MouseHover | HitMode::MousePress if native => {
            x > i64::from(bounds.x) && y > i64::from(bounds.y) && x < right && y < bottom
        }
        // 00459a20/00459b00 both call the closed-rectangle 0045aae0.
        HitMode::MouseRelease if native => {
            x >= i64::from(bounds.x) && y >= i64::from(bounds.y) && x <= right && y <= bottom
        }
        HitMode::DoubleClick => {
            x >= i64::from(bounds.x) && y >= i64::from(bounds.y) && x <= right && y <= bottom
        }
        _ => x >= i64::from(bounds.x) && y >= i64::from(bounds.y) && x < right && y < bottom,
    }
}
pub(crate) fn hit(scene: &SceneFrame, point: (i32, i32), mode: HitMode) -> Option<SceneControl> {
    if !(0..640).contains(&point.0) || !(0..480).contains(&point.1) {
        return None;
    }
    scene
        .controls
        .iter()
        .enumerate()
        .filter(|(_, control)| {
            // The native track reacts only while held. Its shared endpoints
            // must not cover the arrow buttons' inclusive release rectangles.
            if (control.touch_only && !matches!(mode, HitMode::Touch))
                || (matches!(mode, HitMode::MouseRelease) && control.native_scroll.is_some())
            {
                return false;
            }
            let bounds = if matches!(mode, HitMode::DoubleClick) {
                let Some(bounds) = control.double_click_bounds else {
                    return false;
                };
                bounds
            } else {
                control.bounds
            };
            (control.enabled || matches!(mode, HitMode::MouseHover) && control.hover_when_disabled)
                && contains(
                    bounds,
                    point,
                    mode,
                    native_mouse_button(control) || control.native_scroll.is_some() || control.native_held,
                )
        })
        .max_by_key(|(index, control)| (control.z, *index))
        .map(|(_, control)| control.clone())
}
fn key_names(physical: &str) -> Vec<String> {
    let canonical = if physical == " " {
        "Space".to_owned()
    } else if physical.len() == 1 && physical.as_bytes()[0].is_ascii_alphabetic() {
        format!("Key{}", physical.to_ascii_uppercase())
    } else if physical.len() == 1 && physical.as_bytes()[0].is_ascii_digit() {
        format!("Digit{physical}")
    } else {
        physical.to_owned()
    };
    let mut names = vec![canonical.clone()];
    if let Some(letter) = canonical.strip_prefix("Key") {
        names.push(letter.to_owned());
        names.push(letter.to_lowercase());
    }
    if let Some(digit) = canonical.strip_prefix("Digit") {
        names.push(digit.to_owned());
    }
    names
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct KeySample {
    key: String,
    down: bool,
    repeat: bool,
}

fn last_native_key_sample(
    inputs: &mut ActiveInputs,
    samples: impl IntoIterator<Item = KeySample>,
) -> Option<KeySample> {
    let mut last = None;
    for sample in samples {
        // 00459b60 reads only the final buffered event, including a release
        // or an unrelated key. Still retire every released browser capture:
        // an overwritten release must not suppress its next physical press.
        if !sample.down {
            inputs.captures.remove(&Source::Key(key_names(&sample.key)[0].clone()));
        }
        last = Some(sample);
    }
    last
}

fn overview_exit(key: Option<&KeySample>, point: (i32, i32), right_released: bool) -> bool {
    key.is_some_and(|key| key.key == "Escape" && key.down)
        || right_released
            && (0..=640).contains(&point.0)
            && (0..=480).contains(&point.1)
}

fn n1_choice_step(mut selection: usize, count: usize, key: Option<&str>, movement: i32) -> usize {
    // 0040B85E..0040B8AC applies Down, mouse up, Up, mouse down in that order.
    if key == Some("ArrowDown") {
        selection = (selection + 1) % count;
    }
    if movement < 0 {
        selection = selection.saturating_sub(1);
    }
    if key == Some("ArrowUp") {
        selection = (selection + count - 1) % count;
    }
    if movement > 0 {
        selection = (selection + 1).min(count - 1);
    }
    selection
}

fn held_action(scene: &SceneFrame, point: (i32, i32)) -> Option<Action> {
    held_button_action(scene, point, false)
}
fn held_button_action(scene: &SceneFrame, point: (i32, i32), right: bool) -> Option<Action> {
    if !(0..640).contains(&point.0) || !(0..480).contains(&point.1) { return None; }
    // Fire/hammer help reads the held flags directly, unlike 004599e0's
    // strict rectangle. Only controls declaring the button use that path.
    let key = if right { "MouseRight" } else { "MouseLeft" };
    if let Some(control) = key_control(scene, &[key.into()], false).filter(|control| control.native_held) {
        return Some(control.on_press.unwrap_or(control.action));
    }
    if right { return None; }
    hit(scene, point, HitMode::MousePress)
        .filter(|control| control.native_held)
        .map(|control| control.on_press.unwrap_or(control.action))
}
fn key_control(scene: &SceneFrame, names: &[String], up: bool) -> Option<SceneControl> {
    scene
        .controls
        .iter()
        .rev()
        .find(|control| {
            control.enabled
                && control.keys.iter().any(|key| {
                    if up {
                        key.strip_suffix(":up")
                            .is_some_and(|key| names.iter().any(|name| name == key))
                    } else {
                        !key.ends_with(":up") && names.contains(key)
                    }
                })
        })
        .cloned()
}

fn poll_quiz_answer(
    scene: &SceneFrame,
    previous: usize,
    point: (i32, i32),
    released: bool,
    double_click: bool,
    key: Option<&KeySample>,
) -> [Option<Action>; 2] {
    use crate::presentation::{choose_answer, submit_answer};
    let rows = || scene.controls.iter().filter_map(|control| {
        let row = control.id.strip_prefix("competition-answer-")?.parse::<usize>().ok()?;
        (row < 4 && control.enabled).then_some((row, control.bounds))
    });
    let mut selected = previous;
    if released {
        // 0044AF55 scans each closed row rectangle before polling the keys.
        for (row, bounds) in rows() {
            if contains(bounds, point, HitMode::MouseRelease, true) {
                if selected == row {
                    return [None, Some(submit_answer(row))];
                }
                selected = row;
            }
        }
    }
    if double_click && let Some((row, _)) = rows()
        .find(|(_, bounds)| contains(*bounds, point, HitMode::DoubleClick, true))
    {
        return [None, Some(submit_answer(row))];
    }
    let key_action = key.and_then(|key| {
        let names = key_names(&key.key);
        let control = key_control(scene, &names, !key.down)?;
        Some(match control.id.as_str() {
            "competition-answer-up" => choose_answer(selected.saturating_sub(1)),
            "competition-answer-down" => choose_answer((selected + 1).min(3)),
            "competition-answer-enter" => submit_answer(selected),
            _ => control.action,
        })
    });
    [(selected != previous).then(|| choose_answer(selected)), key_action]
}

fn hammer_action(control: &SceneControl, point: (i32, i32), mouse: bool) -> Action {
    let Action::Game(value) = &control.action else {
        return control.action.clone();
    };
    if value["type"] == "minigameAction"
        && (value["action"] == "strike" || mouse && value["action"] == "strikeIndex")
    {
        Action::Game(
            json!({"type":"minigameAction","action":"strike","x":point.0.clamp(102,467),"y":point.1.clamp(59,339)}),
        )
    } else {
        control.action.clone()
    }
}

#[cfg(feature = "web-client")]
fn hammer_key_point(action: &Action) -> Option<(i32, i32)> {
    let Action::Game(value) = action else { return None };
    if value["action"] != "strikeIndex" {
        return None;
    }
    let index = value["index"].as_u64()? as usize;
    let &[x, y] = virtual_life_core::hammer::HammerGame::POSITIONS.get(index)?;
    Some((x + 38, y - 28))
}
#[cfg(feature = "web-client")]
mod web {
    use super::*;
    use crate::runtime::{Actions, CurrentScene, DialogPointerSample, ExitDialogFrame, ExitDialogSubmission, GameHost};
    use bevy::{
        input::{
            ButtonState, InputSystems,
            keyboard::{KeyboardFocusLost, KeyboardInput},
            mouse::{MouseButtonInput, MouseWheel},
            touch::{TouchInput, TouchPhase},
        },
        prelude::*,
        window::{CursorOptions, PrimaryWindow, WindowEvent, WindowFocused},
    };

    #[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
    pub struct GameInputSystems;
    pub struct InputPlugin;
    impl Plugin for InputPlugin {
        fn build(&self, app: &mut App) {
            app.init_resource::<ActiveInputs>()
                .init_resource::<CanvasViewport>()
                .add_message::<WindowEvent>()
                .add_systems(
                    PreUpdate,
                    (
                        lifecycle,
                        keyboard_input,
                        pointer_input,
                        wheel_input,
                        touch_input,
                        long_touch,
                        test_input,
                        flush_held,
                    )
                        .chain()
                        .after(InputSystems)
                        .in_set(GameInputSystems),
                )
                .add_systems(
                    Update,
                    post_actions_lifecycle
                        .after(crate::runtime::apply_actions)
                        .before(crate::runtime::advance_game),
                )
                .add_systems(PostUpdate, synchronize_cursor);
        }
    }
    fn s<'a>(v: &'a Value, path: &str) -> &'a str {
        v.pointer(path).and_then(Value::as_str).unwrap_or("")
    }
    fn n(v: &Value, path: &str) -> i32 {
        v.pointer(path).and_then(Value::as_i64).unwrap_or(0) as i32
    }
    fn game(host: &GameHost) -> &str {
        s(&host.snapshot, "/pending/game")
    }
    fn spirit_lottery_active(host: &GameHost) -> bool {
        host.ui.screen == Screen::Game && game(host) == "spiritSlots" && host.error.is_none()
            && !crate::presentation::sequence_active(&host.ui)
    }
    fn fire_polls_input(host: &GameHost) -> bool {
        host.ui.screen == Screen::Game
            && game(host) == "fire"
            && host.snapshot["pending"]["state"]["phase"] == "playing"
            && host.error.is_none()
            && !crate::presentation::sequence_active(&host.ui)
    }
    fn scope(host: &GameHost) -> String {
        format!(
            "{:?}:{}:{}:{}:page={}:options={}:error={}:cue={:?}",
            host.ui.screen,
            s(&host.snapshot, "/pending/kind"),
            game(host),
            s(&host.snapshot, "/pending/state/phase"),
            s(&host.snapshot, "/pending/state/page"),
            s(&host.ui.profile, "/_optionsPage"),
            host.error.is_some(),
            host.ui
                .runtime
                .sequence
                .as_ref()
                .and_then(|q| q.cues.front())
                .map(|cue| cue.serial)
        )
    }
    fn editing(host: &GameHost) -> bool {
        host.ui.profile["_imeActive"].as_bool().unwrap_or(false)
    }
    fn startup_movie(host: &GameHost) -> bool {
        host.ui.runtime.sequence.as_ref().and_then(|queue| queue.cues.front())
            .is_some_and(|cue| cue.kind == "opening")
    }
    fn final_opening_movie(host: &GameHost, scene: &SceneFrame) -> bool {
        host.ui.screen == Screen::Game && game(host) == "final"
            && s(&host.snapshot, "/pending/state/phase") == "opening" && scene.video.is_some()
    }
    fn end_image_active(host: &GameHost) -> bool {
        host.ui.screen == Screen::Game && host.error.is_none()
            && s(&host.snapshot, "/pending/kind") == "ending"
            && s(&host.snapshot, "/pending/state/phase") == "endImage"
    }
    fn active_quiz_phase(host: &GameHost) -> Option<&str> {
        let phase = s(&host.snapshot, "/pending/state/phase");
        (host.ui.screen == Screen::Game && host.error.is_none()
            && host.snapshot["pending"]["kind"] == "competition"
            && matches!(phase, "quizIntro" | "quizQuestion" | "quizResult")).then_some(phase)
    }
    fn blocked(host: &GameHost, _inputs: &ActiveInputs) -> bool {
        // IME owns keyboard text, while canvas buttons remain clickable. A load
        // error replaces the busy overlay with controls that must accept retry.
        host.hidden || host.die_choice_pending() || host.pending_save_exit.is_some()
            || host.exit_dialog_frame.is_some() || host.shell_departure.is_some()
            || host.mission_map_poll_pending()
            || host.save_completion.is_some()
            || host.error.is_none()
                && (host.loading || host.native_load_front.is_some() || crate::presentation::motion_active(&host.ui))
    }

    fn held_game(host: &GameHost) -> bool {
        host.ui.screen == Screen::Game
            && !crate::presentation::sequence_active(&host.ui)
            && ["fist", "firebee"].contains(&game(host))
            && s(&host.snapshot, "/pending/state/phase") == "playing"
    }
    fn release_domain(host: &mut GameHost, focus_lost: bool) {
        if focus_lost && game(host) == "fire" && s(&host.snapshot, "/pending/state/phase") == "playing" {
            let rest = n(&host.snapshot, "/pending/state/bodyRest");
            if rest == 1 || rest == 2 {
                host.send(json!({"type":"minigameAction","action":if rest==1{"releaseLeft"}else{"releaseRight"}}));
            }
        }
        if ["fist", "firebee"].contains(&game(host)) {
            let state = &host.snapshot["pending"]["state"];
            if ["left", "right", "fire"]
                .iter()
                .any(|field| state[*field].as_bool().unwrap_or(false))
            {
                host.send(Held::default().packet());
            }
        }
    }
    fn release_capture_edges(host: &mut GameHost, inputs: &ActiveInputs) {
        let kind = s(&host.snapshot, "/pending/kind").to_owned();
        let current_game = game(host).to_owned();
        for capture in inputs.captures.values() {
            if let Some(Action::Game(value)) = &capture.control.on_release {
                let same = kind == "ending" && value["type"] == "endingAction"
                    || current_game == "fire" && value["type"] == "minigameAction";
                if same {
                    host.send(value.clone());
                }
            }
        }
    }
    fn reconcile(host: &mut GameHost, inputs: &mut ActiveInputs) {
        let next = scope(host);
        let changed = inputs.scope != next;
        let reset_poll = changed || host.hidden || !inputs.focused;
        if host.ui.screen != Screen::Game || host.hidden || !inputs.focused || host.error.is_some()
            || buffered_reward(&host.snapshot).is_none()
        {
            inputs.reward_key = None;
        }
        if !inputs.focused || !host.n1_dialogue_first_poll_pending() {
            host.n1_dialogue_input = Default::default();
        }
        if reset_poll {
            host.shell_load_pointer = None;
            host.ui.runtime.new_game_guide_input = Default::default();
            inputs.exit_key = None;
            inputs.exit_mouse_release = None;
            if host.exit_dialog_frame.as_ref().is_some_and(|frame| frame.submission == ExitDialogSubmission::Response) {
                host.exit_dialog_frame = None;
            }
            inputs.ending_key = None;
            host.status_preview_input = Default::default();
            inputs.ending_speed_during_load = false;
            inputs.reincarnation_mouse_release = None;
            host.quiz_welcome_mouse_release = false;
            if host.reincarnation_poll.as_ref().is_some_and(|poll| !poll.rendered) {
                host.reincarnation_poll = None;
            }
        }
        if changed || blocked(host, inputs) {
            release_capture_edges(host, inputs);
            // Loading can pause a fire iteration while the mouse is still held.
            let focus_lost = host.hidden || !inputs.focused;
            release_domain(host, focus_lost);
            inputs.clear();
            // Exit confirmation polls before its first complete draw. Keep the
            // sampled button art while its graphics are still being loaded.
            if reset_poll || host.ui.screen != Screen::ExitConfirm || !host.loading {
                host.ui.pressed = None;
                host.ui.hover = None;
            }
            host.ui.runtime.allocation_held = None;
        }
        inputs.scope = next;
        host.ui.runtime.hammer_strike_held = inputs.hammer_strike_held();
        if !inputs.focused || host.hidden || !crate::presentation::motion_active(&host.ui) {
            host.ui.runtime.motion_hud = Default::default();
        }
    }
    fn lifecycle(
        windows: Query<&Window, With<PrimaryWindow>>,
        mut focus: MessageReader<WindowFocused>,
        mut lost: MessageReader<KeyboardFocusLost>,
        mut host: ResMut<GameHost>,
        mut inputs: ResMut<ActiveInputs>,
    ) {
        let was_focused = inputs.focused;
        for event in focus.read() {
            inputs.focused = event.focused;
        }
        let lost_event = lost.read().count() > 0;
        if let Ok(window) = windows.single() {
            inputs.focused = window.focused;
        }
        if lost_event || was_focused && !inputs.focused {
            host.cancel_die_choice();
            release_capture_edges(&mut host, &inputs);
            release_domain(&mut host, true);
            inputs.clear();
            host.shell_load_pointer = None;
            host.ui.runtime.new_game_guide_input = Default::default();
            host.n1_dialogue_input = Default::default();
            inputs.exit_key = None;
            inputs.exit_mouse_release = None;
            if host.ui.screen == Screen::ExitConfirm {
                host.ui.pressed = None;
                host.ui.hover = None;
            }
            if host.exit_dialog_frame.as_ref().is_some_and(|frame| frame.submission == ExitDialogSubmission::Response) {
                host.exit_dialog_frame = None;
            }
            inputs.ending_key = None;
            inputs.reward_key = None;
            host.status_preview_input = Default::default();
            inputs.ending_speed_during_load = false;
            inputs.reincarnation_mouse_release = None;
            host.quiz_welcome_mouse_release = false;
            if host.reincarnation_poll.as_ref().is_some_and(|poll| !poll.rendered) {
                host.reincarnation_poll = None;
            }
        }
        reconcile(&mut host, &mut inputs);
    }
    fn post_actions_lifecycle(mut host: ResMut<GameHost>, mut inputs: ResMut<ActiveInputs>) {
        reconcile(&mut host, &mut inputs);
    }
    fn map_active(host: &GameHost) -> bool {
        host.ui.screen == Screen::Game
            && host.snapshot["pending"].is_null()
            && !crate::presentation::motion_active(&host.ui)
            && !crate::presentation::sequence_active(&host.ui)
            && !host.hidden
            && !host.loading
            && host.error.is_none()
    }
    fn n1_event_active(host: &GameHost) -> bool {
        host.ui.screen == Screen::Game
            && host.error.is_none()
            && !crate::presentation::sequence_active(&host.ui)
    }
    fn emit(actions: &mut Actions, action: Action) {
        actions.0.push_back(action);
    }
    fn key_event(
        key: &str,
        down: bool,
        repeat: bool,
        scene: &SceneFrame,
        host: &mut GameHost,
        inputs: &mut ActiveInputs,
        actions: &mut Actions,
    ) {
        let names = key_names(key);
        let source = Source::Key(names[0].clone());
        if !down {
            if !host.hidden
                && names.iter().any(|key| key == "Escape")
                && host
                    .ui
                    .runtime
                    .sequence
                    .as_ref()
                    .and_then(|q| q.cues.front())
                    .is_some_and(|cue| cue.kind == "prologue")
            {
                emit(actions, Action::Ui(UiAction::AdvancePresentation));
                return;
            }
            if let Some(capture) = inputs.captures.remove(&source) {
                if capture.held.is_none() {
                    if let Some(action) = capture.control.on_release {
                        emit(actions, action);
                    }
                }
            }
            if !host.hidden && !editing(host) {
                if let Some(control) = key_control(scene, &names, true) {
                    emit(actions, control.action);
                }
            }
            return;
        }
        if down && !repeat && host.ui.profile["_nameDialog"].as_bool().unwrap_or(false) {
            if names[0] == "Enter" {
                emit(actions, Action::Ui(UiAction::ConfirmName));
            }
            if names[0] == "Escape" {
                emit(actions, Action::Ui(UiAction::CancelName));
            }
            return;
        }
        if host.hidden || editing(host) || !inputs.focused {
            return;
        }
        if !repeat && let Some(action) = host.battle_transition_shortcut(&names[0]) {
            emit(actions, Action::Game(json!({"type":"battleAction","action":action})));
            return;
        }
        if blocked(host, inputs) {
            return;
        }
        if map_active(host) {
            if !repeat {
                if names[0] == "KeyF" {
                    let previous = crate::presentation::map_fps_visible(&host.ui);
                    host.ui.runtime.map_fps_toggle = Some(crate::scene::MapFpsToggle {
                        previous,
                        through_frame: None,
                    });
                    let value = !host.ui.profile["_showFps"].as_bool().unwrap_or(false);
                    host.ui.profile["_showFps"] = json!(value);
                }
                if let Some(letter) = names[0].strip_prefix("Key").filter(|v| v.len() == 1) {
                    let codes = [
                        "workstar",
                        "dollarok",
                        "longlife",
                        "hpisok",
                        "myexp",
                        "ethicok",
                        "addint",
                        "mycharm",
                        "strengthhigh",
                        "ilovework",
                    ];
                    let mut buffer = s(&host.ui.profile, "/_secretBuffer").to_owned();
                    buffer.push_str(&letter.to_lowercase());
                    if codes.contains(&buffer.as_str()) {
                        emit(actions, Action::Game(json!({"type":"cheat","code":buffer})));
                        buffer.clear();
                    } else if !codes.iter().any(|code| code.starts_with(&buffer)) {
                        buffer.clear();
                    }
                    host.ui.profile["_secretBuffer"] = json!(buffer);
                }
            }
        }
        if repeat {
            return;
        }
        if let Some(control) = key_control(scene, &names, false) {
            let strike = if game(host) == "hammer" {
                hammer_key_point(&control.action)
            } else {
                None
            };
            if strike.is_some() && inputs.hammer_strike_held() {
                return;
            }
            if inputs.begin(source, control.clone(), game(host)) {
                if let Some(point) = strike {
                    host.ui.pointer = point;
                }
                host.mark_ui_click(&control);
                if held_field(&control, game(host)).is_none() {
                    emit(actions, control.on_press.unwrap_or(control.action));
                }
            }
        }
    }
    fn workshop_polls_key(host: &GameHost) -> bool {
        host.ui.screen == Screen::Game
            && host.snapshot["nativeView"]["kind"] == "equipmentWorkshop"
    }

    fn stat_shop_active(host: &GameHost) -> bool {
        host.ui.screen == Screen::Game && host.snapshot["nativeView"]["kind"] == "statShop"
    }

    fn inventory_confirmation_active(host: &GameHost) -> bool {
        host.ui.screen == Screen::Game && host.snapshot["pending"]["kind"] == "inventory"
            && host.snapshot["pending"]["state"]["confirmDrop"] == true
    }

    fn confirm_key(key: &str) -> bool {
        matches!(key, "KeyY" | "Y" | "y" | "Enter")
    }

    fn keyboard_input(
        keys: Res<ButtonInput<KeyCode>>,
        mut events: MessageReader<KeyboardInput>,
        scene: Res<CurrentScene>,
        mut host: ResMut<GameHost>,
        mut inputs: ResMut<ActiveInputs>,
        mut actions: ResMut<Actions>,
    ) {
        let mut samples: Vec<_> = events.read().map(|event| KeySample {
            key: format!("{:?}", event.key_code),
            down: event.state == ButtonState::Pressed,
            repeat: event.repeat,
        }).collect();
        if fire_polls_input(&host) {
            samples.extend(take_test_keys(&mut host));
            inputs.sampled_key = last_native_key_sample(&mut inputs, samples.into_iter().filter(|sample| !sample.repeat));
            return;
        }
        if spirit_lottery_active(&host) {
            samples.extend(take_test_keys(&mut host));
            inputs.sampled_key = last_native_key_sample(&mut inputs, samples.into_iter().filter(|key| !key.repeat));
            return;
        }
        if host.ui.screen == Screen::Game && host.error.is_none()
            && buffered_reward(&host.snapshot).is_some()
        {
            samples.extend(take_test_keys(&mut host));
            if inputs.focused && !host.hidden && !editing(&host)
                && let Some(key) = last_native_key_sample(&mut inputs, samples.into_iter().filter(|key| !key.repeat))
            {
                inputs.reward_key = Some((host.audio_epoch, !key.down && key.key == "Escape"));
            }
            return;
        }
        if host.n1_dialogue_first_poll_pending() {
            samples.extend(take_test_keys(&mut host));
            if inputs.focused && !editing(&host) {
                if let Some(key) = last_native_key_sample(&mut inputs, samples.into_iter().filter(|key| !key.repeat)) {
                    host.n1_dialogue_input.key_confirm = key.down && key.key == "Enter";
                }
            } else {
                host.n1_dialogue_input.key_confirm = false;
            }
            return;
        }
        if host.error.is_none() && crate::presentation::new_game_guide_active(&host.ui) {
            samples.extend(take_test_keys(&mut host));
            if inputs.focused && !host.hidden && !editing(&host) {
                if let Some(key) = last_native_key_sample(&mut inputs, samples.into_iter().filter(|key| !key.repeat)) {
                    host.ui.runtime.new_game_guide_input.key_confirm =
                        key.down && matches!(key.key.as_str(), "Enter" | "Space" | "Escape");
                }
            } else {
                host.ui.runtime.new_game_guide_input.key_confirm = false;
            }
            return;
        }
        if host.error.is_none() && crate::presentation::mission_input_phase(&host.ui).is_some() {
            samples.extend(take_test_keys(&mut host));
            if inputs.focused && !host.hidden && !editing(&host) {
                if let Some(key) = last_native_key_sample(&mut inputs, samples.into_iter().filter(|key| !key.repeat)) {
                    host.ui.runtime.mission_input.key_confirm =
                        key.down && matches!(key.key.as_str(), "Enter" | "Escape");
                }
            } else {
                host.ui.runtime.mission_input.key_confirm = false;
            }
            return;
        }
        if host.status_preview_active() {
            samples.extend(take_test_keys(&mut host));
            if inputs.focused && !host.hidden && !editing(&host)
                && let Some(key) = last_native_key_sample(&mut inputs, samples.into_iter().filter(|key| !key.repeat))
            {
                host.status_preview_input.key_exit = matches!((key.key.as_str(), key.down), ("Enter", true) | ("Escape", false));
            }
            return;
        }
        if end_image_active(&host) || host.reincarnation_active() {
            samples.extend(take_test_keys(&mut host));
            if inputs.focused && !host.hidden && !editing(&host) {
                // 00452D4B is the first poll after the asset and palette are
                // ready. Releases and unrelated keys still overwrite a press.
                if let Some(sample) = last_native_key_sample(&mut inputs, samples.into_iter().filter(|sample| !sample.repeat)) {
                    inputs.ending_key = Some(sample);
                }
                if end_image_active(&host) && !blocked(&host, &inputs)
                    && scene.0.controls.iter().any(|control| control.id == "ending-end-continue" && control.enabled)
                {
                    inputs.sampled_key = inputs.ending_key.take();
                }
            }
            return;
        }
        if !keys.pressed(KeyCode::KeyS) || !inputs.focused || host.hidden || editing(&host) {
            inputs.ending_speed_during_load = false;
        } else if host.loading && keys.just_pressed(KeyCode::KeyS)
            && scene.0.controls.iter().any(|control| control.id == "ending-summary-speed")
        {
            inputs.ending_speed_during_load = true;
        } else if inputs.ending_speed_during_load && !blocked(&host, &inputs) {
            // Resume the existing hold as soon as its scene can accept input.
            inputs.ending_speed_during_load = false;
            samples.insert(0, KeySample { key: "KeyS".into(), down: true, repeat: false });
        }
        let workshop = workshop_polls_key(&host);
        let stat_shop = stat_shop_active(&host);
        let overview = host.ui.screen == Screen::MapOverview;
        let inventory_confirm = inventory_confirmation_active(&host);
        let exit_confirm = host.ui.screen == Screen::ExitConfirm && host.error.is_none();
        let dialog_shortcut = inventory_confirm || exit_confirm;
        let housing_selection = crate::presentation::housing_selection_active(&host.snapshot, &host.ui);
        let relationship_question = host.relationship_question_key().is_some();
        let quiz = active_quiz_phase(&host).is_some();
        let poll_with_mouse = map_active(&host) || workshop || stat_shop || overview || dialog_shortcut
            || housing_selection || relationship_question || quiz
            || host.relationship_notice_kind().is_some() || host.relationship_selection_active() || n1_event_active(&host)
            && (crate::presentation::n1_choice_options(&host.snapshot).is_some()
                || crate::presentation::native_event_dialogue(&host.snapshot));
        let saves = host.ui.screen == Screen::Saves && host.error.is_none();
        let opening = startup_movie(&host);
        let final_movie = final_opening_movie(&host, &scene.0);
        let minigame = game(&host);
        let minigame_polls_last_key = host.ui.screen == Screen::Game
            && host.error.is_none()
            && !crate::presentation::sequence_active(&host.ui)
            && matches!((minigame, s(&host.snapshot, "/pending/state/phase")),
                ("fist" | "firebee" | "gas", "playing"));
        let scene_polls_last_key = host.battle_transition_shortcut("Enter").is_some()
            || host.battle_transition_shortcut("F1").is_some() || scene.0.controls.iter().any(|control| {
            control.enabled
                && matches!(control.id.as_str(), "help-exit" | "battle-start" | "battle-help" | "battle-help-next"
                    | "competition-run-left" | "competition-run-right")
        });
        let mut opening_escape_held = keys.pressed(KeyCode::Escape);
        if opening {
            for sample in take_test_keys(&mut host) {
                if sample.key == "Escape" {
                    opening_escape_held = sample.down;
                } else {
                    samples.push(sample);
                }
            }
        } else if minigame_polls_last_key {
            let directions_are_held = held_game(&host);
            let help_is_held = minigame == "fist";
            samples.extend(take_test_keys(&mut host));
            samples.retain(|sample| !sample.repeat);
            if let Some(last) = samples.pop() {
                // 004599A0 reads the held direction and boxing help keys.
                // The buffered queries at 00459B60/00459BA0 see only the last edge.
                samples.retain(|sample| {
                    let held = directions_are_held && matches!(sample.key.as_str(), "ArrowLeft" | "ArrowRight")
                        || help_is_held && sample.key == "F1";
                    if !held && !sample.down {
                        inputs.captures.remove(&Source::Key(key_names(&sample.key)[0].clone()));
                    }
                    held
                });
                samples.push(last);
            }
        } else if poll_with_mouse || saves || final_movie || scene_polls_last_key
            || host.snapshot["pending"]["kind"] == "relationship"
            || scene.0.key.starts_with("school:question:")
        {
            // Keep injected keyboard edges in the same sample, before the
            // pointer poll. The later test_input system sees an empty value.
            samples.extend(take_test_keys(&mut host));
            if scene_polls_last_key || workshop || stat_shop || overview || quiz || exit_confirm {
                // Native buffered key queries observe hardware edges without typematic repeats.
                samples.retain(|sample| !sample.repeat);
            }
            let mut accepted = Vec::new();
            if saves && host.ui.saves.confirm {
                // Enter and Escape are supported independently as Web dialog
                // shortcuts. Native Y/N still use the last DirectInput record.
                accepted.extend(samples.iter().take(samples.len().saturating_sub(1))
                    .filter(|sample| matches!(sample.key.as_str(), "Enter" | "Escape"))
                    .cloned());
            }
            let shortcut = dialog_shortcut.then(|| samples.iter().rev().find(|sample| {
                sample.down && !sample.repeat && matches!(sample.key.as_str(), "Enter" | "Escape")
            }).cloned()).flatten();
            let native = last_native_key_sample(&mut inputs, samples);
            if dialog_shortcut && !native.as_ref().is_some_and(|key|
                key.down && matches!(key.key.as_str(), "KeyY" | "KeyN" | "Y" | "N" | "y" | "n"))
            {
                // Preserve the Web shortcuts alongside the native Y/N poll.
                accepted.extend(shortcut.or(native));
            } else {
                accepted.extend(native);
            }
            samples = accepted;
        }
        let save_key = saves && samples.last().is_some_and(|sample| sample.down && matches!(
            (host.ui.saves.confirm, sample.key.as_str()),
            (false, "Enter") | (true, "KeyY" | "KeyN" | "Y" | "N" | "y" | "n")
        ));
        if poll_with_mouse || save_key || final_movie {
            inputs.sampled_key = samples.pop();
        }
        for sample in samples {
            key_event(
                &sample.key,
                sample.down,
                sample.repeat,
                &scene.0,
                &mut host,
                &mut inputs,
                &mut actions,
            );
        }
        // The original reads the held state after the input batch, including a
        // hold that began before the opening queue or video was ready.
        if opening && opening_escape_held && inputs.focused && !host.hidden && !editing(&host)
        {
            emit(&mut actions, Action::Ui(UiAction::AdvancePresentation));
        }
        if keys.pressed(KeyCode::F1) && !keys.just_pressed(KeyCode::F1)
            && inputs.focused && !blocked(&host, &inputs) && !editing(&host)
        {
            if let Some(control) = key_control(&scene.0, &["F1".into()], false)
                .filter(|control| control.id == "fist-help")
            {
                emit(&mut actions, control.action);
            }
        }
    }
    fn take_test_keys(host: &mut GameHost) -> Vec<KeySample> {
        let value = host.ui.profile["_testKey"].take();
        let values = if let Value::Array(values) = value { values } else { vec![value] };
        values.into_iter().filter_map(|value| Some(KeySample {
            key: value["key"].as_str()?.to_owned(),
            down: value["down"].as_bool().unwrap_or(true),
            repeat: value["repeat"].as_bool().unwrap_or(false),
        })).collect()
    }
    fn test_input(
        scene: Res<CurrentScene>,
        mut host: ResMut<GameHost>,
        mut inputs: ResMut<ActiveInputs>,
        mut actions: ResMut<Actions>,
    ) {
        for sample in take_test_keys(&mut host) {
            key_event(
                &sample.key,
                sample.down,
                sample.repeat,
                &scene.0,
                &mut host,
                &mut inputs,
                &mut actions,
            );
        }
    }
    fn hover(
        host: &mut GameHost,
        inputs: &mut ActiveInputs,
        target: Option<&SceneControl>,
        actions: &mut Actions,
    ) {
        if inputs.hovered.as_ref().map(|control| &control.id) != target.map(|control| &control.id) {
            if let Some(previous) = inputs.hovered.take() {
                if let Some(action) = previous.on_leave {
                    emit(actions, action);
                }
            }
            if let Some(target) = target {
                if let Some(action) = &target.on_hover {
                    emit(actions, action.clone());
                }
                inputs.hovered = Some(target.clone());
            }
        }
        host.ui.hover = target.map(|control| control.id.clone());
    }
    fn press(
        source: Source,
        point: (i32, i32),
        mouse: bool,
        scene: &SceneFrame,
        host: &mut GameHost,
        inputs: &mut ActiveInputs,
        actions: &mut Actions,
    ) {
        let mut target = hit(
            scene,
            point,
            if mouse {
                HitMode::MousePress
            } else {
                HitMode::Touch
            },
        );
        if !mouse && target.is_none() {
            // A touch may start in the wider activation region, but cannot
            // activate it until that same contact has completed a second tap.
            target = hit(scene, point, HitMode::DoubleClick);
        }
        if !mouse
            && host
                .ui
                .runtime
                .sequence
                .as_ref()
                .and_then(|q| q.cues.front())
                .is_some_and(|cue| ["opening", "prologue"].contains(&cue.kind.as_str()))
        {
            // Touch has no Escape key; tapping the movie provides the same
            // skip action without changing the original desktop hitboxes.
            target = scene
                .controls
                .iter()
                .find(|c| c.id == "native-presentation-continue")
                .cloned();
            if let Some(control) = target.as_mut() {
                control.on_press = Some(control.action.clone());
            }
        }
        if game(host) == "hammer" && s(&host.snapshot, "/pending/state/phase") == "playing" {
            if inputs.hammer_strike_held() {
                return;
            }
            if let Some(control) = target.as_mut() {
                let action = hammer_action(control, point, mouse);
                host.ui.pointer = hammer_key_point(&action)
                    .unwrap_or((point.0.clamp(102, 467), point.1.clamp(59, 339)));
                control.action = action.clone();
                control.on_press = Some(action);
            }
        }
        if let Some(control) = target {
            host.ui.pressed = Some(control.id.clone());
            if inputs.begin(source, control.clone(), game(host)) {
                if held_field(&control, game(host)).is_none() {
                    if control.on_press.is_some() {
                        host.mark_ui_click(&control);
                    }
                    if let Some(action) = control.on_press {
                        // Mouse sliders update through the current held-button sample.
                        if !mouse
                            || !control.native_held
                                && !matches!(action, Action::Ui(UiAction::SetVolumeAt { .. }))
                        {
                            emit(actions, action);
                        }
                    }
                }
            }
        }
    }
    fn activate_double_click(control: SceneControl, host: &mut GameHost, actions: &mut Actions) {
        if let Some(action) = control.on_double_click.clone() {
            host.mark_ui_click(&control);
            emit(actions, action);
        } else if let Action::Ui(UiAction::SelectSave(slot)) = control.action {
            if host.ui.saves.parent_return == Screen::Menu {
                let mut clicked = control.clone();
                clicked.id = "load-selected".into();
                host.mark_ui_click(&clicked);
            }
            emit(actions, Action::Ui(UiAction::ActivateSaveSlot(slot)));
        }
    }
    fn release(
        source: &Source,
        point: (i32, i32),
        cancelled: bool,
        scene: &SceneFrame,
        host: &mut GameHost,
        inputs: &mut ActiveInputs,
        actions: &mut Actions,
    ) -> bool {
        let released =
            inputs.release_pointer(source, point, cancelled, scene, game(host), host.ui.time_ms);
        let activated = released.control.is_some();
        if let Some(edge) = released.edge {
            emit(actions, edge);
        }
        if let Some(control) = released.control {
            if matches!(source, Source::Touch(_)) && host.ui.screen == Screen::ExitConfirm
                && let Action::Ui(action @ (UiAction::ConfirmExit | UiAction::CancelExit)) = &control.action
            {
                host.exit_dialog_frame = Some(ExitDialogFrame {
                    action: action.clone(),
                    pointer: point,
                    hover: host.ui.hover.clone(),
                    pressed: Some(control.id.clone()),
                    released_back: control.id == "options-back",
                    submission: ExitDialogSubmission::Response,
                });
                return activated;
            }
            if matches!(source, Source::Touch(_)) && host.ui.screen == Screen::Saves && !host.ui.saves.confirm
                && matches!(control.id.as_str(), "save-selected" | "load-selected")
            {
                host.ui.saves.activation_released = true;
            }
            if matches!(source, Source::Mouse)
                && matches!(&control.action, Action::Ui(UiAction::RelationshipAnswerClick { .. }))
            {
                // 00438E9D checks every row in order, including both ends of
                // each rectangle. A later selection does not erase an answer.
                let mut double_pending = released.double_click;
                for row in &scene.controls {
                    if !row.enabled || !matches!(&row.action, Action::Ui(UiAction::RelationshipAnswerClick { .. })) {
                        continue;
                    }
                    if contains(row.bounds, point, HitMode::MouseRelease, true) {
                        emit(actions, row.action.clone());
                    }
                    if double_pending
                        && row.double_click_bounds.is_some_and(|bounds| contains(bounds, point, HitMode::DoubleClick, true))
                        && let Some(action) = &row.on_double_click
                    {
                        emit(actions, action.clone());
                        double_pending = false;
                    }
                }
            } else if released.double_click {
                activate_double_click(control, host, actions);
            } else if host.ui.screen == Screen::MainOptions
                && matches!(control.action, Action::Ui(UiAction::SetLengthPreset(_)))
            {
                let mode = if matches!(source, Source::Mouse) { HitMode::MouseRelease } else { HitMode::Touch };
                host.stage_main_options_length_release(scene, point, mode);
            } else if !matches!(control.action, Action::Ui(UiAction::SetField { .. }))
                || !host.apply_profile_field_release(scene, point, if matches!(source, Source::Mouse) {
                    HitMode::MouseRelease
                } else { HitMode::Touch })
            {
                if host.stage_shell_departure(&control, point) {
                    return activated;
                }
                host.mark_ui_click(&control);
                let mouse = matches!(source, Source::Mouse);
                if mouse && matches!(control.action, Action::Ui(UiAction::OpenMission)) {
                    host.ui.runtime.mission_open_release = true;
                }
                let mut action = if mouse && control.id.starts_with("relationship-offer-")
                    && matches!(&control.action, Action::Game(value) if value["action"] == "selectOffer")
                {
                    let mut action = control.action;
                    if let Action::Game(value) = &mut action {
                        value["action"] = json!("releaseOffer");
                        value["hoverIndex"] = json!(crate::presentation::relationship_offer_at(point));
                    }
                    action
                } else if mouse && control.id == "relationship-continue"
                    && host.relationship_notice_kind() == Some(1)
                {
                    let mut action = control.action;
                    if let Action::Game(value) = &mut action {
                        value["index"] = json!(crate::presentation::relationship_offer_release_at(point));
                    }
                    action
                } else if mouse && control.id.starts_with("native-stat-")
                    && host.snapshot["nativeView"]["kind"] == "statShop"
                {
                    // 0042C270 draws the inclusive release before checking the strict hover.
                    host.ui.runtime.stat_shop_release = Some(control.id.clone());
                    if contains(control.bounds, point, HitMode::MouseHover, true) {
                        control.action
                    } else {
                        Action::Noop
                    }
                } else if mouse && matches!(control.action, Action::Ui(UiAction::AdjustAllocation { .. })) {
                    // 0045A186 draws the release crop but retains the held bit
                    // from the preceding allocation poll.
                    let held = host.ui.runtime.allocation_held.as_deref() == Some(control.id.as_str());
                    host.ui.runtime.allocation_release = Some(control.id.clone());
                    if held { control.action } else { Action::Noop }
                } else if mouse && control.id == "native-equipment-description" {
                    crate::presentation::purchase_description_release(
                        &host.snapshot,
                        &host.ui,
                        &host.catalogs["manifest"]["_nativeUi"]["common"],
                        point,
                    ).unwrap_or(control.action)
                } else {
                    control.action
                };
                if mouse && let Action::Game(value) = &mut action
                    && value["type"] == "relationshipAction"
                    && contains(crate::scene::RELATIONSHIP_EXIT_BOUNDS, point, HitMode::MouseRelease, true)
                {
                    value["exitButtonReleased"] = json!(true);
                }
                if mouse && host.ui.runtime.mission_input.return_poll && map_active(host) {
                    host.ui.runtime.mission_input.released_control = Some(control.id);
                } else if host.ui.screen == Screen::Help
                    && (matches!(action, Action::Ui(UiAction::Back))
                        || matches!(&action, Action::Ui(UiAction::SetField { field, .. }) if field == "_help"))
                {
                    host.help_released_control = Some(control.id);
                }
                emit(actions, action);
            }
        }
        host.ui.pressed = inputs
            .captures
            .values()
            .next()
            .map(|capture| capture.control.id.clone());
        activated
    }
    fn move_volume(
        source: &Source,
        point: (i32, i32),
        scene: &SceneFrame,
        host: &GameHost,
        inputs: &ActiveInputs,
        actions: &mut Actions,
    ) {
        if let Some(action @ Action::Ui(UiAction::SetVolumeAt { level, pixel })) =
            inputs.volume_action(source, point, scene)
        {
            if !matches!(source, Source::Mouse) || level != i32::from(host.ui.volume)
                || host.ui.runtime.volume_thumb_pixel != Some(pixel)
            {
                emit(actions, action);
            }
        }
    }
    fn apply_sampled_key(
        sample: Option<KeySample>,
        scene: &SceneFrame,
        host: &mut GameHost,
        inputs: &mut ActiveInputs,
        actions: &mut Actions,
    ) {
        if let Some(sample) = sample {
            key_event(&sample.key, sample.down, sample.repeat, scene, host, inputs, actions);
        }
    }

    fn poll_n1_choice(
        host: &mut GameHost,
        inputs: &mut ActiveInputs,
        actions: &mut Actions,
        key: Option<&str>,
        pointer_y: Option<i32>,
        released: bool,
    ) {
        use crate::presentation::{event_choice_selection, event_choice_value, n1_choice_options};
        let Some(options) = n1_choice_options(&host.snapshot) else { return; };
        let revision = host.snapshot["revision"].as_u64().unwrap_or(0);
        let previous = std::mem::replace(&mut inputs.n1_mouse_y, pointer_y.map(|y| (revision, y)));
        let movement = previous.zip(pointer_y)
            .filter(|((entry, _), _)| *entry == revision)
            .map_or(0, |((_, old_y), y)| y - old_y);
        if movement == 0 && !released && !matches!(key, Some("ArrowUp" | "ArrowDown" | "Enter")) {
            return;
        }
        let count = options.len();
        let (scope, previous) = event_choice_selection(&host.snapshot, &host.ui, count);
        let selection = n1_choice_step(previous, count, key, movement);
        let option = &options[selection];
        let submit = key == Some("Enter") || released;
        if submit && option["disabled"] != true {
            emit(actions, Action::Game(json!({"type":"chooseOption","index":option["index"]})));
        } else if selection != previous {
            // 0040B84E draws the old arrow before the four directional checks.
            host.ui.runtime.n1_choice_arrow_row = Some(previous);
            host.ui.profile["_eventChoice"] = event_choice_value(&scope, selection);
        }
    }

    fn last_native_mouse_record<'a>(
        records: impl Iterator<Item = &'a WindowEvent>,
        window: Entity,
        buttons: &[MouseButtonInput],
        button: MouseButton,
    ) -> Option<bool> {
        // Winit emits a cursor position before button events. Only actual
        // motion should replace the last buffered button or wheel record.
        records.filter_map(|event| match event {
            WindowEvent::MouseButtonInput(event) if event.window == window =>
                Some(event.button == button && event.state == ButtonState::Released),
            WindowEvent::CursorMoved(event) if event.window == window
                && event.delta.is_some_and(|delta| delta != Vec2::ZERO) => Some(false),
            WindowEvent::MouseWheel(event) if event.window == window => Some(false),
            _ => None,
        }).last().or_else(|| buttons.iter().rev().find(|event| event.window == window)
            .map(|event| event.button == button && event.state == ButtonState::Released))
    }

    fn poll_exit_dialog(
        host: &mut GameHost,
        inputs: &mut ActiveInputs,
        scene: &SceneFrame,
        mouse: Option<DialogPointerSample>,
        mouse_record: Option<bool>,
        key: Option<KeySample>,
    ) {
        if !inputs.focused || host.hidden || editing(host)
            || host.exit_dialog_frame.as_ref().is_some_and(|frame| frame.submission != ExitDialogSubmission::Response)
        {
            return;
        }
        // Keep the final record from each device while the parent frame is held.
        if key.is_some() {
            inputs.exit_key = key;
        }
        if mouse_record.is_some() {
            inputs.exit_mouse_release = mouse_record;
        }
        let keyboard = inputs.exit_key.as_ref().filter(|key| key.down)
            .and_then(|key| key_control(scene, &key_names(&key.key), false));
        let released = mouse.filter(|sample| sample.released)
            .and_then(|sample| hit(scene, sample.point, HitMode::MouseRelease));
        let pressed = released.clone().or_else(|| mouse.filter(|sample| sample.held)
            .and_then(|sample| hit(scene, sample.point, HitMode::MousePress)));
        if let Some(sample) = mouse {
            host.ui.pointer = sample.point;
            host.ui.runtime.mouse_left_down = sample.held;
            inputs.last_mouse_point = Some(sample.point);
            host.ui.hover = hit(scene, sample.point, HitMode::MouseHover).map(|control| control.id);
            host.ui.pressed = pressed.as_ref().map(|control| control.id.clone());
        }
        let confirms = |control: &&SceneControl| control.action == Action::Ui(UiAction::ConfirmExit);
        let selected = released.as_ref().filter(confirms).or_else(|| keyboard.as_ref().filter(confirms))
            .or(released.as_ref()).or(keyboard.as_ref());
        host.exit_dialog_frame = selected.and_then(|control| {
            let Action::Ui(action @ (UiAction::ConfirmExit | UiAction::CancelExit)) = &control.action else {
                return None;
            };
            Some(ExitDialogFrame {
                action: action.clone(),
                pointer: host.ui.pointer,
                hover: host.ui.hover.clone(),
                pressed: host.ui.pressed.clone(),
                released_back: released.as_ref().is_some_and(|control| control.id == "options-back"),
                submission: ExitDialogSubmission::Response,
            })
        });
        if !host.loading {
            inputs.exit_key = None;
            inputs.exit_mouse_release = None;
        }
    }

    fn poll_reincarnation(
        host: &mut GameHost,
        inputs: &mut ActiveInputs,
        scene: &SceneFrame,
        point: (i32, i32),
        mouse: Option<bool>,
        touch_captured: bool,
        left_held: bool,
    ) {
        use crate::{runtime::ReincarnationPoll, scene::REINCARNATION_BUTTONS};
        if host.hidden || !inputs.focused || editing(host)
            || host.reincarnation_poll.as_ref().is_some_and(|poll| poll.rendered)
        {
            return;
        }
        if !touch_captured {
            host.ui.pointer = point;
            inputs.last_mouse_point = Some(point);
            if mouse.is_some() {
                inputs.reincarnation_mouse_release = mouse;
            }
        }
        let [Some(yes), Some(no)] = REINCARNATION_BUTTONS.map(|id| {
            scene.controls.iter().find(|control| control.id == id && control.enabled)
        }) else { return };
        let bounds = [yes.bounds, no.bounds];
        let inside = |mode| bounds.iter().position(|bounds| contains(*bounds, point, mode, true));
        let release = (!touch_captured && inputs.reincarnation_mouse_release == Some(true))
            .then(|| inside(HitMode::MouseRelease)).flatten();
        let key = inputs.ending_key.as_ref().filter(|sample| sample.down).and_then(|sample| match sample.key.as_str() {
            "KeyY" | "Y" | "y" => Some(0),
            "KeyN" | "N" | "n" => Some(1),
            _ => None,
        });
        let button_frames = if touch_captured { None } else {
            let hover = inside(HitMode::MouseHover);
            let pressed = release.or_else(|| left_held.then(|| inside(HitMode::MousePress)).flatten());
            Some([0, 1].map(|i| if pressed == Some(i) { 2 } else { u32::from(hover == Some(i)) }))
        };
        // 0041C23E..0041C263 gives No the final word for both devices.
        let choice = if release == Some(1) || key == Some(1) { Some(1) } else { release.or(key) };
        host.reincarnation_poll = Some(ReincarnationPoll { button_frames, choice, rendered: false });
        if !host.loading {
            inputs.ending_key = None;
            inputs.reincarnation_mouse_release = None;
        }
    }

    fn pointer_input(
        windows: Query<(Entity, &Window), With<PrimaryWindow>>,
        viewport: Res<CanvasViewport>,
        time: Res<Time<bevy::time::Real>>,
        buttons: Res<ButtonInput<MouseButton>>,
        mut events: MessageReader<MouseButtonInput>,
        mut window_events: MessageReader<WindowEvent>,
        scene: Res<CurrentScene>,
        mut host: ResMut<GameHost>,
        mut inputs: ResMut<ActiveInputs>,
        mut actions: ResMut<Actions>,
    ) {
        // Consume the browser edges for capture cleanup even when the scene
        // grants activation only to the last device record.
        let edges = events.read().copied().collect::<Vec<_>>();
        let pointer_records = window_events.read();
        let mut sample = inputs.sampled_key.take();
        host.fire_buttons = None;
        host.ui.runtime.mouse_left_down = false;
        host.ui.runtime.allocation_release = None;
        let Ok((window_entity, window)) = windows.single() else { return };
        let (width, height) = viewport.size.unwrap_or((window.width(), window.height()));
        let window_point = window.cursor_position().map(|p| (p.x, p.y));
        let point = window_point.map(|p| logical(width, height, p)).unwrap_or((-1, -1));
        let touch_captured = inputs.captures.keys().any(|source| matches!(source, Source::Touch(_)));
        if spirit_lottery_active(&host) {
            if !touch_captured {
                host.ui.pointer = point;
                inputs.last_mouse_point = Some(point);
            }
            let key_stop = !editing(&host) && sample.is_some_and(|key| {
                key.down && matches!(key.key.as_str(), "Enter" | "Space" | "Escape")
            });
            // These are the only two device queries after the spinning flip.
            // A later wheel or mouse motion can cover the left button release.
            let mouse_stop = !key_stop && !touch_captured && viewport.margin_pointer.is_none()
                && (0..=640).contains(&point.0) && (0..=480).contains(&point.1)
                && last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left) == Some(true);
            if inputs.focused && !blocked(&host, &inputs) && (key_stop || mouse_stop)
                && let Some(control) = scene.0.controls.iter().find(|control| control.id == "spirit-stop" && control.enabled)
            {
                emit(&mut actions, control.action.clone());
            }
            return;
        }
        if host.n1_dialogue_first_poll_pending() {
            if inputs.focused && !touch_captured {
                if let Some(released) = last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left) {
                    host.n1_dialogue_input.mouse_release = released && viewport.margin_pointer.is_none()
                        && (0..=640).contains(&point.0) && (0..=480).contains(&point.1);
                }
            } else {
                host.n1_dialogue_input.mouse_release = false;
            }
            return;
        }
        if host.loading && host.error.is_none()
            && let Some(background) = match host.ui.screen {
                Screen::Menu => Some("menu-background"),
                Screen::Profile => Some("profile-background"),
                Screen::MainOptions => Some("main-options-background"),
                _ => None,
            }
            && scene.0.sprites.iter().any(|sprite| sprite.id == background)
        {
            if inputs.focused && !host.hidden && !touch_captured {
                let record = last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left);
                let released = record.unwrap_or_else(|| host.shell_load_pointer.is_some_and(|sample| sample.released));
                host.ui.pointer = point;
                host.shell_load_pointer = Some(DialogPointerSample {
                    point,
                    released: released && viewport.margin_pointer.is_none(),
                    held: buttons.pressed(MouseButton::Left),
                });
            }
            return;
        }
        if host.ui.screen == Screen::ExitConfirm && host.error.is_none() {
            let record = (!touch_captured).then(|| {
                last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left)
            }).flatten();
            let mouse = (!touch_captured).then_some(DialogPointerSample {
                point,
                released: record.or(inputs.exit_mouse_release) == Some(true),
                held: buttons.pressed(MouseButton::Left),
            });
            poll_exit_dialog(&mut host, &mut inputs, &scene.0, mouse, record, sample);
            return;
        }
        if host.error.is_none() && crate::presentation::new_game_guide_active(&host.ui) {
            if inputs.focused && !host.hidden && !touch_captured {
                host.ui.pointer = point;
                inputs.last_mouse_point = Some(point);
                if let Some(released) = last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left) {
                    host.ui.runtime.new_game_guide_input.mouse_release = released && viewport.margin_pointer.is_none()
                        && (0..=640).contains(&point.0) && (0..=480).contains(&point.1);
                }
            } else {
                host.ui.runtime.new_game_guide_input.mouse_release = false;
            }
            return;
        }
        if host.error.is_none() && crate::presentation::mission_input_phase(&host.ui).is_some() {
            if inputs.focused && !host.hidden && !touch_captured {
                let input = &mut host.ui.runtime.mission_input;
                input.point = Some(point);
                if let Some(released) = last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left) {
                    input.mouse_release = released && viewport.margin_pointer.is_none()
                        && (0..640).contains(&point.0) && (0..480).contains(&point.1);
                }
            } else {
                host.ui.runtime.mission_input.mouse_release = false;
            }
            return;
        }
        if host.error.is_none() && crate::presentation::polls_return_mouse(&host.ui, &scene.0) {
            if !host.hidden && inputs.focused && !touch_captured {
                host.ui.pointer = point;
                inputs.last_mouse_point = Some(point);
                host.ui.runtime.mouse_left_down = buttons.pressed(MouseButton::Left);
                // 0041003E reads the mouse after the award's final poll at 0044C754.
                if let Some(released) = last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left) {
                    host.ui.runtime.competition_return_release = released && viewport.margin_pointer.is_none();
                }
            } else {
                host.ui.runtime.competition_return_release = false;
            }
            return;
        }
        let battle_mouse = !touch_captured && inputs.focused
            && host.ui.screen == Screen::Game
            && host.snapshot["pending"]["kind"] == "battle"
            && host.snapshot["pending"]["game"] == "ordinary"
            && host.snapshot["pending"]["state"]["phase"] == "playing"
            && !blocked(&host, &inputs);
        if !battle_mouse {
            host.battle_pointer = None;
        }
        if host.status_preview_active() {
            if inputs.focused && !host.hidden && !touch_captured {
                host.status_preview_input.pointer = Some(point);
                if let Some(released) = last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left) {
                    host.status_preview_input.mouse_release = released;
                }
            }
            return;
        }
        if host.reincarnation_active() {
            // 00459844 clamps the accumulated motion before the cursor is drawn.
            let point = viewport.margin_pointer.or(window_point).map_or(host.ui.pointer, |position| {
                let (x, y) = logical(width, height, position);
                (x.clamp(0, 639), y.clamp(0, 479))
            });
            let mouse = last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left);
            poll_reincarnation(&mut host, &mut inputs, &scene.0, point, mouse,
                touch_captured, buttons.pressed(MouseButton::Left));
            return;
        }
        if active_quiz_phase(&host) == Some("quizIntro") {
            if host.hidden || !inputs.focused || editing(&host) {
                return;
            }
            if !touch_captured {
                host.ui.pointer = point;
                inputs.last_mouse_point = Some(point);
                host.ui.runtime.mouse_left_down = buttons.pressed(MouseButton::Left);
                // 0044B624 first drains the device buffer after resources load.
                // A later motion, button, or wheel record replaces the release.
                if let Some(released) = last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left) {
                    host.quiz_welcome_mouse_release = released && viewport.margin_pointer.is_none()
                        && (0..640).contains(&point.0) && (0..480).contains(&point.1);
                }
            }
            if !blocked(&host, &inputs)
                && let Some(control) = scene.0.controls.iter().find(|c| c.enabled && c.id == "competition-continue")
            {
                let released = std::mem::take(&mut host.quiz_welcome_mouse_release) && !touch_captured;
                let confirm = sample.is_some_and(|key| key.down && key.key == "Enter");
                if released || confirm {
                    emit(&mut actions, control.action.clone());
                }
            }
            return;
        }
        if blocked(&host, &inputs) {
            if host.ui.screen == Screen::Game && !host.hidden && inputs.focused && !touch_captured
                && host.error.is_none() && crate::presentation::motion_active(&host.ui)
            {
                let point = if viewport.margin_pointer.is_some() { (-1, -1) } else { point };
                crate::presentation::sample_motion_hud(&mut host.ui, point,
                    buttons.pressed(MouseButton::Left), buttons.just_released(MouseButton::Left));
            }
            return;
        }
        if fire_polls_input(&host) {
            if !inputs.focused || editing(&host) {
                return;
            }
            // 0044FBE1 checks the last keyboard record before the held mouse
            // buttons. Even a matched key with no action suppresses the mouse.
            let key = sample.as_ref().map(|key| (key.key.as_str(), key.down));
            let action = match key {
                Some(("ArrowLeft", true)) => Some("left"),
                Some(("ArrowRight", true)) => Some("right"),
                Some(("ArrowLeft", false)) => Some("releaseLeft"),
                Some(("ArrowRight", false)) => Some("releaseRight"),
                _ => None,
            };
            if let Some(action) = action {
                emit(&mut actions, Action::Game(json!({"type":"minigameAction","action":action})));
                sample = None;
            } else if !matches!(key, Some(("Escape", false) | ("Space" | "F1", true))) && !touch_captured {
                host.fire_buttons = Some(virtual_life_core::fire::FireButtons {
                    left: buttons.pressed(MouseButton::Left),
                    right: buttons.pressed(MouseButton::Right),
                });
            }
            if host.snapshot["pending"]["state"]["rewardStarted"] != true {
                return;
            }
        }
        if matches!(active_quiz_phase(&host), Some("quizQuestion" | "quizResult")) {
            let result = active_quiz_phase(&host) == Some("quizResult");
            if !inputs.focused || editing(&host) {
                return;
            }
            let in_canvas = !touch_captured && viewport.margin_pointer.is_none()
                && (0..640).contains(&point.0) && (0..480).contains(&point.1);
            let released = in_canvas
                && last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left) == Some(true);
            if !touch_captured {
                host.ui.pointer = point;
                inputs.last_mouse_point = Some(point);
                host.ui.runtime.mouse_left_down = buttons.pressed(MouseButton::Left);
            }
            if result {
                // 0044B910 and 0044B921 check the final mouse and keyboard records.
                let confirm = sample.is_some_and(|key| key.down && key.key == "Enter");
                if (released || confirm)
                    && let Some(control) = scene.0.controls.iter().find(|c| c.enabled && c.id == "competition-continue")
                {
                    emit(&mut actions, control.action.clone());
                }
                return;
            }
            let now = if host.test_clock { host.ui.time_ms } else { time.elapsed().as_millis() as u64 };
            let double_click = inputs.poll_mouse_double_click(released, now) && in_canvas;
            for action in poll_quiz_answer(&scene.0, crate::presentation::selected_answer(&host.ui),
                point, released, double_click, sample.as_ref()).into_iter().flatten()
            {
                emit(&mut actions, action);
            }
            return;
        }
        if host.ui.screen == Screen::MapOverview {
            if !touch_captured {
                host.ui.pointer = point;
                inputs.last_mouse_point = Some(point);
            }
            let right_released = !touch_captured
                && last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Right) == Some(true);
            if inputs.focused && !editing(&host) && overview_exit(sample.as_ref(), point, right_released) {
                // 00402DC7 checks Escape after the flip, then 00402DE4
                // falls back to the last in-bounds right-button release.
                emit(&mut actions, Action::Ui(UiAction::Back));
            }
            return;
        }
        if workshop_polls_key(&host) && inputs.focused && !editing(&host)
            && let Some(key) = sample.as_ref()
        {
            let selector = s(&host.snapshot, "/nativeView/mode").is_empty();
            let enter = !selector && key.key == "Enter" && key.down && !key.repeat;
            let escape = key.key == "Escape" && key.down == selector;
            if enter || escape {
                // Exit is latched for this iteration, including mouse samples it still consumes.
                sample = None;
                let action = crate::presentation::equipment_keyboard_exit(&host.snapshot, &host.ui, enter);
                emit(&mut actions, action);
            }
        }
        if final_opening_movie(&host, &scene.0) {
            // 004540A2 inspects the last key record. 004540B1 reads the
            // current right button directly, independently of cursor bounds.
            let escape_released = sample.is_some_and(|key| key.key == "Escape" && !key.down);
            if inputs.focused
                && host.snapshot["pending"]["state"]["pendingContinue"] != true
                && (escape_released || buttons.pressed(MouseButton::Right))
                && let Some(control) = key_control(&scene.0, &["Escape".into()], true)
            {
                emit(&mut actions, control.action);
            }
            return;
        }
        let native_map = map_active(&host);
        let returning_from_mission = native_map && host.ui.runtime.mission_input.return_poll;
        let sampled_release = native_map || scene.0.sampled_mouse_release;
        let final_attack = scene.0.controls.iter().find(|control| control.id == "final-attack");
        let native_choice = n1_event_active(&host)
            && crate::presentation::n1_choice_options(&host.snapshot).is_some();
        let native_dialogue = n1_event_active(&host)
            && crate::presentation::native_event_dialogue(&host.snapshot);
        if end_image_active(&host) {
            if !touch_captured {
                host.ui.pointer = point;
                inputs.last_mouse_point = Some(point);
            }
            let confirm = sample.is_some_and(|key| key.down && matches!(key.key.as_str(), "Escape" | "Space" | "Enter"));
            let held = !touch_captured && (0..640).contains(&point.0) && (0..480).contains(&point.1)
                && (buttons.pressed(MouseButton::Left) || buttons.pressed(MouseButton::Right));
            if inputs.focused && !editing(&host) && (confirm || held)
                && let Some(control) = scene.0.controls.iter().find(|control| control.id == "ending-end-continue" && control.enabled)
            {
                emit(&mut actions, control.action.clone());
            }
            return;
        }
        let last_button = edges.iter().rposition(|event| event.window == window_entity);
        let native_mouse = if !touch_captured
            && (sampled_release || native_choice || native_dialogue)
        {
            last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left)
        } else {
            None
        };
        let buffered_mission_release = returning_from_mission && native_mouse.is_none()
            && host.ui.runtime.mission_input.mouse_release && inputs.focused && !touch_captured;
        let native_release = native_mouse == Some(true) || buffered_mission_release;
        if stat_shop_active(&host) {
            let key = sample.take();
            if host.ui.runtime.stat_shop_growth.is_none() && inputs.focused && !editing(&host)
                && key.is_some_and(|key| key.key == "Escape" && !key.down)
            {
                // 0042C6BC and 0042C92B consume the first poll's keys before 0042CD95.
                let repolled = native_release
                    && last_button.is_some_and(|i| edges[i].button == MouseButton::Left && edges[i].state == ButtonState::Released)
                    && hit(&scene.0, point, HitMode::MouseRelease)
                        .is_some_and(|control| matches!(control.id.as_str(), "native-yes" | "native-no"));
                if !repolled {
                    emit(&mut actions, crate::presentation::request_stat_shop_exit(&host.snapshot, false));
                }
            }
        }
        if battle_mouse {
            // The combat loop tests this poll after updating cooldown and
            // dealing. The controls still describe the previous submission.
            let released = native_mouse.unwrap_or_else(|| {
                host.battle_pointer.is_some_and(|previous| previous.point == point && previous.left_released)
            });
            host.battle_pointer = Some(virtual_life_core::battle::BattlePointerSample {
                point,
                left_released: released,
                left_held: buttons.pressed(MouseButton::Left),
            });
        }
        let over_final_attack = final_attack.is_some_and(|control| {
            contains(control.bounds, point, HitMode::MouseRelease, true)
        });
        if native_release && over_final_attack {
            // 0044481E draws the button before checking whether an attack
            // can begin. Disabled controls still show the sampled release.
            host.ui.runtime.battle_button_release_frame =
                Some(host.ui.runtime.frame_number.saturating_add(1));
        }
        if native_release && host.snapshot["pending"]["kind"] == "inventory"
            && host.snapshot["pending"]["state"]["confirmDrop"] != true
        {
            // The button draws its release crop before the item-count check.
            host.ui.runtime.inventory_action_release = scene.0.controls.iter().find(|control| {
                (matches!(control.id.as_str(), "inventory-use" | "inventory-action-wear" | "inventory-action-unequip")
                    || !control.enabled && matches!(control.id.as_str(), "inventory-drop" | "inventory-action-drop"))
                    && contains(control.bounds, point, HitMode::MouseRelease, true)
            }).map(|control| control.id.clone());
        }
        if native_choice || native_dialogue {
            let key = sample.as_ref()
                .filter(|s| s.down && !s.repeat && inputs.focused && !editing(&host))
                .map(|s| s.key.as_str());
            let in_canvas = !touch_captured && viewport.margin_pointer.is_none()
                && (0..640).contains(&point.0) && (0..480).contains(&point.1);
            let released = native_release && in_canvas;
            if native_choice {
                let pointer_y = if touch_captured {
                    None
                } else if let Some((_, y)) = viewport.margin_pointer {
                    Some(logical(width, height, (0.0, y)).1.clamp(0, 479))
                } else {
                    in_canvas.then_some(point.1)
                };
                poll_n1_choice(&mut host, &mut inputs, &mut actions, key, pointer_y, released);
            } else if key == Some("Enter") || released {
                if let Some(control) = scene.0.controls.iter().find(|c| c.id == "event-continue" && c.enabled) {
                    emit(&mut actions, control.action.clone());
                }
            }
            return;
        }
        if touch_captured {
            if returning_from_mission {
                host.ui.runtime.mission_input = Default::default();
            }
            apply_sampled_key(sample, &scene.0, &mut host, &mut inputs, &mut actions);
            return;
        }
        let relationship_poll = host.relationship_question_key().is_some() || host.relationship_notice_kind().is_some()
            || host.relationship_selection_active();
        if relationship_poll && sample.as_ref().is_some_and(|key| key.key != "Escape" || key.down) {
            // 00438DF9..00438E74 checks answer keys before the mouse rows.
            apply_sampled_key(sample.take(), &scene.0, &mut host, &mut inputs, &mut actions);
        }
        // 004599E0 observes the sampled button even over disabled cards or
        // empty space. It does not use the actionable-control capture below.
        host.ui.runtime.mouse_left_down = buttons.pressed(MouseButton::Left);
        // A held strike owns both the impact and the displayed hammer position.
        let moved = inputs.last_mouse_point != Some(point);
        inputs.last_mouse_point = Some(point);
        if !inputs.hammer_strike_held()
            && (returning_from_mission || moved
                || buttons.just_pressed(MouseButton::Left)
                || buttons.just_released(MouseButton::Left))
        {
            host.ui.pointer = point;
        }
        let target = hit(&scene.0, point, HitMode::MouseHover);
        let hover_target = target.as_ref().filter(|control| {
            // 0045A1A9 draws the held HUD button without setting its tooltip flag.
            !native_map || !buttons.pressed(MouseButton::Left)
                || !matches!(control.id.as_str(), "hud-0" | "hud-1" | "hud-2" | "hud-3")
                || host.ui.hover.as_deref() == Some(control.id.as_str())
        });
        hover(&mut host, &mut inputs, hover_target, &mut actions);
        if buttons.pressed(MouseButton::Left) {
            if let Some(action) = held_action(&scene.0, point) {
                emit(&mut actions, action);
            }
            // Native scrollbars follow a held mouse even when the press began
            // outside their track; touch contacts still require their own capture.
            if let Some(action) = inputs.scroll_action(&Source::Mouse, point, &scene.0) {
                emit(&mut actions, action);
            }
            host.ui.pressed = hit(&scene.0, point, HitMode::MousePress)
                .as_ref()
                .filter(|control| native_mouse_button(control))
                .map(|control| control.id.clone())
                .or_else(|| {
                    inputs
                        .captures
                        .get(&Source::Mouse)
                        .filter(|capture| !native_mouse_button(&capture.control))
                        .map(|capture| capture.control.id.clone())
                });
        }
        if point != (-1, -1) {
            if buttons.pressed(MouseButton::Left) {
                move_volume(
                    &Source::Mouse,
                    point,
                    &scene.0,
                    &host,
                    &inputs,
                    &mut actions,
                );
            }
        }
        let double_click = if scene.0.sampled_mouse_double_click {
            let release_in_canvas = native_release && (0..640).contains(&point.0) && (0..480).contains(&point.1);
            let now = if host.test_clock { host.ui.time_ms } else { time.elapsed().as_millis() as u64 };
            // 00459B00 tests the current cursor after that poll and takes
            // priority over a slot's single-click region.
            if inputs.poll_mouse_double_click(release_in_canvas, now) && !touch_captured {
                hit(&scene.0, point, HitMode::DoubleClick)
            } else {
                None
            }
        } else {
            None
        };
        let saves = host.ui.screen == Screen::Saves && host.error.is_none();
        let save_confirmation = saves && host.ui.saves.confirm;
        let inventory_confirm = inventory_confirmation_active(&host);
        let release_hit = if (saves || inventory_confirm) && native_release {
            hit(&scene.0, point, HitMode::MouseRelease)
        } else { None };
        if saves && !save_confirmation && release_hit.as_ref().is_some_and(|control|
            matches!(control.id.as_str(), "save-selected" | "load-selected"))
        {
            host.ui.saves.activation_released = true;
        }
        let mut activated = false;
        if crate::presentation::housing_selection_active(&host.snapshot, &host.ui) {
            let direction = sample.as_ref().filter(|key| !key.down).and_then(|key| match key.key.as_str() {
                "ArrowLeft" => Some(-1),
                "ArrowRight" => Some(1),
                _ => None,
            });
            if direction.is_some() {
                sample = None;
            }
            let buying = native_release && hit(&scene.0, point, HitMode::MouseRelease)
                .is_some_and(|control| control.id == "native-housing-yes");
            if !buying {
                let host = &mut *host;
                let content = crate::scene::SceneContent {
                    manifest: &host.catalogs["manifest"],
                    maps: &host.catalogs["maps"],
                    rules: &host.catalogs["rules"],
                };
                activated = crate::presentation::poll_housing_selection(
                    &content, &host.snapshot, &mut host.ui, point, native_release,
                    buttons.pressed(MouseButton::Left), direction,
                );
            }
        }
        if inventory_confirm {
            host.inventory_confirm_release = release_hit.as_ref().map(|control| control.id.clone());
            if let Some(key) = sample.take() {
                // 004251E0 tests Yes click, Y, No click, then N.
                let pointer_first = release_hit.as_ref().is_some_and(|control|
                    control.id == "inventory-confirm-yes" || control.id == "inventory-confirm-no"
                        && !(key.down && confirm_key(&key.key)));
                if !pointer_first {
                    let before = actions.0.len();
                    apply_sampled_key(Some(key), &scene.0, &mut host, &mut inputs, &mut actions);
                    activated = actions.0.len() != before;
                }
            }
        }
        if saves && let Some(key) = sample.take()
        {
            let pointer_first = if save_confirmation {
                // 00425216 checks the Yes button, Y, the No button, then N.
                release_hit.as_ref().is_some_and(|control| match control.action {
                    Action::Ui(UiAction::ConfirmSave) => true,
                    Action::Ui(UiAction::CancelSave) => !matches!(key.key.as_str(), "KeyY" | "Y" | "y"),
                    _ => false,
                })
            } else {
                let selected = host.ui.saves.selected;
                // The EXE scans rows in order. In a row it checks double-click,
                // then Enter for the selected row, then a single mouse release.
                double_click.as_ref().is_some_and(|control|
                    matches!(control.action, Action::Ui(UiAction::SelectSave(slot)) if slot <= selected))
                    || release_hit.as_ref().is_some_and(|control|
                        matches!(control.action, Action::Ui(UiAction::SelectSave(slot)) if slot < selected))
            };
            if !pointer_first {
                let before = actions.0.len();
                apply_sampled_key(Some(key), &scene.0, &mut host, &mut inputs, &mut actions);
                activated = actions.0.len() != before;
            }
        }
        if !activated && let Some(control) = double_click {
            activate_double_click(control, &mut host, &mut actions);
            activated = true;
        }
        let release_consumed = activated;
        if buffered_mission_release && !release_consumed {
            activated |= release(&Source::Mouse, point, false, &scene.0, &mut host, &mut inputs, &mut actions);
        }
        for (i, event) in edges.into_iter().enumerate() {
            if event.window != window_entity { continue; }
            match (event.button, event.state) {
                (MouseButton::Left, ButtonState::Pressed) => press(
                    Source::Mouse, point, true, &scene.0, &mut host, &mut inputs, &mut actions,
                ),
                (MouseButton::Left, ButtonState::Released) => {
                    let cancelled = release_consumed
                        || sampled_release && !(native_release && last_button == Some(i));
                    activated |= release(
                        &Source::Mouse, point, cancelled, &scene.0, &mut host, &mut inputs, &mut actions,
                    );
                }
                (MouseButton::Right, ButtonState::Pressed) => {
                    if let Some(control) = key_control(&scene.0, &["MouseRight".into()], false)
                        .filter(|control| !control.native_held)
                    {
                        emit(&mut actions, control.action);
                    }
                }
                _ => {}
            }
        }
        if native_release && host.snapshot["pending"]["kind"] == "allocation"
            && host.ui.runtime.allocation_release != host.ui.runtime.allocation_held
        {
            host.ui.runtime.allocation_held = None;
        }
        if buttons.pressed(MouseButton::Right) && buffered_reward(&host.snapshot).is_none() {
            if let Some(action) = held_button_action(&scene.0, point, true) {
                emit(&mut actions, action);
            }
        }
        // 00414EE0 returns for a valid mouse action before checking Enter,
        // toggling the frame rate, or feeding the cheat-code prefix.
        if !activated || relationship_poll {
            // 004392B9 checks Escape release after any answer has been resolved.
            apply_sampled_key(sample, &scene.0, &mut host, &mut inputs, &mut actions);
        }
        if returning_from_mission {
            // Keep the sampled button art and pointer together until 00414F92's
            // first interactive map has reached the canvas.
            host.stage_mission_map_poll(&mut actions);
        }
        let back_release = release_hit.as_ref().is_some_and(|control| control.id == "save-back");
        if saves && let Some(exit) = actions.0.iter().find_map(|action| match action {
            Action::Ui(action @ (UiAction::ConfirmSave | UiAction::CancelSave)) if save_confirmation => Some(action.clone()),
            Action::Ui(UiAction::Back) if back_release && !save_confirmation => Some(UiAction::Back),
            _ => None,
        }) {
            // 004251E0 draws the sampled pointer state even if the keyboard
            // chooses the opposite button. The caller submits before exiting.
            let pressed = release_hit.or_else(|| {
                if !touch_captured && buttons.pressed(MouseButton::Left) {
                    hit(&scene.0, point, HitMode::MousePress)
                } else {
                    None
                }
            });
            if exit == UiAction::ConfirmSave {
                host.save_pointer = Some(DialogPointerSample {
                    point,
                    released: native_release,
                    held: buttons.pressed(MouseButton::Left),
                });
            }
            host.stage_save_exit(exit, target.map(|control| control.id), pressed.map(|control| control.id));
        }
    }
    fn wheel_input(
        mut events: MessageReader<MouseWheel>,
        scene: Res<CurrentScene>,
        host: Res<GameHost>,
        inputs: Res<ActiveInputs>,
        mut actions: ResMut<Actions>,
    ) {
        for event in events.read() {
            if blocked(&host, &inputs) || editing(&host) || !inputs.focused {
                continue;
            }
            let key = if event.y > 0.0 {
                "WheelUp"
            } else if event.y < 0.0 {
                "WheelDown"
            } else {
                continue;
            };
            if let Some(control) = key_control(&scene.0, &[key.to_owned()], false) {
                emit(&mut actions, control.action);
            }
        }
    }
    fn touch_input(
        mut events: MessageReader<TouchInput>,
        windows: Query<&Window, With<PrimaryWindow>>,
        viewport: Res<CanvasViewport>,
        scene: Res<CurrentScene>,
        mut host: ResMut<GameHost>,
        mut inputs: ResMut<ActiveInputs>,
        mut actions: ResMut<Actions>,
    ) {
        let Ok(window) = windows.single() else { return };
        let (width, height) = viewport.size.unwrap_or((window.width(), window.height()));
        for event in events.read() {
            let point = logical(width, height, (event.position.x, event.position.y));
            let source = Source::Touch(event.id);
            if blocked(&host, &inputs) {
                continue;
            }
            host.fire_buttons = None;
            host.ui.pointer = point;
            match event.phase {
                TouchPhase::Started => {
                    if host.reincarnation_active()
                        && host.reincarnation_poll.as_ref().is_some_and(|poll| poll.choice.is_none())
                    {
                        host.reincarnation_poll = None;
                    }
                    if key_control(&scene.0, &["MouseRight".into()], false).is_some() {
                        inputs.start_touch_hold(event.id, point, host.ui.time_ms);
                    }

                    let target = hit(&scene.0, point, HitMode::Touch);
                    hover(&mut host, &mut inputs, target.as_ref(), &mut actions);
                    press(
                        source.clone(),
                        point,
                        false,
                        &scene.0,
                        &mut host,
                        &mut inputs,
                        &mut actions,
                    );
                    if let Some(action) = inputs.scroll_action(&source, point, &scene.0) {
                        emit(&mut actions, action);
                    }
                }
                TouchPhase::Moved => {
                    inputs.move_touch_hold(event.id, point);
                    move_volume(&source, point, &scene.0, &host, &inputs, &mut actions);
                    if let Some(action) = inputs.scroll_action(&source, point, &scene.0) {
                        emit(&mut actions, action);
                    }
                }
                TouchPhase::Ended => {
                    if inputs.finish_touch_hold(event.id) {
                        inputs.captures.remove(&source);
                        inputs.last_touch_tap = None;
                        host.ui.pressed = None;
                    } else {
                        release(
                            &source,
                            point,
                            false,
                            &scene.0,
                            &mut host,
                            &mut inputs,
                            &mut actions,
                        );
                    }
                }
                TouchPhase::Canceled => {
                    inputs.finish_touch_hold(event.id);
                    release(
                        &source,
                        point,
                        true,
                        &scene.0,
                        &mut host,
                        &mut inputs,
                        &mut actions,
                    );
                }
            }
        }
    }
    fn long_touch(
        scene: Res<CurrentScene>,
        mut host: ResMut<GameHost>,
        mut inputs: ResMut<ActiveInputs>,
        mut actions: ResMut<Actions>,
    ) {
        if let Some(control) = key_control(&scene.0, &["MouseRight".into()], false) {
            if let Some(id) = inputs.take_long_touch(host.ui.time_ms) {
                inputs.captures.remove(&Source::Touch(id));
                host.ui.pressed = None;
                emit(&mut actions, control.action);
            }
        }
    }
    fn flush_held(
        host: Res<GameHost>,
        mut inputs: ResMut<ActiveInputs>,
        mut actions: ResMut<Actions>,
    ) {
        if !held_game(&host) || blocked(&host, &inputs) || host.error.is_some() {
            return;
        }
        let game = game(&host).to_owned();
        if let Some(packet) = inputs.packet(&game) {
            emit(&mut actions, Action::Game(packet));
        }
    }
    fn synchronize_cursor(
        host: Res<GameHost>,
        scene: Res<CurrentScene>,
        mut windows: Query<&mut CursorOptions, With<PrimaryWindow>>,
    ) {
        let hidden =
            !host.hidden
                && !host.loading
                && host.error.is_none()
                && scene.0.requests.iter().any(|request| {
                    matches!(request, crate::scene::SceneRequest::CursorHidden(true))
                });
        for mut cursor in &mut windows {
            cursor.visible = !hidden;
        }
    }
}
#[cfg(feature = "web-client")]
pub use web::{GameInputSystems, InputPlugin};

#[cfg(test)]
#[path = "final_hover_input_tests.rs"]
mod final_hover_input_tests;

#[cfg(all(test, feature = "web-client"))]
#[path = "final_cursor_input_tests.rs"]
mod final_cursor_input_tests;

#[cfg(test)]
mod tests {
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
        let sample = |key: &str, down| KeySample { key: key.into(), down, repeat: false };
        for last in [sample("KeyB", true), sample("KeyA", false), sample("KeyZ", true), sample("ArrowDown", true)] {
            let mut inputs = ActiveInputs::default();
            let old_key = Source::Key("KeyC".into());
            assert!(inputs.begin(old_key.clone(), control("held-c"), ""));
            assert!(inputs.begin(Source::Mouse, control("held-mouse"), ""));
            inputs.last_mouse_release = Some(777);
            let selected = last_native_key_sample(&mut inputs, [
                sample("KeyC", false), sample("KeyA", true), last.clone(),
            ]);
            assert_eq!(selected, Some(last));
            assert!(inputs.begin(old_key, control("new-c"), ""), "an overwritten key-up must still unlock its next press");
            assert!(!inputs.captures.contains_key(&Source::Key("KeyA".into())), "an overwritten key-down must not capture a control");
            assert!(inputs.captures.contains_key(&Source::Mouse));
            assert_eq!(inputs.last_mouse_release, Some(777), "keyboard sampling must preserve pointer click timing");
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
        let rules: Value =
            serde_json::from_str(include_str!("../../../assets/catalog/rules.json")).unwrap();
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
        choice.action = Action::Ui(UiAction::ChooseDie { value: 1, release: None });
        let mut scene = SceneFrame::default();
        scene.controls.push(choice.clone());
        for source in [Source::Mouse, Source::Touch(1)] {
            let mut inputs = ActiveInputs::default();
            assert!(inputs.begin(source.clone(), choice.clone(), ""));
            let edge = inputs.release_pointer(&source, (145, 438), false, &scene, "", 100);
            assert_eq!(edge.control.unwrap().action, Action::Ui(UiAction::ChooseDie {
                value: 1, release: Some((145, 438)),
            }));
        }
        // A held/moving pointer never produces a release command of its own.
        assert_eq!(scene.controls[0].action, Action::Ui(UiAction::ChooseDie { value: 1, release: None }));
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
        ui.saves.ready = true;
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
            "../../../tests/fixtures/original-map-lifecycle.json"
        )).unwrap();
        assert!(evidence["volumeSlider"]["updateHeldPixel"].as_array().unwrap().iter()
            .any(|row| row["address"] == "0045A72A" && row["bytes"] == "89460c"));
        for (screen, origin, top, travel) in [
            (Screen::Options, 233, 218, 145), (Screen::MainOptions, 247, 315, 144),
        ] {
            let mut ui = PresentationState { screen, ..Default::default() };
            ui.profile["_optionsPage"] = json!("volume");
            let scene = shell_scene(&ui);
            let mut inputs = ActiveInputs::default();
            let point = (origin + 110, top + 12);
            let expected = Action::Ui(UiAction::SetVolumeAt { level: 110 * 100 / travel, pixel: 110 });
            assert_eq!(inputs.volume_action(&Source::Mouse, point, &scene), Some(expected.clone()));
            for edge in [(origin - 1, point.1), (origin + travel + 10, point.1), (point.0, top), (point.0, top + 24)] {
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
                item_count: rows, visible_items: visible, top_button_height: 0, pixel_step: Some(step),
            });
            let mut scene = SceneFrame { controls: vec![track.clone()], ..Default::default() };
            let mut inputs = ActiveInputs::default();
            let point = (bounds.x + 5, bounds.y + step as i32 + 1);
            let expected = Action::Game(json!({"type":"statusAction","action":"scroll","index":1}));
            assert_eq!(inputs.scroll_action(&Source::Mouse, point, &scene), Some(expected.clone()));
            assert!(inputs.scroll_action(&Source::Touch(7), point, &scene).is_none());
            assert!(inputs.begin(Source::Touch(7), track, ""));
            assert_eq!(inputs.scroll_action(&Source::Touch(7), point, &scene), Some(expected.clone()));
            // Both moves can arrive before composition updates the old row=0.
            // The second move must not vanish merely because it returns there.
            assert_eq!(inputs.scroll_action(&Source::Touch(7), (point.0, bounds.y + 1), &scene),
                Some(Action::Game(json!({"type":"statusAction","action":"scroll","index":0}))));
            for edge in [(bounds.x, point.1), (bounds.x + bounds.width as i32, point.1),
                (point.0, bounds.y), (point.0, bounds.y + bounds.height as i32)] {
                assert!(inputs.scroll_action(&Source::Mouse, edge, &scene).is_none());
            }
            scene.controls[0].action = expected;
            assert!(inputs.scroll_action(&Source::Mouse, point, &scene).is_none());
            assert!(inputs.release_pointer(&Source::Touch(7), point, false, &scene, "", 1000).control.is_none());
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
        let vectors: Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/original-shell-input.json"
        ))
        .unwrap();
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
        intro.action = Action::Ui(UiAction::SetField { field: "_intro".into(), value: json!("finished") });
        intro.on_press = Some(intro.action.clone());
        let mut scene = SceneFrame { controls: vec![intro.clone()], ..Default::default() };
        assert!(held_action(&scene, (320, 200)).is_none(), "ordinary press controls do not repeat while held");
        scene.controls[0].native_held = true;
        assert_eq!(held_action(&scene, (320, 200)), Some(intro.action.clone()), "a prior scene's press needs no capture here");
        for point in [(0, 200), (639, 0), (640, 200), (320, 480), (-1, -1)] {
            assert!(held_action(&scene, point).is_none(), "native strict boundary {point:?}");
        }
        assert_eq!(held_action(&scene, (639, 479)), Some(intro.action));
        let mut inputs = ActiveInputs::default();
        assert!(inputs.release_pointer(&Source::Mouse, (320, 200), false, &scene, "", 1000).control.is_none(), "the held action is not also a release action");
        scene.controls[0].enabled = false;
        assert!(held_action(&scene, (320, 200)).is_none());
    }
    #[test]
    fn end_image_polls_held_mouse_buttons_and_retains_touch_tap() {
        let mut end = control("ending-end-continue");
        end.action = Action::Game(json!({"type":"endingAction","action":"continue"}));
        end.native_held = true;
        end.keys = vec!["MouseLeft".into(), "MouseRight".into()];
        let scene = SceneFrame { controls: vec![end.clone()], ..Default::default() };
        let mut inputs = ActiveInputs::default();
        let point = (167, 124);
        assert!(inputs.release_pointer(&Source::Mouse, point, false, &scene, "", 1000).control.is_none());
        assert!(inputs.begin(Source::Mouse, end.clone(), ""));
        assert!(inputs.release_pointer(&Source::Mouse, point, false, &scene, "", 1600).control.is_none());
        for right in [false, true] {
            assert_eq!(held_button_action(&scene, point, right), Some(end.action.clone()));
        }
        let touch = Source::Touch(1);
        assert!(inputs.begin(touch.clone(), end.clone(), ""));
        let tap = inputs.release_pointer(&touch, point, false, &scene, "", 2200).control.unwrap();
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
        let mut scene = SceneFrame { controls: vec![help], ..Default::default() };
        for right in [false, true] {
            for point in [(0,0), (639,0), (0,479), (639,479), (320,200)] {
                assert_eq!(held_button_action(&scene, point, right), Some(action.clone()));
            }
            assert!(held_button_action(&scene, (-1,-1), right).is_none());
        }
        scene.controls[0].keys.retain(|key| key != "MouseRight");
        assert!(held_button_action(&scene, (320,200), true).is_none());
        scene.controls[0].enabled = false;
        assert!(held_action(&scene, (320,200)).is_none());
    }
    #[test]
    fn quiz_mouse_and_keyboard_keep_original_release_and_double_click_semantics() {
        let rules: Value = serde_json::from_str(include_str!("../../../assets/catalog/rules.json")).unwrap();
        let content = SceneContent { rules: &rules, manifest: &Value::Null, maps: &Value::Null };
        let snapshot = json!({"pending":{"kind":"competition","state":{"phase":"quizQuestion","exam":{"answered":0,"score":0,"current":{"question":"问题","options":["甲","乙","丙","丁"]}}}}});
        let mut ui = PresentationState::default();
        ui.screen = Screen::Game;
        ui.profile["_competitionAnswer"] = json!(0);
        let scene = crate::presentation::compose(&content, &snapshot, &ui);
        let answer = scene.controls.iter().find(|c| c.id == "competition-answer-1").unwrap();
        let point = (answer.bounds.x + 10, answer.bounds.y + 8);
        let mut inputs = ActiveInputs::default();
        let first = inputs.release_pointer(&Source::Mouse, point, false, &scene, "", 1000);
        assert!(!first.double_click);
        assert_eq!(first.control.unwrap().action, Action::Ui(UiAction::SetField { field: "_competitionAnswer".into(), value: json!(1) }));
        let down = KeySample { key: "ArrowDown".into(), down: false, repeat: false };
        let enter = KeySample { key: "Enter".into(), down: false, repeat: false };
        let unrelated = KeySample { key: "KeyQ".into(), down: true, repeat: false };
        use crate::presentation::{choose_answer, submit_answer};
        assert_eq!(poll_quiz_answer(&scene, 0, point, true, false, Some(&down)),
            [Some(choose_answer(1)), Some(choose_answer(2))]);
        assert_eq!(poll_quiz_answer(&scene, 0, point, true, false, Some(&enter)),
            [Some(choose_answer(1)), Some(submit_answer(1))]);
        assert_eq!(poll_quiz_answer(&scene, 1, point, true, false, Some(&down)),
            [None, Some(submit_answer(1))]);
        let last = last_native_key_sample(&mut inputs, [enter, unrelated]);
        assert_eq!(poll_quiz_answer(&scene, 1, point, false, false, last.as_ref()), [None, None]);
        assert_eq!(poll_quiz_answer(&scene, 0, point, false, true, Some(&down)),
            [None, Some(submit_answer(1))]);
        assert_eq!(poll_quiz_answer(&scene, 2, (615, 345), false, true, None), [None, None]);
        ui.profile["_competitionAnswer"] = json!(1);
        let selected = crate::presentation::compose(&content, &snapshot, &ui);
        let later = inputs.release_pointer(&Source::Mouse, point, false, &selected, "", 2000);
        assert!(!later.double_click);
        assert_eq!(later.control.unwrap().action, Action::Game(json!({"type":"competitionAction","action":"answer","index":1})));
        for (key, value) in [("A", 0), ("B", 1), ("C", 2), ("D", 3)] {
            assert!(key_control(&scene, &key_names(key), false).is_none());
            assert_eq!(key_control(&scene, &key_names(key), true).unwrap().action,
                Action::Ui(UiAction::SetField { field: "_competitionAnswer".into(), value: json!(value) }));
        }
        for key in ["ArrowUp", "ArrowDown", "Enter"] {
            let down = key_control(&scene, &key_names(key), false).unwrap();
            assert!(matches!(down.action, Action::Ui(UiAction::SetField { ref field, .. }) if field == "_nativeQuizKeySound"));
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
        assert_eq!(hit(&main, (450, 125), HitMode::DoubleClick).unwrap().id, "save-slot-0");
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
    #[cfg(feature = "web-client")]
    fn save_enter_and_delayed_double_click_use_the_original_row_order() {
        use crate::runtime::{Actions, CurrentScene, GameHost};
        use bevy::{
            input::{ButtonState, keyboard::{Key, KeyboardInput}},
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
                resolution: WindowResolution::new(640, 480), focused: true, ..Default::default()
            };
            window.set_cursor_position(Some(Vec2::new(426.0, 125.0 + 36.0 * pointed as f32)));
            let window = app.world_mut().spawn((window, PrimaryWindow)).id();
            app.update();

            let mut input = app.world_mut().resource_mut::<ActiveInputs>();
            input.previous_poll_ended_with_release = true;
            input.last_mouse_release = Some(10_001);
            app.world_mut().write_message(KeyboardInput {
                key_code: KeyCode::Enter, logical_key: Key::Enter, state: ButtonState::Pressed,
                text: None, repeat: false, window,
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
        let escape = KeySample { key: "Escape".into(), down: true, repeat: false };
        let q = KeySample { key: "KeyQ".into(), down: true, repeat: false };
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
        hit.action = Action::Game(
            json!({"type":"minigameAction","action":"strikeIndex","index":2,"x":0,"y":0}),
        );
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
            assert_eq!(logical(639.984375, 480.0, point), (point.0 as i32, point.1 as i32));
            assert_eq!(logical(640.0, 479.984375, point), (point.0 as i32, point.1 as i32));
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
}
