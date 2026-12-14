use super::*;

pub(super) fn item_shop(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
    common: &Value,
    meta: &Value,
    view: &Value,
    state: &Value,
) {
    f.hold_while_loading = true;
    base(f, meta, state);
    let stock = a(view, "/offers");
    if let Some(growth) = ui
        .runtime
        .furniture_growth
        .as_ref()
        .filter(|_| s(state, "/phase") == FURNITURE_GROWTH_FRONT)
        && let Some(offer) = stock
            .iter()
            .find(|entry| n(entry, "/index") == growth.index)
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
        if let Some(group) = a(meta, "/furnitureGrowthDigitMaps")
            .iter()
            .find(|group| (n(group, "/first")..=n(group, "/last")).contains(&offer_index))
        {
            let index_map = a(group, "/indexMap")
                .iter()
                .map(|pair| [n(pair, "/0") as u8, n(pair, "/1") as u8])
                .collect::<Vec<_>>();
            for sprite in &mut f.sprites[digit_start..] {
                if sprite.id.starts_with("native-stat-growth-digit-") {
                    sprite.index_map.clone_from(&index_map);
                }
            }
        }
        hud(f, snapshot, "itemShop", Some((attribute, growth.shown)));
        if !matches!(growth.step, StatShopGrowthStep::Complete) {
            let mut next = state.clone();
            next["skipGrowth"] = json!(true);
            control(
                f,
                "native-furniture-growth-skip",
                "跳过属性动画",
                Rect::new(0, 0, 0, 0),
                Action::Ui(UiAction::SetField {
                    field: "_nativePanel".into(),
                    value: next,
                }),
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
    let result = phase == "result";
    let greeting = phase == "greeting";
    let farewell = phase == ITEM_SHOP_FAREWELL;
    let empty_tab = !item_shop_has_stock(stock, tab);
    let return_tab = if empty_tab { -1 } else { tab };
    let sold_out =
        matches!(tab, 2 | 3) && stock.iter().any(|offer| n(offer, "/category") == tab) && empty_tab;
    let browse = |category| {
        let mut next = state.clone();
        enter_item_shop_shelf(&mut next, snapshot, category);
        Action::Ui(UiAction::SetField {
            field: "_nativePanel".into(),
            value: next,
        })
    };
    if greeting {
        control(
            f,
            "native-item-enter",
            "继续",
            Rect::new(0, 0, 640, 480),
            browse(-1),
            &[],
        );
    }
    for v in a(meta, "/tabs") {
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
        strip(
            f,
            &id,
            v,
            browse(if result && category == tab {
                return_tab
            } else {
                category
            }),
            label,
            ui,
            false,
        );
    }
    let offers: Vec<_> = stock
        .iter()
        .filter(|v| {
            n(v, "/category") == tab
                && (!b(v, "/purchased") || result && n(v, "/index") == selection)
        })
        .collect();
    if let Some(first) = offers.first() {
        let resource = if tab == 1 {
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
        if farewell || result || selection >= 0 && selection != index {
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
        moving(f, &format!("native-item-{index}"), &media, 20, true, false);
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
    let error = error_message(ui);
    let message = if farewell {
        "这次挑的商品还合心意吗？记得及时用上，欢迎下回再来！"
    } else if !error.is_empty() {
        match error {
            "持有金不足。" => s(meta, "/insufficientMoneyText"),
            "这类道具的携带数量已达八件。" => s(meta, "/capacityReachedText"),
            error => error,
        }
    } else if result && tab == 1 {
        ""
    } else if result {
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
    if !result && let Some(entry) = entry.filter(|_| selection >= 0) {
        confirm(f, common, state, ui, selection, !b(entry, "/available"));
    }
    // 0043BD8F and 0043BDB3 handle shop exit only in the outer shelf loop.
    if !result && !farewell && selection < 0 {
        back(f, &common["back"], ui, n(view, "/exitIndex"));
    }
    if farewell {
        f.key = ITEM_SHOP_FAREWELL.into();
        f.controls.clear();
    }
    if result {
        // A category release takes priority over the full-screen dismissal.
        // The back hit area relays the release without drawing the button.
        delay(f, state, 2001, browse(return_tab));
        control(
            f,
            "native-item-result-continue",
            "继续",
            Rect::new(0, 0, 640, 480),
            browse(return_tab),
            &[],
        );
        f.controls.last_mut().unwrap().z -= 1;
        control(
            f,
            "native-item-result-exit",
            "离开",
            rect(&common["back"][0]),
            choose(n(view, "/exitIndex")),
            &[],
        );
    }
}
