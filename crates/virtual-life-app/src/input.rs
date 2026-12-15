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
    if v.page == virtual_life_render::viewport::Page::Reference {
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
            if virtual_life_render::viewport::inside(a.project(rect), point) {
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
    use virtual_life_render::viewport::Page;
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

#[cfg(feature = "web-client")]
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
#[cfg(feature = "web-client")]
mod web;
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
            "../../../tests/fixtures/original-map-lifecycle.json"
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
        let rules: Value =
            serde_json::from_str(include_str!("../../../assets/catalog/rules.json")).unwrap();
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
    #[cfg(feature = "web-client")]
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
}
