//! Original native storefronts and career selector. Catalog coordinates come
//! from the fixed executable; the view only projects the core's real choices.
use super::*;
mod career;
use career::career;
mod equipment;
use equipment::equipment;
mod item_shop;
use item_shop::item_shop;
mod stat_shop;
use crate::input::{HitMode, contains};
use stat_shop::stat_shop;

const RESEARCH_RESULT: &str = "native-research-result";
const EQUIPMENT_WAIT_MS: u64 = 10_000;
const STAT_SHOP_GROWTH_FRONT: &str = "stat-shop-growth-front";
const FURNITURE_GROWTH_FRONT: &str = "furniture-growth-front";
const ITEM_SHOP_FAREWELL: &str = "item-shop-farewell";
const FURNITURE_STATS: [(&str, i32); 4] = [
    ("charm", 379),
    ("intelligence", 77),
    ("stamina", 530),
    ("morality", 229),
];
fn equipment_exit(ui: &PresentationState) -> &Value {
    let exit = &ui.profile["_equipmentExit"];
    if exit.is_null() {
        &ui.profile["_researchExit"]
    } else {
        exit
    }
}

pub(super) fn accept_equipment_result(
    previous: &Value,
    snapshot: &Value,
    events: &[Value],
    ui: &mut PresentationState,
) {
    if !events
        .iter()
        .any(|event| matches!(s(event, "/type"), "equipmentPurchase" | "equipmentResearch"))
    {
        return;
    }
    let mut state = panel(snapshot, ui);
    state["phase"] = json!("result");
    state["elapsed"] = json!(0);
    let exit = equipment_exit(ui);
    if s(exit, "/scope") == scope(previous) {
        // Enter can mark this iteration for exit before the mouse settles the offer.
        let mut exit = exit.clone();
        exit["scope"] = state["scope"].clone();
        ui.profile["_equipmentExit"] = exit;
    }
    ui.profile["_nativePanel"] = state;
}

pub(crate) fn accept_stat_shop_rejection(snapshot: &Value, ui: &mut PresentationState) -> bool {
    if s(snapshot, "/nativeView/kind") != "statShop" {
        return false;
    }
    let state = &mut ui.profile["_nativePanel"];
    if s(state, "/scope") != scope(snapshot) || selected(state) < 0 {
        return false;
    }
    clear_stat_shop_selection(state, "insufficient");
    ui.profile["_nativeHover"] = Value::Null;
    true
}

pub(crate) fn begin_stat_shop_growth(
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &mut PresentationState,
    index: i32,
) -> bool {
    let view = &snapshot["nativeView"];
    if s(view, "/kind") != "statShop" || selected(&panel(snapshot, ui)) != index {
        return false;
    }
    let Some(offer) = a(view, "/offers")
        .iter()
        .find(|offer| n(offer, "/index") == index && !b(offer, "/disabled"))
    else {
        return false;
    };
    let shop = &c.native_ui()["statShop"];
    let group = n(offer, "/group") as usize;
    let Some(effect) = a(shop, "/growth/effects").get(group) else {
        return false;
    };
    let current = stat_shop_attribute(snapshot, s(effect, "/attribute"));
    let amount = virtual_life_core::original_rules::stat_shop_growth_amount(
        group,
        current,
        i32::from(n(offer, "/amount") as i16),
    );
    if amount <= 0 || n(snapshot, "/stats/money") < n(offer, "/price") {
        return false;
    }
    ui.runtime.stat_shop_growth = Some(StatShopGrowth {
        index,
        group,
        shown: current,
        submission: 5,
        rendered: false,
        digits: amount
            .to_string()
            .bytes()
            .map(|value| value - b'0')
            .collect(),
        step: StatShopGrowthStep::Effect {
            frame: 0,
            elapsed_ms: 0,
        },
    });
    let serial = ui.runtime.frame_number;
    super::clocks::queue_sound(ui, "native-stat-buy", s(shop, "/buySound"), serial);
    true
}

pub(crate) fn completed_stat_shop_growth(ui: &PresentationState) -> Option<i32> {
    let growth = ui.runtime.stat_shop_growth.as_ref()?;
    (growth.rendered && matches!(growth.step, StatShopGrowthStep::Complete)).then_some(growth.index)
}

pub(super) fn accept_furniture_growth(
    previous: &Value,
    snapshot: &Value,
    ui: &mut PresentationState,
) {
    if s(previous, "/pending/returnTo") != "shop" || s(snapshot, "/nativeView/kind") != "itemShop" {
        return;
    }
    let Some(offer) = a(snapshot, "/nativeView/offers")
        .iter()
        .find(|offer| n(offer, "/category") == 0 && b(offer, "/purchased"))
    else {
        return;
    };
    let index = n(offer, "/index");
    let mut state = panel(snapshot, ui);
    state["tab"] = json!(0);
    state["selection"] = json!(index);
    state["phase"] = json!("result");
    state["elapsed"] = json!(0);
    if let Some((group, before, amount)) =
        FURNITURE_STATS
            .iter()
            .enumerate()
            .find_map(|(group, (key, _))| {
                let before = stat_shop_attribute(previous, key);
                let amount = stat_shop_attribute(snapshot, key) - before;
                (amount > 0).then_some((group, before, amount))
            })
    {
        state["phase"] = json!(FURNITURE_GROWTH_FRONT);
        ui.runtime.furniture_growth = Some(StatShopGrowth {
            index,
            group,
            shown: before,
            submission: 0,
            rendered: false,
            digits: amount
                .to_string()
                .bytes()
                .map(|value| value - b'0')
                .collect(),
            step: StatShopGrowthStep::Effect {
                frame: 0,
                elapsed_ms: 0,
            },
        });
    }
    ui.profile["_nativePanel"] = state;
}

pub(super) fn accept_stat_shop_purchase(
    previous: &Value,
    snapshot: &Value,
    ui: &mut PresentationState,
) {
    if s(previous, "/nativeView/kind") != "statShop"
        || s(snapshot, "/nativeView/kind") != "statShop"
        || n(snapshot, "/nativeView/purchases") <= n(previous, "/nativeView/purchases")
    {
        return;
    }
    let previous = panel(previous, ui);
    let mut state = panel(snapshot, ui);
    clear_stat_shop_selection(&mut state, "empty");
    state["elapsed"] = if n(snapshot, "/nativeView/purchases") >= 3 {
        json!(0)
    } else {
        previous["elapsed"].clone()
    };
    ui.profile["_nativePanel"] = state;
}

fn clear_stat_shop_selection(state: &mut Value, message: &str) {
    state["selection"] = json!(-1);
    state["phase"] = json!("menu");
    state["retainedMessage"] = json!(message);
    state["retainedOffer"] = Value::Null;
}

pub(crate) fn finish_native_panel_submission(
    frame: &SceneFrame,
    snapshot: &Value,
    ui: &mut PresentationState,
) {
    if frame.key == STAT_SHOP_GROWTH_FRONT {
        if let Some(growth) = &mut ui.runtime.stat_shop_growth {
            growth.rendered = true;
        }
        return;
    }
    if frame.key == FURNITURE_GROWTH_FRONT {
        if let Some(growth) = &mut ui.runtime.furniture_growth {
            growth.rendered = true;
            if matches!(growth.step, StatShopGrowthStep::Complete) {
                ui.runtime.furniture_growth = None;
                let state = &mut ui.profile["_nativePanel"];
                state["phase"] = json!("result");
                state["elapsed"] = json!(0);
            }
        }
        return;
    }
    if frame.key == ITEM_SHOP_FAREWELL {
        let state = &mut ui.profile["_nativePanel"];
        if s(state, "/scope") == scope(snapshot) && s(state, "/phase") == frame.key {
            state["submitted"] = json!(true);
        }
    }
}

pub(crate) fn take_native_panel_exit(snapshot: &Value, ui: &mut PresentationState) -> Option<i64> {
    if s(snapshot, "/nativeView/kind") == "itemShop" {
        let state = &mut ui.profile["_nativePanel"];
        let phase = s(state, "/phase");
        if s(state, "/scope") == scope(snapshot)
            && (phase == ITEM_SHOP_FAREWELL && b(state, "/submitted")
                || phase == "item-shop-exit-front")
        {
            state["phase"] = json!("menu");
            state["submitted"] = json!(false);
            return snapshot["nativeView"]["exitIndex"].as_i64();
        }
        return None;
    }
    if s(snapshot, "/nativeView/kind") == "statShop" {
        let exit = &ui.profile["_statShopExit"];
        if s(exit, "/scope") == scope(snapshot) {
            ui.profile["_statShopExit"] = Value::Null;
            return snapshot["nativeView"]["exitIndex"].as_i64();
        }
        return None;
    }
    let view = &snapshot["nativeView"];
    if s(view, "/kind") != "equipmentWorkshop" {
        return None;
    }
    let scope = scope(snapshot);
    let exit = equipment_exit(ui);
    let requested = s(exit, "/scope") == scope;
    let state = &ui.profile["_nativePanel"];
    let timed_out = s(state, "/scope") == scope
        && (s(state, "/phase") == "cancelled" || !s(view, "/outcome").is_empty())
        && state["elapsed"].as_u64().unwrap_or(0) >= EQUIPMENT_WAIT_MS;
    if !requested && !timed_out {
        return None;
    }
    // Older continuation saves may have a pending mode choice.
    let mode_option = if requested && s(view, "/mode").is_empty() {
        exit["modeOption"].as_i64()
    } else {
        None
    };
    let index = mode_option
        .or_else(|| view["continueIndex"].as_i64())
        .or_else(|| view["exitIndex"].as_i64())?;
    if timed_out {
        ui.profile["_nativePanel"]["elapsed"] = json!(0);
    }
    ui.profile["_equipmentExit"] = Value::Null;
    ui.profile["_researchExit"] = Value::Null;
    Some(index)
}

pub(crate) fn request_stat_shop_exit(snapshot: &Value) -> Action {
    Action::Ui(UiAction::SetField {
        field: "_statShopExit".into(),
        value: json!({"scope":scope(snapshot)}),
    })
}

fn request_equipment_exit(scope: &Value) -> Action {
    Action::Ui(UiAction::SetField {
        field: "_equipmentExit".into(),
        value: json!({"scope":scope}),
    })
}

#[cfg(any(feature = "device-input", test))]
pub(crate) fn equipment_keyboard_exit(snapshot: &Value) -> Action {
    request_equipment_exit(&json!(scope(snapshot)))
}

fn next_purchase_phase(phase: &str) -> Option<&'static str> {
    match phase {
        "intro" => Some("description"),
        "description" => Some("confirm"),
        _ => None,
    }
}

fn scope(snapshot: &Value) -> String {
    format!(
        "{}:{}:{}:{}:{}",
        s(snapshot, "/nativeView/kind"),
        n(snapshot, "/revision"),
        n(snapshot, "/turn"),
        s(snapshot, "/nativeView/mode"),
        s(snapshot, "/nativeView/outcome")
    )
}
pub(crate) fn accept_item_shop_result(snapshot: &Value, ui: &mut PresentationState) -> bool {
    if s(snapshot, "/nativeView/kind") != "itemShop" {
        return false;
    }
    let state = panel(snapshot, ui);
    if s(&state, "/phase") != "result" {
        return false;
    }
    ui.profile["_nativePanel"] = state;
    ui.profile["_nativeHover"] = Value::Null;
    true
}

fn panel(snapshot: &Value, ui: &PresentationState) -> Value {
    let scope = scope(snapshot);
    let old = &ui.profile["_nativePanel"];
    let same_scope = s(old, "/scope") == scope;
    let mut state = if same_scope {
        old.clone()
    } else {
        json!({"scope":scope,"selection":-1,"tab":-1,"scroll":0,"elapsed":0,"purchases":n(snapshot,"/nativeView/purchases"),
            "phase":match s(snapshot,"/nativeView/kind") {"career"=>"intro","itemShop"=>"greeting","equipmentWorkshop" if s(snapshot,"/nativeView/mode")=="purchase"=>"intro",_=>"menu"}})
    };
    if s(snapshot, "/nativeView/kind") == "statShop" {
        // Older presentation saves can resume during one of the removed redraws.
        let message = match s(&state, "/phase") {
            "stat-shop-cancellation-front"
            | "stat-shop-payment-front"
            | "stat-shop-direct-payment-front" => Some("empty"),
            "stat-shop-rejection-front" => Some("insufficient"),
            _ => None,
        };
        if let Some(message) = message {
            clear_stat_shop_selection(&mut state, message);
        }
    } else if s(snapshot, "/nativeView/kind") == "itemShop" {
        let selection = selected(old);
        let offers = a(snapshot, "/nativeView/offers");
        if selection >= 0
            && s(old, "/scope").starts_with("itemShop:")
            && s(old, "/phase") == "menu"
            && (if same_scope {
                !error_message(ui).is_empty()
            } else {
                offers
                    .iter()
                    .any(|v| n(v, "/index") == selection && b(v, "/purchased"))
            })
        {
            state["tab"] = old["tab"].clone();
            state["selection"] = json!(selection);
            state["phase"] = json!("result");
            state["elapsed"] = json!(0);
        }
        // Restore the destination of any redraw checkpoint saved by older clients.
        let tab = n(&state, "/tab");
        match s(&state, "/phase") {
            "item-shop-confirmation-front" | "furniture-result-front" => {
                state["phase"] = json!("result")
            }
            FURNITURE_GROWTH_FRONT if ui.runtime.furniture_growth.is_none() => {
                state["phase"] = json!("result");
                state["elapsed"] = json!(0);
            }
            "item-shop-open-category-front"
            | "item-shop-cancellation-front"
            | "item-shop-sold-out-return" => {
                enter_item_shop_shelf(&mut state, snapshot, tab);
            }
            "item-shop-result-close-front" => {
                let tab = if item_shop_has_stock(offers, tab) {
                    tab
                } else {
                    -1
                };
                enter_item_shop_shelf(&mut state, snapshot, tab);
            }
            "item-shop-farewell-exit" => state["phase"] = json!(ITEM_SHOP_FAREWELL),
            _ => {}
        }
        if let Some(fields) = state.as_object_mut() {
            for key in ["resultClose", "soldOutResult", "exitResult", "exit"] {
                fields.remove(key);
            }
        }
    } else if s(snapshot, "/nativeView/kind") == "equipmentWorkshop" {
        // Restore the settled state of earlier view-only checkpoints.
        match s(&state, "/phase") {
            "equipment-purchase-confirmation-front" | "equipment-research-confirmation-front" => {
                state["phase"] = json!("result")
            }
            "equipment-purchase-cancellation-front" | "equipment-research-cancellation-front" => {
                state["phase"] = json!("cancelled")
            }
            "equipment-research-selection-front" => state["phase"] = json!("menu"),
            _ => {}
        }
    }
    state
}
fn change(state: &Value, field: &str, value: Value) -> Action {
    let mut state = state.clone();
    state[field] = value;
    // 0042C970 keeps the entry time through selection and cancellation.
    if !s(&state, "/scope").starts_with("statShop:") {
        state["elapsed"] = json!(0);
    }
    if field == "selection" && selected(&state) < 0 && s(&state, "/phase") == "result" {
        state["phase"] = json!("menu");
    }
    Action::Ui(UiAction::SetField {
        field: "_nativePanel".into(),
        value: state,
    })
}
fn choose(index: i32) -> Action {
    Action::Game(json!({"type":"chooseOption","index":index}))
}
fn selected(state: &Value) -> i32 {
    state["selection"].as_i64().unwrap_or(-1) as i32
}
fn item_shop_has_stock(offers: &[Value], tab: i32) -> bool {
    offers
        .iter()
        .any(|offer| n(offer, "/category") == tab && !b(offer, "/purchased"))
}
fn item_shop_sold_out(snapshot: &Value) -> bool {
    a(snapshot, "/nativeView/offers")
        .iter()
        .all(|offer| b(offer, "/purchased"))
}
fn enter_item_shop_shelf(state: &mut Value, snapshot: &Value, tab: i32) {
    let sold_out = item_shop_sold_out(snapshot);
    state["tab"] = json!(if sold_out { -2 } else { tab });
    state["selection"] = json!(-1);
    state["phase"] = json!(if sold_out { ITEM_SHOP_FAREWELL } else { "menu" });
    state["elapsed"] = json!(0);
    state["submitted"] = json!(false);
}
fn hovered(snapshot: &Value, ui: &PresentationState) -> i32 {
    if s(&ui.profile, "/_nativeHover/scope") == scope(snapshot) {
        ui.profile["_nativeHover"]["index"].as_i64().unwrap_or(-1) as i32
    } else {
        -1
    }
}
fn stat_shop_attribute(snapshot: &Value, attribute: &str) -> i32 {
    if attribute == "affection" {
        n(snapshot, "/life/affection")
    } else {
        n(&snapshot["stats"], &format!("/{attribute}"))
    }
}
pub(crate) fn retain_stat_shop_description(snapshot: &Value, ui: &mut PresentationState) {
    if ui.screen != Screen::Game || s(snapshot, "/nativeView/kind") != "statShop" {
        return;
    }
    let mut state = panel(snapshot, ui);
    let over = hovered(snapshot, ui);
    if selected(&state) >= 0 {
        state["retainedMessage"] = Value::Null;
        state["retainedOffer"] = Value::Null;
    } else if over >= 0 {
        state["retainedMessage"] = Value::Null;
        state["retainedOffer"] = json!(over);
    } else if n(&state, "/elapsed") < 4000 && s(&state, "/retainedMessage") != "insufficient" {
        state["retainedMessage"] = Value::Null;
        state["retainedOffer"] = Value::Null;
    }
    ui.profile["_nativePanel"] = state;
}
fn hover(f: &mut SceneFrame, snapshot: &Value, index: i32) {
    let control = f.controls.last_mut().unwrap();
    control.on_hover = Some(Action::Ui(UiAction::SetField {
        field: "_nativeHover".into(),
        value: json!({"scope":scope(snapshot),"index":index}),
    }));
    // 0043D088 only replaces the research description index on a hit.
    if s(snapshot, "/nativeView/kind") != "equipmentWorkshop"
        || s(snapshot, "/nativeView/mode") != "research"
    {
        control.on_leave = Some(Action::Ui(UiAction::SetField {
            field: "_nativeHover".into(),
            value: Value::Null,
        }));
    }
}
fn rect(v: &Value) -> Rect {
    Rect::new(
        n(v, "/x"),
        n(v, "/y"),
        n(v, "/width").max(1) as u32,
        n(v, "/height").max(1) as u32,
    )
}
fn layer(f: &mut SceneFrame, id: &str, v: &Value, z: i32) {
    image(f, id, v, z);
}
fn moving(f: &mut SceneFrame, id: &str, v: &Value, z: i32, animate: bool, once: bool) {
    if let Some(index) = image(f, id, v, z) {
        let sp = &mut f.sprites[index];
        sp.frame_count = v["frameCount"].as_u64().map(|v| v as u32);
        if animate {
            sp.playback = Some(Playback {
                interval_ms: n(v, "/interval").max(1) as u32,
                once,
                max_advances: 1,
                immediate: true,
            });
        }
    }
}
fn strip(
    f: &mut SceneFrame,
    id: &str,
    v: &Value,
    action: Action,
    label: &str,
    ui: &PresentationState,
    disabled: bool,
) {
    let frame = if disabled || ui.pressed.as_deref() == Some(id) {
        2
    } else if ui.hover.as_deref() == Some(id) {
        1
    } else {
        0
    };
    let bounds = strip_face(f, id, v, frame);
    control(f, id, label, bounds, action, &[]);
    f.controls.last_mut().unwrap().enabled = !disabled;
}
fn strip_face(f: &mut SceneFrame, id: &str, v: &Value, frame: u32) -> Rect {
    let index = image(f, id, v, 30).expect("Native button metadata has a resource");
    let sp = &mut f.sprites[index];
    let bounds = strip_bounds(v);
    sp.frame_count = Some(3);
    sp.height = Some(bounds.height);
    sp.frame = frame;
    bounds
}
fn strip_bounds(v: &Value) -> Rect {
    Rect::new(
        n(v, "/x"),
        n(v, "/y"),
        v["width"].as_u64().unwrap_or(51) as u32,
        v["frameHeight"]
            .as_u64()
            .unwrap_or(n(v, "/height").max(3) as u64 / 3) as u32,
    )
}

#[cfg(any(feature = "device-input", test))]
pub(crate) fn purchase_description_release(
    snapshot: &Value,
    ui: &PresentationState,
    common: &Value,
    point: (i32, i32),
) -> Option<Action> {
    let state = panel(snapshot, ui);
    if s(&state, "/phase") != "description" {
        return None;
    }
    // 0043D8E5 changes the phase, then both buttons read this same release.
    let hit = |id| {
        contains(
            strip_bounds(&common[id]),
            point,
            HitMode::MouseRelease,
            true,
        )
    };
    if hit("yes") {
        Some(choose(0))
    } else if hit("no") {
        Some(change(&state, "phase", json!("cancelled")))
    } else {
        None
    }
}
fn body(f: &mut SceneFrame, common: &Value, message: impl Into<String>) {
    text(f, "native-text", message, rect(&common["text"]), [255; 4]);
    let text = f.texts.last_mut().unwrap();
    text.z = 20;
    text.font = TextFont::Gdi {
        size: 16,
        bold: true,
    };
    text.line_height = 20;
    text.clip = Some(text.bounds);
}
fn delay(f: &mut SceneFrame, state: &Value, milliseconds: u64, action: Action) {
    f.requests.push(SceneRequest::AfterDelay {
        elapsed_ms: state["elapsed"].as_u64().unwrap_or(0),
        delay_ms: milliseconds,
        action,
    });
}
fn error_message(ui: &PresentationState) -> &str {
    s(&ui.profile, "/_nativeError")
}
fn number(f: &mut SceneFrame, id: &str, value: i32, x: i32, y: i32, color: [u8; 4]) {
    text(f, id, value.to_string(), Rect::new(x, y, 100, 18), color);
    f.texts.last_mut().unwrap().font = TextFont::Gdi {
        size: 16,
        bold: false,
    };
}
fn hud(f: &mut SceneFrame, snapshot: &Value, kind: &str, growth: Option<(&str, i32)>) {
    let (money_y, stats_y) = match kind {
        "itemShop" => (3, 24),
        "career" => (46, 17),
        _ => (17, 46),
    };
    number(
        f,
        "native-money",
        n(snapshot, "/stats/money"),
        77,
        money_y,
        [255; 4],
    );
    if kind == "statShop" || kind == "itemShop" {
        number(
            f,
            "native-hp",
            if kind == "statShop" {
                growth
                    .filter(|(key, _)| *key == "affection")
                    .map_or_else(|| n(snapshot, "/life/affection"), |(_, shown)| shown)
            } else {
                n(snapshot, "/stats/hp")
            },
            if kind == "statShop" { 251 } else { 229 },
            money_y,
            [255; 4],
        );
    }
    for (key, x) in [
        ("intelligence", 77),
        ("morality", 229),
        ("charm", 379),
        ("stamina", 530),
    ] {
        number(
            f,
            &format!("native-{key}"),
            growth
                .filter(|(attribute, _)| *attribute == key)
                .map_or_else(|| n(snapshot, &format!("/stats/{key}")), |(_, shown)| shown),
            x,
            stats_y,
            [255; 4],
        );
    }
}
fn base(f: &mut SceneFrame, meta: &Value, state: &Value) {
    for (i, v) in a(meta, "/layers").iter().enumerate() {
        layer(f, &format!("native-layer-{i}"), v, i as i32);
    }
    if let Some(first) = a(meta, "/layers").first() {
        f.palette = Some(s(first, "/resource").into());
    }
    if n(state, "/elapsed") % 2100 > 2000 {
        layer(f, "native-blink", &meta["blink"], 3);
    }
    for entry in a(meta, "/paletteSections") {
        f.palette_sections.push((
            s(entry, "/resource").into(),
            n(entry, "/first") as u8,
            n(entry, "/last") as u8,
        ));
    }
    sound(f, "native-music", s(meta, "/music"), true, 0);
}
fn retain_back(f: &mut SceneFrame, meta: &Value) {
    for v in a(meta, "") {
        let resource = s(v, "/resource");
        if !resource.is_empty() && !f.required_resources.iter().any(|id| id == resource) {
            f.required_resources.push(resource.into());
        }
    }
}
fn back(f: &mut SceneFrame, meta: &Value, ui: &PresentationState, exit: i32) {
    retain_back(f, meta);
    let active = usize::from(ui.hover.as_deref() == Some("native-back"));
    // 00459c60 constructs both animations; 00459d80 advances both before
    // choosing which one to draw. Hover must not reload or reset either clock.
    for (index, v) in a(meta, "").iter().enumerate() {
        moving(f, &format!("native-back-{index}"), v, 60, true, false);
        if index != active {
            let sprite = f.sprites.last_mut().unwrap();
            sprite.x = -1000;
            sprite.y = -1000;
        }
    }
    control(
        f,
        "native-back",
        "离开",
        rect(&meta[active]),
        choose(exit),
        &["Escape:up"],
    );
}
fn stat_shop_back(f: &mut SceneFrame, meta: &Value, snapshot: &Value, ui: &PresentationState) {
    back(f, meta, ui, n(snapshot, "/nativeView/exitIndex"));
    f.controls.last_mut().unwrap().action = request_stat_shop_exit(snapshot);
}
fn confirm(
    f: &mut SceneFrame,
    common: &Value,
    state: &Value,
    ui: &PresentationState,
    index: i32,
    disabled: bool,
) {
    strip(
        f,
        "native-yes",
        &common["yes"],
        choose(index),
        "确定购买",
        ui,
        disabled,
    );
    strip(
        f,
        "native-no",
        &common["no"],
        change(state, "selection", json!(-1)),
        "取消",
        ui,
        false,
    );
}

fn update_shop_growth(
    effect: &Value,
    growth: &mut StatShopGrowth,
    target: (i32, i32),
    elapsed_ms: u32,
) {
    use StatShopGrowthStep::*;
    if !growth.rendered {
        return;
    }
    let (target_x, target_y) = target;
    let fly = |growth: &mut StatShopGrowth, digit, x: i32, y: i32| {
        let x = (x - 6).max(target_x);
        let y = (y - 16).max(target_y);
        if x == target_x && y == target_y {
            let place = growth.digits.len() - digit - 1;
            growth.shown += i32::from(growth.digits[digit]) * 10i32.pow(place as u32);
            if place == 0 {
                return Complete;
            }
        }
        Flight { digit, x, y }
    };
    growth.step = match growth.step {
        Effect {
            frame,
            elapsed_ms: age,
        } => {
            let elapsed_ms = age + u64::from(elapsed_ms);
            // 004585C0 advances only when the frame interval is exceeded.
            if elapsed_ms <= n(effect, "/interval") as u64 {
                Effect { frame, elapsed_ms }
            } else if frame + 2 >= n(effect, "/frameCount") as u32 {
                Overlap
            } else {
                Effect {
                    frame: frame + 1,
                    elapsed_ms: 0,
                }
            }
        }
        Overlap => fly(growth, 0, target_x, (230 - 16).max(target_y)),
        Flight { digit, x, y } if (x, y) == (target_x, target_y) => {
            let digit = digit + 1;
            fly(growth, digit, target_x + digit as i32 * 30, 230)
        }
        Flight { digit, x, y } => fly(growth, digit, x, y),
        Complete => return,
    };
    growth.submission = growth.submission.wrapping_add(1);
    growth.rendered = false;
}

fn draw_shop_growth(
    f: &mut SceneFrame,
    catalog: &Value,
    growth: &StatShopGrowth,
    target: (i32, i32),
) {
    use StatShopGrowthStep::*;
    f.submission = Some(growth.submission);
    f.hold_while_loading = true;
    let effect = &catalog["effects"][growth.group];
    let (target_x, target_y) = target;
    let effect_frame = match growth.step {
        Effect { frame, .. } => Some(frame),
        Overlap => Some(n(effect, "/frameCount") as u32 - 1),
        _ => None,
    };
    let mut digit_at = |i: usize, x, y| {
        let bitmap = &catalog["digits"][usize::from(growth.digits[i])];
        if let Some(sprite) = image(f, &format!("native-stat-growth-digit-{i}-{y}"), bitmap, 30) {
            f.sprites[sprite].x = x;
            f.sprites[sprite].y = y;
        }
    };
    match growth.step {
        Effect { .. } | Overlap => {
            for i in 0..growth.digits.len() {
                digit_at(i, target_x + i as i32 * 30, 230);
            }
            if matches!(growth.step, Overlap) {
                digit_at(0, target_x, (230 - 16).max(target_y));
            }
        }
        Flight { digit, x, y } => {
            for i in digit + 1..growth.digits.len() {
                digit_at(i, target_x + i as i32 * 30, 230);
            }
            digit_at(digit, x, y);
        }
        Complete => {}
    }
    if let Some(frame) = effect_frame
        && let Some(sprite) = image(f, "native-stat-growth-effect", effect, 20)
    {
        f.sprites[sprite].x = target_x;
        f.sprites[sprite].frame = frame;
    }
}

fn draw_stat_shop_growth(
    f: &mut SceneFrame,
    meta: &Value,
    snapshot: &Value,
    growth: &StatShopGrowth,
) {
    let catalog = &meta["growth"];
    let effect = &catalog["effects"][growth.group];
    f.key = STAT_SHOP_GROWTH_FRONT.into();
    draw_shop_growth(f, catalog, growth, (n(effect, "/x"), n(effect, "/targetY")));
    hud(
        f,
        snapshot,
        "statShop",
        Some((s(effect, "/attribute"), growth.shown)),
    );
    // Digit surfaces are constructed after the FLC palette range is installed.
    apply_gdi(f, &catalog["gdiIndexMaps"]);
}

/// Presentation timers have no access to the shared gameplay RNG or save data.
pub(super) fn update(
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &mut PresentationState,
    elapsed_ms: u32,
) {
    if ui.screen != Screen::Game {
        return;
    }
    if !matches!(
        s(snapshot, "/nativeView/kind"),
        "statShop" | "itemShop" | "equipmentWorkshop" | "career"
    ) {
        return;
    }
    let mut state = panel(snapshot, ui);
    let phase = s(&state, "/phase");
    let elapsed = if phase == FURNITURE_GROWTH_FRONT {
        0
    } else {
        state["elapsed"].as_u64().unwrap_or(0) + u64::from(elapsed_ms)
    };
    state["elapsed"] = json!(elapsed);
    let next = match (s(snapshot, "/nativeView/kind"), s(&state, "/phase")) {
        ("career", "intro") if elapsed >= 10000 => Some("menu"),
        ("itemShop", "greeting") if elapsed >= 12000 && item_shop_sold_out(snapshot) => {
            Some(ITEM_SHOP_FAREWELL)
        }
        ("itemShop", "greeting") if elapsed >= 12000 => Some("menu"),
        ("itemShop", "menu") if item_shop_sold_out(snapshot) => Some(ITEM_SHOP_FAREWELL),
        ("equipmentWorkshop", phase) if elapsed >= EQUIPMENT_WAIT_MS => next_purchase_phase(phase),
        ("career", "accepted") if elapsed >= 10000 => Some("transition"),
        _ => None,
    };
    if let Some(next) = next {
        state["phase"] = json!(next);
        state["elapsed"] = json!(0);
        if next == ITEM_SHOP_FAREWELL {
            state["tab"] = json!(-2);
            state["submitted"] = json!(false);
        }
    }
    if s(snapshot, "/nativeView/kind") == "career" && s(&state, "/phase") == "transition" {
        state["actorY"] = json!((n(&state, "/actorY") + 20).min(100));
    }
    if let Some(clock) = ui.runtime.animations.get_mut(RESEARCH_RESULT) {
        // Older continuation saves could stop this loop on its last frame.
        clock.finished = false;
    }
    if let Some(growth) = &mut ui.runtime.stat_shop_growth {
        let effect = &c.native_ui()["statShop"]["growth"]["effects"][growth.group];
        update_shop_growth(
            effect,
            growth,
            (n(effect, "/x"), n(effect, "/targetY")),
            elapsed_ms,
        );
    }
    if s(&state, "/phase") == FURNITURE_GROWTH_FRONT
        && let Some(growth) = &mut ui.runtime.furniture_growth
    {
        let (attribute, x) = FURNITURE_STATS[growth.group];
        if b(&state, "/skipGrowth") {
            growth.shown = stat_shop_attribute(snapshot, attribute);
            growth.step = StatShopGrowthStep::Complete;
            growth.submission = growth.submission.wrapping_add(1);
            growth.rendered = false;
            state.as_object_mut().unwrap().remove("skipGrowth");
        } else {
            let effect = &c.native_ui()["statShop"]["growth"]["effects"][growth.group];
            update_shop_growth(effect, growth, (x, 24), elapsed_ms);
        }
    } else {
        ui.runtime.furniture_growth = None;
    }
    ui.profile["_nativePanel"] = state;
}

pub(super) fn compose(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
) -> bool {
    let kind = s(snapshot, "/nativeView/kind");
    if !matches!(
        kind,
        "statShop" | "itemShop" | "equipmentWorkshop" | "career"
    ) {
        return false;
    }
    f.hold_on_exit = true;
    let state = panel(snapshot, ui);
    let catalog = c.native_ui();
    let view = &snapshot["nativeView"];
    f.key = format!(
        "native:{kind}:{}:{}:{}:{}",
        scope(snapshot),
        s(&state, "/phase"),
        selected(&state),
        n(&state, "/tab")
    );
    match kind {
        "statShop" => stat_shop(
            f,
            c,
            snapshot,
            ui,
            &catalog["common"],
            &catalog[kind],
            view,
            &state,
        ),
        "itemShop" => item_shop(
            f,
            c,
            snapshot,
            ui,
            &catalog["common"],
            &catalog[kind],
            view,
            &state,
        ),
        "equipmentWorkshop" => equipment(
            f,
            c,
            snapshot,
            ui,
            &catalog["common"],
            &catalog[kind],
            view,
            &state,
        ),
        "career" => career(
            f,
            c,
            snapshot,
            ui,
            &catalog["common"],
            &catalog[kind],
            view,
            &state,
        ),
        _ => unreachable!(),
    };
    // The native bitmap constructor uses LoadImageA -> StretchBlt into the
    // construction-time display palette. Stored BMP indices are not surface
    // indices; later FLC palette changes must recolor the converted indices.
    apply_gdi(f, &catalog[kind]["gdiIndexMaps"]);
    true
}
fn apply_gdi(f: &mut SceneFrame, maps: &Value) {
    for sprite in &mut f.sprites {
        if let Some(mapping) = maps[&sprite.resource_id].as_array() {
            sprite.index_map = mapping
                .iter()
                .map(|pair| [n(pair, "/0") as u8, n(pair, "/1") as u8])
                .collect();
        }
    }
}

#[cfg(all(test, not(framework_regression)))]
mod keyboard_tests {
    use super::*;
    #[test]
    fn no_purchase_description_accepts_a_release_outside_its_phase() {
        let ui = PresentationState::default();
        assert!(
            purchase_description_release(&Value::Null, &ui, &Value::Null, (422, 435)).is_none()
        );
        assert_eq!(
            equipment_keyboard_exit(&json!({
                "revision": 4, "turn": 17, "nativeView": {"kind": "equipment", "mode": "buy"}
            })),
            Action::Ui(UiAction::SetField {
                field: "_equipmentExit".into(),
                value: json!({"scope":"equipment:4:17:buy:"}),
            })
        );
    }
}

#[cfg(all(test, framework_regression))]
crate::regression!("presentation/native_panels");
