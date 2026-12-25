use super::*;
use std::{path::PathBuf, sync::OnceLock};
fn content() -> SceneContent<'static> {
    static DATA: OnceLock<(Value, Value, Value)> = OnceLock::new();
    let (manifest, maps, rules) = DATA.get_or_init(|| {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |file: &str| {
            serde_json::from_slice::<Value>(
                &virtual_life_integration::read(root.join(file)).unwrap(),
            )
            .unwrap()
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
        if let Some(expected) =
            c.native_ui()[s(snapshot, "/nativeView/kind")]["gdiIndexMaps"].get(&sprite.resource_id)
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
        &virtual_life_integration::read(root.join("tests/fixtures/original-native-ui-gdi.json"))
            .unwrap(),
    )
    .unwrap();
    let school: Value = serde_json::from_slice(
        &virtual_life_integration::read(root.join("assets/catalog/native-school.json")).unwrap(),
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
                virtual_life_integration::read(root.join(s(object, "/path"))).unwrap(),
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
            assert!(
                held.sprites
                    .iter()
                    .any(|sprite| sprite.id == "native-stat-growth-effect" && sprite.frame == 0)
            );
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
    let offers: Vec<_> = a(c.rules, "/statShops/young")[0]
        .as_array()
        .unwrap()
        .iter()
        .take(2)
        .enumerate()
        .map(|(index, item)| {
            json!({
                "index":index,"resource":item["resource"],"name":item["name"],"price":item["price"]
            })
        })
        .collect();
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
        "../../../../fixtures/original-shop-result.json"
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
            frame
                .texts
                .iter()
                .any(|text| text.text == evidence["messages"][message]["text"].as_str().unwrap())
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
        "../../../../fixtures/original-equipment-cancellation.json"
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
