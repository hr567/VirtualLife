use super::*;

pub(super) fn equipment(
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
    let cancelled = phase == "cancelled";
    let waiting = cancelled || !outcome.is_empty();
    f.sampled_mouse_release = true;
    if mode.is_empty() {
        for (i, v) in a(meta, "/modes").iter().enumerate() {
            let id = format!("native-equipment-mode-{i}");
            strip(
                f,
                &id,
                v,
                choose(i as i32),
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
        f.required_resources
            .extend(["yes", "no"].map(|id| s(&common[id], "/resource").to_owned()));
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
        if waiting {
            body(
                f,
                common,
                if cancelled {
                    s(meta, "/messages/cancelled")
                } else {
                    s(meta, &format!("/messages/{outcome}"))
                },
            );
        } else if phase == "confirm" {
            body(f, common, s(meta, "/messages/purchase"));
            // The opening of confirmation can occur before these controls exist for input.
            for (id, key, label, action) in [
                ("native-yes", "yes", "购买装备", choose(0)),
                (
                    "native-no",
                    "no",
                    "取消购买",
                    change(state, "phase", json!("cancelled")),
                ),
            ] {
                let bounds = strip_bounds(&common[key]);
                let hovered = contains(bounds, ui.pointer, HitMode::MouseHover, true);
                let frame =
                    if ui.pressed.as_deref() == Some(id) || hovered && ui.runtime.mouse_left_down {
                        2
                    } else {
                        u32::from(hovered || ui.hover.as_deref() == Some(id))
                    };
                strip_face(f, id, &common[key], frame);
                control(f, id, label, bounds, action, &[]);
            }
        } else {
            body(
                f,
                common,
                if phase == "intro" {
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
                change(
                    state,
                    "phase",
                    json!(next_purchase_phase(phase).unwrap_or("confirm")),
                ),
                &[],
            );
        }
    } else {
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
        if !waiting && selection < 0 {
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
                    change(state, "selection", entry["index"].clone()),
                    s(entry, "/name"),
                    ui,
                    b(entry, "/disabled"),
                );
                hover(f, snapshot, index);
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
        if outcome == "upgraded" {
            f.palette_sections
                .push((s(result, "/resource").into(), 2, 161));
            moving(f, RESEARCH_RESULT, result, 11, true, false);
        } else if !waiting && let Some(entry) = entry.filter(|_| selection >= 0) {
            confirm(f, common, state, ui, selection, b(entry, "/disabled"));
            // 0043dd46 enters a farewell wait; declining research does not
            // return to item selection.
            f.controls.last_mut().unwrap().action = change(state, "phase", json!("cancelled"));
        }
    }
    if waiting {
        control(
            f,
            if cancelled {
                "native-equipment-cancelled"
            } else {
                "native-equipment-continue"
            },
            if cancelled {
                "离开装备商店"
            } else {
                "继续"
            },
            Rect::new(0, 0, 640, 480),
            request_equipment_exit(&state["scope"]),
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
        back.action = request_equipment_exit(&state["scope"]);
        if mode.is_empty() {
            back.keys = vec!["Escape".into()];
        }
    }
}
