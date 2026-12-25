use super::*;

pub(super) fn compose_round(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
    confirmed: bool,
) {
    let state = &snapshot["pending"]["state"];
    let phase = s(state, "/phase");
    let rules = &c.rules["competition"];
    let rendering = &rules["rendering"];
    let black = phase == "rankPrize" || phase == "running" && b(state, "/running/clearedFrame");
    f.blank_while_loading = matches!(phase, "opening" | "quizIntro");
    f.hold_while_loading = matches!(
        phase,
        "arrival"
            | "menu"
            | "intro"
            | "beauty"
            | "running"
            | "quizQuestion"
            | "quizFeedback"
            | "quizResult"
            | "moneyPrize"
            | "rankPrize"
    );
    if matches!(
        phase,
        "menu" | "quizIntro" | "quizQuestion" | "quizFeedback" | "quizResult"
    ) {
        // 004470B0 loads both samples before the competition menu. A key press
        // must not start a resource load that can swallow its release.
        f.required_resources.extend(
            ["/sounds/select", "/sounds/confirm"]
                .into_iter()
                .map(|path| s(c.native_school(), path))
                .filter(|resource| !resource.is_empty())
                .map(str::to_owned),
        );
    }
    if phase == "quizIntro" {
        // Prepare the score display before the welcome screen can accept input.
        f.required_resources.extend(
            [
                s(rendering, "/quizScoreBackground/resource"),
                s(rendering, "/quizScoreResources/0"),
            ]
            .into_iter()
            .filter(|resource| !resource.is_empty())
            .map(str::to_owned),
        );
    }
    if matches!(
        phase,
        "arrival" | "opening" | "running" | "rankPrize" | "moneyPrize"
    ) {
        f.requests.push(SceneRequest::CursorHidden(true));
    }
    if phase == "arrival" {
        super::super::map::compose(f, c, snapshot, ui);
        // Arrival overlays the currently displayed map. Its old controls cannot remain active.
        f.controls.clear();
    } else if !black {
        let background = if phase == "intro" {
            rules["rendering"]["introBackgrounds"][n(state, "/sex").clamp(0, 1) as usize]
                [(n(state, "/introPage") - 1).clamp(0, 3) as usize]
                .as_str()
                .unwrap_or("")
        } else {
            s(rendering, "/background/resource")
        };
        let index = sprite(f, "competition-background", background, 0, 0, 0);
        let backdrop = &mut f.sprites[index];
        backdrop.transparent = Transparency::Opaque;
        match phase {
            "beauty" => {
                // 0044845B constructs the surface with MOA01's palette. The stage
                // palette installed at 0044A5DA recolours the resulting indices.
                backdrop.index_map = vec![[227, 16], [255, 64]];
                use_contest_palette(backdrop, rendering, s(rules, "/beautyStage/resource"));
            }
            "running" => {
                // 00448FB1 constructs the backdrop with RUA01's palette.
                backdrop.index_map = vec![
                    [226, 53],
                    [227, 53],
                    [228, 58],
                    [229, 94],
                    [230, 2],
                    [231, 161],
                ];
                use_contest_palette(backdrop, rendering, running_palette(rules, state));
            }
            "opening" | "menu" | "quizIntro" | "quizQuestion" | "quizFeedback" | "quizResult"
            | "moneyPrize" => {
                // 00446E97 constructs with BV201A.BMP. The resulting indices
                // survive the later palette writes and never use entries 2..=201.
                backdrop.palette = Some(background.into());
                backdrop.index_map = vec![
                    [226, 204],
                    [227, 204],
                    [228, 204],
                    [229, 217],
                    [230, 217],
                    [231, 232],
                ];
                if phase != "moneyPrize" {
                    let host = if phase == "opening" {
                        "install/harvest/bv201a.bmp"
                    } else {
                        s(rendering, "/hostAnimation/resource")
                    };
                    backdrop.palette_sections.push((host.into(), 202, 231));
                }
            }
            _ => {}
        }
    }
    f.tick = Some(json!({"type":"competitionTick"}));
    if phase == "rankPrize"
        && state["animation"]["frame"]
            .as_i64()
            .zip(state["animation"]["frameCount"].as_i64())
            .is_some_and(|(frame, count)| frame + 1 == count)
    {
        f.submission = Some(RANK_END_SUBMISSION);
        if n(state, "/prize") > 0 {
            f.hold_on_exit = true;
        }
    }
    if phase == "menu" {
        menu(f, rules, state, snapshot, ui);
    } else if [
        "intro",
        "beauty",
        "running",
        "quizIntro",
        "quizQuestion",
        "quizFeedback",
        "quizResult",
    ]
    .contains(&phase)
        && !black
    {
        bitmap(f, "competition-talk", &rendering["talkBackground"], 1);
        if phase != "running" {
            let host = &rendering["hostAnimation"];
            if let Some(index) = animation(f, "competition-host", host, 2) {
                use_display_white(&mut f.sprites[index], rendering);
                f.sprites[index].playback = Some(Playback {
                    interval_ms: n(host, "/interval").max(1) as u32,
                    max_advances: 1,
                    ..Default::default()
                });
            }
        }
        let commentary = if phase == "beauty" && beauty_score_handoff(&state["beauty"]) {
            // 0044A99E draws the existing buffer before 0044AC89/0044ACB9 replace it.
            s(rules, "/beautyText/4")
        } else {
            s(snapshot, "/pending/text")
        };
        textbox(
            f,
            "competition-commentary",
            commentary,
            &rendering["talkText"],
        );
    }
    if phase == "moneyPrize" {
        if n(state, "/prize") > 0 {
            f.hold_on_exit = true;
        }
        let mut opening = rules["openingAnimation"].clone();
        opening["frame"] = json!((n(&opening, "/frameCount") - 1).max(0));
        animation(f, "competition-opening", &opening, 19);
    }
    let animation_layer = match phase {
        // 00419511 draws the balloon over the completed map and HUD.
        "arrival" => 901,
        // 0044C2A1 draws the retained FLC before the title and menu.
        "menu" => 9,
        _ => 20,
    };
    animation(f, "competition-main", &state["animation"], animation_layer);
    match phase {
        "beauty" => beauty(f, rules, state),
        "running" => running(f, rules, state),
        "quizQuestion" | "quizFeedback" | "quizResult" => quiz(f, rules, state, ui, confirmed),
        _ => {}
    }
    if ["intro", "quizIntro", "quizResult"].contains(&phase) {
        control(
            f,
            "competition-continue",
            "继续比赛",
            Rect::new(0, 0, 640, 480),
            game("competitionAction", "continue", None),
            &["Enter"],
        );
    }
    audio(f, rules, state);
}
