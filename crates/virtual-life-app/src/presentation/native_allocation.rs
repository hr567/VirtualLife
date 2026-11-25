//! Original 00420840 reward preview and 00420250 button/bitmap-font allocation.
use super::*;
use crate::scene::AllocationConfirmation;

const FIELDS: [&str; 4] = ["intelligence", "morality", "charm", "stamina"];
const PREVIEW_RELEASE: &str = "allocation-preview-release";
const ALLOCATION_RELEASE: &str = "allocation-confirm-release";

fn state(snapshot: &Value, ui: &PresentationState) -> Value {
    let scope = format!(
        "{}:{}:{}",
        n(snapshot, "/revision"),
        n(snapshot, "/turn"),
        n(snapshot, "/pending/points")
    );
    if s(&ui.profile, "/_allocation/scope") == scope {
        return ui.profile["_allocation"].clone();
    }
    json!({"scope":scope,"phase":"preview","elapsed":0})
}
fn remaining(snapshot: &Value, ui: &PresentationState) -> i64 {
    let allocated = ui.allocations.as_object()
        .map(|allocation| allocation.values().filter_map(Value::as_i64).sum::<i64>())
        .unwrap_or(0);
    i64::from(n(snapshot, "/pending/points")) - allocated
}

pub(crate) fn adjust_allocation(snapshot: &Value, ui: &mut PresentationState, field: &str, delta: i32) {
    let value = ui.allocations[field].as_i64().unwrap_or(0);
    if delta < 0 && value > 0 || delta > 0 && remaining(snapshot, ui) > 0 {
        ui.allocations[field] = json!((value + i64::from(delta)).max(0));
    }
}

pub(crate) fn stage_allocation_confirmation(snapshot: &Value, ui: &mut PresentationState) {
    if ui.screen != Screen::Game || s(snapshot, "/pending/kind") != "allocation"
        || ui.runtime.allocation_confirmation.is_some()
    {
        return;
    }
    ui.runtime.allocation_confirmation = match s(&state(snapshot, ui), "/phase") {
        "preview" => Some(AllocationConfirmation::Preview),
        "allocate" if remaining(snapshot, ui) <= 0 => Some(AllocationConfirmation::Allocation),
        _ => None,
    };
}

pub(crate) fn finish_allocation_submission(frame: &SceneFrame, snapshot: &Value, ui: &mut PresentationState) {
    match (frame.key.as_str(), ui.runtime.allocation_confirmation) {
        (PREVIEW_RELEASE, Some(AllocationConfirmation::Preview)) => {
            let mut current = state(snapshot, ui);
            current["phase"] = json!("allocate");
            current["elapsed"] = json!(0);
            ui.profile["_allocation"] = current;
            ui.runtime.allocation_confirmation = None;
        }
        (ALLOCATION_RELEASE, Some(AllocationConfirmation::Allocation)) => {
            ui.runtime.allocation_confirmation = Some(AllocationConfirmation::Submitted);
        }
        _ => {}
    }
}

pub(crate) fn take_allocation_confirmation(snapshot: &Value, ui: &mut PresentationState) -> bool {
    if s(snapshot, "/pending/kind") != "allocation" {
        ui.runtime.allocation_confirmation = None;
        return false;
    }
    if ui.runtime.allocation_confirmation == Some(AllocationConfirmation::Submitted) {
        ui.runtime.allocation_confirmation = None;
        return true;
    }
    false
}
pub(super) fn update(
    _c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &mut PresentationState,
    elapsed: u32,
) {
    if ui.screen != Screen::Game || s(snapshot, "/pending/kind") != "allocation" {
        ui.runtime.allocation_held = None;
        return;
    }
    let mut current = state(snapshot, ui);
    if s(&ui.profile, "/_allocation/scope") != s(&current, "/scope") {
        ui.allocations = json!({"intelligence":0,"morality":0,"charm":0,"stamina":0});
    }
    current["elapsed"] = json!(current["elapsed"].as_u64().unwrap_or(0) + u64::from(elapsed));
    if s(&current, "/phase") == "preview" && n(&current, "/elapsed") >= 5001
        && ui.runtime.allocation_confirmation.is_none()
    {
        current["phase"] = json!("allocate");
        current["elapsed"] = json!(0);
    }
    if ui.runtime.allocation_release.is_none() {
        ui.runtime.allocation_held = None;
    }
    if s(&current, "/phase") == "allocate" && ui.runtime.allocation_release.is_none() {
        if let Some(id) = ui.pressed.clone() {
            for (field, delta) in FIELDS.into_iter().flat_map(|field| [(field, 1), (field, -1)]) {
                if id == format!("allocation-{field}-{delta}") {
                    adjust_allocation(snapshot, ui, field, delta);
                    if ui.runtime.mouse_left_down {
                        ui.runtime.allocation_held = Some(id);
                    }
                    break;
                }
            }
        }
    }
    ui.profile["_allocation"] = current;
}
fn number(f: &mut SceneFrame, id: &str, value: impl ToString, x: i32, y: i32, palette: &str) {
    text(
        f,
        id,
        value.to_string(),
        Rect::new(x, y, 80, 16),
        [0, 0, 0, 255],
    );
    let text = f.texts.last_mut().unwrap();
    text.font = TextFont::Original;
    text.centered = true;
    text.palette = Some(palette.into());
    text.palette_index = Some(0);
    text.z = 503;
}
fn ok(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    meta: &Value,
    enabled: bool,
    ui: &PresentationState,
    phase: &str,
) {
    let hovered = usize::from(enabled && ui.hover.as_deref() == Some("allocation-confirm"));
    // Each panel constructs both FLC objects. The disabled branch in 00459D89
    // blits the current normal frame and skips both animation updates.
    for (index, key) in ["/resource", "/hover"].into_iter().enumerate() {
        let resource = s(meta, key);
        if !f.required_resources.iter().any(|id| id == resource) {
            f.required_resources.push(resource.into());
        }
        let i = sprite(
            f,
            &format!("allocation-confirm-{phase}-{index}"),
            resource,
            if index == hovered && ui.runtime.allocation_confirmation.is_none() { n(meta, "/x") } else { -1000 },
            n(meta, "/y"),
            505,
        );
        let sp = &mut f.sprites[i];
        sp.playback_paused = !enabled;
        sp.frame_count = Some(n(&c.media(resource), "/frameCount").max(1) as u32);
        sp.playback = Some(Playback {
            interval_ms: 114,
            once: false,
            max_advances: 1,
            immediate: true,
        });
    }
    control(
        f,
        "allocation-confirm",
        "确定",
        Rect::new(n(meta, "/x"), n(meta, "/y"), 62, 62),
        Action::Ui(UiAction::ConfirmAllocation),
        &[],
    );
    f.controls.last_mut().unwrap().enabled = enabled;
    f.controls.last_mut().unwrap().z = 505;
}
pub(super) fn compose(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
) {
    let metadata = c.native_allocation();
    let local = state(snapshot, ui);
    let preview = s(&local, "/phase") == "preview";
    let meta = &metadata[if preview { "preview" } else { "allocation" }];
    let resource = s(meta, "/resource");
    if resource.is_empty() {
        return;
    }
    f.sampled_mouse_release = true;
    if !preview || ui.runtime.allocation_confirmation.is_some() {
        f.hold_while_loading = true;
    }
    let x = n(meta, "/x");
    let y = n(meta, "/y");
    let i = sprite(f, "allocation-panel", resource, x, y, 500);
    f.sprites[i].transparent = Transparency::Index(1);
    if preview {
        let view = &snapshot["nativeView"];
        for (i, value) in [
            n(view, "/battles").to_string(),
            format!("{}%", n(view, "/winPercent")),
            n(view, "/stageTurn").to_string(),
            n(snapshot, "/pending/points").to_string(),
            n(snapshot, "/pending/money").to_string(),
        ]
        .iter()
        .enumerate()
        {
            number(
                f,
                &format!("allocation-preview-{i}"),
                value,
                x + 96,
                y + 29 + i as i32 * 38,
                resource,
            );
        }
        ok(f, c, &meta["ok"], true, ui, "preview");
    } else {
        let remaining = remaining(snapshot, ui);
        number(
            f,
            "allocation-remaining",
            remaining,
            x + 105,
            y + 27,
            resource,
        );
        for (row, key) in FIELDS.into_iter().enumerate()
        {
            number(
                f,
                &format!("allocation-value-{key}"),
                n(&ui.allocations, &format!("/{key}")),
                x + 105,
                y + 65 + row as i32 * 38,
                resource,
            );
        }
        for (index, button_meta) in a(metadata, "/buttons").iter().enumerate() {
            let action = if index == 0 {
                Action::Ui(UiAction::AutoAllocate)
            } else {
                Action::Ui(UiAction::AdjustAllocation {
                    field: FIELDS[(index - 1) % 4].into(),
                    delta: if index <= 4 { 1 } else { -1 },
                })
            };
            let id = if index == 0 {
                "allocation-auto".into()
            } else {
                format!(
                    "allocation-{}-{}",
                    FIELDS[(index - 1) % 4],
                    if index <= 4 { 1 } else { -1 }
                )
            };
            button(
                f,
                &id,
                button_meta,
                action,
                if index == 0 {
                    "自动分配"
                } else if index <= 4 {
                    "增加"
                } else {
                    "减少"
                },
                504,
                ui,
            );
            if let Some(control) = f.controls.last_mut() {
                control.z = 504;
            }
            if ui.runtime.allocation_release.as_deref() == Some(&id)
                && let Some(sprite) = f.sprites.last_mut().filter(|sprite| sprite.id == id)
            {
                sprite.frame = 2;
            }
        }
        ok(
            f,
            c,
            &meta["ok"],
            remaining <= 0,
            ui,
            "allocate",
        );
    }
    if ui.runtime.allocation_confirmation.is_some() {
        // 00459DC1 accepts the release without drawing either FLC, then the
        // preview or allocation loop submits its old panel before proceeding.
        f.key = if preview { PREVIEW_RELEASE } else { ALLOCATION_RELEASE }.into();
        f.submission = Some(if preview { 10 } else { 11 });
        for control in &mut f.controls {
            control.enabled = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn catalog() -> Value {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |path: &str| {
            serde_json::from_str::<Value>(&std::fs::read_to_string(root.join(path)).unwrap())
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
        let c = SceneContent { manifest: &manifest, maps: &Value::Null, rules: &Value::Null };
        let snapshot = snapshot();
        let mut ui = PresentationState { screen: Screen::Game, ..Default::default() };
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
                assert_eq!(ui.runtime.animations[&format!("allocation-confirm-{phase}-{index}")].frame, 0);
            }
            for (step, hovered) in [false, true, false, true].into_iter().enumerate() {
                ui.hover = hovered.then(|| "allocation-confirm".into());
                super::super::clocks::update_animations(&c, &snapshot, &mut ui, 115);
                let mut frame = SceneFrame::default();
                compose(&mut frame, &c, &snapshot, &ui);
                for (index, resource) in ["install/ani/oka6.flc", "install/ani/okb6.flc"].into_iter().enumerate() {
                    assert_eq!(frame.required_resources.iter().filter(|id| id.as_str() == resource).count(), 1);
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
        assert!(!ui.runtime.animations.keys().any(|id| id.starts_with("allocation-confirm-preview-")));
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
}
