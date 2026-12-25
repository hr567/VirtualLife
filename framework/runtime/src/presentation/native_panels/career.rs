use super::*;

pub(super) fn career(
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
        if ui
            .runtime
            .animations
            .get("native-career-intro")
            .is_some_and(|clock| clock.frame + 1 >= n(&meta["intro"], "/frameCount") as u32)
        {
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
            if !matches!(
                control.id.as_str(),
                "native-career-accepted" | "native-back"
            ) {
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
        exit.label = if b(view, "/enteringAdulthood") {
            "接受推荐职业"
        } else {
            "暂不择业"
        }
        .into();
    }
}
