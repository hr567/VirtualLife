//! Original native storefronts and career selector. Catalog coordinates come
//! from the fixed executable; the view only projects the core's real choices.
use super::*;
use crate::input::{HitMode, contains};

const PURCHASE_CONFIRMATION_FRONT: &str = "equipment-purchase-confirmation-front";
const PURCHASE_CANCELLATION_FRONT: &str = "equipment-purchase-cancellation-front";
const RESEARCH_RESULT: &str = "native-research-result";
const RESEARCH_SELECTION_FRONT: &str = "equipment-research-selection-front";
const RESEARCH_CONFIRMATION_FRONT: &str = "equipment-research-confirmation-front";
const RESEARCH_CANCELLATION_FRONT: &str = "equipment-research-cancellation-front";
const EQUIPMENT_EXIT_FRONT: &str = "equipment-exit-front";
const STAT_SHOP_EXIT_FRONT: &str = "stat-shop-exit-front";
const STAT_SHOP_CANCELLATION_FRONT: &str = "stat-shop-cancellation-front";
const STAT_SHOP_REJECTION_FRONT: &str = "stat-shop-rejection-front";
const STAT_SHOP_GREETING_FRONT: &str = "stat-shop-greeting-front";
const STAT_SHOP_GROWTH_FRONT: &str = "stat-shop-growth-front";
const FURNITURE_GROWTH_FRONT: &str = "furniture-growth-front";
const FURNITURE_RESULT_FRONT: &str = "furniture-result-front";
const ITEM_SHOP_CANCELLATION_FRONT: &str = "item-shop-cancellation-front";
const ITEM_SHOP_OPEN_CATEGORY_FRONT: &str = "item-shop-open-category-front";
const ITEM_SHOP_CONFIRMATION_FRONT: &str = "item-shop-confirmation-front";
const ITEM_SHOP_RESULT_CLOSE_FRONT: &str = "item-shop-result-close-front";
const ITEM_SHOP_EXIT_FRONT: &str = "item-shop-exit-front";
const ITEM_SHOP_SOLD_OUT_RETURN: &str = "item-shop-sold-out-return";
const ITEM_SHOP_FAREWELL: &str = "item-shop-farewell";
const ITEM_SHOP_FAREWELL_EXIT: &str = "item-shop-farewell-exit";
const FURNITURE_STATS: [(&str, i32); 4] = [
    ("charm", 379), ("intelligence", 77), ("stamina", 530), ("morality", 229),
];
pub(super) const STAT_SHOP_PAYMENT_FRONT: &str = "stat-shop-payment-front";
const STAT_SHOP_DIRECT_PAYMENT_FRONT: &str = "stat-shop-direct-payment-front";

fn equipment_exit(ui: &PresentationState) -> &Value {
    let exit = &ui.profile["_equipmentExit"];
    if exit.is_null() { &ui.profile["_researchExit"] } else { exit }
}

pub(super) fn accept_equipment_result(
    previous: &Value,
    snapshot: &Value,
    events: &[Value],
    ui: &mut PresentationState,
) {
    let Some(front) = events.iter().find_map(|event| match s(event, "/type") {
        "equipmentPurchase" => Some(PURCHASE_CONFIRMATION_FRONT),
        "equipmentResearch" => Some(RESEARCH_CONFIRMATION_FRONT),
        _ => None,
    }) else { return };
    let mut state = panel(snapshot, ui);
    state["phase"] = json!(front);
    let exit = equipment_exit(ui);
    if s(exit, "/scope") == scope(previous) && !b(exit, "/submitted") {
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
    state["phase"] = json!(STAT_SHOP_REJECTION_FRONT);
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
    let Some(offer) = a(view, "/offers").iter()
        .find(|offer| n(offer, "/index") == index && !b(offer, "/disabled"))
    else { return false };
    let shop = &c.native_ui()["statShop"];
    let group = n(offer, "/group") as usize;
    let Some(effect) = a(shop, "/growth/effects").get(group) else { return false };
    let current = stat_shop_attribute(snapshot, s(effect, "/attribute"));
    let amount = virtual_life_core::original_rules::stat_shop_growth_amount(
        group, current, i32::from(n(offer, "/amount") as i16),
    );
    if amount <= 0 || n(snapshot, "/stats/money") < n(offer, "/price") {
        return false;
    }
    ui.runtime.stat_shop_growth = Some(StatShopGrowth {
        index, group, shown: current, submission: 5, rendered: false,
        digits: amount.to_string().bytes().map(|value| value - b'0').collect(),
        step: StatShopGrowthStep::Effect { frame: 0, elapsed_ms: 0 },
    });
    let serial = ui.runtime.frame_number;
    super::clocks::queue_sound(ui, "native-stat-buy", s(shop, "/buySound"), serial);
    true
}

pub(crate) fn completed_stat_shop_growth(ui: &PresentationState) -> Option<i32> {
    let growth = ui.runtime.stat_shop_growth.as_ref()?;
    (growth.rendered && matches!(growth.step, StatShopGrowthStep::LastClear)).then_some(growth.index)
}

pub(super) fn accept_furniture_growth(previous: &Value, snapshot: &Value, ui: &mut PresentationState) {
    if s(previous, "/pending/returnTo") != "shop" || s(snapshot, "/nativeView/kind") != "itemShop" {
        return;
    }
    let Some(offer) = a(snapshot, "/nativeView/offers").iter()
        .find(|offer| n(offer, "/category") == 0 && b(offer, "/purchased"))
    else { return };
    let index = n(offer, "/index");
    let mut state = panel(snapshot, ui);
    state["tab"] = json!(0);
    state["selection"] = json!(index);
    state["phase"] = json!("result");
    state["elapsed"] = json!(0);
    if let Some((group, before, amount)) = FURNITURE_STATS
        .iter().enumerate().find_map(|(group, (key, _))| {
            let before = stat_shop_attribute(previous, key);
            let amount = stat_shop_attribute(snapshot, key) - before;
            (amount > 0).then_some((group, before, amount))
        })
    {
        state["phase"] = json!(FURNITURE_GROWTH_FRONT);
        ui.runtime.furniture_growth = Some(StatShopGrowth {
            index, group, shown: before, submission: 0, rendered: false,
            digits: amount.to_string().bytes().map(|value| value - b'0').collect(),
            step: StatShopGrowthStep::Effect { frame: 0, elapsed_ms: 0 },
        });
    }
    ui.profile["_nativePanel"] = state;
}

pub(super) fn accept_stat_shop_purchase(previous: &Value, snapshot: &Value, ui: &mut PresentationState) {
    if s(previous, "/nativeView/kind") != "statShop" || s(snapshot, "/nativeView/kind") != "statShop"
        || n(snapshot, "/nativeView/purchases") <= n(previous, "/nativeView/purchases")
    {
        return;
    }
    let previous = panel(previous, ui);
    let growth = completed_stat_shop_growth(ui).is_some();
    let selection = selected(&previous);
    if !growth && selection < 0 {
        return;
    }
    let mut state = panel(snapshot, ui);
    state["selection"] = json!(if growth { -1 } else { selection });
    state["retainedMessage"] = json!("empty");
    state["phase"] = json!(if growth { STAT_SHOP_PAYMENT_FRONT } else { STAT_SHOP_DIRECT_PAYMENT_FRONT });
    // The third purchase starts a separate 2,000ms goodbye timer.
    state["elapsed"] = if n(snapshot, "/nativeView/purchases") >= 3 { json!(0) } else { previous["elapsed"].clone() };
    ui.profile["_nativePanel"] = state;
}

pub(super) fn stat_shop_payment_front(key: &str) -> bool {
    matches!(key, STAT_SHOP_PAYMENT_FRONT | STAT_SHOP_DIRECT_PAYMENT_FRONT)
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
            if matches!(growth.step, StatShopGrowthStep::LastClear) {
                ui.runtime.furniture_growth = None;
                let state = &mut ui.profile["_nativePanel"];
                state["phase"] = json!(FURNITURE_RESULT_FRONT);
                state["elapsed"] = json!(0);
            }
        }
        return;
    }
    if matches!(frame.key.as_str(), ITEM_SHOP_CANCELLATION_FRONT | ITEM_SHOP_OPEN_CATEGORY_FRONT) {
        let state = &mut ui.profile["_nativePanel"];
        if s(state, "/scope") == scope(snapshot) && s(state, "/phase") == frame.key {
            state["selection"] = json!(-1);
            state["phase"] = json!("menu");
            ui.profile["_nativeHover"] = Value::Null;
        }
        return;
    }
    if matches!(frame.key.as_str(), ITEM_SHOP_SOLD_OUT_RETURN | ITEM_SHOP_FAREWELL | ITEM_SHOP_FAREWELL_EXIT | ITEM_SHOP_EXIT_FRONT) {
        let state = &mut ui.profile["_nativePanel"];
        if s(state, "/scope") == scope(snapshot) && s(state, "/phase") == frame.key {
            state["submitted"] = json!(true);
        }
        return;
    }
    if matches!(frame.key.as_str(), ITEM_SHOP_CONFIRMATION_FRONT | FURNITURE_RESULT_FRONT | ITEM_SHOP_RESULT_CLOSE_FRONT) {
        let mut state = panel(snapshot, ui);
        if s(&state, "/phase") == frame.key {
            state["elapsed"] = json!(0);
            if frame.key != ITEM_SHOP_RESULT_CLOSE_FRONT {
                state["phase"] = json!("result");
            } else {
                let offers = a(snapshot, "/nativeView/offers");
                let tab = n(&state, "/tab");
                enter_item_shop_shelf(&mut state, snapshot, if item_shop_has_stock(offers, tab) { tab } else { -1 });
                state.as_object_mut().unwrap().remove("resultClose");
                ui.profile["_nativeHover"] = Value::Null;
            }
            ui.profile["_nativePanel"] = state;
        }
        return;
    }
    if stat_shop_payment_front(&frame.key) {
        let state = &mut ui.profile["_nativePanel"];
        if s(state, "/scope") == scope(snapshot) && s(state, "/phase") == frame.key {
            state["selection"] = json!(-1);
            state["phase"] = json!("menu");
        }
        return;
    }
    if frame.key == STAT_SHOP_EXIT_FRONT {
        let scope = scope(snapshot);
        let exit = &mut ui.profile["_statShopExit"];
        if s(exit, "/scope") != scope {
            *exit = json!({"scope":scope});
        }
        exit["submitted"] = json!(true);
        return;
    }
    if matches!(frame.key.as_str(), STAT_SHOP_CANCELLATION_FRONT | STAT_SHOP_REJECTION_FRONT) {
        let state = &mut ui.profile["_nativePanel"];
        if s(state, "/scope") == scope(snapshot) && s(state, "/phase") == frame.key {
            state["selection"] = json!(-1);
            state["phase"] = json!("menu");
            state["retainedMessage"] =
                json!(if frame.key == STAT_SHOP_REJECTION_FRONT { "insufficient" } else { "empty" });
            state["retainedOffer"] = Value::Null;
        }
        return;
    }
    if frame.key == STAT_SHOP_GREETING_FRONT {
        let state = &mut ui.profile["_nativePanel"];
        if s(state, "/scope") == scope(snapshot) {
            state["retainedOffer"] = Value::Null;
            state["retainedMessage"] = Value::Null;
        }
        return;
    }
    if frame.key == EQUIPMENT_EXIT_FRONT {
        let scope = scope(snapshot);
        let exit = equipment_exit(ui);
        let same_scope = s(exit, "/scope") == scope;
        ui.profile["_equipmentExit"] = json!({"scope":scope,"submitted":true,
            "backButton":same_scope && b(exit, "/backButton"),
            "modeOption":same_scope.then(|| exit["modeOption"].as_i64()).flatten()});
        return;
    }
    let next = match frame.key.as_str() {
        RESEARCH_SELECTION_FRONT | RESEARCH_CONFIRMATION_FRONT => "menu",
        PURCHASE_CONFIRMATION_FRONT => "confirm",
        PURCHASE_CANCELLATION_FRONT | RESEARCH_CANCELLATION_FRONT => "cancelled",
        _ => return,
    };
    let panel = &mut ui.profile["_nativePanel"];
    if s(panel, "/phase") == frame.key {
        panel["phase"] = json!(next);
    }
}

pub(crate) fn take_native_panel_exit(snapshot: &Value, ui: &mut PresentationState) -> Option<i64> {
    if s(snapshot, "/nativeView/kind") == "itemShop" {
        let state = &mut ui.profile["_nativePanel"];
        if matches!(s(state, "/phase"), ITEM_SHOP_FAREWELL_EXIT | ITEM_SHOP_EXIT_FRONT)
            && s(state, "/scope") == scope(snapshot) && b(state, "/submitted")
        {
            state["submitted"] = json!(false);
            return snapshot["nativeView"]["exitIndex"].as_i64();
        }
        return None;
    }
    if s(snapshot, "/nativeView/kind") == "statShop" {
        let exit = &ui.profile["_statShopExit"];
        if b(exit, "/submitted") && s(exit, "/scope") == scope(snapshot) {
            ui.profile["_statShopExit"] = Value::Null;
            return snapshot["nativeView"]["exitIndex"].as_i64();
        }
        return None;
    }
    let exit = equipment_exit(ui);
    if !b(exit, "/submitted") || s(exit, "/scope") != scope(snapshot) {
        return None;
    }
    let view = &snapshot["nativeView"];
    if s(view, "/kind") != "equipmentWorkshop" {
        return None;
    }
    let mode_option = if s(view, "/mode").is_empty() { exit["modeOption"].as_i64() } else { None };
    let index = mode_option.or_else(|| view["continueIndex"].as_i64()).or_else(|| view["exitIndex"].as_i64())?;
    ui.profile["_equipmentExit"] = Value::Null;
    ui.profile["_researchExit"] = Value::Null;
    Some(index)
}

pub(crate) fn request_stat_shop_exit(snapshot: &Value, back_button: bool) -> Action {
    Action::Ui(UiAction::SetField {
        field: "_statShopExit".into(),
        value: json!({"scope":scope(snapshot),"backButton":back_button}),
    })
}

fn request_equipment_exit(state: &Value, source: &str) -> Action {
    // Back's release is also seen by the earlier full-screen purchase check.
    let advance = if matches!(source, "enter" | "back") { next_purchase_phase(s(state, "/phase")) } else { None };
    Action::Ui(UiAction::SetField {
        field: "_equipmentExit".into(),
        value: json!({"scope":state["scope"],"backButton":source == "back","advance":advance}),
    })
}

#[cfg(any(feature = "web-client", test))]
pub(crate) fn equipment_keyboard_exit(snapshot: &Value, ui: &PresentationState, enter: bool) -> Action {
    request_equipment_exit(&panel(snapshot, ui), if enter { "enter" } else { "keyboard" })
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
    let selection = selected(old);
    if s(snapshot, "/nativeView/kind") == "itemShop"
        && selection >= 0
        && s(old, "/scope").starts_with("itemShop:")
        && ((!same_scope && a(snapshot, "/nativeView/offers")
            .iter().any(|v| n(v, "/index") == selection && b(v, "/purchased")))
            || (!error_message(ui).is_empty() && !item_shop_result(s(old, "/phase"))))
    {
        // 0043A9E8/0043AA2D/0043AD48/0043AD92 enter the same result
        // loop on failure. A rejected purchase leaves the domain revision alone.
        state["tab"] = old["tab"].clone();
        state["selection"] = json!(selection);
        state["phase"] = json!(ITEM_SHOP_CONFIRMATION_FRONT);
        state["elapsed"] = json!(0);
    }
    if s(&state, "/phase") == FURNITURE_GROWTH_FRONT && ui.runtime.furniture_growth.is_none() {
        state["phase"] = json!("result");
        state["elapsed"] = json!(0);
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
fn item_shop_result(phase: &str) -> bool {
    matches!(phase, ITEM_SHOP_CONFIRMATION_FRONT | FURNITURE_RESULT_FRONT | "result" | ITEM_SHOP_RESULT_CLOSE_FRONT)
}
fn item_shop_has_stock(offers: &[Value], tab: i32) -> bool {
    offers.iter().any(|offer| n(offer, "/category") == tab && !b(offer, "/purchased"))
}
fn item_shop_sold_out(snapshot: &Value) -> bool {
    a(snapshot, "/nativeView/offers").iter().all(|offer| b(offer, "/purchased"))
}
fn start_item_shop_exit(state: &mut Value, back_button: bool) {
    state["exit"] = json!({
        "hideBack": back_button,
        "greeting": s(state, "/phase") == "greeting" && !back_button,
    });
    state["phase"] = json!(ITEM_SHOP_EXIT_FRONT);
    state["submitted"] = json!(false);
}

pub(super) fn submit_item_shop_result_before_exit(frame: &mut SceneFrame, ui: &PresentationState) {
    if frame.key == ITEM_SHOP_EXIT_FRONT && ui.profile["_nativePanel"]["exitResult"].is_object() {
        // 0043AFDD and 0043BEE3 both submit on the same sampled release.
        // The outer loop retains the result surface and omits the Back art.
        let mut result = frame.clone();
        result.key = ITEM_SHOP_RESULT_CLOSE_FRONT.into();
        result.submission = Some(3);
        result.sprites.retain(|sprite| !sprite.id.starts_with("native-back-"));
        frame.prior_frames.push(result);
    }
}

fn enter_item_shop_shelf(state: &mut Value, snapshot: &Value, tab: i32) {
    let phase = match s(state, "/phase") {
        phase if item_shop_result(phase) && (tab == -1 || item_shop_sold_out(snapshot)) => {
            state["soldOutResult"] = json!({ "tab": state["tab"], "selection": state["selection"] });
            state["submitted"] = json!(false);
            ITEM_SHOP_SOLD_OUT_RETURN
        }
        "greeting" if tab >= 0 => ITEM_SHOP_OPEN_CATEGORY_FRONT,
        _ => "menu",
    };
    state["tab"] = json!(tab);
    state["selection"] = json!(-1);
    state["phase"] = json!(phase);
    state["elapsed"] = json!(0);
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
    if selected(&state) >= 0 || over >= 0 {
        state["retainedMessage"] = Value::Null;
    }
    if selected(&state) >= 0 {
        state["retainedOffer"] = Value::Null;
    } else if over >= 0 {
        state["retainedOffer"] = json!(over);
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
        n(v, "/x"), n(v, "/y"), v["width"].as_u64().unwrap_or(51) as u32,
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
    let hit = |id| contains(strip_bounds(&common[id]), point, HitMode::MouseRelease, true);
    if hit("yes") { Some(choose(0)) }
    else if hit("no") { Some(change(&state, "phase", json!(PURCHASE_CANCELLATION_FRONT))) }
    else { None }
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
fn error_message<'a>(ui: &'a PresentationState) -> &'a str {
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
                growth.filter(|(key, _)| *key == "affection")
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
            growth.filter(|(attribute, _)| *attribute == key)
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
fn stat_shop_back(
    f: &mut SceneFrame,
    meta: &Value,
    snapshot: &Value,
    ui: &PresentationState,
    state: &Value,
    time_up: bool,
) {
    back(f, meta, ui, n(snapshot, "/nativeView/exitIndex"));
    f.controls.last_mut().unwrap().action = request_stat_shop_exit(snapshot, true);
    let exit = &ui.profile["_statShopExit"];
    let requested = s(exit, "/scope") == s(state, "/scope");
    if (time_up || requested)
        && !matches!(s(state, "/phase"), STAT_SHOP_CANCELLATION_FRONT | STAT_SHOP_REJECTION_FRONT | STAT_SHOP_DIRECT_PAYMENT_FRONT)
    {
        // 0042CDA8 flips this iteration before the shop handles its exit flag.
        f.key = STAT_SHOP_EXIT_FRONT.into();
        f.submission = Some(2);
        if requested && b(exit, "/backButton") {
            for picture in f.sprites.iter_mut().filter(|picture| picture.id.starts_with("native-back-")) {
                picture.x = -1000;
            }
        }
    }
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
    effect: &Value, growth: &mut StatShopGrowth, target: (i32, i32), elapsed_ms: u32,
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
                return FirstClear;
            }
        }
        Flight { digit, x, y }
    };
    growth.step = match growth.step {
        Effect { frame, elapsed_ms: age } => {
            let elapsed_ms = age + u64::from(elapsed_ms);
            // 004585C0 advances only when the frame interval is exceeded.
            if elapsed_ms <= n(effect, "/interval") as u64 {
                Effect { frame, elapsed_ms }
            } else if frame + 2 >= n(effect, "/frameCount") as u32 {
                Overlap
            } else {
                Effect { frame: frame + 1, elapsed_ms: 0 }
            }
        }
        Overlap => fly(growth, 0, target_x, (230 - 16).max(target_y)),
        Flight { digit, x, y } if (x, y) == (target_x, target_y) => {
            let digit = digit + 1;
            fly(growth, digit, target_x + digit as i32 * 30, 230)
        }
        Flight { digit, x, y } => fly(growth, digit, x, y),
        FirstClear => LastClear,
        LastClear => return,
    };
    growth.submission = growth.submission.wrapping_add(1);
    growth.rendered = false;
}

fn draw_shop_growth(
    f: &mut SceneFrame, catalog: &Value, growth: &StatShopGrowth, target: (i32, i32),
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
        FirstClear | LastClear => {}
    }
    if let Some(frame) = effect_frame
        && let Some(sprite) = image(f, "native-stat-growth-effect", effect, 20)
    {
        f.sprites[sprite].x = target_x;
        f.sprites[sprite].frame = frame;
    }
}

fn draw_stat_shop_growth(f: &mut SceneFrame, meta: &Value, snapshot: &Value, growth: &StatShopGrowth) {
    let catalog = &meta["growth"];
    let effect = &catalog["effects"][growth.group];
    f.key = STAT_SHOP_GROWTH_FRONT.into();
    draw_shop_growth(f, catalog, growth, (n(effect, "/x"), n(effect, "/targetY")));
    hud(f, snapshot, "statShop", Some((s(effect, "/attribute"), growth.shown)));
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
    let elapsed = if matches!(phase, PURCHASE_CONFIRMATION_FRONT | PURCHASE_CANCELLATION_FRONT
        | RESEARCH_CONFIRMATION_FRONT | RESEARCH_CANCELLATION_FRONT | FURNITURE_GROWTH_FRONT
        | ITEM_SHOP_CONFIRMATION_FRONT | FURNITURE_RESULT_FRONT)
        || stat_shop_payment_front(phase) && n(snapshot, "/nativeView/purchases") >= 3 {
        // The result wait starts on the same release that shows the two buttons.
        0
    } else {
        state["elapsed"].as_u64().unwrap_or(0) + u64::from(elapsed_ms)
    };
    state["elapsed"] = json!(elapsed);
    let next = match (s(snapshot, "/nativeView/kind"), s(&state, "/phase")) {
        ("career", "intro") if elapsed >= 10000 => Some("menu"),
        ("itemShop", "greeting") if elapsed >= 12000 && item_shop_sold_out(snapshot) => Some(ITEM_SHOP_FAREWELL),
        ("itemShop", "greeting") if elapsed >= 12000 => Some("menu"),
        ("itemShop", "menu") if item_shop_sold_out(snapshot) => Some(ITEM_SHOP_FAREWELL),
        ("itemShop", ITEM_SHOP_SOLD_OUT_RETURN) if b(&state, "/submitted") =>
            Some(if item_shop_sold_out(snapshot) { ITEM_SHOP_FAREWELL } else { "menu" }),
        ("itemShop", ITEM_SHOP_FAREWELL) if b(&state, "/submitted") => Some(ITEM_SHOP_FAREWELL_EXIT),
        ("equipmentWorkshop", phase) if elapsed >= 10000 => next_purchase_phase(phase),
        ("career", "accepted") if elapsed >= 10000 => Some("transition"),
        _ => None,
    };
    if let Some(next) = next {
        state["phase"] = json!(next);
        state["elapsed"] = json!(0);
        if matches!(next, ITEM_SHOP_FAREWELL | ITEM_SHOP_FAREWELL_EXIT) {
            state["tab"] = json!(-2);
            state["submitted"] = json!(false);
        } else if next == "menu" && state["soldOutResult"].is_object() {
            if let Some(fields) = state.as_object_mut() {
                fields.remove("soldOutResult");
                fields.remove("submitted");
            }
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
        update_shop_growth(effect, growth, (n(effect, "/x"), n(effect, "/targetY")), elapsed_ms);
    }
    if s(&state, "/phase") == FURNITURE_GROWTH_FRONT && let Some(growth) = &mut ui.runtime.furniture_growth {
        let (attribute, x) = FURNITURE_STATS[growth.group];
        if b(&state, "/skipGrowth") {
            growth.shown = stat_shop_attribute(snapshot, attribute);
            growth.step = StatShopGrowthStep::LastClear;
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
    let call = match kind {
        "statShop" => 0x0042CDC1,
        "itemShop" => crate::scene::ITEM_SHOP_PALETTE_EXIT.call,
        "equipmentWorkshop" => 0x0043DEA4,
        "career" => 0x0042F181,
        _ => return false,
    };
    palette_exit(f, call, true);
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
fn stat_shop(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
    common: &Value,
    meta: &Value,
    view: &Value,
    state: &Value,
) {
    base(f, meta, state);
    let phase = s(state, "/phase");
    if let Some(growth) = &ui.runtime.stat_shop_growth {
        f.sprites.retain(|sprite| sprite.id != "native-blink");
        retain_back(f, &common["back"]);
        draw_stat_shop_growth(f, meta, snapshot, growth);
        return;
    }
    hud(f, snapshot, "statShop", None);
    if phase == STAT_SHOP_PAYMENT_FRONT {
        f.sprites.retain(|sprite| sprite.id != "native-blink");
        retain_back(f, &common["back"]);
        f.key = STAT_SHOP_PAYMENT_FRONT.into();
        f.submission = Some(6);
        return;
    }
    let direct_payment = phase == STAT_SHOP_DIRECT_PAYMENT_FRONT;
    if !direct_payment && n(view, "/purchases") >= 3 {
        // The purchase flip precedes the goodbye text. No shelf routine runs
        // in the following wait, including on the iteration that exits.
        f.sampled_mouse_release = true;
        body(f, common, s(meta, "/messages/completed"));
        let time_up = n(state, "/elapsed") >= 2000;
        stat_shop_back(f, &common["back"], snapshot, ui, state, time_up);
        return;
    }
    f.sampled_mouse_release = true;
    f.required_resources.extend(["yes", "no"].map(|id| s(&common[id], "/resource").to_owned()));
    let selection = selected(state);
    let cancellation = phase == STAT_SHOP_CANCELLATION_FRONT;
    let rejection = phase == STAT_SHOP_REJECTION_FRONT;
    let over = hovered(snapshot, ui);
    // 0042C31C leaves the text layer alone on a miss. 0042CCE2 stops
    // replacing it with the greeting four seconds after the shop opens.
    let description_index = if over < 0 {
        state["retainedOffer"].as_i64().unwrap_or(-1) as i32
    } else {
        over
    };
    for (i, offer) in a(view, "/offers").iter().enumerate() {
        let mut v = meta["slots"][i].clone();
        v["resource"] = json!(c.resolve(s(offer, "/resource")));
        v["height"] = json!(153);
        v["frameHeight"] = json!(51);
        let id = format!("native-stat-{i}");
        if direct_payment {
            // 0042C620 has already drawn this shelf by the time a zero gain
            // returns. The new purchase count only applies on the next loop.
            let frame = if selection == n(offer, "/index") { 0 } else { 2 };
            strip_face(f, &id, &v, frame);
            continue;
        }
        strip(
            f,
            &id,
            &v,
            if selection < 0 {
                change(state, "selection", json!(n(offer, "/index")))
            } else {
                Action::Noop
            },
            s(offer, "/name"),
            ui,
            b(offer, "/disabled") || selection >= 0 && selection != n(offer, "/index"),
        );
        if ui.runtime.stat_shop_release.as_deref() == Some(&id) {
            // The selected item is painted again with the same release in 0042C620.
            f.sprites.last_mut().unwrap().frame = 2;
            f.submission = Some(1);
        }
        hover(f, snapshot, n(offer, "/index"));
    }
    if direct_payment {
        strip_face(f, "native-yes", &common["yes"], 2);
        strip_face(f, "native-no", &common["no"], 0);
        stat_shop_back(f, &common["back"], snapshot, ui, state, false);
        f.controls.clear();
        f.key = STAT_SHOP_DIRECT_PAYMENT_FRONT.into();
        f.submission = Some(7);
        return;
    }
    let entry = a(view, "/offers")
        .iter()
        .find(|v| n(v, "/index") == if selection >= 0 { selection } else { description_index });
    let retained_message = s(state, "/retainedMessage");
    let insufficient = s(meta, "/messages/insufficient");
    let greeting = if b(view, "/missionContact") && n(state, "/elapsed") < 4000 {
        "接头成功。中环区的情报已经交给你，请带回去交给委托人。"
    } else {
        s(meta, "/messages/greeting")
    };
    let message = if cancellation {
        String::new()
    } else if rejection || !error_message(ui).is_empty() {
        insufficient.into()
    } else if selection >= 0 {
        s(meta, "/messages/confirm").into()
    } else if let Some(entry) = entry {
        let resource = c.resolve(s(entry, "/resource"));
        let description = if n(snapshot, "/life/stage") <= 3 {
            meta["descriptions"]["young"][&resource]
                .as_str()
                .unwrap_or("")
        } else {
            meta["descriptions"]["adult"][&resource]
                [usize::from(s(snapshot, "/player/sex") == "female")]
            .as_str()
            .unwrap_or("")
        };
        format!(
            "{}{}{}{}{}{}{}{}",
            s(meta, "/messages/select"),
            s(entry, "/name"),
            s(meta, "/messages/separator"),
            s(meta, "/messages/price"),
            n(entry, "/price"),
            s(meta, "/messages/currency"),
            s(meta, "/messages/separator"),
            description
        )
    } else {
        match retained_message {
            "empty" => String::new(),
            "insufficient" => insufficient.into(),
            _ => greeting.into(),
        }
    };
    body(f, common, message);
    if selection < 0 && over < 0 && n(state, "/elapsed") < 4000
        && error_message(ui).is_empty()
        && (description_index >= 0 || !retained_message.is_empty())
    {
        // The second color-key blit leaves the previous text's exposed pixels
        // on this back buffer, then the greeting becomes the retained text.
        body(f, common, greeting);
        let overlay = f.texts.last_mut().unwrap();
        overlay.id = "stat-shop-greeting".into();
        overlay.z += 1;
        f.key = STAT_SHOP_GREETING_FRONT.into();
        f.submission = Some(4);
    }
    if cancellation || rejection {
        // 0042C620 paints the old shelf and released button before clearing
        // confirmation. The browsing frame can only follow this submission.
        f.key = phase.into();
        f.submission = Some(3);
        strip_face(f, "native-yes", &common["yes"], if rejection { 2 } else { 0 });
        strip_face(f, "native-no", &common["no"], if cancellation { 2 } else { 0 });
    } else if let Some(entry) = entry.filter(|_| selection >= 0) {
        confirm(f, common, state, ui, selection, b(entry, "/disabled"));
        f.controls.last_mut().unwrap().action = change(state, "phase", json!(STAT_SHOP_CANCELLATION_FRONT));
    }
    stat_shop_back(f, &common["back"], snapshot, ui, state, false);
}
fn item_shop(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
    common: &Value,
    meta: &Value,
    view: &Value,
    state: &Value,
) {
    base(f, meta, state);
    let stock = a(view, "/offers");
    if let Some(growth) = ui.runtime.furniture_growth.as_ref()
        .filter(|_| s(state, "/phase") == FURNITURE_GROWTH_FRONT)
        && let Some(offer) = stock.iter().find(|entry| n(entry, "/index") == growth.index)
    {
        let (attribute, x) = FURNITURE_STATS[growth.group];
        let catalog = &c.native_ui()["statShop"]["growth"];
        let resource = c.resolve(s(offer, "/resource"));
        f.palette_sections.push((resource, 2, 141));
        f.sprites.retain(|sprite| sprite.id == "native-layer-0");
        f.requests.push(SceneRequest::CursorHidden(true));
        f.key = FURNITURE_GROWTH_FRONT.into();
        let digit_start = f.sprites.len();
        draw_shop_growth(f, catalog, growth, (x, 24));
        let offer_index = n(offer, "/catalogIndex");
        if let Some(group) = a(meta, "/furnitureGrowthDigitMaps").iter().find(|group| {
            (n(group, "/first")..=n(group, "/last")).contains(&offer_index)
        }) {
            let index_map = a(group, "/indexMap").iter()
                .map(|pair| [n(pair, "/0") as u8, n(pair, "/1") as u8])
                .collect::<Vec<_>>();
            for sprite in &mut f.sprites[digit_start..] {
                if sprite.id.starts_with("native-stat-growth-digit-") {
                    sprite.index_map.clone_from(&index_map);
                }
            }
        }
        hud(f, snapshot, "itemShop", Some((attribute, growth.shown)));
        if !matches!(growth.step, StatShopGrowthStep::LastClear) {
            let mut next = state.clone();
            next["skipGrowth"] = json!(true);
            control(
                f, "native-furniture-growth-skip", "跳过属性动画", Rect::new(0, 0, 0, 0),
                Action::Ui(UiAction::SetField { field: "_nativePanel".into(), value: next }),
                &["Escape:up"],
            );
        }
        return;
    }
    hud(f, snapshot, "itemShop", None);
    let tab = state["tab"].as_i64().unwrap_or(-1) as i32;
    let selection = selected(state);
    let over = hovered(snapshot, ui);
    let phase = s(state, "/phase");
    let result = item_shop_result(phase);
    let confirmation = phase == ITEM_SHOP_CONFIRMATION_FRONT;
    let furniture_result = phase == FURNITURE_RESULT_FRONT;
    let closing = phase == ITEM_SHOP_RESULT_CLOSE_FRONT;
    let cancellation = phase == ITEM_SHOP_CANCELLATION_FRONT;
    let opening_category = phase == ITEM_SHOP_OPEN_CATEGORY_FRONT;
    let exiting = phase == ITEM_SHOP_EXIT_FRONT;
    let greeting = phase == "greeting" || exiting && b(state, "/exit/greeting");
    let sold_out_return = phase == ITEM_SHOP_SOLD_OUT_RETURN;
    let farewell_exit = phase == ITEM_SHOP_FAREWELL_EXIT;
    let farewell = phase == ITEM_SHOP_FAREWELL || farewell_exit;
    let empty_tab = !item_shop_has_stock(stock, tab);
    let sold_out = matches!(tab, 2 | 3)
        && stock.iter().any(|offer| n(offer, "/category") == tab)
        && empty_tab;
    let browse = |category| {
        let mut next = state.clone();
        enter_item_shop_shelf(&mut next, snapshot, category);
        Action::Ui(UiAction::SetField { field: "_nativePanel".into(), value: next })
    };
    let close_result = |category_pressed| {
        let mut next = state.clone();
        next["phase"] = json!(ITEM_SHOP_RESULT_CLOSE_FRONT);
        next["resultClose"] = json!({ "error": error_message(ui), "categoryPressed": category_pressed });
        Action::Ui(UiAction::SetField { field: "_nativePanel".into(), value: next })
    };
    if greeting {
        control(
            f,
            "native-item-enter",
            "继续",
            Rect::new(0, 0, 640, 480),
            change(state, "phase", json!("menu")),
            &[],
        );
    }
    for v in a(meta, "/tabs").iter().filter(|_| !farewell_exit) {
        let category = n(v, "/category");
        let id = format!("native-category-{category}");
        let label = ["家具", "战斗装备领取", "普通道具", "职业道具"][category as usize];
        if greeting {
            // 0043BAC8 and 0043BB04 read the same release. The hit areas
            // select a category on that release before any button is visible.
            f.required_resources.push(s(v, "/resource").to_owned());
            control(f, &id, label, strip_bounds(v), browse(category), &[]);
            continue;
        }
        if category == tab && (opening_category || closing && b(state, "/resultClose/categoryPressed")) {
            // Both routes paint the selected category's release crop.
            strip_face(f, &id, v, 2);
            continue;
        }
        strip(
            f,
            &id,
            v,
            if result && category == tab { close_result(true) } else { browse(category) },
            label,
            ui,
            false,
        );
    }
    // The parent keeps the result palette and backdrop during either return.
    let result_exit = state["exitResult"].is_object();
    let retained = if result_exit { &state["exitResult"] } else { &state["soldOutResult"] };
    let retained_result = retained.is_object();
    let display_tab = if retained_result { n(retained, "/tab") } else { tab };
    let display_selection = if retained_result { n(retained, "/selection") } else { selection };
    let offers: Vec<_> = stock
        .iter()
        .filter(|v| {
            n(v, "/category") == display_tab
                && (!b(v, "/purchased") || (result || retained_result) && n(v, "/index") == display_selection)
        })
        .collect();
    if let Some(first) = offers.first() {
        let resource = if display_tab == 1 {
            s(
                &meta["equipmentAnimations"][n(first, "/catalogIndex") as usize],
                "/resource",
            )
            .to_owned()
        } else {
            c.resolve(s(first, "/resource"))
        };
        f.palette_sections.push((resource, 2, 141));
    }
    for (i, offer) in offers.iter().take(3).enumerate() {
        let index = n(offer, "/index");
        if farewell || sold_out_return || result_exit || result && !confirmation || selection >= 0 && selection != index {
            continue;
        }
        let resource = if tab == 1 {
            s(
                &meta["equipmentAnimations"][n(offer, "/catalogIndex") as usize],
                "/resource",
            )
            .to_owned()
        } else {
            c.resolve(s(offer, "/resource"))
        };
        let raw = c.media(&resource);
        let slot = &meta["slots"][i];
        // 004399B0 fixes each product's color key from frame zero (index 1).
        // The full FLC surface is drawn, and the smaller slot is used for hits.
        let media = json!({
            "resource": resource,
            "x": slot["x"], "y": slot["y"],
            "frameCount": raw["frames"], "interval": raw["speedRaw"],
            "transparent": 1,
        });
        let sprite_index = f.sprites.len();
        moving(
            f,
            &format!("native-item-{index}"),
            &media,
            20,
            true,
            false,
        );
        if let Some(sprite) = f.sprites.get_mut(sprite_index) {
            sprite.playback_paused = selection != index && over != index;
        }
        if !result && selection < 0 {
            control(
                f,
                &format!("native-item-{index}"),
                s(offer, "/description"),
                rect(slot),
                change(state, "selection", json!(index)),
                &[],
            );
            let target = f.controls.last_mut().unwrap();
            target.on_press = Some(target.action.clone());
            target.native_held = true;
            hover(f, snapshot, index);
        }
    }
    let entry = offers
        .iter()
        .find(|v| n(v, "/index") == if selection >= 0 { selection } else { over });
    let error = if closing {
        s(state, "/resultClose/error")
    } else if result_exit {
        s(retained, "/error")
    } else {
        error_message(ui)
    };
    let message = if farewell {
        "这次挑的商品还合心意吗？记得及时用上，欢迎下回再来！"
    } else if sold_out_return {
        // The parent clears the text surface, then blits it transparently over
        // the previous result buffer without clearing the shop backdrop.
        if display_tab == 1 { "" } else { s(meta, "/purchasedText") }
    } else if !error.is_empty() {
        match error {
            "持有金不足。" => s(meta, "/insufficientMoneyText"),
            "这类道具的携带数量已达八件。" => s(meta, "/capacityReachedText"),
            error => error,
        }
    } else if (result || result_exit) && display_tab == 1 {
        ""
    } else if result || result_exit {
        s(meta, "/purchasedText")
    } else if selection >= 0 {
        if tab == 1 {
            // 0043A848 checks this visit's remaining display slots.
            if offers.len() == 3 {
                "研究所送来的装备请这次都领走。店里不能长期寄存，再不领取，我就得处理这批装备了。"
            } else {
                s(meta, "/retrieveText")
            }
        } else {
            s(meta, "/confirmText")
        }
    } else if let Some(entry) = entry {
        s(entry, "/description")
    } else if sold_out {
        "本次来访的这类商品已经售完，请选择其他分类。"
    } else if tab == -1 && !greeting {
        "请选择想查看的商品分类。"
    } else if tab == 0 && empty_tab {
        if view["hasHousing"] == false {
            "购置住宅后，就可以在这里添置家具。"
        } else if b(view, "/canAddFurniture") {
            "每次来访可按顺序购买一件家具。本次的家具已经售出。"
        } else {
            "这间住宅的家具已经配齐。"
        }
    } else if tab == 1 && empty_tab {
        "这里没有待领取的装备。请先到研究所预订。"
    } else if greeting {
        if b(view, "/missionContact") {
            "暗号对上了。这是委托人要的情报，你现在可以回去交差。"
        } else {
            s(meta, "/greeting")
        }
    } else {
        ""
    };
    if !message.is_empty() {
        body(f, common, message);
        f.texts.last_mut().unwrap().color = [100, 255, 255, 255];
    }
    if opening_category || cancellation || confirmation || furniture_result || closing {
        // 0043AFDD submits the release iteration before returning to the shelf
        // or starting the next result poll. Keep it renderable with no actions.
        f.key = phase.into();
        f.submission = Some(match phase {
            ITEM_SHOP_CANCELLATION_FRONT => 1,
            ITEM_SHOP_CONFIRMATION_FRONT => 2,
            ITEM_SHOP_RESULT_CLOSE_FRONT => 3,
            FURNITURE_RESULT_FRONT => 4,
            _ => 5,
        });
        f.hold_while_loading = true;
        for control in &mut f.controls {
            control.enabled = false;
        }
        if furniture_result {
            // 0043BF80 leaves the shop backdrop after its last flip. The parent
            // overlays the result text and HUD before it polls the categories again.
            f.sprites.retain(|sprite| sprite.id == "native-layer-0");
        } else if !opening_category && !closing {
            strip_face(f, "native-yes", &common["yes"], if confirmation { 2 } else { 0 });
            strip_face(f, "native-no", &common["no"], if cancellation { 2 } else { 0 });
        }
    } else if !result && let Some(entry) = entry.filter(|_| selection >= 0) {
        confirm(f, common, state, ui, selection, !b(entry, "/available"));
        f.controls.last_mut().unwrap().action =
            change(state, "phase", json!(ITEM_SHOP_CANCELLATION_FRONT));
    }
    // 0043BD8F and 0043BDB3 handle shop exit only in the outer shelf loop.
    if !result && selection < 0 {
        back(f, &common["back"], ui, n(view, "/exitIndex"));
        let request_exit = |back_button| {
            let mut next = state.clone();
            start_item_shop_exit(&mut next, back_button);
            Action::Ui(UiAction::SetField { field: "_nativePanel".into(), value: next })
        };
        let target = f.controls.last_mut().unwrap();
        target.action = request_exit(true);
        target.keys.clear();
        control(f, "native-item-shop-escape", "", Rect::new(0, 0, 0, 0), request_exit(false), &["Escape:up"]);
        if exiting && b(state, "/exit/hideBack") {
            for sprite in f.sprites.iter_mut().filter(|sprite| sprite.id.starts_with("native-back-")) {
                sprite.x = -1000;
            }
        }
    }
    if sold_out_return || farewell || exiting {
        f.key = phase.into();
        f.submission = Some(match phase {
            ITEM_SHOP_SOLD_OUT_RETURN => 6,
            ITEM_SHOP_FAREWELL => 7,
            ITEM_SHOP_FAREWELL_EXIT => 8,
            _ => 9,
        });
        f.hold_while_loading = true;
        for control in &mut f.controls {
            control.enabled = false;
        }
    }
    if phase == "result" {
        // A category release takes priority over the full-screen dismissal.
        // The back hit area relays the release without drawing the button.
        delay(f, state, 2001, browse(if empty_tab { -1 } else { tab }));
        control(
            f,
            "native-item-result-continue",
            "继续",
            Rect::new(0, 0, 640, 480),
            close_result(false),
            &[],
        );
        f.controls.last_mut().unwrap().z -= 1;
        let mut next = state.clone();
        next["exitResult"] = json!({ "tab": tab, "selection": selection, "error": error_message(ui) });
        next["selection"] = json!(-1);
        start_item_shop_exit(&mut next, true);
        control(
            f, "native-item-result-exit", "离开", rect(&common["back"][0]),
            Action::Ui(UiAction::SetField { field: "_nativePanel".into(), value: next }), &[],
        );
    }
}
fn equipment(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
    common: &Value,
    meta: &Value,
    view: &Value,
    state: &Value,
) {
    base(f, meta, state);
    text(
        f,
        "native-equipment-money",
        n(snapshot, "/stats/money").to_string(),
        Rect::new(83, 17, 150, 20),
        [255; 4],
    );
    let mode = s(view, "/mode");
    let selection = selected(state);
    let over = hovered(snapshot, ui);
    let phase = s(state, "/phase");
    let outcome = s(view, "/outcome");
    let declining = matches!(phase, PURCHASE_CANCELLATION_FRONT | RESEARCH_CANCELLATION_FRONT);
    let confirmed = matches!(phase, PURCHASE_CONFIRMATION_FRONT | RESEARCH_CONFIRMATION_FRONT);
    let cancelled = declining || phase == "cancelled";
    let waiting = cancelled || !outcome.is_empty();
    let exit = equipment_exit(ui);
    let requested = s(exit, "/scope") == s(state, "/scope");
    let closing = requested || waiting && !declining && !confirmed
        && state["elapsed"].as_u64().unwrap_or(0) >= 10000;
    // 0043D4EE and 0043DE65 submit the completed iteration before leaving the screen.
    let submission = if closing { Some((EQUIPMENT_EXIT_FRONT, 2)) }
        else if declining || confirmed || phase == RESEARCH_SELECTION_FRONT { Some((phase, 1)) }
        else { None };
    if let Some((key, serial)) = submission {
        f.key = key.into();
        f.submission = Some(serial);
    }
    f.sampled_mouse_release = true;
    if mode.is_empty() {
        let choice = exit["modeOption"].as_u64().filter(|_| requested);
        for (i, v) in a(meta, "/modes").iter().enumerate() {
            let id = format!("native-equipment-mode-{i}");
            if let Some(choice) = choice {
                strip_face(f, &id, v, if choice == i as u64 { 2 } else { 0 });
                continue;
            }
            strip(
                f,
                &id,
                v,
                Action::Ui(UiAction::SetField {
                    field: "_equipmentExit".into(),
                    value: json!({"scope":state["scope"],"modeOption":i}),
                }),
                if i == 0 {
                    "购买装备"
                } else {
                    "研究装备"
                },
                ui,
                false,
            );
        }
        body(f, common, s(meta, "/messages/greeting"));
    } else if mode == "purchase" {
        // The release that advances the description can immediately draw these buttons.
        f.required_resources.extend(["yes", "no"].map(|id| s(&common[id], "/resource").to_owned()));
        let id = n(view, "/offeredId").max(0) as usize;
        f.palette_sections
            .push((s(&meta["animations"][id], "/resource").into(), 2, 141));
        moving(
            f,
            &format!("native-equipment-offer-{id}"),
            &meta["animations"][id],
            10,
            true,
            false,
        );
        let purchase_phase = exit["advance"].as_str().filter(|_| requested).unwrap_or(phase);
        if waiting {
            body(f, common, if cancelled {
                s(meta, "/messages/cancelled")
            } else {
                s(meta, &format!("/messages/{outcome}"))
            });
        } else if purchase_phase == "confirm" {
            body(f, common, s(meta, "/messages/purchase"));
            // The opening of confirmation can occur before these controls exist for input.
            for (id, key, label, action) in [
                ("native-yes", "yes", "购买装备", choose(0)),
                ("native-no", "no", "取消购买", change(state, "phase", json!(PURCHASE_CANCELLATION_FRONT))),
            ] {
                let bounds = strip_bounds(&common[key]);
                let hovered = contains(bounds, ui.pointer, HitMode::MouseHover, true);
                let frame = if ui.pressed.as_deref() == Some(id) || hovered && ui.runtime.mouse_left_down {
                    2
                } else { u32::from(hovered || ui.hover.as_deref() == Some(id)) };
                strip_face(f, id, &common[key], frame);
                control(f, id, label, bounds, action, &[]);
            }
        } else {
            body(
                f,
                common,
                if purchase_phase == "intro" {
                    if b(view, "/forcePurchase") {
                        "欢迎来到装备研究所。你可以在这里投资研发装备，完成后到道具店领取。"
                    } else {
                        "感谢再次光临。研究所有一件新装备可以研发，请先查看介绍和费用。"
                    }
                } else {
                    s(view, "/offered/description")
                },
            );
            control(
                f,
                "native-equipment-description",
                "继续",
                Rect::new(0, 0, 640, 480),
                change(state, "phase", json!(next_purchase_phase(purchase_phase).unwrap_or("confirm"))),
                &[],
            );
        }
    } else {
        // The accepted upgrade draws with this palette on its first submission.
        let result = &meta["resultAnimation"];
        f.required_resources.push(s(result, "/resource").into());
        layer(
            f,
            "native-research-background",
            &meta["researchBackground"],
            0,
        );
        f.palette_sections
            .push((s(meta, "/research/resource").into(), 2, 161));
        moving(
            f,
            "native-research-machine",
            &meta["research"],
            10,
            true,
            false,
        );
        let selecting = phase == RESEARCH_SELECTION_FRONT;
        if outcome.is_empty() && !cancelled && (selection < 0 || selecting) {
            let mut release = state.clone();
            release["phase"] = json!(RESEARCH_SELECTION_FRONT);
            for (i, entry) in a(view, "/entries").iter().take(8).enumerate() {
                let mut v = meta["slots"][i].clone();
                let description = rect(&v);
                let resource = c.resolve(s(entry, "/resource"));
                let media = c.media(&resource);
                v["resource"] = json!(resource);
                v["width"] = media["width"].clone();
                v["height"] = media["height"].clone();
                v["frameHeight"] = json!(n(&media, "/height") / 3);
                let index = n(entry, "/index");
                let id = format!("native-research-{index}");
                if selecting {
                    // 0043D03D draws the shelf once before setting the selection.
                    strip_face(f, &id, &v, if selection == index { 2 } else { 0 });
                } else {
                    // 0043D07F polls a 51×51 description region separately
                    // from the smaller 0045A090 bitmap button.
                    control(
                        f,
                        &format!("{id}-description"),
                        s(entry, "/name"),
                        description,
                        Action::Noop,
                        &[],
                    );
                    let description = f.controls.last_mut().unwrap();
                    description.enabled = false;
                    description.hover_when_disabled = true;
                    hover(f, snapshot, index);
                    strip(
                        f,
                        &id,
                        &v,
                        change(&release, "selection", entry["index"].clone()),
                        s(entry, "/name"),
                        ui,
                        b(entry, "/disabled"),
                    );
                    hover(f, snapshot, index);
                }
            }
        }
        let entry = a(view, "/entries")
            .iter()
            .find(|e| n(e, "/index") == if selection >= 0 { selection } else { over });
        let description = entry.map(|entry| {
            let index = n(entry, "/index") as usize;
            if n(&view["known"][index], "/level") >= 4 {
                return s(meta, "/messages/maximumLevel").to_owned();
            }
            format!(
                "{}{}{}{}{}",
                s(meta, "/messages/researchItem"),
                s(entry, "/name"),
                s(meta, "/messages/itemSeparator"),
                s(meta, "/messages/researchPrice"),
                n(entry, "/researchPrice")
            )
        });
        body(
            f,
            common,
            if cancelled {
                s(meta, "/messages/cancelled")
            } else if !outcome.is_empty() {
                s(meta, &format!("/messages/{outcome}"))
            } else if selection >= 0 {
                s(meta, "/messages/confirmResearch")
            } else if let Some(description) = &description {
                description
            } else {
                s(meta, "/messages/research")
            },
        );
        if waiting {
            if outcome == "upgraded" {
                // The success branch restores the palette saved before research.
                f.palette_sections.push((s(result, "/resource").into(), 2, 161));
                if !confirmed {
                    moving(f, RESEARCH_RESULT, result, 11, true, false);
                }
            }
        } else if let Some(entry) = entry.filter(|_| selection >= 0) {
            confirm(f, common, state, ui, selection, b(entry, "/disabled"));
            // 0043dd46 enters a farewell wait; declining research does not
            // return to item selection.
            f.controls.last_mut().unwrap().action =
                change(state, "phase", json!(RESEARCH_CANCELLATION_FRONT));
        }
    }
    if declining || confirmed {
        // Both purchase and research draw the controls before settling the choice.
        strip_face(f, "native-yes", &common["yes"], if declining { 0 } else { 2 });
        strip_face(f, "native-no", &common["no"], if declining { 2 } else { 0 });
    }
    if waiting {
        control(
            f,
            if cancelled { "native-equipment-cancelled" } else { "native-equipment-continue" },
            if cancelled { "离开装备商店" } else { "继续" },
            Rect::new(0, 0, 640, 480),
            request_equipment_exit(state, "pointer"),
            &["Enter"],
        );
    }
    if let Some(index) = view["exitIndex"]
        .as_i64()
        .or_else(|| view["continueIndex"].as_i64())
    {
        back(f, &common["back"], ui, index as i32);
        // The mode selector checks Escape down at 0043d440; the purchase
        // and research loop checks its release at 0043de16.
        let back = f.controls.last_mut().unwrap();
        back.action = request_equipment_exit(state, "back");
        if mode.is_empty() {
            back.keys = vec!["Escape".into()];
        }
        if closing && requested && b(exit, "/backButton") {
            // The animated Back button returns before blitting on release.
            for sprite in f.sprites.iter_mut().filter(|sprite| sprite.id.starts_with("native-back-")) {
                sprite.x = -1000;
            }
        }
    }
}
fn career(
    f: &mut SceneFrame,
    _c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
    common: &Value,
    meta: &Value,
    view: &Value,
    state: &Value,
) {
    f.sampled_mouse_release = true;
    layer(f, "native-career-background", &meta["background"], 0);
    retain_back(f, &meta["exit"]);
    f.palette = Some(s(meta, "/background/resource").into());
    hud(f, snapshot, "career", None);
    sound(f, "native-music", s(meta, "/music"), true, 0);
    let selection = selected(state);
    let over = hovered(snapshot, ui);
    let sex = usize::from(s(snapshot, "/player/sex") == "female");
    let visit_message = match n(view, "/visits") {
        0 => "/messages/firstVisit",
        1 => "/messages/secondVisit",
        _ => "/messages/laterVisit",
    };
    f.palette_sections.push((
        s(&meta["entries"][0]["actors"][sex], "/resource").into(),
        2,
        141,
    ));
    f.palette_sections
        .push(("install/public/button/yes_a.flc".into(), 163, 200));
    let entries: Vec<_> = a(view, "/careers")
        .iter()
        .filter(|e| n(e, "/id") != n(snapshot, "/life/profession"))
        .collect();
    // The native constructor loads every list label and both arrow states.
    // Keep them resident before accepting input: loading a newly visible row
    // or pressed arrow would otherwise cancel the active pointer capture.
    let mut scroll_resources: Vec<String> = entries
        .iter()
        .map(|entry| {
            s(
                &meta["entries"][n(entry, "/index") as usize]["label"],
                "/resource",
            )
            .to_owned()
        })
        .chain(
            a(meta, "/scroll/parts")
                .iter()
                .map(|part| s(part, "/resource").to_owned()),
        )
        .filter(|resource| !resource.is_empty())
        .collect();
    scroll_resources.sort();
    scroll_resources.dedup();
    f.required_resources.extend(scroll_resources);
    if s(state, "/phase") == "transition" && selection >= 0 {
        f.sprites.clear();
        f.texts.clear();
        f.palette_sections.clear();
        f.palette = Some(s(meta, "/transitionIn/resource").into());
        moving(
            f,
            "native-career-transition-in",
            &meta["transitionIn"],
            0,
            true,
            true,
        );
        let mut actor = meta["entries"][selection as usize]["actors"][sex].clone();
        actor["x"] = json!(260);
        actor["y"] = json!(n(state, "/actorY"));
        moving(f, "native-career-transition-actor", &actor, 1, true, false);
        moving(
            f,
            "native-career-transition-out",
            &meta["transitionOut"],
            2,
            true,
            true,
        );
        if ui
            .runtime
            .animations
            .get("native-career-transition-in")
            .is_some_and(|clock| clock.frame + 1 >= n(&meta["transitionIn"], "/frameCount") as u32)
        {
            f.requests.push(SceneRequest::AfterDelay {
                elapsed_ms: 0,
                delay_ms: 0,
                action: choose(selection),
            });
        }
        back(f, &meta["exit"], ui, selection);
        return;
    }
    if s(state, "/phase") == "intro" {
        let mut intro = meta["intro"].clone();
        // The introduction uses palette index 1 as its color key.
        intro["transparent"] = json!(1);
        moving(f, "native-career-intro", &intro, 10, true, true);
        if ui.runtime.animations.get("native-career-intro").is_some_and(|clock| {
            clock.frame + 1 >= n(&meta["intro"], "/frameCount") as u32
        }) {
            layer(f, "native-career-detail", &meta["defaultDetail"], 11);
            body(f, common, s(meta, "/messages/greeting"));
        }
        control(
            f,
            "native-career-enter",
            "继续",
            Rect::new(0, 0, 640, 480),
            change(state, "phase", json!("menu")),
            &["Enter"],
        );
        // 0042e895 polls for a held left button in addition to the release check.
        let ctl = f.controls.last_mut().unwrap();
        ctl.on_press = Some(ctl.action.clone());
        ctl.native_held = true;
        return;
    }
    let start = n(state, "/scroll")
        .max(0)
        .min((entries.len() as i32 - 10).max(0)) as usize;
    for (row, entry) in entries.iter().skip(start).take(10).enumerate() {
        let index = n(entry, "/index");
        let mut v = meta["entries"][index as usize]["label"].clone();
        v["x"] = meta["rows"][row]["x"].clone();
        v["y"] = meta["rows"][row]["y"].clone();
        let i = image(f, &format!("native-career-label-{index}"), &v, 20).unwrap();
        let sp = &mut f.sprites[i];
        sp.frame_count = Some(3);
        sp.height = Some(n(&v, "/height") as u32 / 3);
        sp.frame = if over == index || selection == index {
            1
        } else if b(entry, "/disabled") {
            2
        } else {
            0
        };
        control(
            f,
            &format!("native-career-{index}"),
            s(entry, "/name"),
            rect(&meta["rows"][row]),
            change(state, "selection", json!(index)),
            &[],
        );
        hover(f, snapshot, index);
        if n(entry, "/level") == 5 {
            let mut star = meta["marker"].clone();
            star["x"] = v["x"].clone();
            star["y"] = v["y"].clone();
            let i = image(f, &format!("native-career-star-{index}"), &star, 22).unwrap();
            f.sprites[i].frame_count = Some(2);
            f.sprites[i].height = Some(17);
        }
    }
    let scroll = &meta["scroll"];
    let parts = a(scroll, "/parts");
    let x = n(scroll, "/x");
    let y = n(scroll, "/y");
    let track_height = n(&parts[4], "/height").max(1);
    let scroll_step = (track_height / entries.len().max(1) as i32).max(1);
    for (id, part, top, delta) in [
        ("up", 0, y, -1),
        (
            "down",
            2,
            y + n(&parts[0], "/height") + n(&parts[4], "/height"),
            1,
        ),
    ] {
        let mut v = parts[part
            + usize::from(ui.pressed.as_deref() == Some(&format!("native-career-scroll-{id}")))]
        .clone();
        v["x"] = json!(x);
        v["y"] = json!(top);
        layer(f, &format!("native-career-scroll-{id}"), &v, 25);
        let next = (start as i32 + delta).clamp(0, (entries.len() as i32 - 10).max(0));
        let mut next_state = state.clone();
        next_state["scrollPercent"] = json!(next * scroll_step);
        control(
            f,
            &format!("native-career-scroll-{id}"),
            if delta < 0 {
                "上一项职业"
            } else {
                "下一项职业"
            },
            rect(&v),
            change(&next_state, "scroll", json!(next)),
            &[if delta < 0 { "ArrowUp" } else { "ArrowDown" }],
        );
    }
    let mut track = parts[4].clone();
    track["x"] = json!(x);
    track["y"] = json!(y + n(&parts[0], "/height"));
    layer(f, "native-career-track", &track, 24);
    control(
        f,
        "native-career-scroll-track",
        "滚动职业列表",
        Rect::new(
            x,
            n(&track, "/y"),
            n(&parts[0], "/width") as u32,
            track_height as u32,
        ),
        change(state, "scroll", json!(start)),
        &[],
    );
    f.controls.last_mut().unwrap().native_scroll = Some(crate::scene::NativeScroll {
        item_count: entries.len() as u32,
        visible_items: 10,
        top_button_height: n(&parts[0], "/height") as u32,
        pixel_step: None,
    });
    let range = (n(&parts[4], "/height") - n(&parts[5], "/height")).max(0);
    let percent = state["scrollPercent"]
        .as_i64()
        .map(|v| v.clamp(0, 100) as i32)
        .unwrap_or(start as i32 * scroll_step);
    let mut thumb = parts[5].clone();
    thumb["x"] = json!(x);
    thumb["y"] = json!(n(&track, "/y") + (percent * track_height / 100).min(range));
    layer(f, "native-career-thumb", &thumb, 26);
    if let Some(entry) = entries.iter().find(|e| n(e, "/index") == selection) {
        let e = &meta["entries"][selection as usize];
        layer(f, "native-career-detail", &e["detail"], 5);
        moving(
            f,
            &format!("native-career-actor-{selection}"),
            &e["actors"][sex],
            6,
            true,
            false,
        );
        let mut y = if selection == 21 || selection == 22 {
            168
        } else {
            173
        };
        let step = if selection == 21 || selection == 22 {
            21
        } else {
            25
        };
        for key in [
            "intelligence",
            "morality",
            "charm",
            "stamina",
            "money",
            "baseSalary",
        ] {
            let value = n(entry, &format!("/{key}"));
            if value != 0 {
                number(
                    f,
                    &format!("native-career-requirement-{key}"),
                    value,
                    448,
                    y,
                    [255, 255, 0, 255],
                );
                y += step;
            }
        }
        text(
            f,
            "native-career-effect",
            s(e, "/description"),
            Rect::new(310, 276, 220, 30),
            [0, 0, 0, 255],
        );
        let accepted = s(state, "/phase") == "accepted";
        let message = if accepted {
            "已选定这份职业。你可以观看变身，也可以离开并完成转职。"
        } else if b(entry, "/eligible") {
            s(meta, "/messages/confirm")
        } else if s(entry, "/ineligibility") == "mastered" || n(entry, "/level") == 5 {
            s(meta, "/messages/current")
        } else if s(entry, "/ineligibility") == "education" {
            s(meta, "/messages/degree")
        } else {
            s(meta, "/messages/insufficient")
        };
        body(f, common, message);
        if accepted {
            strip(
                f,
                "native-career-accepted",
                &common["yes"],
                change(state, "phase", json!("transition")),
                "观看变身",
                ui,
                false,
            );
            f.controls.last_mut().unwrap().keys = vec!["Enter".into()];
            back(f, &meta["exit"], ui, selection);
            f.controls.last_mut().unwrap().keys.clear();
        } else if b(entry, "/eligible") {
            strip(
                f,
                "native-yes",
                &common["yes"],
                change(state, "phase", json!("accepted")),
                "确定职业",
                ui,
                false,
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
    } else {
        layer(f, "native-career-detail", &meta["defaultDetail"], 5);
        body(f, common, s(meta, visit_message));
    }
    if s(state, "/phase") == "accepted" {
        for control in &mut f.controls {
            if !matches!(control.id.as_str(), "native-career-accepted" | "native-back") {
                control.enabled = false;
            }
        }
        // The Escape branch at 0042f128 only exits in stages 0 and 2.
        return;
    }
    back(f, &meta["exit"], ui, n(view, "/exitIndex"));
    // Career's separate loop uses key down (0042e400), unlike storefronts.
    let exit = f.controls.last_mut().unwrap();
    exit.keys = vec!["Escape".into()];
    if n(snapshot, "/life/profession") == -1 {
        exit.label = if b(view, "/enteringAdulthood") { "接受推荐职业" } else { "暂不择业" }.into();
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
                if kind == "itemShop" {
                    let pointer = by_id(&f, "native-back");
                    let keyboard = by_id(&f, "native-item-shop-escape");
                    assert!(pointer.keys.is_empty());
                    assert_eq!(keyboard.keys, ["Escape:up"]);
                    for (request, visible) in [(pointer, false), (keyboard, true)] {
                        let mut leaving = ui.clone();
                        field(&mut leaving, &request.action);
                        let front = render(&c, &snapshot, &leaving);
                        assert_eq!(front.key, ITEM_SHOP_EXIT_FRONT);
                        let shown = front.sprites.iter().find(|sprite| sprite.id.starts_with("native-back-") && sprite.x >= 0);
                        assert_eq!(shown.is_some(), visible);
                        if let Some(sprite) = shown {
                            assert_eq!(sprite.id, format!("native-back-{}", usize::from(hovered)));
                            assert_eq!(leaving.runtime.animations[&sprite.id].frame, frame);
                        }
                        assert_eq!(take_native_panel_exit(&snapshot, &mut leaving), None);
                        finish_native_panel_submission(&front, &snapshot, &mut leaving);
                        assert_eq!(take_native_panel_exit(&snapshot, &mut leaving), Some(24));
                    }
                    continue;
                }
                let leave = if kind == "equipmentWorkshop" {
                    request_equipment_exit(&panel(&snapshot, &ui), "back")
                } else if kind == "statShop" {
                    request_stat_shop_exit(&snapshot, true)
                } else {
                    choose(24)
                };
                assert_eq!(by_id(&f, "native-back").action, leave);
                assert_eq!(by_id(&f, "native-back").keys,
                    [if ["career", "equipmentWorkshop"].contains(&kind) { "Escape" } else { "Escape:up" }]);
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
        ui.runtime.stat_shop_release = Some("native-stat-7".into());
        let shelf_release = render(&c, &snapshot, &ui);
        assert!(shelf_release.sprites.iter().any(|v| v.id == "native-stat-7" && v.frame == 2));
        assert!(!shelf_release.controls.iter().any(|v| v.id == "native-yes"));
        field(&mut ui, &by_id(&f, "native-stat-7").action);
        let confirmation_release = render(&c, &snapshot, &ui);
        assert_eq!(by_id(&confirmation_release, "native-yes").action, choose(7));
        assert!(confirmation_release.sprites.iter().any(|v| v.id == "native-stat-7" && v.frame == 2));
        ui.runtime.stat_shop_release = None;
        ui.hover = Some("native-stat-7".into());
        let f = render(&c, &snapshot, &ui);
        assert!(f.sprites.iter().any(|v| v.id == "native-stat-7" && v.frame == 1));
        assert!(
            f.sprites
                .iter()
                .any(|v| v.id == "native-stat-2" && v.frame == 2)
        );
        field(&mut ui, &by_id(&f, "native-no").action);
        let cancellation = render(&c, &snapshot, &ui);
        finish_native_panel_submission(&cancellation, &snapshot, &mut ui);
        let f = render(&c, &snapshot, &ui);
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
            render(&c, &snapshot, ui).texts.into_iter().find(|text| text.id == "native-text").unwrap().text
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
            assert_eq!(text(&ui), description);
            if elapsed < 4000 {
                assert_eq!(front.key, STAT_SHOP_GREETING_FRONT);
                assert_eq!(front.texts.last().unwrap().text, greeting);
                finish_native_panel_submission(&front, &snapshot, &mut ui);
                assert_eq!(text(&ui), greeting);
            } else {
                assert_ne!(front.key, STAT_SHOP_GREETING_FRONT);
            }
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
        for i in 0..35 {
            let front = render(&c, &snapshot, &ui);
            assert_eq!(front.key, STAT_SHOP_GROWTH_FRONT);
            assert!(front.controls.is_empty());
            let value = |id| front.texts.iter().find(|text| text.id == id).unwrap().text.as_str();
            let digits: Vec<_> = front.sprites.iter().filter(|s| s.id.starts_with("native-stat-growth-digit-"))
                .map(|s| (s.x, s.y)).collect();
            let effect = front.sprites.iter().find(|s| s.id == "native-stat-growth-effect");
            assert_eq!(effect.map(|s| s.frame), (i <= 10).then_some(i as u32));
            assert_eq!(value("native-money"), "10000");
            assert_eq!(value("native-charm"), match i { 0..=20 => "100", 21..=32 => "140", _ => "145" });
            match i {
                10 => assert_eq!(digits, [(356, 230), (386, 230), (356, 214)]),
                21 => assert_eq!(digits, [(386, 230), (356, 46)]),
                22 => assert_eq!(digits, [(380, 214)]),
                33 | 34 => assert!(digits.is_empty()),
                _ => {}
            }
            assert_eq!(completed_stat_shop_growth(&ui), None);
            finish_native_panel_submission(&front, &snapshot, &mut ui);
            assert_eq!(completed_stat_shop_growth(&ui), (i == 34).then_some(0));
            if i == 0 {
                update(&c, &snapshot, &mut ui, 114);
                let held = render(&c, &snapshot, &ui);
                assert!(held.sprites.iter().any(|s| s.id == "native-stat-growth-effect" && s.frame == 0));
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
        let payment = render(&c, &paid, &ui);
        assert_eq!(payment.key, STAT_SHOP_PAYMENT_FRONT);
        assert!(payment.controls.is_empty() && payment.sprites.iter().all(|s| s.id.starts_with("native-layer-")));
        assert!(payment.texts.iter().any(|text| text.id == "native-money" && text.text == "7800"));
        finish_native_panel_submission(&payment, &paid, &mut ui);
        assert!(render(&c, &paid, &ui).controls.iter().any(|control| control.id == "native-stat-0"));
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

        for i in 0..44 {
            let frame = render(&c, &paid, &ui);
            assert_eq!(frame.key, FURNITURE_GROWTH_FRONT);
            assert_eq!(n(&ui.profile, "/_nativePanel/elapsed"), 0);
            let intelligence = frame.texts.iter().find(|text| text.id == "native-intelligence").unwrap();
            assert_eq!(intelligence.text, match i { 0..=28 => "100", 29..=41 => "120", _ => "125" });
            let digits: Vec<_> = frame.sprites.iter()
                .filter(|sprite| sprite.id.starts_with("native-stat-growth-digit-"))
                .map(|sprite| {
                    assert!(sprite.index_map.contains(&[254, 1]));
                    (sprite.x, sprite.y)
                })
                .collect();
            let effect = frame.sprites.iter().find(|sprite| sprite.id == "native-stat-growth-effect");
            assert_eq!(effect.map(|sprite| (sprite.x, sprite.y, sprite.frame)),
                (i <= 17).then_some((77, 160, i as u32)));
            match i {
                0 => assert_eq!(digits, [(77, 230), (107, 230)]),
                17 => assert_eq!(digits, [(77, 230), (107, 230), (77, 214)]),
                29 => assert_eq!(digits, [(107, 230), (77, 24)]),
                30 => assert_eq!(digits, [(101, 214)]),
                42 | 43 => assert!(digits.is_empty()),
                _ => {}
            }
            finish_native_panel_submission(&frame, &paid, &mut ui);
            if i == 0 {
                update(&c, &paid, &mut ui, 114);
                let held = render(&c, &paid, &ui);
                assert!(held.sprites.iter().any(|sprite| sprite.id == "native-stat-growth-effect" && sprite.frame == 0));
                finish_native_panel_submission(&held, &paid, &mut ui);
            }
            if i < 43 {
                update(&c, &paid, &mut ui, if i == 0 { 1 } else { 115 });
            }
        }
        assert_eq!(n(&ui.profile, "/_nativePanel/elapsed"), 0);
        let first_result = render(&c, &paid, &ui);
        assert_eq!(first_result.key, FURNITURE_RESULT_FRONT);
        assert!(first_result.sprites.iter().all(|sprite| sprite.id == "native-layer-0"));
        assert!(first_result.texts.iter().any(|text| text.id == "native-text"));
        assert!(first_result.controls.iter().all(|control| !control.enabled));
        finish_native_panel_submission(&first_result, &paid, &mut ui);
        let result = render(&c, &paid, &ui);
        by_id(&result, "native-item-result-continue");
        assert_eq!(first_result.texts, result.texts);
        assert!(result.sprites.iter().any(|sprite| sprite.id == "native-layer-1"));
        assert!(result.requests.iter().any(|request|
            matches!(request, SceneRequest::AfterDelay { elapsed_ms: 0, delay_ms: 2001, .. })));

        let effect = render(&c, &paid, &skip);
        let escape = by_id(&effect, "native-furniture-growth-skip");
        assert_eq!(escape.keys, ["Escape:up"]);
        field(&mut skip, &escape.action);
        update(&c, &paid, &mut skip, 1);
        let clear = render(&c, &paid, &skip);
        assert!(clear.sprites.iter().all(|sprite| sprite.id == "native-layer-0"));
        assert!(clear.texts.iter().any(|text| text.id == "native-intelligence" && text.text == "125"));
        finish_native_panel_submission(&clear, &paid, &mut skip);
        let first_result = render(&c, &paid, &skip);
        assert_eq!(first_result.key, FURNITURE_RESULT_FRONT);
        finish_native_panel_submission(&first_result, &paid, &mut skip);
        by_id(&render(&c, &paid, &skip), "native-item-result-continue");
    }

    #[test]
    fn capped_stat_shop_third_payment_submits_buttons_then_waits_without_shelf() {
        let c = content();
        let mut snapshot = snapshot("statShop");
        let offers: Vec<_> = c.rules["statShops"]["young"][0].as_array().unwrap()
            .iter().take(2).enumerate().map(|(index, item)| json!({
                "index":index,"group":0,"resource":item["resource"],"name":item["name"],
                "price":item["price"],"amount":item["amount"]
            })).collect();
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
        let front = render(&c, &paid, &ui);
        assert_eq!(front.key, STAT_SHOP_DIRECT_PAYMENT_FRONT);
        for (id, crop) in [("native-stat-0", 0), ("native-stat-1", 2), ("native-yes", 2), ("native-no", 0)] {
            assert!(front.sprites.iter().any(|sprite| sprite.id == id && sprite.frame == crop));
        }
        assert!(front.texts.iter().all(|text| text.id != "native-text"));
        assert!(front.controls.is_empty());
        finish_native_panel_submission(&front, &paid, &mut ui);
        update(&c, &paid, &mut ui, 1999);
        let wait = render(&c, &paid, &ui);
        assert_ne!(wait.key, STAT_SHOP_EXIT_FRONT);
        assert_eq!(wait.controls.len(), 1);
        assert!(wait.sprites.iter().all(|sprite| !sprite.id.starts_with("native-stat-")));
        assert_eq!(wait.texts.iter().find(|text| text.id == "native-text").unwrap().text,
            s(c.native_ui(), "/statShop/messages/completed"));
        update(&c, &paid, &mut ui, 1);
        let last = render(&c, &paid, &ui);
        assert_eq!(last.key, STAT_SHOP_EXIT_FRONT);
        assert_eq!(take_native_panel_exit(&paid, &mut ui), None);
        finish_native_panel_submission(&last, &paid, &mut ui);
        assert_eq!(take_native_panel_exit(&paid, &mut ui), Some(2));
        assert_eq!(take_native_panel_exit(&paid, &mut ui), None);
    }
    #[test]
    fn stat_shop_cancel_and_rejection_submit_controls_before_restoring_the_shelf() {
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
                    assert!(accept_stat_shop_rejection(&snapshot, &mut ui));
                } else {
                    field(&mut ui, &by_id(&confirm, "native-no").action);
                }
                let first = render(&c, &snapshot, &ui);
                let frame = |scene: &SceneFrame, id| {
                    scene.sprites.iter().find(|sprite| sprite.id == id).map(|sprite| sprite.frame)
                };
                assert_eq!(frame(&first, "native-yes"), Some(if rejection { 2 } else { 0 }));
                assert_eq!(frame(&first, "native-no"), Some(if rejection { 0 } else { 2 }));
                assert_eq!(frame(&first, "native-stat-1"), Some(2));
                let first_text = if rejection { s(messages, "/insufficient") } else { "" };
                assert_eq!(first.texts.last().unwrap().text, first_text);
                finish_native_panel_submission(&first, &snapshot, &mut ui);
                retain_stat_shop_description(&snapshot, &mut ui);
                let next = render(&c, &snapshot, &ui);
                assert_eq!(n(&ui.profile["_nativePanel"], "/elapsed"), elapsed);
                assert_eq!(frame(&next, "native-yes"), None);
                assert_eq!(frame(&next, "native-no"), None);
                assert_eq!(frame(&next, "native-stat-1"), Some(0));
                assert_eq!(next.texts.last().unwrap().text, if elapsed < 4000 { s(messages, "/greeting") } else { first_text });
                assert!(next.texts.iter().any(|text| text.id == "native-text" && text.text == first_text));
            }
        }
    }
    #[test]
    fn stat_shop_escape_during_selection_flips_confirmation_before_leaving() {
        let c = content();
        let mut snapshot = snapshot("statShop");
        let item = &c.rules["statShops"]["young"][0][0];
        snapshot["nativeView"]["offers"] = json!([{
            "index":0,"resource":item["resource"],"name":item["name"],"price":item["price"]
        }]);
        snapshot["nativeView"]["exitIndex"] = json!(1);
        let mut ui = view_ui(&snapshot);
        let shelf = render(&c, &snapshot, &ui);
        field(&mut ui, &request_stat_shop_exit(&snapshot, false));
        field(&mut ui, &by_id(&shelf, "native-stat-0").action);
        ui.runtime.stat_shop_release = Some("native-stat-0".into());
        let final_frame = render(&c, &snapshot, &ui);
        assert_eq!(final_frame.key, STAT_SHOP_EXIT_FRONT);
        assert_eq!(by_id(&final_frame, "native-yes").action, choose(0));
        assert!(final_frame.sprites.iter().any(|sprite| sprite.id == "native-stat-0" && sprite.frame == 2));
        assert!(final_frame.sprites.iter().any(|sprite| sprite.id == "native-back-0" && sprite.x >= 0));
        assert_eq!(take_native_panel_exit(&snapshot, &mut ui), None);
        finish_native_panel_submission(&final_frame, &snapshot, &mut ui);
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
        assert!(f.sprites.iter().all(|sprite| !sprite.id.starts_with("native-category-")));
        let mut timed = ui.clone();
        update(&c, &snapshot, &mut timed, 11999);
        assert!(render(&c, &snapshot, &timed).sprites.iter()
            .all(|sprite| !sprite.id.starts_with("native-category-")));
        update(&c, &snapshot, &mut timed, 1);
        assert_eq!(render(&c, &snapshot, &timed).sprites.iter()
            .filter(|sprite| sprite.id.starts_with("native-category-")).count(), 4);
        field(&mut ui, &by_id(&f, "native-category-2").action);
        let first_shelf = render(&c, &snapshot, &ui);
        assert_eq!(first_shelf.key, ITEM_SHOP_OPEN_CATEGORY_FRONT);
        assert!(first_shelf.sprites.iter().any(|sprite| sprite.id == "native-category-2" && sprite.frame == 2));
        assert!(first_shelf.sprites.iter().any(|sprite| sprite.id == "native-item-5"));
        finish_native_panel_submission(&first_shelf, &snapshot, &mut ui);
        let f = render(&c, &snapshot, &ui);
        assert!(f.texts.iter().all(|text| text.id != "native-text"));
        for (id, x) in [(5, 9), (6, 220), (7, 431)] {
            let offer = by_id(&f, &format!("native-item-{id}"));
            assert_eq!(offer.bounds, Rect::new(x, 44, 177, 194));
            assert!(offer.native_held);
            assert_eq!(offer.on_press.as_ref(), Some(&offer.action));
            let sprite = f.sprites.iter().find(|sprite| sprite.id == offer.id).unwrap();
            assert_eq!((sprite.width, sprite.height), (None, None));
            assert_eq!(sprite.transparent, Transparency::Index(1));
        }
        field(&mut ui, &by_id(&f, "native-item-7").action);
        ui.profile["_nativeHover"] = json!({"scope":scope(&snapshot),"index":7});
        let f = render(&c, &snapshot, &ui);
        assert_eq!(by_id(&f, "native-yes").action, choose(7));
        assert!(f.controls.iter().all(|control| control.id != "native-back"));
        assert!(f.sprites.iter().all(|sprite| !sprite.id.starts_with("native-back-")));
        field(&mut ui, &by_id(&f, "native-no").action);
        let release = render(&c, &snapshot, &ui);
        assert_eq!(release.key, ITEM_SHOP_CANCELLATION_FRONT);
        assert_eq!(release.texts, f.texts);
        assert!(release.controls.iter().all(|control| !control.enabled));
        for (id, crop) in [("native-yes", 0), ("native-no", 2), ("native-item-7", 0)] {
            assert_eq!(release.sprites.iter().find(|sprite| sprite.id == id).unwrap().frame, crop);
        }
        finish_native_panel_submission(&release, &snapshot, &mut ui);
        assert_eq!(selected(&ui.profile["_nativePanel"]), -1);
        assert_eq!(n(&ui.profile, "/_nativePanel/tab"), 2);
        let shelf = render(&c, &snapshot, &ui);
        assert!(by_id(&shelf, "native-back").enabled);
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
            a(c.rules, "/itemShop/ordinaryYoung").iter().take(3).enumerate().map(|(index, item)| json!({
                "index": index, "category": 2, "catalogIndex": item["index"],
                "resource": item["resource"], "description": item["description"],
                "available": true, "purchased": false,
            })).collect::<Vec<_>>()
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
            ui.profile["_nativeHover"] = hit.map_or(Value::Null, |index| json!({
                "scope": scope(&snapshot), "index": index,
            }));
            super::super::clocks::update_animations(&c, &snapshot, &mut ui, now - clock);
            let frame = super::super::compose(&c, &snapshot, &ui);
            let item = frame.sprites.iter().find(|sprite| sprite.id == "native-item-0").unwrap();
            assert_eq!(item.frame, expected, "shelf frame at {now}ms");
            assert_eq!(ui.runtime.animations["native-item-0"].elapsed_ms, u64::from(now - last_advance));
            clock = now;
        }
    }
    #[test]
    fn native_item_results_share_the_original_deadline_and_prioritize_categories() {
        let evidence: Value = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/original-shop-result.json"
        )).unwrap();
        let c = content();
        for (error, message) in [("", "purchased"), ("持有金不足。", "insufficientMoney"),
            ("这类道具的携带数量已达八件。", "capacityReached")] {
            let mut snapshot = snapshot("itemShop");
            let item = &c.rules["itemShop"]["ordinaryYoung"][0];
            snapshot["nativeView"]["offers"] = json!([{"index":0,"category":2,
                "catalogIndex":item["index"],"resource":item["resource"],
                "description":item["description"],"available":true,"purchased":false}]);
            snapshot["nativeView"]["exitIndex"] = json!(1);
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
            let first = render(&c, &snapshot, &ui);
            assert_eq!(first.key, ITEM_SHOP_CONFIRMATION_FRONT);
            assert!(first.controls.iter().all(|control| !control.enabled));
            for (id, crop) in [("native-yes", 2), ("native-no", 0), ("native-item-0", 0)] {
                assert!(first.sprites.iter().any(|sprite| sprite.id == id && sprite.frame == crop));
            }
            update(&c, &snapshot, &mut ui, 17);
            assert_eq!(n(&ui.profile, "/_nativePanel/elapsed"), 0);
            finish_native_panel_submission(&first, &snapshot, &mut ui);
            let frame = render(&c, &snapshot, &ui);
            assert!(frame.texts.iter().any(|text|
                text.text == evidence["messages"][message]["text"].as_str().unwrap()));
            assert_eq!(first.texts, frame.texts);
            let resume = by_id(&frame, "native-item-result-continue");
            let category = by_id(&frame, "native-category-3");
            assert!(category.enabled && category.z > resume.z);
            assert!(frame.controls.iter().all(|control| control.id != "native-back"));
            assert!(frame.sprites.iter().all(|sprite| !sprite.id.starts_with("native-back-")));
            assert_eq!(resume.bounds, Rect::new(0, 0, 640, 480));
            assert!(resume.keys.is_empty());
            assert!(resume.on_press.is_none());
            assert!(frame.sprites.iter().all(|sprite| !["native-item-0", "native-yes", "native-no"].contains(&sprite.id.as_str())));
            assert_eq!(s(&ui.profile, "/_nativePanel/phase"), "result");
            assert_eq!(n(&ui.profile, "/_nativePanel/elapsed"), 0);

            let mut clicked = ui.clone();
            field(&mut clicked, &resume.action);
            // A field change consumes the host's error before composing this frame.
            clicked.profile["_nativeError"] = Value::Null;
            let last = render(&c, &snapshot, &clicked);
            assert_eq!(last.key, ITEM_SHOP_RESULT_CLOSE_FRONT);
            assert_eq!(last.texts, frame.texts);
            assert_eq!(last.sprites, frame.sprites);
            assert!(last.controls.iter().all(|control| !control.enabled));
            finish_native_panel_submission(&last, &snapshot, &mut clicked);
            assert_eq!(s(&clicked.profile, "/_nativePanel/phase"),
                if error.is_empty() { ITEM_SHOP_SOLD_OUT_RETURN } else { "menu" });
            assert_eq!(selected(&clicked.profile["_nativePanel"]), -1);
            assert_eq!(n(&clicked.profile, "/_nativePanel/tab"), if error.is_empty() { -1 } else { 2 });

            let mut leaving = ui.clone();
            let exit = by_id(&frame, "native-item-result-exit");
            assert_eq!(exit.bounds, Rect::new(519, 272, 62, 62));
            assert!(exit.enabled && exit.z > resume.z && exit.keys.is_empty());
            field(&mut leaving, &exit.action);
            leaving.profile["_nativeError"] = Value::Null;
            let mut exit_front = render(&c, &snapshot, &leaving);
            assert_eq!(exit_front.key, ITEM_SHOP_EXIT_FRONT);
            submit_item_shop_result_before_exit(&mut exit_front, &leaving);
            let [last] = &exit_front.prior_frames[..] else { panic!("expected one close frame") };
            assert_eq!(last.key, ITEM_SHOP_RESULT_CLOSE_FRONT);
            assert_eq!(last.texts, frame.texts);
            assert_eq!(take_native_panel_exit(&snapshot, &mut leaving), None);
            assert_eq!(exit_front.texts, frame.texts);
            assert_eq!(exit_front.palette_sections, frame.palette_sections);
            assert!(exit_front.controls.iter().all(|control| !control.enabled));
            assert!(exit_front.sprites.iter().filter(|sprite| sprite.id.starts_with("native-back-"))
                .all(|sprite| sprite.x == -1000));
            finish_native_panel_submission(&exit_front, &snapshot, &mut leaving);
            assert_eq!(take_native_panel_exit(&snapshot, &mut leaving), Some(1));
            assert_eq!(take_native_panel_exit(&snapshot, &mut leaving), None);

            update(&c, &snapshot, &mut ui, 2000);
            let mut restored: PresentationState = serde_json::from_value(serde_json::to_value(&ui).unwrap()).unwrap();
            let frame = render(&c, &snapshot, &restored);
            assert!(!frame.sprites.iter().any(|sprite| sprite.id == "native-item-0"));
            assert!(frame.requests.iter().any(|request| matches!(request,
                SceneRequest::AfterDelay { elapsed_ms: 2000, delay_ms: 2001, .. })));
            update(&c, &snapshot, &mut restored, 1);
            let frame = render(&c, &snapshot, &restored);
            let action = frame.requests.iter().find_map(|request| match request {
                SceneRequest::AfterDelay { elapsed_ms: 2001, delay_ms: 2001, action } => Some(action),
                _ => None,
            }).unwrap();
            field(&mut restored, action);
            assert_eq!(s(&restored.profile, "/_nativePanel/phase"),
                if error.is_empty() { ITEM_SHOP_SOLD_OUT_RETURN } else { "menu" });
            assert_eq!(selected(&restored.profile["_nativePanel"]), -1);
            assert_eq!(n(&restored.profile, "/_nativePanel/tab"), if error.is_empty() { -1 } else { 2 });
            assert_eq!(snapshot, before);
        }
    }
    #[test]
    fn item_shop_exits_after_both_farewell_frames_only_if_every_shelf_is_empty() {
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
            field(&mut ui, &by_id(&result, "native-item-result-continue").action);
            let close = render(&c, &snapshot, &ui);
            finish_native_panel_submission(&close, &snapshot, &mut ui);
            let returned = render(&c, &snapshot, &ui);
            assert_eq!(returned.key, ITEM_SHOP_SOLD_OUT_RETURN);
            assert_eq!(returned.texts, close.texts);
            assert!(returned.controls.iter().all(|control| !control.enabled));
            update(&c, &snapshot, &mut ui, 17);
            assert_eq!(render(&c, &snapshot, &ui).key, ITEM_SHOP_SOLD_OUT_RETURN);
            finish_native_panel_submission(&returned, &snapshot, &mut ui);
            update(&c, &snapshot, &mut ui, 17);
            if other_stock {
                assert_eq!(s(&ui.profile, "/_nativePanel/phase"), "menu");
                assert!(ui.profile["_nativePanel"]["soldOutResult"].is_null());
                assert_eq!(take_native_panel_exit(&snapshot, &mut ui), None);
                continue;
            }
            let farewell = render(&c, &snapshot, &ui);
            assert_eq!(farewell.key, ITEM_SHOP_FAREWELL);
            assert_ne!(farewell.texts, returned.texts);
            assert_eq!(farewell.sprites.iter().filter(|sprite| sprite.id.starts_with("native-category-")).count(), 4);
            finish_native_panel_submission(&farewell, &snapshot, &mut ui);
            assert_eq!(take_native_panel_exit(&snapshot, &mut ui), None);
            update(&c, &snapshot, &mut ui, 17);
            let last = render(&c, &snapshot, &ui);
            assert_eq!(last.key, ITEM_SHOP_FAREWELL_EXIT);
            assert_eq!(last.texts, farewell.texts);
            assert!(last.sprites.iter().all(|sprite| !sprite.id.starts_with("native-category-")));
            assert_eq!(take_native_panel_exit(&snapshot, &mut ui), None);
            finish_native_panel_submission(&last, &snapshot, &mut ui);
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
            ]);
            if has_remaining {
                snapshot["nativeView"]["offers"].as_array_mut().unwrap().push(json!(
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

            let first = render(&c, &snapshot, &ui);
            assert_eq!(first.texts.iter().any(|text| text.id == "native-text"), tab == 0);
            finish_native_panel_submission(&first, &snapshot, &mut ui);
            let frame = render(&c, &snapshot, &ui);
            let category = format!("native-category-{tab}");
            field(&mut ui, &by_id(&frame, &category).action);
            let last = render(&c, &snapshot, &ui);
            assert_eq!(last.key, ITEM_SHOP_RESULT_CLOSE_FRONT);
            assert!(last.sprites.iter().any(|sprite| sprite.id == category && sprite.frame == 2));
            finish_native_panel_submission(&last, &snapshot, &mut ui);
            assert_eq!(n(&ui.profile, "/_nativePanel/tab"), if has_remaining { tab } else { -1 });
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
        assert!(f.texts.iter().any(|text| text.id == "native-text" && text.text.contains("感谢再次光临")));
        snapshot["nativeView"]["forcePurchase"] = json!(true);
        let direct = render(&c, &snapshot, &ui);
        assert!(direct.texts.iter().any(|text| text.id == "native-text" && text.text.contains("欢迎来到装备研究所")));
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
        assert_eq!(f.key, RESEARCH_SELECTION_FRONT);
        assert_eq!(f.sprites.iter().find(|sprite| sprite.id == "native-research-7").unwrap().frame, 2);
        finish_native_panel_submission(&f, &snapshot, &mut ui);
        let f = render(&c, &snapshot, &ui);
        assert!(!f.sprites.iter().any(|sprite| sprite.id == "native-research-7"));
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
        assert_eq!(purchase_description_release(&previous, &ui, common, (422, 435)), None);

        let intro = render(&c, &previous, &ui);
        field(&mut ui, &by_id(&intro, "native-equipment-description").action);
        assert_eq!(purchase_description_release(&previous, &ui, common, (452, 448)), Some(choose(0)));
        assert_eq!(purchase_description_release(&previous, &ui, common, (453, 448)), None);
        let decline = purchase_description_release(&previous, &ui, common, (487, 435)).unwrap();
        assert!(matches!(decline, Action::Ui(UiAction::SetField { value, .. }) if value["phase"] == PURCHASE_CANCELLATION_FRONT));

        let enter = equipment_keyboard_exit(&previous, &ui, true);
        field(&mut ui, &enter);
        let mut result = previous.clone();
        result["revision"] = json!(2);
        result["nativeView"]["outcome"] = json!("purchased");
        result["nativeView"]["continueIndex"] = json!(0);
        accept_equipment_result(&previous, &result, &[json!({"type":"equipmentPurchase"})], &mut ui);

        let terminal = render(&c, &result, &ui);
        assert_eq!(terminal.key, EQUIPMENT_EXIT_FRONT);
        assert_eq!(terminal.sprites.iter().find(|sprite| sprite.id == "native-yes").unwrap().frame, 2);
        assert_eq!(take_native_panel_exit(&result, &mut ui), None);
        finish_native_panel_submission(&terminal, &result, &mut ui);
        assert_eq!(take_native_panel_exit(&result, &mut ui), Some(0));
        assert_eq!(take_native_panel_exit(&result, &mut ui), None);
    }
    #[test]
    fn equipment_mode_selection_presents_the_released_button_before_switching() {
        let c = content();
        let mut snapshot = snapshot("equipmentWorkshop");
        snapshot["nativeView"]["exitIndex"] = json!(2);
        for index in 0..2 {
            let mut ui = view_ui(&snapshot);
            let menu = render(&c, &snapshot, &ui);
            field(&mut ui, &by_id(&menu, &format!("native-equipment-mode-{index}")).action);
            let terminal = render(&c, &snapshot, &ui);
            assert_eq!(terminal.key, EQUIPMENT_EXIT_FRONT);
            for button in 0..2 {
                let id = format!("native-equipment-mode-{button}");
                let picture = terminal.sprites.iter().find(|sprite| sprite.id == id).unwrap();
                assert_eq!(picture.frame, if button == index { 2 } else { 0 });
            }
            assert_eq!(take_native_panel_exit(&snapshot, &mut ui), None);
            finish_native_panel_submission(&terminal, &snapshot, &mut ui);
            assert_eq!(take_native_panel_exit(&snapshot, &mut ui), Some(index));
            assert_eq!(take_native_panel_exit(&snapshot, &mut ui), None);
        }
    }
    #[test]
    fn purchase_back_uses_the_same_release_to_advance_before_leaving() {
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
            let terminal = render(&c, &snapshot, &ui);
            assert_eq!(terminal.key, EQUIPMENT_EXIT_FRONT);
            assert!(terminal.sprites.iter().filter(|s| s.id.starts_with("native-back-")).all(|s| s.x < 0));
            if phase == "intro" {
                assert!(terminal.texts.iter().any(|text| text.text == s(&snapshot, "/nativeView/offered/description")));
            } else {
                assert!(terminal.sprites.iter().any(|s| s.id == "native-yes" && s.frame == 0));
                assert!(terminal.sprites.iter().any(|s| s.id == "native-no" && s.frame == 0));
            }
            assert_eq!(take_native_panel_exit(&snapshot, &mut ui), None);
            finish_native_panel_submission(&terminal, &snapshot, &mut ui);
            assert_eq!(take_native_panel_exit(&snapshot, &mut ui), Some(1));
        }
    }
    #[test]
    fn declining_equipment_purchase_and_research_waits_before_leaving() {
        let c = content();
        let evidence: Value = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/original-equipment-cancellation.json"
        )).unwrap();
        let wait_ms = evidence["farewell"]["waitMs"].as_u64().unwrap();
        for (mode, exit) in [("purchase", 1), ("research", 18)] {
            let mut snapshot = snapshot("equipmentWorkshop");
            snapshot["nativeView"]["mode"] = json!(mode);
            snapshot["nativeView"]["offeredId"] = json!(4);
            snapshot["nativeView"]["offered"] = c.rules["equipment"][4].clone();
            snapshot["nativeView"]["exitIndex"] = json!(exit);
            snapshot["nativeView"]["entries"] = json!(a(c.rules, "/equipment").iter().take(2)
                .enumerate().map(|(index, item)| json!({"index":index,"resource":item["icon"],
                    "name":item["name"],"description":item["description"],"researchPrice":1000}))
                .collect::<Vec<_>>());
            let mut ui = view_ui(&snapshot);
            if mode == "purchase" {
                ui.profile["_nativePanel"]["phase"] = json!("confirm");
            } else {
                let f = render(&c, &snapshot, &ui);
                field(&mut ui, &by_id(&f, "native-research-1").action);
                let first = render(&c, &snapshot, &ui);
                finish_native_panel_submission(&first, &snapshot, &mut ui);
            }
            let confirmation = render(&c, &snapshot, &ui);
            assert_eq!(by_id(&confirmation, "native-back").action,
                request_equipment_exit(&panel(&snapshot, &ui), "back"));
            field(&mut ui, &by_id(&confirmation, "native-no").action);
            let first = render(&c, &snapshot, &ui);
            assert_eq!(first.key, if mode == "research" { RESEARCH_CANCELLATION_FRONT } else { PURCHASE_CANCELLATION_FRONT });
            assert_eq!(first.sprites.iter().find(|sprite| sprite.id == "native-no").unwrap().frame, 2);
            finish_native_panel_submission(&first, &snapshot, &mut ui);
            assert_eq!(s(&ui.profile, "/_nativePanel/phase"), "cancelled");
            if mode == "research" {
                assert_eq!(selected(&ui.profile["_nativePanel"]), 1);
            }
            update(&c, &snapshot, &mut ui, (wait_ms - 1) as u32);
            // Historical browser captures must resume the remaining wait,
            // including the selected research item, instead of reopening it.
            let mut restored: PresentationState = serde_json::from_value(
                serde_json::to_value(&ui).unwrap()
            ).unwrap();
            let f = render(&c, &snapshot, &restored);
            assert!(f.texts.iter().any(|text| text.text == evidence["farewell"]["text"].as_str().unwrap()));
            assert!(!f.controls.iter().any(|control|
                control.enabled && (control.id == "native-yes" || control.id == "native-no"
                    || control.id.starts_with("native-research-"))));
            let continue_control = by_id(&f, "native-equipment-cancelled");
            assert_eq!(continue_control.bounds, Rect::new(0, 0, 640, 480));
            assert_eq!(continue_control.keys, ["Enter"]);
            update(&c, &snapshot, &mut restored, 1);
            let due = render(&c, &snapshot, &restored);
            assert_eq!(by_id(&f, "native-back").keys, ["Escape:up"]);
            assert_ne!(f.key, EQUIPMENT_EXIT_FRONT);
            assert_eq!(due.key, EQUIPMENT_EXIT_FRONT);
            assert_eq!(take_native_panel_exit(&snapshot, &mut restored), None);
            finish_native_panel_submission(&due, &snapshot, &mut restored);
            assert_eq!(take_native_panel_exit(&snapshot, &mut restored), Some(i64::from(exit)));
            assert_eq!(take_native_panel_exit(&snapshot, &mut restored), None);
        }
    }
    #[test]
    fn research_confirmation_submits_without_the_pending_success_overlay() {
        let c = content();
        let mut previous = snapshot("equipmentWorkshop");
        previous["nativeView"]["mode"] = json!("research");
        let mut ui = view_ui(&previous);
        let mut result = previous.clone();
        result["revision"] = json!(2);
        result["nativeView"]["outcome"] = json!("upgraded");
        let events = [json!({"type":"equipmentResearch","outcome":"upgraded","id":12})];
        super::super::accept_response(&c, &previous, &result, &events, &mut ui);
        super::super::update_presentation(&c, &result, &mut ui, 10_000);
        assert_eq!(ui.profile["_nativePanel"]["elapsed"], 0);

        finish_native_panel_submission(&SceneFrame::default(), &result, &mut ui);
        let first = render(&c, &result, &ui);
        assert_eq!(first.key, RESEARCH_CONFIRMATION_FRONT);
        assert!(!first.sprites.iter().any(|sprite| sprite.id == RESEARCH_RESULT));
        assert_eq!(first.sprites.iter().find(|sprite| sprite.id == "native-yes").unwrap().frame, 2);
        assert_eq!(
            first.palette_sections.last(),
            Some(&("install/pm0p/pm0p06.flc".into(), 2, 161)),
        );

        finish_native_panel_submission(&first, &result, &mut ui);
        let next = render(&c, &result, &ui);
        assert_ne!(next.key, RESEARCH_CONFIRMATION_FRONT);
        assert!(next.sprites.iter().any(|sprite| sprite.id == RESEARCH_RESULT));
        assert!(!next.sprites.iter().any(|sprite| sprite.id == "native-yes"));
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
        for (mode, outcome) in [("purchase", "purchased"), ("purchase", "insufficientMoney"),
            ("purchase", "capacityReached"), ("research", "upgraded"), ("research", "insufficientMoney"),
            ("research", "maximumLevel")] {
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
            let message = c.native_ui()["equipmentWorkshop"]["messages"][outcome].as_str().unwrap();
            assert!(frame.texts.iter().any(|text| text.text == message));
            assert_eq!(ctl.bounds, Rect::new(0, 0, 640, 480), "{mode}/{outcome}");
            assert_eq!(ctl.keys, ["Enter"]);
            assert!(ctl.on_press.is_none(), "Results wait for release, unlike the school introduction");
            assert!(!frame.controls.iter().any(|control|
                control.enabled && control.id.starts_with("native-research-")));
            field(&mut ui, &ctl.action);
            let terminal = render(&c, &snapshot, &ui);
            assert_eq!(terminal.key, EQUIPMENT_EXIT_FRONT);
            assert_eq!(take_native_panel_exit(&snapshot, &mut ui), None);
            finish_native_panel_submission(&terminal, &snapshot, &mut ui);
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
            assert!(intro.texts.iter().all(|text| text.text != s(messages, "/greeting")));
            assert!(intro.sprites.iter().all(|sprite| sprite.id != "native-career-detail"));
            assert_eq!(intro.sprites.iter().find(|sprite| sprite.id == "native-career-intro").unwrap().transparent,
                Transparency::Index(1));
            let ctl = by_id(&intro, "native-career-enter");
            assert_eq!(ctl.keys, ["Enter"]);
            assert!(ctl.native_held && ctl.on_press == Some(ctl.action.clone()));
            let asset = &c.native_ui()["career"]["intro"];
            ui.runtime.animations.insert("native-career-intro".into(), AnimationClock {
                frame: n(asset, "/frameCount") as u32 - 1,
                resource: s(asset, "/resource").into(),
                ..Default::default()
            });
            let intro = render(&c, &snapshot, &ui);
            assert!(intro.sprites.iter().any(|sprite| sprite.id == "native-career-detail"));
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
        for (level, reason, message) in [(5, "mastered", "current"), (1, "education", "degree"), (1, "requirements", "insufficient")] {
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
            assert_eq!(frame.texts.iter().find(|text| text.id == "native-text").unwrap().text, messages[message].as_str().unwrap());
            assert_eq!(frame.sprites.iter().any(|sprite| sprite.id == "native-career-star-0"), level == 5);
            assert!(frame.controls.iter().all(|control| !matches!(control.id.as_str(), "native-yes" | "native-no")));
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
        assert!(f.controls.iter().all(|control| !matches!(control.id.as_str(), "native-yes" | "native-no")));
    }
}
