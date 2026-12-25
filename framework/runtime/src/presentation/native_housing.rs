//! Housing counter recovered from 004296b0 / 0042a550. The core remains the
//! sole owner of transactions; this module owns the original counter's cursor,
//! introduction, error wait and frame-driven attribute settlement presentation.
use super::*;
#[cfg(feature = "device-input")]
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

#[cfg(feature = "device-input")]
pub(crate) fn housing_selection_active(snapshot: &Value, ui: &PresentationState) -> bool {
    ui.screen == Screen::Game
        && purchase_preview(snapshot)
        && s(&ui.profile, "/_nativePanel/phase") == "menu"
}

#[cfg(feature = "device-input")]
pub(crate) fn poll_housing_selection(
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &mut PresentationState,
    point: (i32, i32),
    released: bool,
    key_direction: Option<i32>,
) -> bool {
    if !released && key_direction.is_none() {
        return false;
    }
    let mut state = panel(snapshot, ui);
    let mut selection = n(&state, "/selection").clamp(0, 3);
    let mut moved = false;
    let mut clicked = false;
    let meta = c.native_housing();
    // 0042B0FE and 0042B17E each check a button, then its direction key.
    // The left branch can change whether the right branch runs.
    for (delta, limit, name) in [(-1, 0, "previous"), (1, 3, "next")] {
        if selection == limit {
            continue;
        }
        let bounds = rect(&meta[name]);
        let mouse = released && contains(bounds, point, HitMode::MouseRelease, true);
        if mouse {
            selection += delta;
            clicked = true;
            moved = true;
        }
        if key_direction == Some(delta) && selection != limit {
            selection += delta;
            moved = true;
        }
    }
    if moved {
        state["selection"] = json!(selection);
        state["elapsed"] = json!(0);
        ui.profile["_nativePanel"] = state;
    }
    clicked
}

fn bind_preview_tracks(c: &SceneContent<'_>, snap: &Value, ui: &mut PresentationState) {
    let scope = scope(snap);
    if ui
        .runtime
        .housing_preview_tracks
        .as_ref()
        .is_some_and(|old| old.scope == scope)
    {
        return;
    }
    let mut frames = [None; 4];
    if ui.runtime.housing_preview_tracks.is_none()
        && let Some(legacy) = ui
            .runtime
            .animations
            .get(PREVIEW_ID)
            .filter(|clock| !clock.initial)
        && let Some(style) = a(c.native_housing(), "/houses")
            .iter()
            .position(|house| c.resolve(s(house, "/resource")) == legacy.resource)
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
    let Some(sprite) = frame
        .sprites
        .iter_mut()
        .find(|sprite| sprite.id == PREVIEW_ID && sprite.playback.is_none())
    else {
        return;
    };
    let Some(style) = a(meta, "/houses")
        .iter()
        .position(|house| c.resolve(s(house, "/resource")) == sprite.resource_id)
    else {
        return;
    };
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
        None => {
            *clock = Some(HousingPreviewClock {
                frame: 0,
                last_tick: now,
            })
        }
    }
    sprite.frame = clock.unwrap().frame % frame_count;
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
    f.hold_on_exit = true;
    let meta = c.native_housing();
    let view = &snap["nativeView"];
    let state = panel(snap, ui);
    let stage = n(view, "/housing/investmentStage");
    f.hold_while_loading = stage == 0;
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
            f.sprites[index].frame = ui
                .runtime
                .housing_preview_tracks
                .as_ref()
                .filter(|track| track.scope == state["scope"].as_str().unwrap_or_default())
                .and_then(|track| track.frames[selection])
                .map_or(0, |clock| clock.frame);
        }
    } else {
        moving(f, PREVIEW_ID, preview, 10, false);
    }
    if stage > 0
        && s(view, "/result").is_empty()
        && let Some(sp) = f.sprites.iter_mut().find(|v| v.id == PREVIEW_ID)
    {
        sp.frame_count = sp.frame_count.map(|v| v.saturating_sub(1).max(1));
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
        body(f, meta, s(&meta["houses"][selection], "/description"));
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

#[cfg(all(test, framework_regression))]
crate::regression!("presentation/native_housing");
