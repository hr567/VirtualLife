use super::*;

pub(super) fn original_width(value: &str) -> u32 {
    value
        .chars()
        .map(|ch| if ch.is_ascii() { 8 } else { 16 })
        .sum()
}
pub(super) fn wrapped_height(value: &str, width: u32) -> u32 {
    let mut lines = 1;
    let mut x = 0;
    for ch in value.chars() {
        if ch == '\n' {
            lines += 1;
            x = 0;
            continue;
        }
        let cw = if ch.is_ascii() { 8 } else { 16 };
        if x + cw > width && x > 0 {
            lines += 1;
            x = 0;
        }
        x += cw;
    }
    lines * 16
}
pub(crate) fn choose_answer(index: usize) -> Action {
    Action::Ui(UiAction::SetField {
        field: "_competitionAnswer".into(),
        value: json!(index),
    })
}
pub(crate) fn submit_answer(index: usize) -> Action {
    game("competitionAction", "answer", Some(index))
}

pub(crate) fn selected_answer(ui: &PresentationState) -> usize {
    ui.profile["_competitionAnswer"]
        .as_u64()
        .unwrap_or(0)
        .min(3) as usize
}

pub(super) fn quiz(
    f: &mut SceneFrame,
    rules: &Value,
    state: &Value,
    ui: &PresentationState,
    confirmed: bool,
) {
    let r = &rules["rendering"];
    let phase = s(state, "/phase");
    let score_marker = s(r, "/quizScoreResources/0");
    bitmap(f, "competition-scorebar", &r["quizScoreBackground"], 25);
    positioned_bitmap(
        f,
        "competition-scoreicon",
        score_marker,
        n(r, "/quizScorePosition/x"),
        n(r, "/quizScorePosition/baseY")
            + n(state, "/exam/score") / 10 * n(r, "/quizScorePosition/stepY"),
        26,
    );
    if phase == "quizFeedback"
        && let Some(index) = animation(
            f,
            "competition-feedback",
            &state["feedback"][usize::from(b(state, "/lastCorrect"))],
            901,
        )
    {
        // 0044B7CC draws the retained text before the feedback FLC. Both
        // feedback clips use only BG01's retained entries 248, 250, 253, 255.
        f.sprites[index].palette = Some(s(r, "/background/resource").into());
    }
    if !["quizQuestion", "quizFeedback"].contains(&phase) {
        return;
    }
    let question = if phase == "quizFeedback" && !state["answeredQuestion"].is_null() {
        &state["answeredQuestion"]
    } else {
        &state["exam"]["current"]
    };
    let area = &r["quizText"];
    let x = n(area, "/x");
    let top = n(area, "/y");
    let width = n(area, "/width").max(1) as u32;
    let mut y = top;
    let prompt = s(question, "/question");
    let prompt_height = wrapped_height(prompt, width);
    text(
        f,
        "competition-question",
        prompt,
        Rect::new(x, y, width, prompt_height),
        [255; 4],
    );
    y += prompt_height as i32 + 16;
    let selected = selected_answer(ui);
    let highlight = if confirmed && n(state, "/exam/answered") < 10 {
        Some(0)
    } else if phase == "quizQuestion" {
        Some(selected)
    } else {
        None
    };
    for (index, answer) in a(question, "/options").iter().enumerate() {
        let answer = answer.as_str().unwrap_or("");
        let value = format!("   {}:{answer}", (b'A' + index as u8) as char);
        let height = wrapped_height(&value, width);
        let id = format!("competition-answer-{index}");
        if highlight == Some(index) {
            // 0044B20C uses the old A-row coordinates and the newly loaded answer width.
            let highlight_answer = if confirmed {
                s(state, "/exam/current/options/0")
            } else {
                answer
            };
            f.fills.push(SceneFill {
                id: "competition-answer-selection".into(),
                bounds: Rect::new(
                    x + 26,
                    y,
                    (original_width(highlight_answer) + 38).min(274),
                    16,
                ),
                // 0044B20C fills with index 10 after FENG_BA1.BMP installs entries 2..=141.
                palette: Some(score_marker.into()),
                palette_index: Some(10),
                z: 800,
                ..Default::default()
            });
            let mut selection = r["quizSelection"].clone();
            selection["x"] = json!(x);
            selection["y"] = json!(y);
            if let Some(index) = animation(f, QUIZ_SELECTION, &selection, 28) {
                let sprite = &mut f.sprites[index];
                use_display_white(sprite, r);
                // 0044B237 draws the same object after the feedback loop. Its
                // next index is committed only when this drawing is submitted.
                if let Some(clock) = ui
                    .runtime
                    .animations
                    .get(QUIZ_SELECTION)
                    .filter(|clock| clock.resource == sprite.resource_id)
                {
                    let interval = n(&selection, "/interval").max(1) as u64;
                    let count = n(&selection, "/frameCount").max(1) as u32;
                    let advance = !clock.initial && clock.elapsed_ms > interval;
                    sprite.frame = (clock.frame % count + u32::from(advance)) % count;
                }
            }
        }
        text(
            f,
            &format!("competition-answer-text-{index}"),
            value,
            Rect::new(x, y, width, height),
            [255; 4],
        );
        if phase == "quizQuestion" {
            control(
                f,
                &id,
                &format!("{}: {answer}", (b'A' + index as u8) as char),
                // Native answers use only their first 16-pixel line as a hit
                // target, even when their rendered text wraps to more lines.
                Rect::new(x, y, width, 16),
                if index == selected {
                    submit_answer(index)
                } else {
                    choose_answer(index)
                },
                &[],
            );
            let answer = f.controls.last_mut().unwrap();
            answer.double_click_bounds = Some(answer.bounds);
            answer.on_double_click = Some(submit_answer(index));
            control(
                f,
                &format!("competition-select-key-{index}"),
                "选择答案",
                Rect::default(),
                choose_answer(index),
                &[&format!("Key{}:up", (b'A' + index as u8) as char)],
            );
        }
        y += height as i32;
    }
    if phase == "quizQuestion" {
        f.sampled_mouse_double_click = true;
        control(
            f,
            "competition-answer-enter",
            "提交答案",
            Rect::default(),
            submit_answer(selected),
            &["Enter:up"],
        );
        control(
            f,
            "competition-answer-up",
            "上一答案",
            Rect::default(),
            choose_answer(selected.saturating_sub(1)),
            &["ArrowUp:up"],
        );
        control(
            f,
            "competition-answer-down",
            "下一答案",
            Rect::default(),
            choose_answer((selected + 1).min(3)),
            &["ArrowDown:up"],
        );
        // 0044B02E..0044B0DE: these key-down edges play sound only. Letter
        // releases and mouse selection do not play the keyboard selection cue.
        for (key, kind) in [
            ("Enter", "confirm"),
            ("ArrowUp", "select"),
            ("ArrowDown", "select"),
        ] {
            control(
                f,
                &format!("competition-key-sound-{key}"),
                "答题按键声音",
                Rect::default(),
                Action::Ui(UiAction::SetField {
                    field: "_nativeQuizKeySound".into(),
                    value: json!({"frame":ui.runtime.frame_number,"kind":kind,"screen":"competition"}),
                }),
                &[key],
            );
        }
    }
}
