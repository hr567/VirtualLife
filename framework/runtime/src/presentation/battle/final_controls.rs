use super::*;

pub(super) fn final_preview_item(st: &Value) -> Option<usize> {
    let kind = match st
        .pointer("/drawnCombat/itemHud")
        .filter(|hud| hud.is_object())
    {
        Some(hud) => hud["preview"].as_u64(),
        None => st["selectedItem"]
            .as_u64()
            .and_then(|index| st["items"].get(index as usize))
            .and_then(Value::as_u64),
    }?;
    (kind < 10).then_some(kind as usize)
}

pub(super) fn final_items(f: &mut SceneFrame, st: &Value, r: &Value, shop: bool) {
    let positions = &r[if shop {
        "heldShopPositions"
    } else {
        "heldBattlePositions"
    }];
    let scroll = final_item_offset(st, a(positions, "").len(), shop);
    for (slot, item) in a(st, "/items")
        .iter()
        .skip(scroll)
        .take(a(positions, "").len())
        .enumerate()
    {
        let kind = n(item, "");
        if !(0..=9).contains(&kind) {
            continue;
        }
        let p = &positions[slot];
        image(
            f,
            &format!("final-held-{slot}"),
            &final_image(
                r,
                (if shop { 0x495ff4 } else { 0x495fc8 }) + kind as u32 * 4,
                n(p, "/0"),
                n(p, "/1"),
            ),
            20,
        );
    }
    if let Some(selected) = st[if shop {
        "shopSelectedSell"
    } else {
        "selectedItem"
    }]
    .as_u64()
        && let Some(p) = selected
            .checked_sub(scroll as u64)
            .and_then(|i| positions.get(i as usize))
    {
        image(
            f,
            "final-item-selection",
            &final_image(r, 0x495ff0, n(p, "/0") - 1, n(p, "/1") - 1),
            21,
        );
    }
}

pub(super) fn final_item_offset(st: &Value, slots: usize, shop: bool) -> usize {
    let scroll = n(st, "/itemScroll").max(0) as usize;
    if shop {
        scroll.min(a(st, "/items").len().saturating_sub(slots))
    } else {
        scroll
    }
}
pub(in crate::presentation) const FINAL_HEALTH_BACKGROUND_Z: i32 = 2;

pub(super) fn final_health(f: &mut SceneFrame, st: &Value, r: &Value) {
    let health = |captured: &str, fallback: &str| {
        st.pointer(captured)
            .and_then(Value::as_i64)
            .map_or_else(|| n(st, fallback), |hp| hp as i32)
    };
    for (side, hp, range, x, y) in [
        (
            0,
            health("/drawnCombat/health/enemyHp", "/displayedEnemyHp"),
            6000,
            12,
            12,
        ),
        (
            1,
            health("/drawnCombat/health/playerHp", "/displayedHp"),
            12000,
            17,
            317,
        ),
    ] {
        let band = (hp / range).max(0);
        let remainder = (hp % range / (range / 600)).max(0);
        image(
            f,
            &format!("final-hp-start-{side}"),
            &final_image(r, 0x495f2c, x - 4, y),
            2,
        );
        image(
            f,
            &format!("final-hp-end-{side}"),
            &final_image(r, 0x495f34, x + if side == 1 { 601 } else { 600 }, y),
            2,
        );
        strip(
            f,
            &format!("final-hp-border-{side}"),
            &final_image(r, 0x495f30, 0, 0),
            x,
            y,
            600,
            2,
        );
        if band > 0 {
            strip(
                f,
                &format!("final-hp-under-{side}"),
                &final_image(r, 0x495f34 + band.min(5) as u32 * 4, 0, 0),
                x,
                y + 3,
                600,
                3,
            );
        } else {
            fill(
                f,
                &format!("final-hp-empty-{side}"),
                x,
                y + 3,
                600,
                10,
                FINAL_HEALTH_BACKGROUND_Z,
            );
            // 00442445/0044257C pass destination index0 to DirectDraw's
            // colour fill; the fallback helper writes that same byte.
            f.fills.last_mut().unwrap().palette_index = Some(0);
        }
        strip(
            f,
            &format!("final-hp-full-{side}"),
            &final_image(r, 0x495f38 + band.min(4) as u32 * 4, 0, 0),
            x,
            y + 3,
            remainder,
            3,
        );
    }
}
pub(super) fn final_button(
    f: &mut SceneFrame,
    id: &str,
    label: &str,
    rect: Rect,
    action: &str,
    index: Option<usize>,
    address: Option<u32>,
    r: &Value,
    ui: &PresentationState,
    enabled: bool,
) {
    if let Some(address) = address {
        let attack = address == 0x4960c0;
        let sprite_index = f.sprites.len();
        button(
            f,
            id,
            &final_image(r, address, rect.x, rect.y),
            game("battleAction", action, index),
            label,
            if attack { 25 } else { 90 },
            ui,
        );
        let control = f.controls.last_mut().unwrap();
        control.enabled = enabled;
        control.hover_when_disabled = attack;
        // 0045A090 samples held and released input even while the later
        // combat-state guard prevents an attack.
        if attack
            && (attack_release_visible(ui)
                || ui.runtime.mouse_left_down && ui.hover.as_deref() == Some(id))
            && let Some(sprite) = f.sprites.get_mut(sprite_index)
        {
            sprite.frame = 2;
        }
    } else {
        enabled_control(
            f,
            id,
            label,
            rect,
            game("battleAction", action, index),
            enabled,
            &[],
        );
    }
}
pub(super) fn final_controls(
    f: &mut SceneFrame,
    st: &Value,
    r: &Value,
    ui: &PresentationState,
    shop: bool,
) {
    if s(st, "/phase") == "intro" {
        control(
            f,
            "final-continue",
            "继续最终战介绍",
            Rect::new(0, 0, 640, 480),
            game("battleAction", "continue", None),
            &["Enter"],
        );
        return;
    }
    // Both the shop and the combat loop query the last mouse record via 00459A20.
    f.sampled_mouse_release = true;
    if shop {
        for (i, p) in a(r, "/shopCardPositions").iter().enumerate() {
            control(
                f,
                &format!("final-buy-{i}"),
                &format!("查看最终战道具 {}", i + 1),
                Rect::new(n(p, "/0"), n(p, "/1"), 48, 48),
                game("battleAction", "inspectBuy", Some(i)),
                &[],
            );
        }
        final_button(
            f,
            "final-start",
            "开始最终战",
            Rect::new(542, 385, 52, 59),
            "continue",
            None,
            Some(0x4960bc),
            r,
            ui,
            true,
        );
        let selected_buy = st["shopSelectedBuy"]
            .as_u64()
            .filter(|_| st["shopAnimation"].is_null());
        let selected_sell = st["shopSelectedSell"].as_u64();
        let selected = selected_buy.or(selected_sell);
        let (confirm, confirm_label) = if selected_buy.is_some() {
            ("buy", "购买最终战道具")
        } else {
            ("sell", "出售最终战道具")
        };
        let trade_draw = st["drawnShopTrade"].as_str();
        let visible = trade_draw.map_or(selected.is_some(), |draw| draw != "hidden");
        for (id, resource, x, action, label, index, pressed) in [
            (
                "final-trade-confirm",
                "install/public/button/y01.bmp",
                393,
                confirm,
                confirm_label,
                selected.map(|i| i as usize),
                "confirmPressed",
            ),
            (
                "final-trade-cancel",
                "install/public/button/n01.bmp",
                458,
                "cancelShop",
                "取消道具交易",
                None,
                "cancelPressed",
            ),
        ] {
            f.required_resources.push(resource.into());
            if visible
                && let Some(sprite) = button_art(
                    f,
                    id,
                    &json!({"resource":resource,"x":x,"y":423,"width":59,"height":75,"transparent":1}),
                    90,
                    ui,
                )
            {
                // The two shop button bitmaps are copied into the palette installed by 004453F0.
                sprite.index_map.push([163, 200]);
                if trade_draw == Some(pressed) {
                    sprite.frame = 2;
                }
            }
            if selected.is_some() {
                control(
                    f,
                    id,
                    label,
                    Rect::new(x, 423, 59, 25),
                    game("battleAction", action, index),
                    &[],
                );
            }
        }
    } else {
        let cards = a(st, "/cards");
        let positions = a(r, "/cardPositions");
        let hand_ready = !b(st, "/cardsMoving")
            || cards.len() == positions.len()
                && cards
                    .iter()
                    .zip(positions)
                    .all(|(card, position)| n(card, "/x") == n(position, "/0"));
        for (i, p) in positions.iter().take(cards.len()).enumerate() {
            enabled_control(
                f,
                &format!("final-card-{i}"),
                &format!("选择最终战卡片 {}", i + 1),
                Rect::new(n(p, "/0"), n(p, "/1"), 48, 60),
                game("battleAction", "selectCard", Some(i)),
                n(st, "/combatState") == 0 && hand_ready,
                &[],
            );
            // 00443651 tests stationary hover before the later 004437D8
            // combat-state guard on click selection. Observe without acting.
            f.controls.last_mut().unwrap().hover_when_disabled = !b(st, "/cardsMoving");
        }
        final_button(
            f,
            "final-attack",
            "最终战出招",
            Rect::new(375, 389, 53, 51),
            "attack",
            None,
            Some(0x4960c0),
            r,
            ui,
            n(st, "/combatState") == 0,
        );
        if st["selectedItem"].as_u64().is_some() {
            enabled_control(
                f,
                "final-use",
                "使用最终战道具",
                Rect::new(538, 344, 47, 25),
                game("battleAction", "useItem", None),
                n(st, "/combatState") == 0 && !b(st, "/itemUsed"),
                &[],
            );
        }
    }
    let positions = &r[if shop {
        "heldShopPositions"
    } else {
        "heldBattlePositions"
    }];
    let scroll = final_item_offset(st, a(positions, "").len(), shop);
    for (slot, p) in a(positions, "")
        .iter()
        .take(a(st, "/items").len().saturating_sub(scroll))
        .enumerate()
    {
        enabled_control(
            f,
            &format!("final-item-{slot}"),
            &format!("选择最终战道具 {}", slot + scroll + 1),
            Rect::new(n(p, "/0"), n(p, "/1"), 21, 25),
            game(
                "battleAction",
                if shop { "inspectSell" } else { "selectItem" },
                Some(slot + scroll),
            ),
            if shop {
                st["shopAnimation"].is_null()
            } else {
                !b(st, "/itemUsed")
            },
            &[],
        );
    }
    for (left, label, action, x) in [
        (
            true,
            "最终战道具向左",
            "scrollLeft",
            if shop { 24 } else { 3 },
        ),
        (
            false,
            "最终战道具向右",
            "scrollRight",
            if shop { 295 } else { 417 },
        ),
    ] {
        if if left {
            scroll > 0
        } else {
            scroll + a(positions, "").len() < a(st, "/items").len()
        } {
            final_button(
                f,
                &format!("final-scroll-{left}"),
                label,
                Rect::new(
                    x,
                    if shop { 45 } else { 342 },
                    if shop { 21 } else { 30 },
                    if shop { 29 } else { 20 },
                ),
                action,
                None,
                if shop {
                    Some(if left { 0x4960ac } else { 0x4960b0 })
                } else {
                    None
                },
                r,
                ui,
                true,
            );
        }
    }
}
pub(super) fn final_text(
    f: &mut SceneFrame,
    snapshot: &Value,
    st: &Value,
    r: &Value,
    ui: &PresentationState,
    farewell: Option<&str>,
) {
    let phase = s(st, "/phase");
    let shop = phase == "shop" || farewell.is_some();
    let step = st["introDisplayStep"]
        .as_i64()
        .map(|v| v as i32)
        .unwrap_or_else(|| n(st, "/introStep"));
    if phase == "intro" || shop {
        if shop || step > 0 {
            let message = if shop {
                farewell.unwrap_or_else(|| s(st, "/shopMessage"))
            } else if st["introDisplayedMessage"].is_string() {
                s(st, "/introDisplayedMessage")
            } else {
                s(&r["introTexts"][(step - 1).clamp(0, 3) as usize], "")
            };
            label(f, "final-dialogue", message, 128, 371, 16, WHITE, true);
            f.texts.last_mut().unwrap().bounds = Rect::new(128, 371, 400, 84);
            if farewell.is_some() {
                label(
                    f,
                    "final-farewell-line",
                    s(st, "/shopMessage"),
                    128,
                    371,
                    16,
                    WHITE,
                    true,
                );
                f.texts.last_mut().unwrap().bounds = Rect::new(128, 371, 400, 84);
            }
        }
        if shop {
            label(
                f,
                "final-money",
                n(st, "/money").to_string(),
                77,
                334,
                14,
                WHITE,
                false,
            );
            label(
                f,
                "final-item-count",
                a(st, "/items").len().to_string(),
                269,
                326,
                14,
                WHITE,
                false,
            );
        } else if step == 2 || step > 3 {
            let career = snapshot
                .pointer("/life/profession")
                .and_then(Value::as_i64)
                .unwrap_or(-1);
            let (labels, values): (Vec<String>, Vec<String>) = if step == 2 {
                (
                    a(r, "/battleIndexLabels")
                        .iter()
                        .map(|v| s(v, "").into())
                        .collect(),
                    vec![
                        snapshot
                            .pointer("/life/lifeLevel")
                            .and_then(Value::as_i64)
                            .unwrap_or(1)
                            .to_string(),
                        if career < 0 {
                            s(r, "/unemployedCareerName").into()
                        } else {
                            s(&r["careerNames"][career as usize], "").into()
                        },
                        format!(
                            "{:.1}",
                            n(&r["careerHpMultipliers"][(career + 1) as usize], "") as f64 / 10.0
                        ),
                        format!(
                            "{:.1}",
                            n(&r["careerPower"][(career + 1) as usize], "") as f64 / 10.0
                        ),
                        "0.0".into(),
                        format!("{:.1}", n(st, "/power") as f64 / 10.0),
                        n(st, "/hp").to_string(),
                    ],
                )
            } else {
                (
                    a(r, "/valuationLabels")
                        .iter()
                        .map(|v| s(v, "").to_owned())
                        .chain(std::iter::once(s(r, "/totalValuationLabel").into()))
                        .collect(),
                    a(st, "/valuation")
                        .iter()
                        .map(|v| n(v, "").to_string())
                        .chain(std::iter::once(n(st, "/money").to_string()))
                        .collect(),
                )
            };
            for (i, title) in labels.iter().enumerate() {
                let p = &r["valuationLabelPositions"][i];
                let value_p = &r["valuationValuePositions"][i];
                label(
                    f,
                    &format!("final-stat-title-{i}"),
                    title,
                    328 + n(p, "/0"),
                    9 + n(p, "/1"),
                    14,
                    WHITE,
                    false,
                );
                label(
                    f,
                    &format!("final-stat-value-{i}"),
                    values.get(i).cloned().unwrap_or_default(),
                    328 + n(value_p, "/0"),
                    9 + n(value_p, "/1"),
                    14,
                    WHITE,
                    false,
                );
            }
        }
    } else {
        let first_combat_text = f.texts.len();
        label(
            f,
            "final-attack-value",
            st.pointer("/drawnCombat/powers/0")
                .and_then(Value::as_i64)
                .unwrap_or_else(|| i64::from(n(st, "/attack")))
                .to_string(),
            403,
            440,
            14,
            RED,
            false,
        );
        label(
            f,
            "final-defense-value",
            st.pointer("/drawnCombat/powers/1")
                .and_then(Value::as_i64)
                .unwrap_or_else(|| i64::from(n(st, "/defense")))
                .to_string(),
            403,
            456,
            14,
            RED,
            false,
        );
        let (player_delta, enemy_damage) = match st
            .pointer("/drawnCombat/health")
            .filter(|health| health.is_object())
        {
            Some(health) => (
                health["playerDelta"].as_i64(),
                health["enemyDamage"].as_i64(),
            ),
            None => {
                let delta = n(st, "/hpDelta");
                (
                    (n(st, "/hpTextY") > 300 && delta != 0).then_some(i64::from(delta)),
                    (n(st, "/enemyTextY") > 0).then(|| i64::from(n(st, "/enemyHpDelta"))),
                )
            }
        };
        if let Some(delta) = player_delta {
            let change = if delta < 0 { "减去" } else { "加上" };
            label(
                f,
                "final-player-damage",
                format!("Hp{change}{}点！", delta.unsigned_abs()),
                50,
                300,
                16,
                WHITE,
                false,
            );
        }
        if let Some(damage) = enemy_damage {
            label(
                f,
                "final-enemy-damage",
                format!("Hp减去{damage}点！"),
                50,
                0,
                16,
                WHITE,
                false,
            );
        }
        if let Some(kind) = final_preview_item(st) {
            label(
                f,
                "final-item-description",
                s(&r["itemDescriptions"][kind], ""),
                470,
                381,
                16,
                WHITE,
                true,
            );
            f.texts.last_mut().unwrap().bounds = Rect::new(470, 381, 160, 64);
        }
        if !b(st, "/cardsMoving") {
            for (i, card) in a(st, "/cards").iter().enumerate() {
                if ui.hover.as_deref() == Some(&format!("final-card-{i}")) {
                    let p = &r["cardPositions"][i];
                    // 00443707/00443756 draw each number separately at x+60;
                    // concatenation would position it from the label's advance.
                    for (id, value_id, text, field, dy) in [
                        (
                            "final-card-attack",
                            "final-card-attack-value",
                            "攻击力",
                            "/attack",
                            60,
                        ),
                        (
                            "final-card-defense",
                            "final-card-defense-value",
                            "防御力",
                            "/defense",
                            72,
                        ),
                    ] {
                        label(
                            f,
                            id,
                            text,
                            n(p, "/0") + 10,
                            n(p, "/1") + dy,
                            12,
                            RED,
                            false,
                        );
                        label(
                            f,
                            value_id,
                            n(card, field).to_string(),
                            n(p, "/0") + 60,
                            n(p, "/1") + dy,
                            12,
                            RED,
                            false,
                        );
                    }
                }
            }
        }
        // Actual offscreen DirectDraw/GetDC readback with the final combat
        // palette maps red to81 and white to255 (all12 observed cases).
        // Keep COLORREF as metadata, but retain the written destination index
        // so later palette updates recolour it. Intro/shop use another palette.
        // This is a measured modern GDI mapping, not a historical font oracle.
        for text in &mut f.texts[first_combat_text..] {
            // 00444628..004447D7 draws health, powers, hover and item text
            // before the combat actor at00445237/0044528A. Keep each label
            // beside its original UI pass; opaque actors cover these glyphs.
            text.z = match text.id.as_str() {
                "final-player-damage" | "final-enemy-damage" => 4,
                "final-attack-value" | "final-defense-value" => 6,
                "final-card-attack"
                | "final-card-defense"
                | "final-card-attack-value"
                | "final-card-defense-value" => 13,
                "final-item-description" => 19,
                _ => text.z,
            };
            text.palette_index = match text.color {
                RED => Some(81),
                WHITE => Some(255),
                _ => text.palette_index,
            };
        }
    }
}
