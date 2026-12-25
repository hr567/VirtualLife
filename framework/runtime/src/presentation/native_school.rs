//! Native high-school examination, recovered from 0043e030/0043f100/0043ed90.
use super::*;

const RESULT_LAYERS: [&str; 3] = [
    "school-result-background",
    "school-result-door",
    "school-result-band",
];

pub(super) fn owns_result(snapshot: &Value, ui: &PresentationState) -> bool {
    s(snapshot, "/nativeView/kind") != "schoolExam" && ui.profile["_nativeSchool"]["active"] == true
}

fn choose(index: i32) -> Action {
    Action::Game(json!({"type":"chooseOption","index":index}))
}
fn state(snapshot: &Value, ui: &PresentationState) -> Value {
    let current = &ui.profile["_nativeSchool"];
    if current["active"] == true {
        let mut current = current.clone();
        let phase = match s(&current, "/phase") {
            "resultBlank" => Some("resultOpening"),
            "resultShake" | "resultPalette" => Some("result"),
            _ => None,
        };
        if let Some(phase) = phase {
            next(&mut current, phase);
            if let Some(fields) = current.as_object_mut() {
                fields.remove("resultStageFrames");
                fields.remove("shakeFrame");
            }
        }
        return current;
    }
    if s(snapshot, "/nativeView/kind") != "schoolExam" {
        return Value::Null;
    }
    json!({"active":true,"phase":if b(snapshot,"/nativeView/started"){"slide"}else{"entrance"},"view":snapshot["nativeView"],"selection":0,"elapsed":0,"x":0,"y":3,"panelX":400,"seenAnswer":ui.profile["_schoolAnswerEvent"]["revision"],"name":snapshot["player"]["name"]})
}
fn set(state: &Value, key: &str, value: Value) -> Action {
    let mut state = state.clone();
    state[key] = value;
    state["elapsed"] = json!(0);
    Action::Ui(UiAction::SetField {
        field: "_nativeSchool".into(),
        value: state,
    })
}
fn animation(f: &mut SceneFrame, id: &str, v: &Value, once: bool, z: i32) {
    if let Some(i) = image(f, id, v, z) {
        f.sprites[i].frame_count = v["frameCount"].as_u64().map(|v| v as u32);
        f.sprites[i].playback = Some(Playback {
            interval_ms: n(v, "/interval").max(1) as u32,
            once,
            max_advances: 1,
            immediate: true,
        });
    }
}
fn ended(ui: &PresentationState, id: &str, v: &Value) -> bool {
    ui.runtime
        .animations
        .get(id)
        .is_some_and(|clock| clock.frame + 1 >= n(v, "/frameCount") as u32)
}
fn passed(st: &Value) -> bool {
    n(st, "/score") >= 60
}

fn box_text(f: &mut SceneFrame, id: &str, value: impl Into<String>, v: &Value, color: [u8; 4]) {
    text(
        f,
        id,
        value,
        Rect::new(
            n(v, "/x"),
            n(v, "/y"),
            n(v, "/width") as u32,
            n(v, "/height") as u32,
        ),
        color,
    );
    let t = f.texts.last_mut().unwrap();
    t.z = 20;
    t.font = TextFont::Gdi {
        size: 16,
        bold: true,
    };
    t.line_height = 16;
    t.clip = Some(t.bounds);
}
fn button(
    f: &mut SceneFrame,
    id: &str,
    v: &Value,
    action: Action,
    label: &str,
    ui: &PresentationState,
) {
    let i = image(f, id, v, 30).unwrap();
    let sp = &mut f.sprites[i];
    sp.frame_count = Some(3);
    sp.height = Some(n(v, "/frameHeight") as u32);
    sp.frame = if ui.pressed.as_deref() == Some(id) {
        2
    } else if ui.hover.as_deref() == Some(id) {
        1
    } else {
        0
    };
    let r = Rect::new(sp.x, sp.y, sp.width.unwrap_or(59), sp.height.unwrap_or(25));
    control(f, id, label, r, action, &[]);
}
fn next(state: &mut Value, phase: &str) {
    state["phase"] = json!(phase);
    state["elapsed"] = json!(0);
}
pub(super) fn update(
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &mut PresentationState,
    elapsed_ms: u32,
) {
    if ui.screen != Screen::Game {
        return;
    }
    let mut st = state(snapshot, ui);
    if st.is_null() {
        return;
    }
    let phase = s(&st, "/phase").to_owned();
    let active = s(snapshot, "/nativeView/kind") == "schoolExam";
    st["elapsed"] = json!(st["elapsed"].as_u64().unwrap_or(0) + u64::from(elapsed_ms));
    let event = &ui.profile["_schoolAnswerEvent"];
    if event["revision"] != st["seenAnswer"]
        && !event.is_null()
        && event["answer"]["answered"].as_i64().unwrap_or(0) > n(&st, "/view/answered") as i64
    {
        st["seenAnswer"] = event["revision"].clone();
        st["feedback"] = event["previousView"].clone();
        st["correct"] = event["answer"]["correct"].clone();
        st["score"] = event["answer"]["score"].clone();
        st["answered"] = event["answer"]["answered"].clone();
        st["selection"] = json!(0);
        if active {
            st["view"] = snapshot["nativeView"].clone();
        }
        next(&mut st, "feedback");
    } else {
        let meta = c.native_school();
        match phase.as_str() {
            "entrance" => {
                let next_x = (n(&st, "/x") + 8).min(70);
                let next_y = (n(&st, "/y") + 4).min(38);
                if (next_x, next_y) == (70, 38) {
                    next(&mut st, "intro");
                } else {
                    st["x"] = json!(next_x);
                    st["y"] = json!(next_y);
                }
            }
            "intro" if n(&st, "/elapsed") >= 10000 => next(&mut st, "invite"),
            "invite" if active && b(snapshot, "/nativeView/started") => {
                st["view"] = snapshot["nativeView"].clone();
                next(&mut st, "slide");
            }
            "slide" => {
                st["panelX"] = json!((n(&st, "/panelX") - 1).max(289));
                if n(&st, "/panelX") == 289 {
                    next(&mut st, "question");
                }
            }
            "feedback" => {
                let right = b(&st, "/correct");
                let v = &meta[if right { "correct" } else { "wrong" }];
                if ended(ui, "school-feedback", v) {
                    if n(&st, "/answered") >= 10 {
                        next(&mut st, "resultOpening");
                    } else {
                        next(&mut st, "question");
                    }
                }
            }
            "resultOpening" if ended(ui, RESULT_LAYERS[1], &meta["resultAnimations"][1]) => {
                next(&mut st, "resultBand");
            }
            "resultBand" => {
                let part = if passed(&st) { 2 } else { 3 };
                if ended(ui, RESULT_LAYERS[2], &meta["resultAnimations"][part]) {
                    next(&mut st, "result");
                }
            }
            "result" => {
                let v = &meta[if passed(&st) { "win" } else { "lost" }];
                if ended(ui, "school-result-final", v) {
                    st["active"] = json!(false);
                    next(&mut st, "done");
                }
            }
            _ => {}
        }
    }
    if active && phase == "entrance" && b(snapshot, "/nativeView/started") {
        st["view"] = snapshot["nativeView"].clone();
        next(&mut st, "slide");
    }
    if !active && matches!(s(&st, "/phase"), "invite" | "intro" | "entrance") {
        st["active"] = json!(false);
    }
    ui.profile["_nativeSchool"] = st;
}
fn rows(text: &str, width: i32) -> i32 {
    let mut x = 0;
    let mut rows = 1;
    for ch in text.chars() {
        if ch == '\n' {
            rows += 1;
            x = 0;
            continue;
        }
        let w = if ch.is_ascii() { 8 } else { 16 };
        if x + w > width {
            rows += 1;
            x = 0;
        }
        x += w;
    }
    rows
}

fn compose_result(f: &mut SceneFrame, meta: &Value, st: &Value, phase: &str) {
    f.requests.push(SceneRequest::CursorHidden(true));
    let animations = &meta["resultAnimations"];
    let band = if passed(st) { 2 } else { 3 };
    let result = &meta[if passed(st) { "win" } else { "lost" }];
    if phase == "result" {
        f.palette_sections
            .push((s(result, "/resource").into(), 1, 255));
        animation(f, "school-result-final", result, true, 0);
    } else {
        f.palette_sections
            .push((s(&animations[0], "/resource").into(), 1, 255));
        animation(f, RESULT_LAYERS[0], &animations[0], false, 0);
        animation(f, RESULT_LAYERS[1], &animations[1], true, 1);
        if phase == "resultBand" {
            animation(f, RESULT_LAYERS[2], &animations[band], true, 2);
        }
    }
}

pub(super) fn compose(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
) -> bool {
    let st = state(snapshot, ui);
    if st.is_null() || st["active"] != true {
        return false;
    }
    f.hold_on_exit = true;
    let meta = c.native_school();
    let phase = s(&st, "/phase");
    let visited = snapshot
        .pointer("/nativeView/visited")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| b(&st, "/view/visited"));
    f.key = format!("school:{phase}:{}", n(&st, "/view/answered"));
    f.palette = Some(s(meta, "/background/resource").into());
    sound(f, "school-music", s(meta, "/music"), true, 0);
    if phase.starts_with("result") {
        compose_result(f, meta, &st, phase);
        return finish(f, meta);
    }
    for section in a(meta, "/paletteSections") {
        f.palette_sections.push((
            s(section, "/resource").into(),
            n(section, "/first") as u8,
            n(section, "/last") as u8,
        ));
    }
    image(f, "school-background", &meta["background"], 0);
    let mut actor = meta["presenter"].clone();
    let (x, y) = if phase == "entrance" {
        (n(&st, "/x"), n(&st, "/y"))
    } else {
        // The original writes the presenter position before advancing the
        // entrance counters that put the text on screen at (70, 38).
        (64, 35)
    };
    actor["x"] = json!(x);
    actor["y"] = json!(y);
    animation(f, "school-presenter", &actor, false, 2);
    if matches!(phase, "entrance" | "intro" | "invite") {
        if phase != "invite" {
            sound(f, "school-intro-voice", s(meta, "/sounds/intro"), true, 0);
        }
        if phase != "entrance" {
            box_text(
                f,
                "school-introduction",
                s(
                    meta,
                    if phase == "invite" {
                        if visited {
                            "/messages/repeat"
                        } else {
                            "/messages/invite"
                        }
                    } else {
                        "/messages/intro"
                    },
                ),
                &meta["introText"],
                [255; 4],
            );
        }
        if phase == "intro" {
            control(
                f,
                "school-intro-next",
                "继续",
                Rect::new(0, 0, 640, 480),
                set(&st, "phase", json!("invite")),
                &["Enter"],
            );
            // 0043f4b7 tests the held mouse, and 0043f4c8 tests Enter down.
            // The introduction therefore ends on press, before a release.
            let ctl = f.controls.last_mut().unwrap();
            ctl.on_press = Some(ctl.action.clone());
            ctl.native_held = true;
        }
        if phase == "invite" {
            button(f, "school-start", &meta["yes"], choose(0), "参加考试", ui);
            button(
                f,
                "school-decline",
                &meta["no"],
                choose(1),
                "放弃考试，进入社会",
                ui,
            );
        }
        return finish(f, meta);
    }
    let mut panel = meta["questionPanel"].clone();
    panel["x"] = json!(if phase == "slide" {
        n(&st, "/panelX")
    } else {
        289
    });
    image(f, "school-question-panel", &panel, 3);
    if phase == "slide" {
        return finish(f, meta);
    }
    let view = if phase == "feedback" {
        &st["feedback"]
    } else {
        &st["view"]
    };
    let question = &view["currentQuestion"];
    // 0045e552 preserves the source LF. 0045bae0 adds tmHeight both for
    // that LF and once after every append; the separate 21-space append adds
    // another row before the four answers.
    let prompt = s(question, "/prompt");
    let mut y = 146;
    box_text(
        f,
        "school-question",
        prompt,
        &json!({"x":300,"y":y,"width":240,"height":232}),
        [0, 255, 255, 255],
    );
    y += (rows(prompt, 240) + 2) * 16;
    let selection = n(&st, "/selection").clamp(0, 3);
    let mut selected_y = y;
    let mut selected_width = 54;
    for (i, option) in a(question, "/options").iter().enumerate() {
        let value = s(option, "/text");
        let rendered = format!(
            "{}{}",
            meta["answerPrefixes"][i].as_str().unwrap_or(""),
            value
        );
        let h = (rows(&rendered, 240) + 1) * 16;
        let top = y;
        box_text(
            f,
            &format!("school-answer-text-{i}"),
            rendered.clone(),
            &json!({"x":300,"y":top,"width":240,"height":h}),
            [0, 255, 255, 255],
        );
        if phase == "question" {
            if selection == i as i32 {
                selected_y = top;
                let encoded = format!("{rendered}\n");
                let (bytes, _, _) = encoding_rs::GBK.encode(&encoded);
                selected_width = (bytes.len() as i32 * 8 - 32).min(186) + 54;
            }
            control(
                f,
                &format!("school-answer-{i}"),
                value,
                Rect::new(300, top, 240, 16),
                if selection == i as i32 {
                    choose(n(option, "/index"))
                } else {
                    set(&st, "selection", json!(i))
                },
                &[],
            );
            let ctl = f.controls.last_mut().unwrap();
            // 0043ee18 selects on release and submits only if already selected;
            // 0043ee75 separately accepts a double click. Hover is read-only.
            ctl.double_click_bounds = Some(ctl.bounds);
            ctl.on_double_click = Some(choose(n(option, "/index")));
            control(
                f,
                &format!("school-key-{i}"),
                &format!("选择答案 {}", (b'A' + i as u8) as char),
                Rect::new(0, 0, 0, 0),
                set(&st, "selection", json!(i)),
                &[&format!("Key{}:up", (b'A' + i as u8) as char)],
            );
        }
        y += h;
    }
    for (id, value, x, y) in [
        ("name", s(&st, "/name").to_owned(), 349, 104),
        (
            "score",
            if phase == "feedback" {
                n(&st, "/score")
            } else {
                n(view, "/score")
            }
            .to_string(),
            457,
            104,
        ),
        (
            "answered",
            if phase == "feedback" {
                n(&st, "/answered")
            } else {
                n(view, "/answered")
            }
            .to_string(),
            506,
            359,
        ),
        ("total", "10".into(), 525, 368),
    ] {
        text(
            f,
            &format!("school-{id}"),
            value,
            Rect::new(x, y, 100, 18),
            [0, 0, 0, 255],
        );
        f.texts.last_mut().unwrap().font = TextFont::Gdi {
            size: 16,
            bold: true,
        };
    }
    if phase == "feedback" {
        animation(
            f,
            "school-feedback",
            &meta[if b(&st, "/correct") {
                "correct"
            } else {
                "wrong"
            }],
            true,
            50,
        );
    } else {
        f.fills.push(SceneFill {
            id: "school-selected-answer".into(),
            bounds: Rect::new(
                326,
                selected_y,
                selected_width.saturating_sub(26) as u32,
                16,
            ),
            palette: Some(s(meta, "/background/resource").into()),
            palette_index: Some(2),
            z: 4,
            ..Default::default()
        });
        let mut select = meta["selector"].clone();
        select["x"] = json!(300);
        select["y"] = json!(selected_y);
        animation(f, "school-selector", &select, false, 5);
        let options = a(question, "/options");
        let actual = options
            .get(selection as usize)
            .map_or(selection, |v| n(v, "/index"));
        control(
            f,
            "school-submit",
            "提交答案",
            Rect::new(0, 0, 0, 0),
            choose(actual),
            &["Enter:up"],
        );
        for (id, delta, key) in [("up", -1, "ArrowUp:up"), ("down", 1, "ArrowDown:up")] {
            control(
                f,
                &format!("school-{id}"),
                if delta < 0 {
                    "上一个答案"
                } else {
                    "下一个答案"
                },
                Rect::new(0, 0, 0, 0),
                set(&st, "selection", json!((selection + delta).clamp(0, 3))),
                &[key],
            );
        }
        // 0043eef4 / 0043ef39 / 0043ef7b play on key down. Selection and
        // submission above wait for key up; letters and mouse clicks are silent.
        for (id, key, kind) in [
            ("up", "ArrowUp", "select"),
            ("down", "ArrowDown", "select"),
            ("confirm", "Enter", "confirm"),
        ] {
            control(
                f,
                &format!("school-key-sound-{id}"),
                "考试按键音效",
                Rect::new(0, 0, 0, 0),
                Action::Ui(UiAction::SetField {
                    field: "_nativeQuizKeySound".into(),
                    value: json!({"frame":ui.runtime.frame_number,"kind":kind,"screen":"school"}),
                }),
                &[key],
            );
        }
    }
    finish(f, meta)
}
fn finish(f: &mut SceneFrame, meta: &Value) -> bool {
    for sprite in &mut f.sprites {
        if let Some(mapping) = meta["gdiIndexMaps"][&sprite.resource_id].as_array() {
            sprite.index_map = mapping
                .iter()
                .map(|pair| [n(pair, "/0") as u8, n(pair, "/1") as u8])
                .collect();
        }
    }
    true
}

#[cfg(all(test, framework_regression))]
crate::regression!("presentation/native_school");
