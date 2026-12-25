use super::*;

pub(super) fn stat_shop(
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
    if let Some(growth) = &ui.runtime.stat_shop_growth {
        f.sprites.retain(|sprite| sprite.id != "native-blink");
        retain_back(f, &common["back"]);
        draw_stat_shop_growth(f, meta, snapshot, growth);
        return;
    }
    hud(f, snapshot, "statShop", None);
    if n(view, "/purchases") >= 3 {
        f.sampled_mouse_release = true;
        body(f, common, s(meta, "/messages/completed"));
        delay(f, state, 2000, choose(n(view, "/exitIndex")));
        stat_shop_back(f, &common["back"], snapshot, ui);
        return;
    }
    f.sampled_mouse_release = true;
    f.required_resources
        .extend(["yes", "no"].map(|id| s(&common[id], "/resource").to_owned()));
    let selection = selected(state);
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
        hover(f, snapshot, n(offer, "/index"));
    }
    let entry = a(view, "/offers").iter().find(|v| {
        n(v, "/index")
            == if selection >= 0 {
                selection
            } else {
                description_index
            }
    });
    let retained_message = s(state, "/retainedMessage");
    let insufficient = s(meta, "/messages/insufficient");
    let greeting = if b(view, "/missionContact") && n(state, "/elapsed") < 4000 {
        "接头成功。中环区的情报已经交给你，请带回去交给委托人。"
    } else {
        s(meta, "/messages/greeting")
    };
    let message = if !error_message(ui).is_empty() {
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
    if let Some(entry) = entry.filter(|_| selection >= 0) {
        confirm(f, common, state, ui, selection, b(entry, "/disabled"));
        let mut shelf = state.clone();
        clear_stat_shop_selection(&mut shelf, "empty");
        f.controls.last_mut().unwrap().action = Action::Ui(UiAction::SetField {
            field: "_nativePanel".into(),
            value: shelf,
        });
    }
    stat_shop_back(f, &common["back"], snapshot, ui);
}
