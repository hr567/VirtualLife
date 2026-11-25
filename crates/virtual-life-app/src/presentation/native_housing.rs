//! Housing counter recovered from 004296b0 / 0042a550. The core remains the
//! sole owner of transactions; this module owns the original counter's cursor,
//! introduction, error wait and frame-driven attribute settlement presentation.
use super::*;
#[cfg(feature = "web-client")]
use crate::input::{HitMode, contains};

const PREVIEW_ID: &str = "native-housing-preview";

fn scope(snap: &Value) -> String {
    format!(
        "housing:{}:{}:{}:{}",
        n(snap, "/revision"),
        n(snap, "/turn"),
        n(snap, "/nativeView/housing/investmentStage"),
        s(snap, "/nativeView/result")
    )
}
fn panel(snap: &Value, ui: &PresentationState) -> Value {
    let key = scope(snap);
    let old = &ui.profile["_nativePanel"];
    if s(old, "/scope") == key {
        return with_error(old.clone(), ui);
    }
    let result = !s(snap, "/nativeView/result").is_empty();
    let purchased = result
        && n(snap, "/nativeView/housing/investmentStage") == 1
        && !b(snap, "/nativeView/previewInvestment");
    let old_stats = if result && s(old, "/scope").starts_with("housing:") {
        old["oldStats"].clone()
    } else {
        snap["stats"].clone()
    };
    with_error(
        json!({"scope":key,"phase":if purchased {"gain"} else if result {"completed"} else {"intro"},
        "selection":if result {n(snap,"/nativeView/housing/style").max(0)} else {0},
        "elapsed":0,"counterElapsed":if result && s(old,"/scope").starts_with("housing:") {old["counterElapsed"].as_u64().unwrap_or(0)} else {0},"oldStats":old_stats,"shownStats":old_stats,
        "gainIndex":0,"gainPhase":"effect","gainDigit":0,"gainX":0,"gainY":230,"error":""}),
        ui,
    )
}
fn with_error(mut state: Value, ui: &PresentationState) -> Value {
    let error = s(&ui.profile, "/_nativeError");
    if !error.is_empty() && s(&state, "/error") != error {
        state["error"] = json!(error);
        state["phase"] = json!("insufficient");
        state["elapsed"] = json!(0);
    }
    state
}
fn change(state: &Value, field: &str, value: Value) -> Action {
    let mut state = state.clone();
    state[field] = value;
    state["elapsed"] = json!(0);
    Action::Ui(UiAction::SetField {
        field: "_nativePanel".into(),
        value: state,
    })
}
fn choose(index: i32) -> Action {
    Action::Game(json!({"type":"chooseOption","index":index}))
}
fn rect(v: &Value) -> Rect {
    Rect::new(
        n(v, "/x"),
        n(v, "/y"),
        n(v, "/width").max(1) as u32,
        n(v, "/height").max(1) as u32,
    )
}

fn purchase_preview(snapshot: &Value) -> bool {
    s(snapshot, "/nativeView/kind") == "housing"
        && n(snapshot, "/nativeView/housing/investmentStage") == 0
}

#[cfg(feature = "web-client")]
pub(crate) fn housing_selection_active(snapshot: &Value, ui: &PresentationState) -> bool {
    ui.screen == Screen::Game
        && purchase_preview(snapshot)
        && s(&ui.profile, "/_nativePanel/phase") == "menu"
}

#[cfg(feature = "web-client")]
pub(crate) fn poll_housing_selection(
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &mut PresentationState,
    point: (i32, i32),
    released: bool,
    held: bool,
    key_direction: Option<i32>,
) -> bool {
    if (!released && key_direction.is_none()) || ui.runtime.housing_selection_front.is_some() {
        return false;
    }
    let mut state = panel(snapshot, ui);
    let initial = n(&state, "/selection").clamp(0, 3);
    let mut selection = initial;
    let mut arrows = [None; 2];
    let mut palettes = [None; 2];
    let mut writes = palettes.iter_mut();
    let mut clicked = false;
    let meta = c.native_housing();
    // 0042B0FE and 0042B17E each check a button, then its direction key.
    // The left branch can change whether the right branch runs.
    for (index, (delta, limit, name)) in [(-1, 0, "previous"), (1, 3, "next")].into_iter().enumerate() {
        if selection == limit {
            continue;
        }
        let bounds = rect(&meta[name]);
        let mouse = released && contains(bounds, point, HitMode::MouseRelease, true);
        let hover = contains(bounds, point, HitMode::MouseHover, true);
        arrows[index] = Some(if mouse || hover && held { 2 } else { u32::from(hover) });
        if mouse {
            selection += delta;
            clicked = true;
            *writes.next().unwrap() = Some(selection as usize);
        }
        if key_direction == Some(delta) && selection != limit {
            selection += delta;
            *writes.next().unwrap() = Some(selection as usize);
        }
    }
    if palettes[0].is_some() {
        state["selection"] = json!(selection);
        state["elapsed"] = json!(0);
        ui.profile["_nativePanel"] = state;
        ui.runtime.housing_selection_front = Some(HousingSelectionFront { description: initial as usize, arrows, palettes });
    }
    clicked
}

fn bind_preview_tracks(c: &SceneContent<'_>, snap: &Value, ui: &mut PresentationState) {
    let scope = scope(snap);
    if ui.runtime.housing_preview_tracks.as_ref().is_some_and(|old| old.scope == scope) {
        return;
    }
    let mut frames = [None; 4];
    if ui.runtime.housing_preview_tracks.is_none()
        && let Some(legacy) = ui.runtime.animations.get(PREVIEW_ID).filter(|clock| !clock.initial)
        && let Some(style) = a(c.native_housing(), "/houses").iter().position(|house|
            c.resolve(s(house, "/resource")) == legacy.resource)
        && let Some(frame) = frames.get_mut(style)
    {
        *frame = Some(HousingPreviewClock {
            frame: legacy.frame,
            last_tick: ui.time_ms.saturating_sub(legacy.elapsed_ms),
        });
    }
    ui.runtime.housing_preview_tracks = Some(HousingPreviewTracks { scope, frames });
}

pub(crate) fn poll_housing_preview(
    frame: &mut SceneFrame,
    c: &SceneContent<'_>,
    snap: &Value,
    ui: &mut PresentationState,
) {
    if !purchase_preview(snap) || ui.screen != Screen::Game {
        return;
    }
    let meta = c.native_housing();
    let Some(sprite) = frame.sprites.iter_mut().find(|sprite| sprite.id == PREVIEW_ID && sprite.playback.is_none()) else {
        return;
    };
    let Some(style) = a(meta, "/houses").iter().position(|house|
        c.resolve(s(house, "/resource")) == sprite.resource_id)
    else { return };
    bind_preview_tracks(c, snap, ui);
    let frame_count = n(&meta["houses"][style], "/frameCount").max(1) as u32;
    let interval = n(&meta["houses"][style], "/interval").max(1) as u64;
    let now = ui.time_ms;
    let clock = &mut ui.runtime.housing_preview_tracks.as_mut().unwrap().frames[style];
    // 004585C0 polls only the selected FLC. Hidden styles retain their
    // previous time and can advance one frame when the player returns.
    match clock {
        Some(clock) if now.saturating_sub(clock.last_tick) > interval => {
            clock.frame = (clock.frame % frame_count + 1) % frame_count;
            clock.last_tick = now;
        }
        Some(_) => {}
        None => *clock = Some(HousingPreviewClock { frame: 0, last_tick: now }),
    }
    sprite.frame = clock.unwrap().frame % frame_count;
}

pub(crate) fn submit_housing_palette_writes(
    frame: &mut SceneFrame,
    previous: &SceneFrame,
    c: &SceneContent<'_>,
    poll: HousingSelectionFront,
) {
    if frame.palette_exit != previous.palette_exit
        || !previous.sprites.iter().any(|sprite| sprite.id == PREVIEW_ID && sprite.playback.is_none())
    {
        return;
    }
    let meta = c.native_housing();
    let first = n(meta, "/previewPalette/first") as u8;
    let last = n(meta, "/previewPalette/last") as u8;
    for style in poll.palettes.into_iter().flatten() {
        // 00456EB0 installs the active display palette without flipping.
        // Both writes recolor the existing front, including the final write.
        let mut recolored = previous.clone();
        if let Some(section) = recolored.palette_sections.iter_mut()
            .find(|(_, from, to)| (*from, *to) == (first, last))
        {
            section.0 = s(&meta["houses"][style], "/resource").into();
            frame.prior_frames.push(recolored);
        }
    }
}
fn moving(f: &mut SceneFrame, id: &str, v: &Value, z: i32, once: bool) {
    if let Some(i) = image(f, id, v, z) {
        let sp = &mut f.sprites[i];
        sp.frame_count = v["frameCount"].as_u64().map(|v| v as u32);
        sp.playback = Some(Playback {
            interval_ms: n(v, "/interval").max(1) as u32,
            once,
            max_advances: 1,
            immediate: true,
        });
    }
}
fn strip(
    f: &mut SceneFrame,
    id: &str,
    v: &Value,
    label: &str,
    action: Action,
    ui: &PresentationState,
    enabled: bool,
    keys: &[&str],
) {
    if let Some(i) = image(f, id, v, 50) {
        let sp = &mut f.sprites[i];
        sp.frame_count = Some(3);
        sp.height = Some(n(v, "/frameHeight").max(1) as u32);
        sp.frame = if !enabled || ui.pressed.as_deref() == Some(id) {
            2
        } else if ui.hover.as_deref() == Some(id) {
            1
        } else {
            0
        };
        let bounds = Rect::new(sp.x, sp.y, sp.width.unwrap_or(59), sp.height.unwrap_or(25));
        control(f, id, label, bounds, action, keys);
        f.controls.last_mut().unwrap().enabled = enabled;
    }
}
fn animated_pair(f: &mut SceneFrame, id: &str, meta: &Value, ui: &PresentationState, z: i32) {
    let active = usize::from(ui.hover.as_deref() == Some(id));
    // Housing constructs these pairs via 00459bf0 -> 00459c60. Its calls at
    // 0042aa5a, 0042aa7e and 0042ae84 advance both objects before testing hover.
    for (index, v) in a(meta, "").iter().enumerate() {
        let resource = s(v, "/resource");
        if !f.required_resources.iter().any(|id| id == resource) {
            f.required_resources.push(resource.into());
        }
        moving(f, &format!("{id}-{index}"), v, z, false);
        if index != active {
            let sprite = f.sprites.last_mut().unwrap();
            sprite.x = -1000;
            sprite.y = -1000;
        }
    }
}
fn back(f: &mut SceneFrame, meta: &Value, ui: &PresentationState, index: i32) {
    animated_pair(f, "native-housing-back", &meta["back"], ui, 60);
    let v = &meta["back"][usize::from(ui.hover.as_deref() == Some("native-housing-back"))];
    control(
        f,
        "native-housing-back",
        "离开房产店",
        rect(v),
        choose(index),
        &["Escape:up"],
    );
    f.controls.last_mut().unwrap().z = 1100;
}
fn body(f: &mut SceneFrame, meta: &Value, message: &str) {
    text(
        f,
        "native-housing-text",
        message,
        rect(&meta["text"]),
        [255; 4],
    );
    let t = f.texts.last_mut().unwrap();
    // The original text surface is blitted before the confirmation buttons.
    t.z = 40;
    t.font = TextFont::Gdi {
        size: 16,
        bold: true,
    };
    t.line_height = 16;
    t.clip = Some(t.bounds);
}
fn hud(f: &mut SceneFrame, meta: &Value, stats: &Value) {
    for key in ["money", "intelligence", "morality", "charm", "stamina"] {
        let v = &meta["hud"][key];
        text(
            f,
            &format!("native-housing-{key}"),
            n(stats, &format!("/{key}")).to_string(),
            Rect::new(n(v, "/x"), n(v, "/y"), 110, 18),
            [255; 4],
        );
        f.texts.last_mut().unwrap().font = TextFont::Gdi {
            size: 16,
            bold: false,
        };
    }
}
fn has_option(view: &Value, index: i32) -> bool {
    a(view, "/options")
        .iter()
        .any(|v| n(v, "/index") == index && !b(v, "/disabled"))
}
fn gain_amount(snap: &Value, state: &Value, entry: &Value) -> i32 {
    let key = s(entry, "/attribute");
    (n(&snap["stats"], &format!("/{key}")) - n(&state["oldStats"], &format!("/{key}"))).max(0)
}
fn finish_gain(snap: &Value, state: &mut Value, entry: &Value, index: usize) {
    // The purchase already credited the complete, capped bonus in the core.
    // Both landing the final digit and skipping only settle this HUD value.
    let key = s(entry, "/attribute");
    state["shownStats"][key] = snap["stats"][key].clone();
    state["gainIndex"] = json!(index + 1);
    state["gainPhase"] = json!("effect");
    state["gainDigit"] = json!(0);
    state["gainX"] = json!(0);
    state["gainY"] = json!(230);
    state["elapsed"] = json!(0);
}

/// Timers advance only in the active Bevy game screen. Neither UI selection nor
/// these frame counters consume the original RNG or alter the domain snapshot.
pub(super) fn update(c: &SceneContent<'_>, snap: &Value, ui: &mut PresentationState, delta: u32) {
    if ui.screen != Screen::Game || s(snap, "/nativeView/kind") != "housing" {
        ui.runtime.housing_preview_tracks = None;
        return;
    }
    if purchase_preview(snap) {
        bind_preview_tracks(c, snap, ui);
    } else {
        ui.runtime.housing_preview_tracks = None;
    }
    let mut state = panel(snap, ui);
    let elapsed = state["elapsed"]
        .as_u64()
        .unwrap_or(0)
        .saturating_add(u64::from(delta));
    state["elapsed"] = json!(elapsed);
    state["counterElapsed"] = json!(
        state["counterElapsed"]
            .as_u64()
            .unwrap_or(0)
            .saturating_add(u64::from(delta))
    );
    let error = s(&ui.profile, "/_nativeError");
    if !error.is_empty() && s(&state, "/error") != error {
        state["error"] = json!(error);
        state["phase"] = json!("insufficient");
        state["elapsed"] = json!(0);
    }
    let meta = c.native_housing();
    if s(&state, "/phase") == "intro" && elapsed > n(meta, "/clocks/introMs").max(1) as u64 {
        state["phase"] = json!("menu");
        state["elapsed"] = json!(0);
    }
    if s(&state, "/phase") == "gain" {
        let order = a(meta, "/gains/order");
        let mut index = n(&state, "/gainIndex").max(0) as usize;
        // A zero bonus has no native animation; skip at most the four known
        // attributes, without a time catch-up loop.
        while index < order.len() && gain_amount(snap, &state, &order[index]) == 0 {
            finish_gain(snap, &mut state, &order[index], index);
            index += 1;
        }
        state["gainIndex"] = json!(index);
        if index >= order.len() {
            state["phase"] = json!("completed");
            state["elapsed"] = json!(0);
        } else {
            let entry = &order[index];
            let digits = gain_amount(snap, &state, entry).to_string();
            if s(&state, "/gainPhase") == "effect" {
                if ui
                    .runtime
                    .animations
                    .get(&format!("native-housing-gain-effect-{index}"))
                    .is_some_and(|clock| clock.finished)
                {
                    state["gainPhase"] = json!("digits");
                    state["gainDigit"] = json!(0);
                    state["gainX"] = entry["x"].clone();
                    state["gainY"] = json!(230);
                }
            } else {
                let x = (n(&state, "/gainX") - 6).max(n(entry, "/x"));
                let y = (n(&state, "/gainY") - 16).max(n(entry, "/y"));
                state["gainX"] = json!(x);
                state["gainY"] = json!(y);
                if x == n(entry, "/x") && y == n(entry, "/y") {
                    let digit = n(&state, "/gainDigit").max(0) as usize;
                    if let Some(value) = digits.as_bytes().get(digit) {
                        let key = s(entry, "/attribute");
                        let power = 10i32.pow((digits.len() - 1 - digit) as u32);
                        let value = n(&state["shownStats"], &format!("/{key}"))
                            + i32::from(value - b'0') * power;
                        state["shownStats"][key] = json!(value);
                    }
                    let next = digit + 1;
                    if next >= digits.len() {
                        finish_gain(snap, &mut state, entry, index);
                    } else {
                        state["gainDigit"] = json!(next);
                        state["gainX"] = json!(n(entry, "/x") + next as i32 * 30);
                        state["gainY"] = json!(230);
                    }
                }
            }
        }
    }
    ui.profile["_nativePanel"] = state;
}

fn gain(f: &mut SceneFrame, meta: &Value, snap: &Value, state: &Value) {
    image(f, "native-housing-background", &meta["layers"][0], 0);
    let index = n(state, "/gainIndex").max(0) as usize;
    if let Some(entry) = a(meta, "/gains/order").get(index) {
        let amount = gain_amount(snap, state, entry);
        let digits = amount.to_string();
        let moving_digit = n(state, "/gainDigit").max(0) as usize;
        if s(state, "/gainPhase") == "effect" {
            moving(
                f,
                &format!("native-housing-gain-effect-{index}"),
                &entry["effect"],
                20,
                true,
            );
        }
        for (i, value) in digits.bytes().enumerate() {
            if s(state, "/gainPhase") == "digits" && i < moving_digit {
                continue;
            }
            let mut v = meta["gains"]["digits"][usize::from(value - b'0')].clone();
            v["x"] = json!(if s(state, "/gainPhase") == "digits" && i == moving_digit {
                n(state, "/gainX")
            } else {
                n(entry, "/x") + i as i32 * 30
            });
            v["y"] = json!(if s(state, "/gainPhase") == "digits" && i == moving_digit {
                n(state, "/gainY")
            } else {
                230
            });
            image(f, &format!("native-housing-gain-digit-{i}"), &v, 30);
        }
        let mut next = state.clone();
        finish_gain(snap, &mut next, entry, index);
        // 0042B8A7 consumes Escape release for this attribute only. No mouse
        // hot area or core choice may end the remaining reward animations.
        control(
            f,
            "native-housing-settlement-skip",
            "跳过属性动画",
            Rect::new(0, 0, 0, 0),
            Action::Ui(UiAction::SetField {
                field: "_nativePanel".into(),
                value: next,
            }),
            &["Escape:up"],
        );
    }
    let mut stats = state["shownStats"].clone();
    stats["money"] = snap["stats"]["money"].clone();
    hud(f, meta, &stats);
}

pub(super) fn compose(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snap: &Value,
    ui: &PresentationState,
) -> bool {
    if s(snap, "/nativeView/kind") != "housing" {
        return false;
    }
    palette_exit(f, 0x0042B282, true);
    let meta = c.native_housing();
    let view = &snap["nativeView"];
    let state = panel(snap, ui);
    let stage = n(view, "/housing/investmentStage");
    let selection = n(&state, "/selection").clamp(0, 3) as usize;
    let phase = s(&state, "/phase");
    f.key = format!(
        "native:housing:{}:{phase}:{selection}:{}:{}",
        scope(snap),
        n(&state, "/gainIndex"),
        s(&state, "/gainPhase")
    );
    f.palette = Some(s(&meta["layers"][0], "/resource").into());
    let preview = if stage == 0 || (stage == 1 && !s(view, "/result").is_empty()) {
        &meta["houses"][selection]
    } else {
        &meta["investments"][((stage - 1).max(0) % 12) as usize]
    };
    let resource = s(preview, "/resource");
    if !resource.is_empty() {
        // Both original calls push end=0x8d, start=2 (0042a6d7 / 0042a725).
        // The FLC's undeclared high entries are black; copying them would erase
        // the counter background/HUD palette at 224..255.
        f.palette_sections.push((
            resource.into(),
            n(meta, "/previewPalette/first") as u8,
            n(meta, "/previewPalette/last") as u8,
        ));
    }
    for part in a(meta, "/paletteSections") {
        f.palette_sections.push((
            s(part, "/resource").into(),
            n(part, "/first") as u8,
            n(part, "/last") as u8,
        ));
    }
    sound(f, "native-housing-music", s(meta, "/music"), true, 0);
    f.sounds.last_mut().unwrap().position_ms = Some(state["counterElapsed"].as_u64().unwrap_or(0));
    if phase == "gain" {
        gain(f, meta, snap, &state);
        return true;
    }
    for (i, v) in a(meta, "/layers").iter().enumerate() {
        image(f, &format!("native-housing-layer-{i}"), v, i as i32);
    }
    if n(&state, "/counterElapsed") % 2100 > 2000 {
        image(f, "native-housing-blink", &meta["blink"], 3);
    }
    if stage == 0 {
        if let Some(index) = image(f, PREVIEW_ID, preview, 10) {
            f.sprites[index].frame = ui.runtime.housing_preview_tracks.as_ref()
                .filter(|track| track.scope == state["scope"].as_str().unwrap_or_default())
                .and_then(|track| track.frames[selection])
                .map_or(0, |clock| clock.frame);
        }
    } else {
        moving(f, PREVIEW_ID, preview, 10, false);
    }
    if stage > 0 && s(view, "/result").is_empty() {
        if let Some(sp) = f
            .sprites
            .iter_mut()
            .find(|v| v.id == PREVIEW_ID)
        {
            sp.frame_count = sp.frame_count.map(|v| v.saturating_sub(1).max(1));
        }
    }
    hud(f, meta, &snap["stats"]);
    let exit = if stage == 0 { 4 } else { 7 };
    if phase == "intro" {
        let message = if b(view, "/specialGreeting") {
            s(meta, "/messages/specialGreeting")
        } else if stage == 0 {
            s(meta, "/messages/greeting")
        } else {
            a(meta, "/stageDescriptions")
                .get((stage - 1).max(0) as usize)
                .and_then(Value::as_str)
                .unwrap_or("")
        };
        body(f, meta, message);
        control(
            f,
            "native-housing-intro",
            "继续房产介绍",
            Rect::new(0, 0, 640, 480),
            change(&state, "phase", json!("menu")),
            &["Enter"],
        );
        f.controls.last_mut().unwrap().z = 900;
        back(f, meta, ui, exit);
    } else if phase == "insufficient" {
        body(f, meta, s(meta, "/messages/insufficient"));
        control(
            f,
            "native-housing-continue",
            "离开资金不足提示",
            Rect::new(0, 0, 640, 480),
            choose(exit),
            &["Enter"],
        );
        f.requests.push(SceneRequest::AfterDelay {
            elapsed_ms: state["elapsed"].as_u64().unwrap_or(0),
            delay_ms: 10_001, // 0042AD6D waits through the deadline itself.
            action: choose(exit),
        });
        back(f, meta, ui, exit);
    } else if phase == "completed" {
        body(f, meta, s(meta, "/messages/completed"));
        control(
            f,
            "native-housing-continue",
            "继续房产结算",
            Rect::new(0, 0, 640, 480),
            choose(0),
            &["Enter", "Escape"],
        );
        // Native 0042a550 returns immediately after its blocking settlement.
        // The core then opens the original investment preview when appropriate.
        f.requests.push(SceneRequest::AfterDelay {
            elapsed_ms: state["elapsed"].as_u64().unwrap_or(0),
            delay_ms: 0,
            action: choose(0),
        });
    } else if stage == 0 {
        f.sampled_mouse_release = true;
        let selection_front = ui.runtime.housing_selection_front;
        let description = selection_front.map_or(selection, |front| front.description);
        body(f, meta, s(&meta["houses"][description], "/description"));
        control(
            f,
            &format!("native-housing-style-{selection}"),
            ["欧洲式住宅", "美国式住宅", "日本式住宅", "中国式住宅"][selection],
            rect(preview),
            change(&state, "selection", json!(selection)),
            &[],
        );
        if selection > 0 {
            strip(
                f,
                "native-housing-prev",
                &meta["previous"],
                "上一种住宅",
                change(&state, "selection", json!(selection - 1)),
                ui,
                true,
                &["ArrowLeft:up"],
            );
        }
        if selection < 3 {
            strip(
                f,
                "native-housing-next",
                &meta["next"],
                "下一种住宅",
                change(&state, "selection", json!(selection + 1)),
                ui,
                true,
                &["ArrowRight:up"],
            );
        }
        if let Some(front) = selection_front {
            // The description and arrows are drawn before the final preview is selected.
            f.sprites.retain(|sprite| !matches!(sprite.id.as_str(), "native-housing-prev" | "native-housing-next"));
            for ((id, asset), crop) in [("native-housing-prev", "previous"), ("native-housing-next", "next")]
                .into_iter().zip(front.arrows)
            {
                if let Some(crop) = crop
                    && let Some(index) = image(f, id, &meta[asset], 50)
                {
                    f.sprites[index].frame_count = Some(3);
                    f.sprites[index].height = Some(n(&meta[asset], "/frameHeight").max(1) as u32);
                    f.sprites[index].frame = crop;
                }
            }
            f.submission = Some(HOUSING_SELECTION_FRONT);
        }
        strip(
            f,
            "native-housing-yes",
            &meta["yes"],
            "确定购买住宅",
            choose(selection as i32),
            ui,
            has_option(view, selection as i32),
            &["Enter"],
        );
        back(f, meta, ui, exit);
    } else {
        body(
            f,
            meta,
            s(
                meta,
                if stage == 1 {
                    "/messages/investOnly"
                } else if stage >= 13 {
                    "/messages/incomeOnly"
                } else {
                    "/messages/investAndIncome"
                },
            ),
        );
        if stage == 1 {
            strip(
                f,
                "native-housing-yes",
                &meta["yes"],
                "确定房产投资",
                choose(5),
                ui,
                has_option(view, 5),
                &["Enter"],
            );
            strip(
                f,
                "native-housing-no",
                &meta["no"],
                "取消房产投资",
                choose(exit),
                ui,
                true,
                &[],
            );
        } else {
            for (id, key, label, index) in [
                ("native-housing-invest", "invest", "继续投资", 5),
                ("native-housing-income", "income", "提取房产收益", 6),
            ] {
                if has_option(view, index) {
                    let v = &meta[key][usize::from(ui.hover.as_deref() == Some(id))];
                    animated_pair(f, id, &meta[key], ui, 50);
                    control(f, id, label, rect(v), choose(index), &[]);
                }
            }
        }
        back(f, meta, ui, exit);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{path::PathBuf, sync::OnceLock};
    fn content() -> SceneContent<'static> {
        static DATA: OnceLock<(Value, Value, Value)> = OnceLock::new();
        let (manifest, maps, rules) = DATA.get_or_init(|| {
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
            let read = |p: &str| {
                serde_json::from_slice::<Value>(&std::fs::read(root.join(p)).unwrap()).unwrap()
            };
            let mut manifest = read("assets/manifest.json");
            manifest["_nativeHousing"] = read("assets/catalog/native-housing.json");
            (
                manifest,
                read("assets/catalog/maps.json"),
                read("assets/catalog/rules.json"),
            )
        });
        SceneContent {
            manifest,
            maps,
            rules,
        }
    }
    fn snap(stage: i32) -> Value {
        let options = if stage == 0 {
            json!([{"index":0},{"index":1},{"index":2},{"index":3},{"index":4}])
        } else if stage == 1 {
            json!([{"index":5},{"index":7}])
        } else if stage == 13 {
            json!([{"index":6},{"index":7}])
        } else {
            json!([{"index":5},{"index":6},{"index":7}])
        };
        json!({"revision":1,"turn":0,"nativeView":{"kind":"housing","housing":{"style":if stage==0{-1}else{0},"investmentStage":stage},"options":options},"stats":{"money":2460,"morality":100,"intelligence":100,"charm":100,"stamina":100}})
    }
    fn ui(snap: &Value) -> PresentationState {
        let mut ui = PresentationState::default();
        ui.screen = Screen::Game;
        ui.profile["_nativePanel"] = panel(snap, &ui);
        ui
    }
    fn render(c: &SceneContent<'_>, s: &Value, ui: &PresentationState) -> SceneFrame {
        let mut f = SceneFrame::default();
        assert!(compose(&mut f, c, s, ui));
        for sp in &f.sprites {
            assert!(
                !c.manifest["resources"][&sp.resource_id].is_null(),
                "Missing {}",
                sp.resource_id
            );
        }
        f
    }
    fn get<'a>(f: &'a SceneFrame, id: &str) -> &'a SceneControl {
        f.controls.iter().find(|c| c.id == id).unwrap()
    }
    fn apply(ui: &mut PresentationState, action: &Action) {
        if let Action::Ui(UiAction::SetField { field, value }) = action {
            ui.profile[field] = value.clone();
        } else {
            panic!("Expected local UI action");
        }
    }
    #[test]
    fn housing_button_pairs_keep_both_native_clocks_and_resources_across_hover() {
        let c = content();
        let snapshot = snap(2);
        let mut ui = ui(&snapshot);
        ui.profile["_nativePanel"]["phase"] = json!("menu");
        super::super::clocks::update_animations(&c, &snapshot, &mut ui, 0);
        for (step, hovered) in [
            None,
            Some("native-housing-back"),
            Some("native-housing-invest"),
            Some("native-housing-income"),
            None,
        ]
        .into_iter()
        .enumerate()
        {
            ui.hover = hovered.map(str::to_owned);
            super::super::clocks::update_animations(&c, &snapshot, &mut ui, 172);
            let frame = render(&c, &snapshot, &ui);
            for (id, key, interval, option) in [
                ("native-housing-back", "back", 114, 7),
                ("native-housing-invest", "invest", 71, 5),
                ("native-housing-income", "income", 171, 6),
            ] {
                for (index, meta) in a(&c.native_housing()[key], "").iter().enumerate() {
                    let resource = s(meta, "/resource");
                    assert_eq!(
                        frame
                            .required_resources
                            .iter()
                            .filter(|id| id.as_str() == resource)
                            .count(),
                        1
                    );
                    let sprite_id = format!("{id}-{index}");
                    let clock = &ui.runtime.animations[&sprite_id];
                    assert_eq!(clock.resource, resource);
                    assert_eq!(clock.frame, step as u32 + 1, "{sprite_id}");
                    let sprite = frame.sprites.iter().find(|v| v.id == sprite_id).unwrap();
                    assert_eq!(sprite.playback.as_ref().unwrap().interval_ms, interval);
                    assert_eq!(sprite.x >= 0, index == usize::from(hovered == Some(id)));
                }
                assert_eq!(get(&frame, id).action, choose(option));
            }
        }
    }
    #[test]
    fn four_original_house_animations_browse_without_issuing_a_transaction() {
        let c = content();
        let snap = snap(0);
        let before = snap.clone();
        let mut ui = ui(&snap);
        let f = render(&c, &snap, &ui);
        apply(&mut ui, &get(&f, "native-housing-intro").action);
        for selection in 0..4 {
            let f = render(&c, &snap, &ui);
            assert!(
                f.palette_sections.iter().all(|(_, _, last)| *last <= 200),
                "The room's unused colors must not erase the original 224..255 counter palette"
            );
            assert!(f.palette_sections.iter().any(|(id, first, last)| id
                == s(
                    &c.native_housing()["houses"][selection as usize],
                    "/resource"
                )
                && *first == 2
                && *last == 141));
            assert_eq!(
                get(&f, &format!("native-housing-style-{selection}")).bounds,
                Rect::new(357, 51, 200, 200)
            );
            assert_eq!(
                get(&f, "native-housing-yes").bounds,
                Rect::new(393, 423, 59, 25)
            );
            assert_eq!(get(&f, "native-housing-yes").action, choose(selection));
            assert_eq!(get(&f, "native-housing-back").keys, ["Escape:up"]);
            assert_eq!(
                f.controls.iter().any(|v| v.id == "native-housing-prev"),
                selection > 0
            );
            assert_eq!(
                f.controls.iter().any(|v| v.id == "native-housing-next"),
                selection < 3
            );
            if selection < 3 {
                assert_eq!(get(&f, "native-housing-next").keys, ["ArrowRight:up"]);
                apply(&mut ui, &get(&f, "native-housing-next").action);
            }
            if selection > 0 {
                assert_eq!(get(&f, "native-housing-prev").keys, ["ArrowLeft:up"]);
            }
        }
        assert_eq!(snap, before);
        let restored: PresentationState =
            serde_json::from_value(serde_json::to_value(&ui).unwrap()).unwrap();
        assert_eq!(
            get(&render(&c, &snap, &restored), "native-housing-yes").action,
            choose(3)
        );
    }
    #[test]
    fn insufficient_balance_uses_the_original_message_wait_and_exit_index() {
        let c = content();
        let snap = snap(0);
        let mut ui = ui(&snap);
        ui.profile["_nativeError"] = json!("持有金必须高于房价。");
        update(&c, &snap, &mut ui, 16);
        let f = render(&c, &snap, &ui);
        assert_eq!(s(&ui.profile, "/_nativePanel/phase"), "insufficient");
        assert_eq!(get(&f, "native-housing-continue").action, choose(4));
        assert!(
            f.texts
                .iter()
                .any(|t| t.text == s(c.native_housing(), "/messages/insufficient"))
        );
        assert!(f.requests.iter().any(
            |r| matches!(r,SceneRequest::AfterDelay{delay_ms:10_001,action,..} if action==&choose(4))
        ));
        assert!(f.controls.iter().all(|c| !c.id.starts_with("choice-")));
    }
    #[test]
    fn investment_stages_expose_only_original_live_options_and_coordinates() {
        let c = content();
        for stage in 1..=13 {
            let snap = snap(stage);
            let mut ui = ui(&snap);
            ui.profile["_nativePanel"]["phase"] = json!("menu");
            let f = render(&c, &snap, &ui);
            if stage == 1 {
                assert_eq!(get(&f, "native-housing-yes").action, choose(5));
                assert_eq!(get(&f, "native-housing-no").action, choose(7));
            } else {
                assert_eq!(get(&f, "native-housing-income").action, choose(6));
                assert_eq!(
                    get(&f, "native-housing-income").bounds,
                    Rect::new(458, 423, 59, 25)
                );
                assert_eq!(
                    f.controls.iter().any(|v| v.id == "native-housing-invest"),
                    stage < 13
                );
            }
            assert_eq!(get(&f, "native-housing-back").action, choose(7));
        }
    }
    #[test]
    fn native_attribute_digits_advance_one_visible_step_and_survive_a_paused_save() {
        let c = content();
        let mut snap = snap(0);
        let mut ui = ui(&snap);
        ui.profile["_nativePanel"]["phase"] = json!("menu");
        snap["revision"] = json!(2);
        snap["nativeView"]["housing"] = json!({"style":0,"investmentStage":1});
        snap["nativeView"]["result"] = json!("住宅购买成功。");
        for key in ["charm", "morality", "intelligence", "stamina"] {
            snap["stats"][key] = json!(400);
        }
        update(&c, &snap, &mut ui, 16);
        let f = render(&c, &snap, &ui);
        assert!(
            f.sprites
                .iter()
                .any(|s| s.id == "native-housing-gain-effect-0" && s.x == 356 && s.y == 160)
        );
        ui.runtime.animations.insert(
            "native-housing-gain-effect-0".into(),
            AnimationClock {
                finished: true,
                ..Default::default()
            },
        );
        update(&c, &snap, &mut ui, 60000);
        assert_eq!(n(&ui.profile, "/_nativePanel/gainY"), 230);
        update(&c, &snap, &mut ui, 60000);
        assert_eq!(n(&ui.profile, "/_nativePanel/gainY"), 214);
        ui.screen = Screen::Saves;
        let serialized = serde_json::to_value(&ui).unwrap();
        update(&c, &snap, &mut ui, 60000);
        assert_eq!(serde_json::to_value(&ui).unwrap(), serialized);
        let mut restored: PresentationState = serde_json::from_value(serialized).unwrap();
        restored.screen = Screen::Game;
        update(&c, &snap, &mut restored, 16);
        assert_eq!(n(&restored.profile, "/_nativePanel/gainY"), 198);
        assert_eq!(n(&restored.profile, "/_nativePanel/shownStats/charm"), 100);
        assert_eq!(n(&snap, "/stats/charm"), 400);
    }

    fn purchased(old_stats: Value, final_stats: Value) -> (Value, PresentationState) {
        let mut snapshot = snap(0);
        snapshot["stats"] = old_stats;
        let mut ui = ui(&snapshot);
        snapshot["revision"] = json!(2);
        snapshot["nativeView"]["housing"] = json!({"style":1,"investmentStage":1});
        snapshot["nativeView"]["result"] = json!("住宅购买成功。");
        snapshot["stats"] = final_stats;
        update(&content(), &snapshot, &mut ui, 16);
        (snapshot, ui)
    }

    #[test]
    fn housing_gain_escape_release_skips_one_attribute_without_a_core_action() {
        let c = content();
        let old =
            json!({"money":50001,"charm":100,"morality":100,"intelligence":100,"stamina":100});
        let final_stats =
            json!({"money":10001,"charm":250,"morality":250,"intelligence":250,"stamina":250});
        // Escape during the effect, the first digit's flight, or after the
        // hundreds digit landed must all preserve the entire +150 reward.
        for (phase, digit, y, shown) in [
            ("effect", 0, 230, 100),
            ("digits", 0, 134, 100),
            ("digits", 1, 214, 200),
        ] {
            let (snapshot, mut ui) = purchased(old.clone(), final_stats.clone());
            let before = snapshot.clone();
            ui.profile["_nativePanel"]["gainPhase"] = json!(phase);
            ui.profile["_nativePanel"]["gainDigit"] = json!(digit);
            ui.profile["_nativePanel"]["gainX"] = json!(356 + digit * 30);
            ui.profile["_nativePanel"]["gainY"] = json!(y);
            ui.profile["_nativePanel"]["shownStats"]["charm"] = json!(shown);
            let counter = ui.profile["_nativePanel"]["counterElapsed"].clone();
            let frame = render(&c, &snapshot, &ui);
            let skip = get(&frame, "native-housing-settlement-skip");
            assert_eq!(skip.bounds, Rect::new(0, 0, 0, 0));
            assert_eq!(skip.keys, ["Escape:up"]);
            assert!(frame.requests.is_empty());
            assert!(
                frame
                    .controls
                    .iter()
                    .all(|control| !matches!(control.action, Action::Game(_)))
            );
            apply(&mut ui, &skip.action);
            let once = ui.profile.clone();
            // Multiple releases read from the same composed frame must not
            // skip a second attribute or replay a numerical award.
            apply(&mut ui, &skip.action);
            assert_eq!(ui.profile, once);
            assert_eq!(n(&ui.profile, "/_nativePanel/gainIndex"), 1);
            assert_eq!(s(&ui.profile, "/_nativePanel/phase"), "gain");
            assert_eq!(s(&ui.profile, "/_nativePanel/gainPhase"), "effect");
            assert_eq!(n(&ui.profile, "/_nativePanel/gainDigit"), 0);
            assert_eq!(n(&ui.profile, "/_nativePanel/gainX"), 0);
            assert_eq!(n(&ui.profile, "/_nativePanel/gainY"), 230);
            assert_eq!(n(&ui.profile, "/_nativePanel/elapsed"), 0);
            assert_eq!(ui.profile["_nativePanel"]["counterElapsed"], counter);
            assert_eq!(ui.profile["_nativePanel"]["oldStats"], old);
            assert_eq!(
                ui.profile["_nativePanel"]["shownStats"],
                json!({"money":50001,"charm":250,"morality":100,"intelligence":100,"stamina":100})
            );

            for index in 1..4 {
                update(&c, &snapshot, &mut ui, 16);
                let frame = render(&c, &snapshot, &ui);
                assert!(
                    frame
                        .sprites
                        .iter()
                        .any(|sprite| sprite.id == format!("native-housing-gain-effect-{index}"))
                );
                assert!(frame.requests.is_empty());
                apply(
                    &mut ui,
                    &get(&frame, "native-housing-settlement-skip").action,
                );
                assert_eq!(n(&ui.profile, "/_nativePanel/gainIndex"), index + 1);
            }
            update(&c, &snapshot, &mut ui, 16);
            let frame = render(&c, &snapshot, &ui);
            assert_eq!(s(&ui.profile, "/_nativePanel/phase"), "completed");
            assert!(
                !frame
                    .controls
                    .iter()
                    .any(|control| control.id == "native-housing-settlement-skip")
            );
            assert!(frame.requests.iter().any(|request| matches!(request,
                SceneRequest::AfterDelay { delay_ms: 0, action, .. } if *action == choose(0))));
            for key in ["charm", "morality", "intelligence", "stamina"] {
                assert_eq!(
                    ui.profile["_nativePanel"]["shownStats"][key],
                    final_stats[key]
                );
            }
            assert_eq!(snapshot, before);
        }
    }

    #[test]
    fn housing_gain_natural_and_skipped_digit_boundaries_resume_identically() {
        let c = content();
        let old =
            json!({"money":50001,"charm":100,"morality":100,"intelligence":100,"stamina":100});
        let final_stats =
            json!({"money":10001,"charm":250,"morality":250,"intelligence":250,"stamina":250});
        let (snapshot, mut ui) = purchased(old, final_stats);
        ui.profile["_nativePanel"]["gainPhase"] = json!("digits");
        ui.profile["_nativePanel"]["gainDigit"] = json!(2);
        ui.profile["_nativePanel"]["gainX"] = json!(356);
        ui.profile["_nativePanel"]["gainY"] = json!(17);
        ui.profile["_nativePanel"]["shownStats"]["charm"] = json!(250);
        // This is the existing web-save schema: the final zero has not yet
        // landed, while the hundreds and tens were already displayed.
        let saved = serde_json::to_value(&ui).unwrap();
        let mut natural: PresentationState = serde_json::from_value(saved.clone()).unwrap();
        let mut skipped: PresentationState = serde_json::from_value(saved).unwrap();
        let frame = render(&c, &snapshot, &skipped);
        apply(
            &mut skipped,
            &get(&frame, "native-housing-settlement-skip").action,
        );
        update(&c, &snapshot, &mut natural, 0);
        assert_eq!(natural.profile, skipped.profile);
        let mut restored: PresentationState =
            serde_json::from_value(serde_json::to_value(&skipped).unwrap()).unwrap();
        for state in [&mut natural, &mut restored] {
            update(&c, &snapshot, state, 16);
            let frame = render(&c, &snapshot, state);
            assert!(
                frame
                    .sprites
                    .iter()
                    .any(|sprite| sprite.id == "native-housing-gain-effect-1")
            );
            assert_eq!(n(&state.profile, "/_nativePanel/shownStats/charm"), 250);
            assert_eq!(n(&state.profile, "/_nativePanel/shownStats/morality"), 100);
        }
        assert_eq!(natural.profile, restored.profile);
    }

    #[test]
    fn housing_gain_zero_bonuses_and_capped_rewards_preserve_the_final_snapshot() {
        let c = content();
        let old =
            json!({"money":50001,"charm":9999,"morality":9950,"intelligence":100,"stamina":9999});
        let final_stats =
            json!({"money":10001,"charm":9999,"morality":9999,"intelligence":100,"stamina":9999});
        let (snapshot, ui) = purchased(old, final_stats);
        let before = snapshot.clone();
        assert_eq!(n(&ui.profile, "/_nativePanel/gainIndex"), 1);
        for skip in [false, true] {
            let mut state: PresentationState =
                serde_json::from_value(serde_json::to_value(&ui).unwrap()).unwrap();
            let frame = render(&c, &snapshot, &state);
            assert_eq!(
                frame
                    .sprites
                    .iter()
                    .filter(|sprite| sprite.id.starts_with("native-housing-gain-digit-"))
                    .count(),
                2,
                "the capped reward animates 49, not the uncapped 150"
            );
            if skip {
                apply(
                    &mut state,
                    &get(&frame, "native-housing-settlement-skip").action,
                );
            } else {
                state.runtime.animations.insert(
                    "native-housing-gain-effect-1".into(),
                    AnimationClock {
                        finished: true,
                        ..Default::default()
                    },
                );
            }
            for _ in 0..40 {
                update(&c, &snapshot, &mut state, 16);
                assert!(n(&state.profile, "/_nativePanel/shownStats/morality") <= 9999);
                if s(&state.profile, "/_nativePanel/phase") == "completed" {
                    break;
                }
            }
            assert_eq!(s(&state.profile, "/_nativePanel/phase"), "completed");
            assert_eq!(n(&state.profile, "/_nativePanel/gainIndex"), 4);
            for key in ["charm", "morality", "intelligence", "stamina"] {
                assert_eq!(
                    state.profile["_nativePanel"]["shownStats"][key],
                    snapshot["stats"][key]
                );
            }
            assert_eq!(snapshot, before);
        }
    }
}
