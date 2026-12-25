//! Ordered browser input, with one physical held-state packet per visible frame.
#![cfg_attr(not(feature = "device-input"), allow(dead_code))]
#[cfg(feature = "device-input")]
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
    pub insets: [f32; 4],
    pub cursor: Option<(f32, f32)>,
    #[cfg(feature = "test-api")]
    pub reference: bool,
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
        let escape_released = self
            .reward_key
            .take()
            .is_some_and(|(owner, released)| owner == epoch && released);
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
        if !std::mem::replace(
            &mut self.previous_poll_ended_with_release,
            last_record_is_release,
        ) {
            return false;
        }
        self.last_mouse_release
            .replace(now)
            .is_some_and(|at| now.saturating_sub(at) < 500)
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
                && self
                    .last_mouse_release
                    .replace(now)
                    .is_some_and(|at| now.saturating_sub(at) < 500)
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
        release.control = target
            .filter(|target| {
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
            })
            .map(|mut control| {
                // Preserve this edge's coordinates: a later touch in the same
                // PreUpdate can already have moved the shared canvas pointer.
                if let Action::Ui(UiAction::ChooseDie { release, .. }) = &mut control.action {
                    *release = Some(point);
                }
                control
            });
        release
    }
    fn volume_action(
        &self,
        source: &Source,
        point: (i32, i32),
        scene: &SceneFrame,
    ) -> Option<Action> {
        let mouse = matches!(source, Source::Mouse);
        // 0045A6D0 polls 004599E0 each frame. Mouse presses need not start on
        // the slider; touch adaptation still belongs to the initiating contact.
        if !mouse
            && !self.captures.get(source).is_some_and(|capture| {
                matches!(
                    capture.control.action,
                    Action::Ui(UiAction::SetVolumeAt { .. })
                )
            })
        {
            return None;
        }
        let target = hit(
            scene,
            point,
            if mouse {
                HitMode::MousePress
            } else {
                HitMode::Touch
            },
        )?;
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
            let row =
                (offset / step.max(1)).min(scroll.item_count.saturating_sub(scroll.visible_items));
            let Action::Game(mut value) = target.action else {
                return None;
            };
            // Touch events in one frame share the previous scene. Returning to
            // its old row must still override an earlier queued move.
            if mouse && value["index"].as_u64() == Some(u64::from(row)) {
                return None;
            }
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
        (Some("minigame"), Some("gas" | "tracking" | "fist" | "hammer" | "firebee")) => {
            Some((&state["reward"], "minigameAction"))
        }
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
fn scene_point(scene: &SceneFrame, width: f32, height: f32, p: (f32, f32)) -> (i32, i32) {
    let v = &scene.camera.view;
    if v.page == virtual_life_protocol::viewport::Page::Reference {
        return logical(width, height, p);
    }
    let point = v.position((width, height), p);
    // Prioritise the projected receiver, including legacy one-pixel slider
    // segments and touch regions that extend outside a painted panel.
    if !v.modal {
        for c in scene.controls.iter().rev().filter(|c| c.enabled) {
            let b = c.bounds;
            if b.width == 0 || b.height == 0 || b.width >= 640 && b.height >= 480 {
                continue;
            }
            let rect = [b.x, b.y, b.width as i32, b.height as i32];
            let a = v.region(rect);
            if virtual_life_protocol::viewport::inside(a.project(rect), point) {
                return a.inverse(point);
            }
        }
    }
    v.pick(point)
}

/// Give small controls a 44 CSS pixel touch target. Artwork and precise
/// mouse/drag coordinates are unchanged. In a dense row the nearest wins.
fn touch_point(scene: &SceneFrame, width: f32, height: f32, p: (f32, f32)) -> (i32, i32) {
    let v = &scene.camera.view;
    use virtual_life_protocol::viewport::Page;
    let exact = scene_point(scene, width, height, p);
    if matches!(
        v.page,
        Page::Reference | Page::Arcade | Page::Battle | Page::Movie
    ) || hit(scene, exact, HitMode::Touch).is_some()
    {
        return exact;
    }
    let (sx, sy) = (width / v.size[0] as f32, height / v.size[1] as f32);
    let mut best = None;
    let mut distance = f32::INFINITY;
    for c in scene
        .controls
        .iter()
        .rev()
        .filter(|c| c.enabled && c.native_scroll.is_none())
    {
        let r = c.bounds;
        if r.width < 3 || r.height < 3 {
            continue;
        }
        let [x, y, w, h] = v.bounds([r.x, r.y, r.width as i32, r.height as i32]);
        let dx = (p.0 - (x as f32 + w as f32 / 2.) * sx).abs();
        let dy = (p.1 - (y as f32 + h as f32 / 2.) * sy).abs();
        let d = dx * dx + dy * dy;
        if dx < 22.0_f32.max(w as f32 * sx / 2.)
            && dy < 22.0_f32.max(h as f32 * sy / 2.)
            && d < distance
        {
            distance = d;
            best = Some((r.x + r.width as i32 / 2, r.y + r.height as i32 / 2));
        }
    }
    best.unwrap_or(exact)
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
                    native_mouse_button(control)
                        || control.native_scroll.is_some()
                        || control.native_held,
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
            inputs
                .captures
                .remove(&Source::Key(key_names(&sample.key)[0].clone()));
        }
        last = Some(sample);
    }
    last
}

fn overview_exit(key: Option<&KeySample>, point: (i32, i32), right_released: bool) -> bool {
    key.is_some_and(|key| key.key == "Escape" && key.down)
        || right_released && (0..=640).contains(&point.0) && (0..=480).contains(&point.1)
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
    if !(0..640).contains(&point.0) || !(0..480).contains(&point.1) {
        return None;
    }
    // Fire/hammer help reads the held flags directly, unlike 004599e0's
    // strict rectangle. Only controls declaring the button use that path.
    let key = if right { "MouseRight" } else { "MouseLeft" };
    if let Some(control) =
        key_control(scene, &[key.into()], false).filter(|control| control.native_held)
    {
        return Some(control.on_press.unwrap_or(control.action));
    }
    if right {
        return None;
    }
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
    let rows = || {
        scene.controls.iter().filter_map(|control| {
            let row = control
                .id
                .strip_prefix("competition-answer-")?
                .parse::<usize>()
                .ok()?;
            (row < 4 && control.enabled).then_some((row, control.bounds))
        })
    };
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
    if double_click
        && let Some((row, _)) =
            rows().find(|(_, bounds)| contains(*bounds, point, HitMode::DoubleClick, true))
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
    [
        (selected != previous).then(|| choose_answer(selected)),
        key_action,
    ]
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

#[cfg(feature = "device-input")]
fn hammer_key_point(action: &Action) -> Option<(i32, i32)> {
    let Action::Game(value) = action else {
        return None;
    };
    if value["action"] != "strikeIndex" {
        return None;
    }
    let index = value["index"].as_u64()? as usize;
    let &[x, y] = virtual_life_core::hammer::HammerGame::POSITIONS.get(index)?;
    Some((x + 38, y - 28))
}
#[cfg(feature = "device-input")]
mod web;
#[cfg(feature = "device-input")]
pub use web::{GameInputSystems, InputPlugin};

#[cfg(all(test, framework_regression))]
crate::regression!("input");
