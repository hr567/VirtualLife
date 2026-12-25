use super::*;

pub(super) fn menu(
    f: &mut SceneFrame,
    rules: &Value,
    state: &Value,
    snapshot: &Value,
    ui: &PresentationState,
) {
    let r = &rules["rendering"];
    bitmap(f, "competition-menu-title", &r["menuTitle"], 10);
    bitmap(f, "competition-menu-host", &r["menuHost"], 11);
    let mut commentary = s(snapshot, "/pending/text");
    for (index, meta) in a(r, "/menuButtons").iter().enumerate() {
        let id = format!("competition-menu-{index}");
        let width = n(meta, "/width").max(0) as u32;
        let height = n(meta, "/height").max(0) as u32;
        let frame = if ui.pressed.as_deref() == Some(&id) {
            2
        } else if ui.hover.as_deref() == Some(&id) {
            1
        } else {
            0
        };
        let k = sprite(
            f,
            &id,
            s(meta, "/resource"),
            n(meta, "/x"),
            n(meta, "/y"),
            12,
        );
        f.sprites[k].source = Some(Rect::new(0, frame * height as i32, width, height));
        f.sprites[k].width = Some(width);
        f.sprites[k].height = Some(height);
        control(
            f,
            &id,
            ["造型大赛", "飞人大赛", "智力大赛"][index.min(2)],
            Rect::new(n(meta, "/x"), n(meta, "/y"), width, height),
            game("competitionAction", "choose", Some(index)),
            &[],
        );
        if ui.hover.as_deref() == Some(&id) {
            commentary = rules["menu"][(n(state, "/stage") - 2).clamp(0, 2) as usize][index + 1]
                .as_str()
                .unwrap_or(commentary);
        }
    }
    textbox(f, "competition-commentary", commentary, &r["menuText"]);
}

pub(super) fn beauty_score_handoff(contest: &Value) -> bool {
    a(contest, "/layers").is_empty()
        && (s(contest, "/phase") == "walkIn" && n(contest, "/contestant") > 0
            || s(contest, "/phase") == "podium")
}

pub(super) fn portrait_panels(f: &mut SceneFrame, rules: &Value, state: &Value, running: bool) {
    let r = &rules["rendering"];
    let palette = if running {
        running_palette(rules, state)
    } else {
        s(rules, "/beautyStage/resource")
    };
    let resources = if running {
        &rules["running"]["rendering"]
    } else {
        r
    };
    let sex = n(state, "/sex").clamp(0, 1) as usize;
    let stage = (n(state, "/stage") - 2).clamp(0, 2) as usize;
    let contest = if running {
        &state["running"]
    } else {
        &state["beauty"]
    };
    let contestant = n(contest, "/contestant");
    let walking = match s(contest, "/phase") {
        // After a score timeout the outer loop draws its last frame before
        // entering the next walk. The walk has no layers on that frame.
        "walkIn" => !beauty_score_handoff(contest),
        "pose" | "walkOut" | "afterWalk" => true,
        _ => false,
    };
    for index in 0..4 {
        let active = if running {
            n(contest, "/displayedContestant") == index as i32
        } else {
            // 0044AD70 uses the first portrait for every contestant outside the walk loop.
            !walking || contestant == index as i32
        };
        let variants = if index == 0 {
            &resources[if running {
                "playerPortraits"
            } else {
                "beautyPlayerPortraits"
            }][sex][stage]
        } else {
            &resources[if running {
                "otherPortraits"
            } else {
                "beautyOtherPortraits"
            }][index - 1]
        };
        let resource = variants[usize::from(!active)].as_str().unwrap_or("");
        let (x, y) = pair(&r["portraitPositions"][index]);
        let portrait = positioned_bitmap(
            f,
            &format!("competition-portrait-{index}"),
            resource,
            x,
            y,
            21,
        );
        let (x, y) = pair(&r["scorePanelPositions"][index]);
        let panel = positioned_bitmap(
            f,
            &format!("competition-panel-{index}"),
            s(r, "/scorePanelResource"),
            x,
            y,
            22,
        );
        use_contest_palette(&mut f.sprites[portrait], r, palette);
        // 00447162 constructs FE_NA_B before either contest changes the display palette.
        f.sprites[panel].index_map = vec![[222, 192], [223, 249], [228, 24]];
        use_contest_palette(&mut f.sprites[panel], r, palette);
        let (x, y) = pair(&r["scoreNamePositions"][index]);
        let (sx, sy) = pair(&r["scoreValuePositions"][index]);
        label(
            f,
            &format!("competition-name-label-{index}"),
            resources["scoreLabels"][0].as_str().unwrap_or(""),
            x - 40,
            y,
            12,
            false,
        );
        label(
            f,
            &format!("competition-score-label-{index}"),
            resources["scoreLabels"][1].as_str().unwrap_or(""),
            sx - 40,
            sy,
            12,
            false,
        );
        let name = if index == 0 {
            s(state, "/name")
        } else {
            rules[if running {
                "runningOpponents"
            } else {
                "beautyOpponents"
            }][sex][index - 1]
                .as_str()
                .unwrap_or("")
        };
        label(
            f,
            &format!("competition-name-{index}"),
            name,
            x,
            y,
            12,
            false,
        );
        let scored = if running {
            (index as i32) < n(contest, "/displayedContestant")
        } else {
            // 0044ADC8 reads the count advanced after the 2-second score display.
            (index as i32) < contestant
        };
        if scored {
            let score = if running {
                let value = n(contest, &format!("/displayedTimes/{index}"));
                format!("{:02}'{}", value / 10, value % 10)
            } else {
                n(contest, &format!("/totals/{index}")).to_string()
            };
            label(
                f,
                &format!("competition-score-{index}"),
                score,
                sx,
                sy,
                12,
                false,
            );
        }
    }
}
pub(super) fn podium(f: &mut SceneFrame, rules: &Value, state: &Value, running: bool) {
    let contest = if running {
        &state["running"]
    } else {
        &state["beauty"]
    };
    if s(contest, "/phase") != "podium" {
        return;
    }
    let sex = n(state, "/sex").clamp(0, 1) as usize;
    let first = (if running { 4 } else { 3 } - n(contest, "/podiumPlace")).clamp(0, 3) as usize;
    for place in first..3 {
        let winner = n(contest, &format!("/winners/{place}")).clamp(0, 3) as usize;
        let name = if winner == 0 {
            s(state, "/name")
        } else {
            rules[if running {
                "runningOpponents"
            } else {
                "beautyOpponents"
            }][sex][winner - 1]
                .as_str()
                .unwrap_or("")
        };
        let (x, y) = pair(&rules["rendering"]["podiumNamePositions"][place]);
        label(
            f,
            &format!("competition-podium-name-{place}"),
            name,
            x,
            y,
            16,
            true,
        );
    }
}
pub(super) fn beauty(f: &mut SceneFrame, rules: &Value, state: &Value) {
    portrait_panels(f, rules, state, false);
    let contest = &state["beauty"];
    let layers = a(contest, "/layers");
    let arrival = (layers.is_empty() && s(contest, "/phase") == "walkIn").then(|| {
        // Draw the walk-in before the next competition tick moves the contestant.
        let index = n(contest, "/contestant").clamp(0, 3) as usize;
        let mut actor = contest["actors"][index][0].clone();
        actor["x"] = json!(contest["walkX"].as_f64().unwrap_or(435.0) as i32);
        actor["y"] = contest["walkY"].clone();
        [contest["stage"].clone(), actor]
    });
    let layers = arrival
        .as_ref()
        .map(|layers| layers.as_slice())
        .unwrap_or(layers);
    for (index, layer) in layers.iter().enumerate() {
        animation(
            f,
            &format!("competition-beauty-{index}"),
            layer,
            30 + index as i32,
        );
    }
    if s(contest, "/phase") == "scores" {
        let contestant = n(contest, "/contestant").clamp(0, 3) as usize;
        for judge in 0..3 {
            let (x, y) = pair(&rules["rendering"]["judgeScorePositions"][judge]);
            label(
                f,
                &format!("competition-judge-score-{judge}"),
                contest["scores"][contestant][judge].to_string(),
                x,
                y,
                16,
                false,
            );
        }
    }
    podium(f, rules, state, false);
}
pub(super) fn running(f: &mut SceneFrame, rules: &Value, state: &Value) {
    let contest = &state["running"];
    let rendering = &rules["rendering"];
    let host = s(rendering, "/hostAnimation/resource");
    let cleared = b(contest, "/clearedFrame");
    let panels = b(contest, "/showScorePanels");
    if panels && !cleared {
        portrait_panels(f, rules, state, true);
    }
    for (index, layer) in a(contest, "/layers").iter().enumerate() {
        let early = if cleared {
            0
        } else if panels {
            2
        } else {
            1
        };
        let z = if index < early {
            index as i32 + 2
        } else {
            index as i32 + 30
        };
        if let Some(sprite) = animation(f, &format!("competition-running-{index}"), layer, z)
            && f.sprites[sprite].resource_id == host
        {
            use_display_white(&mut f.sprites[sprite], rendering);
        }
    }
    podium(f, rules, state, true);
    if n(contest, "/contestant") == 0 && ["preparing", "running"].contains(&s(contest, "/phase")) {
        for (index, (step, key, label)) in [
            ("left", "ArrowLeft", "左步加速"),
            ("right", "ArrowRight", "右步加速"),
        ]
        .into_iter()
        .enumerate()
        {
            let action = game("competitionAction", step, None);
            control(
                f,
                &format!("competition-run-{step}"),
                label,
                Rect::new(index as i32 * 320, 0, 320, 480),
                action.clone(),
                &[key],
            );
            let control = f.controls.last_mut().unwrap();
            control.on_press = Some(action);
            control.touch_only = true;
        }
    }
}
