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

#[cfg(any(feature = "web-client", test))]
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

#[cfg(any(feature = "web-client", test))]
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
#[cfg(test)]
mod tests {
    use super::*;
    use std::{path::PathBuf, sync::OnceLock};
    fn content() -> SceneContent<'static> {
        static DATA: OnceLock<(Value, Value, Value)> = OnceLock::new();
        let (manifest, maps, rules) = DATA.get_or_init(|| {
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
            let read = |file: &str| {
                serde_json::from_slice::<Value>(&std::fs::read(root.join(file)).unwrap()).unwrap()
            };
            let mut manifest = read("assets/manifest.json");
            manifest["_nativeUi"] = read("assets/catalog/native-ui.json");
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
    fn snapshot(kind: &str) -> Value {
        json!({"revision":1,"turn":0,"nativeView":{"kind":kind},"life":{"stage":2,"profession":-1,"skills":vec![0;24]},"player":{"sex":"male"},"stats":{"money":20000,"hp":100,"intelligence":100,"morality":100,"stamina":100,"charm":100}})
    }
    fn view_ui(snapshot: &Value) -> PresentationState {
        let mut ui = PresentationState::default();
        ui.screen = Screen::Game;
        ui.profile["_nativePanel"] = panel(snapshot, &ui);
        ui
    }
    fn field(ui: &mut PresentationState, action: &Action) {
        match action {
            Action::Ui(UiAction::SetField { field, value }) => ui.profile[field] = value.clone(),
            _ => panic!("Expected presentation-only selection"),
        }
    }
    fn render(c: &SceneContent<'_>, snapshot: &Value, ui: &PresentationState) -> SceneFrame {
        let mut frame = SceneFrame::default();
        assert!(compose(&mut frame, c, snapshot, ui));
        for control in &frame.controls {
            assert!(
                control.bounds.x >= 0
                    && control.bounds.y >= 0
                    && control.bounds.x + control.bounds.width as i32 <= 640
                    && control.bounds.y + control.bounds.height as i32 <= 480,
                "Native hitbox is outside canvas: {} {:?}",
                control.id,
                control.bounds
            );
        }
        for sprite in &frame.sprites {
            assert!(
                c.manifest["resources"].get(&sprite.resource_id).is_some(),
                "Missing native artwork {}",
                sprite.resource_id
            );
            if let Some(expected) = c.native_ui()[s(snapshot, "/nativeView/kind")]["gdiIndexMaps"]
                .get(&sprite.resource_id)
            {
                assert_eq!(
                    serde_json::to_value(&sprite.index_map).unwrap(),
                    *expected,
                    "Native GDI constructor mapping was not applied: {}",
                    sprite.resource_id
                );
            }
        }
        frame
    }
    #[test]
    fn native_bmp_surfaces_match_all_fixed_gdi_observations() {
        // This tests the original constructor's LoadImageA/StretchBlt palette
        // conversion, not an unrecorded original-game screenshot. It covers
        // every pixel, including all three frames of BMP strip buttons.
        let c = content();
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let fixture: Value = serde_json::from_slice(
            &std::fs::read(root.join("tests/fixtures/original-native-ui-gdi.json")).unwrap(),
        )
        .unwrap();
        let school: Value = serde_json::from_slice(
            &std::fs::read(root.join("assets/catalog/native-school.json")).unwrap(),
        )
        .unwrap();
        let mut bank = crate::pixels::ImageBank::default();
        let mut observed = 0;
        for (kind, context) in fixture["contexts"].as_object().unwrap() {
            let maps = match kind.as_str() {
                "school" => &school["gdiIndexMaps"],
                "equipmentResearch" => &c.native_ui()["equipmentWorkshop"]["gdiIndexMaps"],
                "statShopGrowth" => &c.native_ui()["statShop"]["growth"]["gdiIndexMaps"],
                _ => &c.native_ui()[kind]["gdiIndexMaps"],
            };
            for (resource, row) in context["images"].as_object().unwrap() {
                let hash = &c.manifest["resources"][resource]["sha256"];
                let object = a(c.manifest, "/objects")
                    .iter()
                    .find(|object| object["sha256"] == *hash)
                    .unwrap();
                bank.insert(
                    resource.clone(),
                    std::fs::read(root.join(s(object, "/path"))).unwrap(),
                );
                let mut frame = SceneFrame {
                    palette_rgba: Some(
                        context["targetPalette"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|v| v.as_u64().unwrap() as u8)
                            .collect(),
                    ),
                    sprites: vec![SceneSprite {
                        resource_id: resource.clone(),
                        transparent: Transparency::Index(1),
                        ..Default::default()
                    }],
                    ..Default::default()
                };
                apply_gdi(&mut frame, maps);
                assert!(
                    !frame.sprites[0].index_map.is_empty(),
                    "Missing GDI conversion for {kind}/{resource}"
                );
                let mut canvas = crate::pixels::PixelCanvas::default();
                canvas.compose(&frame, &mut bank);
                let width = n(row, "/width") as usize;
                let height = n(row, "/height") as usize;
                let mut hash = 2166136261u32;
                for y in 0..height {
                    for byte in &canvas.rgba[y * 640 * 4..y * 640 * 4 + width * 4] {
                        hash = (hash ^ u32::from(*byte)).wrapping_mul(16777619);
                    }
                }
                assert_eq!(
                    hash,
                    row["colorKeyedBlackRgbaFnv32"].as_u64().unwrap() as u32,
                    "GDI full-image pixels differ: {kind}/{resource}"
                );
                observed += 1;
            }
        }
        assert_eq!(observed, 161);
    }
    fn by_id<'a>(f: &'a SceneFrame, id: &str) -> &'a SceneControl {
        f.controls.iter().find(|v| v.id == id).unwrap()
    }
    #[test]
    fn native_back_retains_both_animations_and_advances_them_across_hover() {
        let c = content();
        for kind in ["statShop", "itemShop", "equipmentWorkshop", "career"] {
            let mut snapshot = snapshot(kind);
            snapshot["nativeView"]["exitIndex"] = json!(24);
            let mut ui = view_ui(&snapshot);
            ui.profile["_nativePanel"]["phase"] = json!("menu");
            super::super::clocks::update_animations(&c, &snapshot, &mut ui, 0);
            for (frame, hovered) in [(1, false), (2, true), (3, false), (4, true)] {
                ui.hover = hovered.then(|| "native-back".into());
                super::super::clocks::update_animations(&c, &snapshot, &mut ui, 115);
                let f = render(&c, &snapshot, &ui);
                for (index, resource) in [
                    "install/public/button/exita.flc",
                    "install/public/button/exitb.flc",
                ]
                .into_iter()
                .enumerate()
                {
                    assert_eq!(
                        f.required_resources
                            .iter()
                            .filter(|id| id.as_str() == resource)
                            .count(),
                        1,
                        "{kind}: {resource}"
                    );
                    let id = format!("native-back-{index}");
                    let clock = &ui.runtime.animations[&id];
                    assert_eq!(clock.resource, resource);
                    assert_eq!(
                        clock.frame, frame,
                        "{kind}: both native objects advance before the hover test"
                    );
                    let sprite = f.sprites.iter().find(|sprite| sprite.id == id).unwrap();
                    assert_eq!(sprite.x >= 0, index == usize::from(hovered));
                }
                let leave = if kind == "equipmentWorkshop" {
                    equipment_keyboard_exit(&snapshot)
                } else if kind == "statShop" {
                    request_stat_shop_exit(&snapshot)
                } else {
                    choose(24)
                };
                assert_eq!(by_id(&f, "native-back").action, leave);
                assert_eq!(
                    by_id(&f, "native-back").keys,
                    [if ["career", "equipmentWorkshop"].contains(&kind) {
                        "Escape"
                    } else {
                        "Escape:up"
                    }]
                );
            }
        }
    }
    #[test]
    fn eight_stat_products_use_original_grid_and_exact_confirmation_index() {
        let c = content();
        let mut snapshot = snapshot("statShop");
        let entries=a(c.rules,"/statShops/young").iter().flat_map(|v|v.as_array().unwrap()).take(8).enumerate().map(|(index,item)|json!({"index":index,"group":0,"resource":item["resource"],"name":item["name"],"price":item["price"],"disabled":index==2,"bought":index==2})).collect::<Vec<_>>();
        snapshot["nativeView"]["offers"] = json!(entries);
        snapshot["nativeView"]["exitIndex"] = json!(8);
        let mut ui = view_ui(&snapshot);
        let f = render(&c, &snapshot, &ui);
        assert_eq!(
            by_id(&f, "native-stat-7").bounds,
            Rect::new(257, 172, 51, 51)
        );
        assert!(!by_id(&f, "native-stat-2").enabled);
        assert!(f.sampled_mouse_release);
        ui.pressed = Some("native-stat-7".into());
        let held = render(&c, &snapshot, &ui);
        assert!(
            held.sprites
                .iter()
                .any(|v| v.id == "native-stat-7" && v.frame == 2)
        );
        assert!(!held.controls.iter().any(|v| v.id == "native-yes"));
        ui.pressed = None;
        ui.hover = Some("native-stat-7".into());
        field(&mut ui, &by_id(&f, "native-stat-7").action);
        let f = render(&c, &snapshot, &ui);
        assert_eq!(by_id(&f, "native-yes").action, choose(7));
        assert!(
            f.sprites
                .iter()
                .any(|v| v.id == "native-stat-7" && v.frame == 1)
        );
        assert!(
            f.sprites
                .iter()
                .any(|v| v.id == "native-stat-2" && v.frame == 2)
        );
        field(&mut ui, &by_id(&f, "native-no").action);
        let f = render(&c, &snapshot, &ui);
        assert!(!f.controls.iter().any(|v| v.id == "native-no"));
        field(
            &mut ui,
            by_id(&f, "native-stat-1").on_hover.as_ref().unwrap(),
        );
        ui.hover = Some("native-stat-1".into());
        let f = render(&c, &snapshot, &ui);
        assert!(
            f.sprites
                .iter()
                .any(|v| v.id == "native-stat-1" && v.frame == 1)
        );
        assert!(
            f.texts
                .iter()
                .all(|v| matches!(v.font, TextFont::Gdi { .. }))
        );
    }
    #[test]
    fn stat_shop_retains_the_last_offer_description_from_four_seconds() {
        let c = content();
        let mut snapshot = snapshot("statShop");
        let item = &c.rules["statShops"]["young"][0][0];
        snapshot["nativeView"]["offers"] = json!([{
            "index":0,"resource":item["resource"],"name":item["name"],"price":item["price"]
        }]);
        let mut ui = view_ui(&snapshot);
        let initial = render(&c, &snapshot, &ui);
        let offer = by_id(&initial, "native-stat-0");
        let text = |ui: &PresentationState| {
            render(&c, &snapshot, ui)
                .texts
                .into_iter()
                .find(|text| text.id == "native-text")
                .unwrap()
                .text
        };
        let greeting = text(&ui);
        for elapsed in [3999, 4000, 4100] {
            ui.profile["_nativePanel"]["elapsed"] = json!(elapsed);
            field(&mut ui, offer.on_hover.as_ref().unwrap());
            retain_stat_shop_description(&snapshot, &mut ui);
            let description = text(&ui);
            assert_ne!(description, greeting);
            field(&mut ui, offer.on_leave.as_ref().unwrap());
            retain_stat_shop_description(&snapshot, &mut ui);
            let front = render(&c, &snapshot, &ui);
            assert_eq!(
                front
                    .texts
                    .iter()
                    .filter(|text| text.id == "native-text")
                    .count(),
                1
            );
            assert_eq!(
                text(&ui),
                if elapsed < 4000 {
                    greeting.as_str()
                } else {
                    description.as_str()
                }
            );
        }
    }
    #[test]
    fn stat_shop_growth_submits_landed_values_before_payment() {
        let c = content();
        let mut snapshot = snapshot("statShop");
        snapshot["stats"]["money"] = json!(10000);
        let item = &c.rules["statShops"]["young"][0][0];
        snapshot["nativeView"]["offers"] = json!([{
            "index":0,"group":0,"resource":item["resource"],"name":item["name"],
            "price":item["price"],"amount":item["amount"]
        }]);
        let mut ui = view_ui(&snapshot);
        ui.profile["_nativePanel"]["selection"] = json!(0);
        assert!(begin_stat_shop_growth(&c, &snapshot, &mut ui, 0));
        for i in 0..=33 {
            let front = render(&c, &snapshot, &ui);
            assert_eq!(front.key, STAT_SHOP_GROWTH_FRONT);
            assert!(front.controls.is_empty());
            let value = |id| {
                front
                    .texts
                    .iter()
                    .find(|text| text.id == id)
                    .unwrap()
                    .text
                    .as_str()
            };
            let digits: Vec<_> = front
                .sprites
                .iter()
                .filter(|s| s.id.starts_with("native-stat-growth-digit-"))
                .map(|s| (s.x, s.y))
                .collect();
            let effect = front
                .sprites
                .iter()
                .find(|s| s.id == "native-stat-growth-effect");
            assert_eq!(effect.map(|s| s.frame), (i <= 10).then_some(i as u32));
            assert_eq!(value("native-money"), "10000");
            assert_eq!(
                value("native-charm"),
                match i {
                    0..=20 => "100",
                    21..=32 => "140",
                    _ => "145",
                }
            );
            match i {
                10 => assert_eq!(digits, [(356, 230), (386, 230), (356, 214)]),
                21 => assert_eq!(digits, [(386, 230), (356, 46)]),
                22 => assert_eq!(digits, [(380, 214)]),
                33 => assert!(digits.is_empty()),
                _ => {}
            }
            assert_eq!(completed_stat_shop_growth(&ui), None);
            finish_native_panel_submission(&front, &snapshot, &mut ui);
            assert_eq!(completed_stat_shop_growth(&ui), (i == 33).then_some(0));
            if i == 0 {
                update(&c, &snapshot, &mut ui, 114);
                let held = render(&c, &snapshot, &ui);
                assert!(
                    held.sprites
                        .iter()
                        .any(|s| s.id == "native-stat-growth-effect" && s.frame == 0)
                );
                finish_native_panel_submission(&held, &snapshot, &mut ui);
            }
            update(&c, &snapshot, &mut ui, if i == 0 { 1 } else { 115 });
        }
        let mut paid = snapshot.clone();
        paid["revision"] = json!(2);
        paid["stats"]["money"] = json!(7800);
        paid["stats"]["charm"] = json!(145);
        paid["nativeView"]["purchases"] = json!(1);
        accept_stat_shop_purchase(&snapshot, &paid, &mut ui);
        ui.runtime.stat_shop_growth = None;
        let shelf = render(&c, &paid, &ui);
        assert!(
            shelf
                .controls
                .iter()
                .any(|control| control.id == "native-stat-0")
        );
        assert!(
            !shelf
                .controls
                .iter()
                .any(|control| control.id == "native-yes")
        );
        assert!(
            shelf
                .texts
                .iter()
                .any(|text| text.id == "native-money" && text.text == "7800")
        );
    }

    #[test]
    fn furniture_reward_uses_shop_coordinates_and_delays_result_until_clear() {
        let c = content();
        let mut preview = snapshot("status");
        preview["pending"] = json!({"kind":"status","state":{"page":"house"},"returnTo":"shop"});
        preview["stats"]["money"] = json!(6200);
        let mut paid = preview.clone();
        paid["pending"] = Value::Null;
        paid["revision"] = json!(2);
        paid["stats"]["intelligence"] = json!(125);
        paid["nativeView"] = json!({
            "kind":"itemShop","exitIndex":1,"hasHousing":true,"canAddFurniture":true,
            "offers":[{
                "index":0,"category":0,"catalogIndex":0,"purchased":true,
                "resource":c.rules["itemShop"]["furniture"][0]["resource"],
            }],
        });
        let mut ui = view_ui(&preview);
        accept_furniture_growth(&preview, &paid, &mut ui);
        let mut skip = ui.clone();
        let mut restored = ui.clone();
        restored.runtime.furniture_growth = None;
        by_id(&render(&c, &paid, &restored), "native-item-result-continue");

        for i in 0..=42 {
            let frame = render(&c, &paid, &ui);
            assert_eq!(frame.key, FURNITURE_GROWTH_FRONT);
            assert_eq!(n(&ui.profile, "/_nativePanel/elapsed"), 0);
            let intelligence = frame
                .texts
                .iter()
                .find(|text| text.id == "native-intelligence")
                .unwrap();
            assert_eq!(
                intelligence.text,
                match i {
                    0..=28 => "100",
                    29..=41 => "120",
                    _ => "125",
                }
            );
            let digits: Vec<_> = frame
                .sprites
                .iter()
                .filter(|sprite| sprite.id.starts_with("native-stat-growth-digit-"))
                .map(|sprite| {
                    assert!(sprite.index_map.contains(&[254, 1]));
                    (sprite.x, sprite.y)
                })
                .collect();
            let effect = frame
                .sprites
                .iter()
                .find(|sprite| sprite.id == "native-stat-growth-effect");
            assert_eq!(
                effect.map(|sprite| (sprite.x, sprite.y, sprite.frame)),
                (i <= 17).then_some((77, 160, i as u32))
            );
            match i {
                0 => assert_eq!(digits, [(77, 230), (107, 230)]),
                17 => assert_eq!(digits, [(77, 230), (107, 230), (77, 214)]),
                29 => assert_eq!(digits, [(107, 230), (77, 24)]),
                30 => assert_eq!(digits, [(101, 214)]),
                42 => assert!(digits.is_empty()),
                _ => {}
            }
            finish_native_panel_submission(&frame, &paid, &mut ui);
            if i == 0 {
                update(&c, &paid, &mut ui, 114);
                let held = render(&c, &paid, &ui);
                assert!(held.sprites.iter().any(|sprite| sprite.id == "native-stat-growth-effect" && sprite.frame == 0));
                finish_native_panel_submission(&held, &paid, &mut ui);
            }
            if i < 42 {
                update(&c, &paid, &mut ui, if i == 0 { 1 } else { 115 });
            }
        }
        assert_eq!(n(&ui.profile, "/_nativePanel/elapsed"), 0);
        let result = render(&c, &paid, &ui);
        assert!(by_id(&result, "native-item-result-continue").enabled);
        assert!(result.texts.iter().any(|text| text.id == "native-text"));
        assert!(
            result
                .sprites
                .iter()
                .any(|sprite| sprite.id == "native-layer-1")
        );
        assert!(result.requests.iter().any(|request| matches!(
            request,
            SceneRequest::AfterDelay {
                elapsed_ms: 0,
                delay_ms: 2001,
                ..
            }
        )));

        let effect = render(&c, &paid, &skip);
        let escape = by_id(&effect, "native-furniture-growth-skip");
        assert_eq!(escape.keys, ["Escape:up"]);
        field(&mut skip, &escape.action);
        update(&c, &paid, &mut skip, 1);
        let clear = render(&c, &paid, &skip);
        assert!(
            clear
                .sprites
                .iter()
                .all(|sprite| sprite.id == "native-layer-0")
        );
        assert!(
            clear
                .texts
                .iter()
                .any(|text| text.id == "native-intelligence" && text.text == "125")
        );
        finish_native_panel_submission(&clear, &paid, &mut skip);
        assert!(by_id(&render(&c, &paid, &skip), "native-item-result-continue").enabled);
    }

    #[test]
    fn capped_stat_shop_third_payment_submits_buttons_then_waits_without_shelf() {
        let c = content();
        let mut snapshot = snapshot("statShop");
        let offers: Vec<_> = c.rules["statShops"]["young"][0]
            .as_array()
            .unwrap()
            .iter()
            .take(2)
            .enumerate()
            .map(|(index, item)| {
                json!({
                    "index":index,"group":0,"resource":item["resource"],"name":item["name"],
                    "price":item["price"],"amount":item["amount"]
                })
            })
            .collect();
        snapshot["nativeView"]["offers"] = json!(offers);
        snapshot["nativeView"]["purchases"] = json!(2);
        snapshot["nativeView"]["exitIndex"] = json!(2);
        snapshot["stats"]["charm"] = json!(9999);
        let mut ui = view_ui(&snapshot);
        ui.profile["_nativePanel"]["selection"] = json!(0);
        assert!(!begin_stat_shop_growth(&c, &snapshot, &mut ui, 0));
        let mut paid = snapshot.clone();
        paid["revision"] = json!(2);
        paid["nativeView"]["purchases"] = json!(3);
        for item in paid["nativeView"]["offers"].as_array_mut().unwrap() {
            item["disabled"] = json!(true);
        }
        accept_stat_shop_purchase(&snapshot, &paid, &mut ui);
        for (step, elapsed) in [(0, 0), (1999, 1999), (1, 2000)] {
            update(&c, &paid, &mut ui, step);
            let wait = render(&c, &paid, &ui);
            assert_eq!(wait.controls.len(), 1);
            assert!(
                wait.sprites
                    .iter()
                    .all(|sprite| !sprite.id.starts_with("native-stat-"))
            );
            assert_eq!(
                wait.texts
                    .iter()
                    .find(|text| text.id == "native-text")
                    .unwrap()
                    .text,
                s(c.native_ui(), "/statShop/messages/completed")
            );
            assert!(wait.requests.iter().any(|request| matches!(request,
                SceneRequest::AfterDelay { elapsed_ms, delay_ms: 2000, action }
                    if *elapsed_ms == elapsed && *action == choose(2))));
        }
    }
    #[test]
    fn stat_shop_cancel_and_rejection_restore_the_shelf_with_current_feedback() {
        let c = content();
        let mut snapshot = snapshot("statShop");
        let offers: Vec<_> = a(c.rules, "/statShops/young")[0].as_array().unwrap()
            .iter().take(2).enumerate().map(|(index, item)| json!({
                "index":index,"resource":item["resource"],"name":item["name"],"price":item["price"]
            })).collect();
        snapshot["nativeView"]["offers"] = json!(offers);
        let messages = &c.native_ui()["statShop"]["messages"];
        for rejection in [false, true] {
            for elapsed in [100, 4100] {
                let mut ui = view_ui(&snapshot);
                ui.profile["_nativePanel"]["elapsed"] = json!(elapsed);
                let shelf = render(&c, &snapshot, &ui);
                field(&mut ui, &by_id(&shelf, "native-stat-0").action);
                let confirm = render(&c, &snapshot, &ui);
                if rejection {
                    field(
                        &mut ui,
                        by_id(&shelf, "native-stat-0").on_hover.as_ref().unwrap(),
                    );
                    assert!(accept_stat_shop_rejection(&snapshot, &mut ui));
                } else {
                    field(&mut ui, &by_id(&confirm, "native-no").action);
                }
                let frame = |scene: &SceneFrame, id| {
                    scene
                        .sprites
                        .iter()
                        .find(|sprite| sprite.id == id)
                        .map(|sprite| sprite.frame)
                };
                retain_stat_shop_description(&snapshot, &mut ui);
                let next = render(&c, &snapshot, &ui);
                assert_eq!(n(&ui.profile["_nativePanel"], "/elapsed"), elapsed);
                assert_eq!(frame(&next, "native-yes"), None);
                assert_eq!(frame(&next, "native-no"), None);
                assert_eq!(frame(&next, "native-stat-1"), Some(0));
                let message = if rejection {
                    s(messages, "/insufficient")
                } else if elapsed < 4000 {
                    s(messages, "/greeting")
                } else {
                    ""
                };
                assert_eq!(
                    next.texts
                        .iter()
                        .find(|text| text.id == "native-text")
                        .unwrap()
                        .text,
                    message
                );
                assert!(
                    next.texts
                        .iter()
                        .all(|text| text.id != "stat-shop-greeting")
                );
            }
        }
    }
    #[test]
    fn stat_shop_escape_with_a_selection_exits_once() {
        let c = content();
        let mut snapshot = snapshot("statShop");
        let item = &c.rules["statShops"]["young"][0][0];
        snapshot["nativeView"]["offers"] = json!([{
            "index":0,"resource":item["resource"],"name":item["name"],"price":item["price"]
        }]);
        snapshot["nativeView"]["exitIndex"] = json!(1);
        let mut ui = view_ui(&snapshot);
        let shelf = render(&c, &snapshot, &ui);
        field(&mut ui, &request_stat_shop_exit(&snapshot));
        field(&mut ui, &by_id(&shelf, "native-stat-0").action);
        let confirming = render(&c, &snapshot, &ui);
        assert_eq!(by_id(&confirming, "native-yes").action, choose(0));
        assert_eq!(confirming.submission, None);
        assert_eq!(take_native_panel_exit(&snapshot, &mut ui), Some(1));
        assert_eq!(take_native_panel_exit(&snapshot, &mut ui), None);
    }
    #[test]
    fn native_item_categories_keep_three_original_animation_slots_and_stable_indices() {
        let c = content();
        let mut snapshot = snapshot("itemShop");
        snapshot["nativeView"]["offers"]=json!(a(c.rules,"/itemShop/ordinaryYoung").iter().take(3).enumerate().map(|(i,item)|json!({"index":i+5,"category":2,"catalogIndex":item["index"],"resource":item["resource"],"description":item["description"],"available":true,"purchased":false})).collect::<Vec<_>>());
        snapshot["nativeView"]["exitIndex"] = json!(8);
        let mut ui = view_ui(&snapshot);
        let f = render(&c, &snapshot, &ui);
        assert!(by_id(&f, "native-item-enter").keys.is_empty());
        assert!(
            f.sprites
                .iter()
                .all(|sprite| !sprite.id.starts_with("native-category-"))
        );
        let mut timed = ui.clone();
        update(&c, &snapshot, &mut timed, 11999);
        assert!(
            render(&c, &snapshot, &timed)
                .sprites
                .iter()
                .all(|sprite| !sprite.id.starts_with("native-category-"))
        );
        update(&c, &snapshot, &mut timed, 1);
        assert_eq!(
            render(&c, &snapshot, &timed)
                .sprites
                .iter()
                .filter(|sprite| sprite.id.starts_with("native-category-"))
                .count(),
            4
        );
        field(&mut ui, &by_id(&f, "native-category-2").action);
        let f = render(&c, &snapshot, &ui);
        assert!(by_id(&f, "native-category-2").enabled);
        assert_eq!(f.submission, None);
        assert!(f.texts.iter().all(|text| text.id != "native-text"));
        for (id, x) in [(5, 9), (6, 220), (7, 431)] {
            let offer = by_id(&f, &format!("native-item-{id}"));
            assert_eq!(offer.bounds, Rect::new(x, 44, 177, 194));
            assert!(offer.native_held);
            assert_eq!(offer.on_press.as_ref(), Some(&offer.action));
            let sprite = f
                .sprites
                .iter()
                .find(|sprite| sprite.id == offer.id)
                .unwrap();
            assert_eq!((sprite.width, sprite.height), (None, None));
            assert_eq!(sprite.transparent, Transparency::Index(1));
        }
        field(&mut ui, &by_id(&f, "native-item-7").action);
        ui.profile["_nativeHover"] = json!({"scope":scope(&snapshot),"index":7});
        let f = render(&c, &snapshot, &ui);
        assert_eq!(by_id(&f, "native-yes").action, choose(7));
        assert!(f.controls.iter().all(|control| control.id != "native-back"));
        assert!(
            f.sprites
                .iter()
                .all(|sprite| !sprite.id.starts_with("native-back-"))
        );
        field(&mut ui, &by_id(&f, "native-no").action);
        ui.profile["_nativeHover"] = Value::Null;
        assert_eq!(selected(&ui.profile["_nativePanel"]), -1);
        assert_eq!(n(&ui.profile, "/_nativePanel/tab"), 2);
        let shelf = render(&c, &snapshot, &ui);
        assert!(by_id(&shelf, "native-back").enabled);
        assert!(by_id(&shelf, "native-item-7").enabled);
        assert!(
            !shelf
                .controls
                .iter()
                .any(|control| control.id == "native-no")
        );
        assert!(shelf.texts.iter().all(|text| text.id != "native-text"));
        snapshot["nativeView"]["offers"][1]["purchased"] = json!(true);
        let f = render(&c, &snapshot, &ui);
        assert!(f.controls.iter().all(|v| v.id != "native-item-6"));
        assert_eq!(by_id(&f, "native-item-7").bounds.x, 220);
    }
    #[test]
    fn item_shelf_resets_frames_on_the_native_poll_and_retains_deadlines() {
        let c = content();
        let mut snapshot = snapshot("itemShop");
        snapshot["nativeView"]["offers"] = json!(
            a(c.rules, "/itemShop/ordinaryYoung")
                .iter()
                .take(3)
                .enumerate()
                .map(|(index, item)| json!({
                    "index": index, "category": 2, "catalogIndex": item["index"],
                    "resource": item["resource"], "description": item["description"],
                    "available": true, "purchased": false,
                }))
                .collect::<Vec<_>>()
        );
        let mut ui = view_ui(&snapshot);
        ui.profile["_nativePanel"]["tab"] = json!(2);
        ui.profile["_nativePanel"]["phase"] = json!("menu");
        let mut clock = 0;
        for (now, hit, expected, last_advance) in [
            (72, Some(0), 0, 72),
            (144, Some(0), 1, 144),
            (145, None, 1, 144),
            (146, None, 0, 144),
            (218, None, 0, 144),
            (219, Some(0), 1, 219),
            (220, Some(1), 0, 219),
            (289, None, 0, 219),
            (290, Some(0), 0, 219),
            (291, Some(0), 1, 291),
        ] {
            ui.profile["_nativeHover"] = hit.map_or(Value::Null, |index| {
                json!({
                    "scope": scope(&snapshot), "index": index,
                })
            });
            super::super::clocks::update_animations(&c, &snapshot, &mut ui, now - clock);
            let frame = super::super::compose(&c, &snapshot, &ui);
            let item = frame
                .sprites
                .iter()
                .find(|sprite| sprite.id == "native-item-0")
                .unwrap();
            assert_eq!(item.frame, expected, "shelf frame at {now}ms");
            assert_eq!(
                ui.runtime.animations["native-item-0"].elapsed_ms,
                u64::from(now - last_advance)
            );
            clock = now;
        }
    }
    #[test]
    fn native_item_results_share_the_original_deadline_and_prioritize_categories() {
        let evidence: Value = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/original-shop-result.json"
        ))
        .unwrap();
        let c = content();
        for (error, message) in [
            ("", "purchased"),
            ("持有金不足。", "insufficientMoney"),
            ("这类道具的携带数量已达八件。", "capacityReached"),
        ] {
            let mut snapshot = snapshot("itemShop");
            let item = &c.rules["itemShop"]["ordinaryYoung"][0];
            snapshot["nativeView"]["offers"] = json!([
                {"index":0,"category":2,
                    "catalogIndex":item["index"],"resource":item["resource"],
                    "description":item["description"],"available":true,"purchased":false},
                {"index":1,"category":3,"available":true,"purchased":false}
            ]);
            snapshot["nativeView"]["exitIndex"] = json!(2);
            let mut ui = view_ui(&snapshot);
            ui.profile["_nativePanel"]["tab"] = json!(2);
            ui.profile["_nativePanel"]["selection"] = json!(0);
            ui.profile["_nativePanel"]["phase"] = json!("menu");
            ui.profile["_nativePanel"]["elapsed"] = json!(1700);
            if error.is_empty() {
                snapshot["revision"] = json!(2);
                snapshot["nativeView"]["offers"][0]["purchased"] = json!(true);
            } else {
                ui.profile["_nativeError"] = json!(error);
            }
            let before = snapshot.clone();
            assert!(accept_item_shop_result(&snapshot, &mut ui));
            let frame = render(&c, &snapshot, &ui);
            assert!(
                frame.texts.iter().any(
                    |text| text.text == evidence["messages"][message]["text"].as_str().unwrap()
                )
            );
            let resume = by_id(&frame, "native-item-result-continue");
            let category = by_id(&frame, "native-category-3");
            assert!(resume.enabled && category.enabled && category.z > resume.z);
            assert!(
                frame
                    .controls
                    .iter()
                    .all(|control| control.id != "native-back")
            );
            assert!(
                frame
                    .sprites
                    .iter()
                    .all(|sprite| !sprite.id.starts_with("native-back-"))
            );
            assert_eq!(resume.bounds, Rect::new(0, 0, 640, 480));
            assert!(resume.keys.is_empty());
            assert!(resume.on_press.is_none());
            assert!(frame.sprites.iter().all(|sprite| {
                !["native-item-0", "native-yes", "native-no"].contains(&sprite.id.as_str())
            }));
            assert_eq!(s(&ui.profile, "/_nativePanel/phase"), "result");
            assert_eq!(n(&ui.profile, "/_nativePanel/elapsed"), 0);

            let mut clicked = ui.clone();
            field(&mut clicked, &resume.action);
            clicked.profile["_nativeError"] = Value::Null;
            let shelf = render(&c, &snapshot, &clicked);
            assert!(by_id(&shelf, "native-category-3").enabled);
            assert!(
                shelf
                    .controls
                    .iter()
                    .all(|control| control.id != "native-item-result-continue")
            );
            assert_eq!(s(&clicked.profile, "/_nativePanel/phase"), "menu");
            assert_eq!(selected(&clicked.profile["_nativePanel"]), -1);
            assert_eq!(
                n(&clicked.profile, "/_nativePanel/tab"),
                if error.is_empty() { -1 } else { 2 }
            );

            let exit = by_id(&frame, "native-item-result-exit");
            assert_eq!(exit.bounds, Rect::new(519, 272, 62, 62));
            assert!(exit.enabled && exit.z > resume.z && exit.keys.is_empty());
            assert_eq!(exit.action, choose(2));

            update(&c, &snapshot, &mut ui, 2000);
            let mut restored: PresentationState =
                serde_json::from_value(serde_json::to_value(&ui).unwrap()).unwrap();
            let frame = render(&c, &snapshot, &restored);
            assert!(
                !frame
                    .sprites
                    .iter()
                    .any(|sprite| sprite.id == "native-item-0")
            );
            assert!(frame.requests.iter().any(|request| matches!(
                request,
                SceneRequest::AfterDelay {
                    elapsed_ms: 2000,
                    delay_ms: 2001,
                    ..
                }
            )));
            update(&c, &snapshot, &mut restored, 1);
            let frame = render(&c, &snapshot, &restored);
            let action = frame
                .requests
                .iter()
                .find_map(|request| match request {
                    SceneRequest::AfterDelay {
                        elapsed_ms: 2001,
                        delay_ms: 2001,
                        action,
                    } => Some(action),
                    _ => None,
                })
                .unwrap();
            field(&mut restored, action);
            assert_eq!(s(&restored.profile, "/_nativePanel/phase"), "menu");
            assert_eq!(selected(&restored.profile["_nativePanel"]), -1);
            assert_eq!(
                n(&restored.profile, "/_nativePanel/tab"),
                if error.is_empty() { -1 } else { 2 }
            );
            assert_eq!(snapshot, before);
        }
    }
    #[test]
    fn item_shop_shows_a_farewell_only_if_every_shelf_is_empty() {
        let c = content();
        for other_stock in [true, false] {
            let mut snapshot = snapshot("itemShop");
            let item = &c.rules["itemShop"]["ordinaryYoung"][0];
            snapshot["nativeView"]["offers"] = json!([
                {"index":0,"category":2,"purchased":true,"resource":item["resource"]},
                {"index":1,"category":3,"purchased":!other_stock},
            ]);
            snapshot["nativeView"]["exitIndex"] = json!(2);
            let mut ui = view_ui(&snapshot);
            ui.profile["_nativePanel"]["phase"] = json!("result");
            ui.profile["_nativePanel"]["tab"] = json!(2);
            ui.profile["_nativePanel"]["selection"] = json!(0);
            let result = render(&c, &snapshot, &ui);
            field(
                &mut ui,
                &by_id(&result, "native-item-result-continue").action,
            );
            let returned = render(&c, &snapshot, &ui);
            if other_stock {
                assert_eq!(s(&ui.profile, "/_nativePanel/phase"), "menu");
                assert!(by_id(&returned, "native-category-3").enabled);
                assert_eq!(take_native_panel_exit(&snapshot, &mut ui), None);
                continue;
            }
            assert_eq!(returned.key, ITEM_SHOP_FAREWELL);
            assert_ne!(returned.texts, result.texts);
            assert!(returned.controls.is_empty());
            assert_eq!(take_native_panel_exit(&snapshot, &mut ui), None);
            finish_native_panel_submission(&returned, &snapshot, &mut ui);
            assert_eq!(take_native_panel_exit(&snapshot, &mut ui), Some(2));
            assert_eq!(take_native_panel_exit(&snapshot, &mut ui), None);
        }
    }
    #[test]
    fn item_results_clear_empty_furniture_or_equipment_tabs_and_hide_claim_text() {
        let c = content();
        let furniture = &c.rules["itemShop"]["furniture"];
        for (tab, has_remaining) in [(0, false), (1, true), (1, false)] {
            let mut snapshot = snapshot("itemShop");
            snapshot["nativeView"]["offers"] = json!([
                {"index": 0, "category": tab, "catalogIndex": 0, "resource": furniture[0]["resource"], "purchased": false},
                {"index": 2, "category": 3, "purchased": false},
            ]);
            if has_remaining {
                snapshot["nativeView"]["offers"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!(
                        {"index": 1, "category": tab, "catalogIndex": 1, "purchased": false}
                    ));
            }
            snapshot["nativeView"]["exitIndex"] = json!(if has_remaining { 2 } else { 1 });
            let mut ui = view_ui(&snapshot);
            ui.profile["_nativePanel"]["tab"] = json!(tab);
            ui.profile["_nativePanel"]["selection"] = json!(0);
            ui.profile["_nativePanel"]["phase"] = json!("menu");
            snapshot["revision"] = json!(2);
            snapshot["nativeView"]["offers"][0]["purchased"] = json!(true);

            assert!(accept_item_shop_result(&snapshot, &mut ui));
            let frame = render(&c, &snapshot, &ui);
            assert_eq!(
                frame.texts.iter().any(|text| text.id == "native-text"),
                tab == 0
            );
            let category = format!("native-category-{tab}");
            field(&mut ui, &by_id(&frame, &category).action);
            let shelf = render(&c, &snapshot, &ui);
            assert!(by_id(&shelf, &category).enabled);
            assert_eq!(
                n(&ui.profile, "/_nativePanel/tab"),
                if has_remaining { tab } else { -1 }
            );
            assert_eq!(selected(&ui.profile["_nativePanel"]), -1);
        }
    }
    #[test]
    fn equipment_intro_confirmation_and_eight_research_icons_stay_in_original_bounds() {
        let c = content();
        let mut snapshot = snapshot("equipmentWorkshop");
        snapshot["nativeView"]["mode"] = json!("purchase");
        snapshot["nativeView"]["offeredId"] = json!(4);
        snapshot["nativeView"]["offered"] = c.rules["equipment"][4].clone();
        snapshot["nativeView"]["exitIndex"] = json!(1);
        let mut ui = view_ui(&snapshot);
        let f = render(&c, &snapshot, &ui);
        assert!(by_id(&f, "native-equipment-description").keys.is_empty());
        assert!(
            f.texts
                .iter()
                .any(|text| text.id == "native-text" && text.text.contains("感谢再次光临"))
        );
        snapshot["nativeView"]["forcePurchase"] = json!(true);
        let direct = render(&c, &snapshot, &ui);
        assert!(
            direct
                .texts
                .iter()
                .any(|text| text.id == "native-text" && text.text.contains("欢迎来到装备研究所"))
        );
        snapshot["nativeView"]["forcePurchase"] = json!(false);
        field(&mut ui, &by_id(&f, "native-equipment-description").action);
        update(&c, &snapshot, &mut ui, 10000);
        let f = render(&c, &snapshot, &ui);
        assert_eq!(by_id(&f, "native-yes").action, choose(0));
        snapshot["revision"] = json!(2);
        snapshot["nativeView"]["mode"] = json!("research");
        snapshot["nativeView"]["exitIndex"] = json!(18);
        snapshot["nativeView"]["entries"]=json!(a(c.rules,"/equipment").iter().take(8).enumerate().map(|(i,item)|json!({"index":i,"resource":item["icon"],"name":item["name"],"description":item["description"],"researchPrice":1000})).collect::<Vec<_>>());
        let mut ui = view_ui(&snapshot);
        let f = render(&c, &snapshot, &ui);
        assert_eq!(
            by_id(&f, "native-research-7").bounds,
            Rect::new(210, 101, 43, 37)
        );
        let description = by_id(&f, "native-research-7-description");
        assert_eq!(description.bounds, Rect::new(210, 101, 51, 51));
        assert!(!description.enabled && description.hover_when_disabled);
        field(&mut ui, &by_id(&f, "native-research-7").action);
        let f = render(&c, &snapshot, &ui);
        assert!(
            !f.sprites
                .iter()
                .any(|sprite| sprite.id == "native-research-7")
        );
        assert_eq!(by_id(&f, "native-yes").action, choose(7));
    }
    #[test]
    fn purchase_description_can_confirm_and_exit_in_the_same_poll() {
        let c = content();
        let common = &c.native_ui()["common"];
        let mut previous = snapshot("equipmentWorkshop");
        previous["nativeView"]["mode"] = json!("purchase");
        previous["nativeView"]["offered"] = c.rules["equipment"][0].clone();
        previous["nativeView"]["exitIndex"] = json!(1);
        let mut ui = view_ui(&previous);
        assert_eq!(
            purchase_description_release(&previous, &ui, common, (422, 435)),
            None
        );

        let intro = render(&c, &previous, &ui);
        field(
            &mut ui,
            &by_id(&intro, "native-equipment-description").action,
        );
        assert_eq!(
            purchase_description_release(&previous, &ui, common, (452, 448)),
            Some(choose(0))
        );
        assert_eq!(
            purchase_description_release(&previous, &ui, common, (453, 448)),
            None
        );
        let decline = purchase_description_release(&previous, &ui, common, (487, 435)).unwrap();
        assert!(
            matches!(decline, Action::Ui(UiAction::SetField { value, .. }) if value["phase"] == "cancelled")
        );

        let enter = equipment_keyboard_exit(&previous);
        field(&mut ui, &enter);
        let mut result = previous.clone();
        result["revision"] = json!(2);
        result["nativeView"]["outcome"] = json!("purchased");
        result["nativeView"]["continueIndex"] = json!(0);
        accept_equipment_result(
            &previous,
            &result,
            &[json!({"type":"equipmentPurchase"})],
            &mut ui,
        );

        assert_eq!(take_native_panel_exit(&result, &mut ui), Some(0));
        assert_eq!(take_native_panel_exit(&result, &mut ui), None);
    }
    #[test]
    fn equipment_mode_selection_uses_the_real_option() {
        let c = content();
        let mut snapshot = snapshot("equipmentWorkshop");
        snapshot["nativeView"]["exitIndex"] = json!(2);
        for index in 0..2 {
            let ui = view_ui(&snapshot);
            let menu = render(&c, &snapshot, &ui);
            assert_eq!(
                by_id(&menu, &format!("native-equipment-mode-{index}")).action,
                choose(index)
            );
        }
    }

    #[test]
    fn equipment_continuation_resumes_old_mode_selection_and_farewell() {
        let c = content();
        let mut snapshot = snapshot("equipmentWorkshop");
        snapshot["nativeView"]["exitIndex"] = json!(2);
        let mut ui = view_ui(&snapshot);
        ui.profile["_equipmentExit"] = json!({"scope":scope(&snapshot),"modeOption":1});
        assert_eq!(take_native_panel_exit(&snapshot, &mut ui), Some(1));

        snapshot["nativeView"]["mode"] = json!("purchase");
        snapshot["nativeView"]["exitIndex"] = json!(1);
        let mut ui = view_ui(&snapshot);
        ui.profile["_nativePanel"]["phase"] = json!("equipment-purchase-cancellation-front");
        let farewell = render(&c, &snapshot, &ui);
        assert!(by_id(&farewell, "native-equipment-cancelled").enabled);
        assert!(
            !farewell
                .sprites
                .iter()
                .any(|sprite| matches!(sprite.id.as_str(), "native-yes" | "native-no"))
        );
        update(&c, &snapshot, &mut ui, EQUIPMENT_WAIT_MS as u32);
        assert_eq!(take_native_panel_exit(&snapshot, &mut ui), Some(1));
    }
    #[test]
    fn purchase_back_leaves_from_each_step() {
        let c = content();
        let mut snapshot = snapshot("equipmentWorkshop");
        snapshot["nativeView"]["mode"] = json!("purchase");
        snapshot["nativeView"]["offered"] = c.rules["equipment"][0].clone();
        snapshot["nativeView"]["exitIndex"] = json!(1);
        for phase in ["intro", "description", "confirm"] {
            let mut ui = view_ui(&snapshot);
            ui.profile["_nativePanel"]["phase"] = json!(phase);
            ui.pointer = (549, 301);
            let panel_frame = render(&c, &snapshot, &ui);
            field(&mut ui, &by_id(&panel_frame, "native-back").action);
            assert_eq!(take_native_panel_exit(&snapshot, &mut ui), Some(1));
        }
    }
    #[test]
    fn declining_equipment_purchase_and_research_waits_before_leaving() {
        let c = content();
        let evidence: Value = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/original-equipment-cancellation.json"
        ))
        .unwrap();
        let wait_ms = evidence["farewell"]["waitMs"].as_u64().unwrap();
        for (mode, exit) in [("purchase", 1), ("research", 18)] {
            let mut snapshot = snapshot("equipmentWorkshop");
            snapshot["nativeView"]["mode"] = json!(mode);
            snapshot["nativeView"]["offeredId"] = json!(4);
            snapshot["nativeView"]["offered"] = c.rules["equipment"][4].clone();
            snapshot["nativeView"]["exitIndex"] = json!(exit);
            snapshot["nativeView"]["entries"] = json!(
                a(c.rules, "/equipment")
                    .iter()
                    .take(2)
                    .enumerate()
                    .map(
                        |(index, item)| json!({"index":index,"resource":item["icon"],
                    "name":item["name"],"description":item["description"],"researchPrice":1000})
                    )
                    .collect::<Vec<_>>()
            );
            let mut ui = view_ui(&snapshot);
            if mode == "purchase" {
                ui.profile["_nativePanel"]["phase"] = json!("confirm");
            } else {
                let f = render(&c, &snapshot, &ui);
                field(&mut ui, &by_id(&f, "native-research-1").action);
            }
            let confirmation = render(&c, &snapshot, &ui);
            assert_eq!(
                by_id(&confirmation, "native-back").action,
                equipment_keyboard_exit(&snapshot)
            );
            field(&mut ui, &by_id(&confirmation, "native-no").action);
            let first = render(&c, &snapshot, &ui);
            assert!(
                !first
                    .sprites
                    .iter()
                    .any(|sprite| matches!(sprite.id.as_str(), "native-no" | "native-yes"))
            );
            assert_eq!(s(&ui.profile, "/_nativePanel/phase"), "cancelled");
            if mode == "research" {
                assert_eq!(selected(&ui.profile["_nativePanel"]), 1);
            }
            update(&c, &snapshot, &mut ui, (wait_ms - 1) as u32);
            // Historical browser captures must resume the remaining wait,
            // including the selected research item, instead of reopening it.
            let mut restored: PresentationState =
                serde_json::from_value(serde_json::to_value(&ui).unwrap()).unwrap();
            let f = render(&c, &snapshot, &restored);
            assert!(
                f.texts
                    .iter()
                    .any(|text| text.text == evidence["farewell"]["text"].as_str().unwrap())
            );
            assert!(!f.controls.iter().any(|control| control.enabled
                && (control.id == "native-yes"
                    || control.id == "native-no"
                    || control.id.starts_with("native-research-"))));
            let continue_control = by_id(&f, "native-equipment-cancelled");
            assert_eq!(continue_control.bounds, Rect::new(0, 0, 640, 480));
            assert_eq!(continue_control.keys, ["Enter"]);
            assert_eq!(by_id(&f, "native-back").keys, ["Escape:up"]);
            assert_eq!(take_native_panel_exit(&snapshot, &mut restored), None);
            update(&c, &snapshot, &mut restored, 1);
            assert_eq!(
                take_native_panel_exit(&snapshot, &mut restored),
                Some(i64::from(exit))
            );
            assert_eq!(take_native_panel_exit(&snapshot, &mut restored), None);
        }
    }
    #[test]
    fn research_confirmation_immediately_shows_the_upgrade_result() {
        let c = content();
        let mut previous = snapshot("equipmentWorkshop");
        previous["nativeView"]["mode"] = json!("research");
        let mut ui = view_ui(&previous);
        let mut result = previous.clone();
        result["revision"] = json!(2);
        result["nativeView"]["outcome"] = json!("upgraded");
        let events = [json!({"type":"equipmentResearch","outcome":"upgraded","id":12})];
        super::super::accept_response(&c, &previous, &result, &events, &mut ui);
        assert_eq!(ui.profile["_nativePanel"]["elapsed"], 0);

        let first = render(&c, &result, &ui);
        assert!(
            first
                .sprites
                .iter()
                .any(|sprite| sprite.id == RESEARCH_RESULT && sprite.frame == 0)
        );
        assert!(
            !first
                .sprites
                .iter()
                .any(|sprite| matches!(sprite.id.as_str(), "native-yes" | "native-no"))
        );
        assert_eq!(
            first.palette_sections.last(),
            Some(&("install/pm0p/pm0p06.flc".into(), 2, 161)),
        );
    }

    #[test]
    fn research_result_resumes_a_legacy_clock_stopped_on_its_last_frame() {
        let c = content();
        let mut snapshot = snapshot("equipmentWorkshop");
        snapshot["nativeView"]["mode"] = json!("research");
        snapshot["nativeView"]["outcome"] = json!("upgraded");
        let mut ui = view_ui(&snapshot);
        ui.runtime.animations.insert(
            RESEARCH_RESULT.into(),
            AnimationClock {
                resource: "install/pm0p/pm0p06.flc".into(),
                frame: 40,
                finished: true,
                ..Default::default()
            },
        );
        for (elapsed, expected) in [(71, 40), (1, 0), (400, 1)] {
            super::super::update_presentation(&c, &snapshot, &mut ui, elapsed);
            let clock = &ui.runtime.animations[RESEARCH_RESULT];
            assert_eq!(clock.frame, expected);
            assert!(!clock.finished);
        }
    }

    #[test]
    fn equipment_results_accept_the_same_full_screen_release_as_declining() {
        let c = content();
        for (mode, outcome) in [
            ("purchase", "purchased"),
            ("purchase", "insufficientMoney"),
            ("purchase", "capacityReached"),
            ("research", "upgraded"),
            ("research", "insufficientMoney"),
            ("research", "maximumLevel"),
        ] {
            let mut snapshot = snapshot("equipmentWorkshop");
            snapshot["nativeView"]["mode"] = json!(mode);
            snapshot["nativeView"]["offeredId"] = json!(4);
            snapshot["nativeView"]["offered"] = c.rules["equipment"][4].clone();
            snapshot["nativeView"]["outcome"] = json!(outcome);
            snapshot["nativeView"]["continueIndex"] = json!(0);
            snapshot["nativeView"]["entries"] = json!([]);
            let mut ui = view_ui(&snapshot);
            let frame = render(&c, &snapshot, &ui);
            let ctl = by_id(&frame, "native-equipment-continue");
            let message = c.native_ui()["equipmentWorkshop"]["messages"][outcome]
                .as_str()
                .unwrap();
            assert!(frame.texts.iter().any(|text| text.text == message));
            assert_eq!(ctl.bounds, Rect::new(0, 0, 640, 480), "{mode}/{outcome}");
            assert_eq!(ctl.keys, ["Enter"]);
            assert!(
                ctl.on_press.is_none(),
                "Results wait for release, unlike the school introduction"
            );
            assert!(
                !frame
                    .controls
                    .iter()
                    .any(|control| control.enabled && control.id.starts_with("native-research-"))
            );
            field(&mut ui, &ctl.action);
            assert_eq!(take_native_panel_exit(&snapshot, &mut ui), Some(0));
        }
    }
    #[test]
    fn career_intro_reveals_greeting_on_last_frame_and_menu_uses_visit_history() {
        let c = content();
        for (visits, key) in [(0, "firstVisit"), (1, "secondVisit"), (2, "laterVisit")] {
            let mut snapshot = snapshot("career");
            snapshot["nativeView"]["visits"] = json!(visits);
            let mut ui = view_ui(&snapshot);
            let intro = render(&c, &snapshot, &ui);
            let messages = &c.native_ui()["career"]["messages"];
            assert!(
                intro
                    .texts
                    .iter()
                    .all(|text| text.text != s(messages, "/greeting"))
            );
            assert!(
                intro
                    .sprites
                    .iter()
                    .all(|sprite| sprite.id != "native-career-detail")
            );
            assert_eq!(
                intro
                    .sprites
                    .iter()
                    .find(|sprite| sprite.id == "native-career-intro")
                    .unwrap()
                    .transparent,
                Transparency::Index(1)
            );
            let ctl = by_id(&intro, "native-career-enter");
            assert_eq!(ctl.keys, ["Enter"]);
            assert!(ctl.native_held && ctl.on_press == Some(ctl.action.clone()));
            let asset = &c.native_ui()["career"]["intro"];
            ui.runtime.animations.insert(
                "native-career-intro".into(),
                AnimationClock {
                    frame: n(asset, "/frameCount") as u32 - 1,
                    resource: s(asset, "/resource").into(),
                    ..Default::default()
                },
            );
            let intro = render(&c, &snapshot, &ui);
            assert!(
                intro
                    .sprites
                    .iter()
                    .any(|sprite| sprite.id == "native-career-detail")
            );
            assert!(
                intro
                    .texts
                    .iter()
                    .any(|text| text.text == s(messages, "/greeting"))
            );
            ui.profile["_nativePanel"]["phase"] = json!("menu");
            let menu = render(&c, &snapshot, &ui);
            assert!(
                menu.texts
                    .iter()
                    .any(|text| text.text == messages[key].as_str().unwrap())
            );
            assert!(
                !menu
                    .texts
                    .iter()
                    .any(|text| text.text == s(messages, "/greeting"))
            );
        }
    }
    #[test]
    fn disabled_career_previews_show_the_reason_without_decision_buttons() {
        let c = content();
        let mut snapshot = snapshot("career");
        let messages = &c.native_ui()["career"]["messages"];
        for (level, reason, message) in [
            (5, "mastered", "current"),
            (1, "education", "degree"),
            (1, "requirements", "insufficient"),
        ] {
            let mut doctor = c.rules["careers"][0].clone();
            doctor["index"] = json!(0);
            doctor["level"] = json!(level);
            doctor["ineligibility"] = json!(reason);
            doctor["eligible"] = json!(false);
            doctor["disabled"] = json!(true);
            snapshot["nativeView"]["careers"] = json!([doctor]);
            let mut ui = view_ui(&snapshot);
            ui.profile["_nativePanel"]["phase"] = json!("menu");
            ui.profile["_nativePanel"]["selection"] = json!(0);
            let frame = render(&c, &snapshot, &ui);
            assert_eq!(
                frame
                    .texts
                    .iter()
                    .find(|text| text.id == "native-text")
                    .unwrap()
                    .text,
                messages[message].as_str().unwrap()
            );
            assert_eq!(
                frame
                    .sprites
                    .iter()
                    .any(|sprite| sprite.id == "native-career-star-0"),
                level == 5
            );
            assert!(
                frame
                    .controls
                    .iter()
                    .all(|control| !matches!(control.id.as_str(), "native-yes" | "native-no"))
            );
        }
    }

    #[test]
    fn original_career_scroll_makes_all_twenty_four_real_choices_reachable() {
        let c = content();
        let mut snapshot = snapshot("career");
        snapshot["nativeView"]["careers"] = json!(
            a(c.rules, "/careers")
                .iter()
                .enumerate()
                .map(|(index, career)| {
                    let mut c = career.clone();
                    c["index"] = json!(index);
                    c["eligible"] = json!(index % 2 == 1);
                    c["disabled"] = json!(index % 2 == 0);
                    c
                })
                .collect::<Vec<_>>()
        );
        snapshot["nativeView"]["exitIndex"] = json!(24);
        let mut ui = view_ui(&snapshot);
        let intro = render(&c, &snapshot, &ui);
        let expected_resources: std::collections::BTreeSet<String> = (1..=24)
            .map(|index| format!("install/pm0j/js{index:02}.bmp"))
            .chain(
                [
                    "install/pm0j/pm0n05a.bmp",
                    "install/pm0j/pm0n05b.bmp",
                    "install/pm0j/pm0n06a.bmp",
                    "install/pm0j/pm0n06b.bmp",
                    "install/pm0j/pm0j04.bmp",
                    "install/pm0j/pm0n07.bmp",
                    "install/public/button/exita.flc",
                    "install/public/button/exitb.flc",
                ]
                .into_iter()
                .map(str::to_owned),
            )
            .collect();
        assert_eq!(intro.required_resources.len(), 32);
        assert_eq!(
            intro
                .required_resources
                .iter()
                .cloned()
                .collect::<std::collections::BTreeSet<_>>(),
            expected_resources
        );
        update(&c, &snapshot, &mut ui, 10000);
        let mut seen = std::collections::BTreeSet::new();
        for start in 0..=14 {
            ui.profile["_nativePanel"]["scroll"] = json!(start);
            let f = render(&c, &snapshot, &ui);
            assert_eq!(
                f.required_resources, intro.required_resources,
                "scrolling must not evict list labels or pressed arrows"
            );
            for control in &f.controls {
                if let Some(index) = control
                    .id
                    .strip_prefix("native-career-")
                    .and_then(|v| v.parse::<usize>().ok())
                {
                    seen.insert(index);
                }
            }
        }
        assert_eq!(seen.len(), 24);
        let f = render(&c, &snapshot, &ui);
        let track = by_id(&f, "native-career-scroll-track");
        assert_eq!(track.bounds, Rect::new(150, 90, 14, 152));
        assert_eq!(track.native_scroll.as_ref().unwrap().item_count, 24);
        let thumb_y = |f: &SceneFrame| {
            f.sprites
                .iter()
                .find(|s| s.id == "native-career-thumb")
                .unwrap()
                .y
        };
        assert_eq!(thumb_y(&f), 202);
        // Original 0045c140 keeps continuous thumb progress separately from
        // the first row. At y99 it is 5%, still row zero, with thumb at y97.
        ui.profile["_nativePanel"]["scroll"] = json!(0);
        ui.profile["_nativePanel"]["scrollPercent"] = json!(5);
        let f = render(&c, &snapshot, &ui);
        assert_eq!(thumb_y(&f), 97);
        field(&mut ui, &by_id(&f, "native-career-scroll-down").action);
        assert_eq!(ui.profile["_nativePanel"]["scroll"], 1);
        assert_eq!(ui.profile["_nativePanel"]["scrollPercent"], 6);
        assert_eq!(thumb_y(&render(&c, &snapshot, &ui)), 99);
        ui.profile["_nativePanel"]["scroll"] = json!(14);
        ui.profile["_nativePanel"]["scrollPercent"] = json!(84);
        let f = render(&c, &snapshot, &ui);
        field(&mut ui, &by_id(&f, "native-career-23").action);
        let f = render(&c, &snapshot, &ui);
        assert!(by_id(&f, "native-yes").enabled);
        field(&mut ui, &by_id(&f, "native-yes").action);
        assert_eq!(s(&ui.profile, "/_nativePanel/phase"), "accepted");
        ui.profile["_nativePanel"]["phase"] = json!("menu");
        field(&mut ui, &by_id(&f, "native-career-22").action);
        let f = render(&c, &snapshot, &ui);
        assert!(
            f.controls
                .iter()
                .all(|control| !matches!(control.id.as_str(), "native-yes" | "native-no"))
        );
    }
}
