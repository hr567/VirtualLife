//! Evaluation scroll, timed movies, credits and original reincarnation controls.
use super::*;

fn color(value: &str) -> [u8; 4] {
    let hex = value.trim_start_matches('#');
    if hex.len() == 6
        && let Ok(value) = u32::from_str_radix(hex, 16)
    {
        return [(value >> 16) as u8, (value >> 8) as u8, value as u8, 255];
    }
    [255, 255, 255, 255]
}
fn clip(value: &Value) -> Rect {
    Rect::new(
        n(value, "/0"),
        n(value, "/1"),
        (n(value, "/2") - n(value, "/0")).max(0) as u32,
        (n(value, "/3") - n(value, "/1")).max(0) as u32,
    )
}
fn timed_sound(f: &mut SceneFrame, id: &str, resource: &str, time_ms: u64, looped: bool) {
    sound(f, id, resource, looped, 0);
    if let Some(last) = f.sounds.last_mut()
        && last.id == id
    {
        last.position_ms = Some(time_ms);
    }
}
fn key_release(f: &mut SceneFrame, id: &str, label: &str, keys: &[&str], down: &str, up: &str) {
    control(
        f,
        id,
        label,
        Rect::new(-1, -1, 0, 0),
        game("endingAction", down, None),
        keys,
    );
    f.controls.last_mut().unwrap().on_release = Some(game("endingAction", up, None));
}

pub(super) fn compose(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
) {
    let st = &snapshot["pending"]["state"];
    let phase = s(st, "/phase");
    let rules = &c.rules["epilogue"];
    if matches!(phase, "summary" | "movie" | "credits" | "endImage") {
        f.requests.push(SceneRequest::CursorHidden(true));
    }
    match phase {
        "summary" => {
            f.hold_on_exit = true;
            summary(f, &st["summary"], &c.rules["endingSummary"]);
            control(
                f,
                "ending-summary-continue",
                "继续结局",
                Rect::new(0, 0, 640, 480),
                game("endingAction", "continue", None),
                &[],
            );
            key_release(
                f,
                "ending-summary-speed",
                "加速人生评价",
                &["KeyS"],
                "sDown",
                "sUp",
            );
            control(
                f,
                "ending-summary-skip",
                "跳过人生评价",
                Rect::new(-1, -1, 0, 0),
                game("endingAction", "escape", None),
                &["Escape:up"],
            );
            timed_sound(
                f,
                "ending-summary-music",
                s(&c.rules["endingSummary"], "/music"),
                n(&st["summary"], "/clockMs").max(0) as u64,
                true,
            );
        }
        "movie" => movie(f, st, rules),
        "credits" => credits(f, &st["credits"], rules),
        "endImage" => {
            let image_meta = &rules["credits"]["end"];
            if let Some(index) = image(f, "ending-end-image", image_meta, 0) {
                f.sprites[index].x = (640 - n(image_meta, "/width")) / 2;
                f.sprites[index].y = (480 - n(image_meta, "/height")) / 2;
                f.sprites[index].transparent = Transparency::Opaque;
                f.palette = Some(f.sprites[index].resource_id.clone());
                f.hold_on_exit = true;
                f.hold_while_loading = true;
            }
            control(
                f,
                "ending-end-continue",
                "继续",
                Rect::new(0, 0, 640, 480),
                game("endingAction", "continue", None),
                &["Enter", "Space", "Escape", "MouseLeft", "MouseRight"],
            );
            // 00452D89 / 00452D90 read the two held-button fields directly.
            f.controls.last_mut().unwrap().native_held = true;
        }
        "reincarnation" => reincarnation(f, &rules["choice"], ui),
        _ => {}
    }
    if !matches!(phase, "endImage" | "reincarnation" | "finished") {
        f.tick = Some(json!({"type":"endingTick"}));
    }
}

fn summary(f: &mut SceneFrame, st: &Value, rules: &Value) {
    let resource = s(st, "/background");
    let index = sprite(f, "ending-summary-background", resource, 0, 0, 0);
    f.camera = CameraState::new(format!(
        "summary/{}",
        resource.rsplit('/').next().unwrap_or("")
    ));
    f.sprites[index].role = Role::Summary;
    let background = &mut f.sprites[index];
    background.transparent = Transparency::Opaque;
    if resource == "cd/data/evaluate/bg/edw05.bmp" {
        // GDI merges this bitmap's duplicate black entries on upload.
        // Keep the background on index 0 when the actor palette replaces index 1.
        background.index_map.push([1, 0]);
    }
    f.palette_rgba = Some(
        a(st, "/palette")
            .iter()
            .flat_map(|row| {
                [
                    n(row, "/0") as u8,
                    n(row, "/1") as u8,
                    n(row, "/2") as u8,
                    255,
                ]
            })
            .collect(),
    );
    let bounds = clip(&rules["clip"]);
    let actor = s(st, "/actor/resource");
    let portrait = s(st, "/portrait");
    if b(st, "/showActor") {
        f.summary = Some(SceneSummary {
            actor_resource: actor.into(),
            actor_frame: n(st, "/actor/frame").max(0) as u32,
            portrait_resource: portrait.into(),
            actor_y: n(st, "/actorY"),
            clip: bounds,
            original_palette: a(st, "/originalPalette")
                .iter()
                .map(|row| [n(row, "/0") as u8, n(row, "/1") as u8, n(row, "/2") as u8])
                .collect(),
        });
    } else {
        // The evaluation needs both images before its fade and scroll timers start.
        f.required_resources.extend(
            [actor, portrait]
                .into_iter()
                .filter(|resource| !resource.is_empty())
                .map(str::to_owned),
        );
    }
    if b(st, "/showText") {
        for (index, paragraph) in a(st, "/paragraphs").iter().enumerate() {
            let y = n(paragraph, "/y") + n(st, "/scrollY");
            let height = n(paragraph, "/height").max(0) as u32;
            if y >= bounds.y + bounds.height as i32 || y + height as i32 <= bounds.y {
                continue;
            }
            // Original line wrapping can split a GBK glyph; decode the stored
            // wrapped bytes, not the convenient unwrapped text annotation.
            let bytes: Vec<u8> = a(paragraph, "/bytes")
                .iter()
                .map(|value| n(value, "") as u8)
                .collect();
            let (decoded, _, _) = encoding_rs::GBK.decode(&bytes);
            text(
                f,
                &format!("ending-summary-paragraph-{index}"),
                decoded.into_owned(),
                Rect::new(n(paragraph, "/x"), y, bounds.width, height),
                [255, 255, 255, 255],
            );
            let text = f.texts.last_mut().unwrap();
            text.font = TextFont::Gdi {
                size: n(rules, "/fontSize").max(1) as u32,
                bold: false,
            };
            text.line_height = n(rules, "/lineHeight").max(1) as u32;
            text.spacing = n(rules, "/characterSpacing");
            text.clip = Some(bounds);
            text.palette_index = Some(255);
            text.edge_palette = true;
            text.z = 1;
        }
    }
}

pub(super) fn movie(f: &mut SceneFrame, st: &Value, rules: &Value) {
    let movie = &st["movie"];
    let video = &rules["video"];
    let phase = s(movie, "/phase");
    let outgoing_time = movie["outgoingVideoTimeMs"].as_u64();
    f.hold_while_loading |= phase == "outro";
    f.video = Some(SceneVideo {
        resource_id: s(
            rules,
            if phase == "subtitles" || outgoing_time.is_some() {
                "/movie"
            } else if !b(st, "/victory") {
                "/lossOutro"
            } else {
                "/outro"
            },
        )
        .into(),
        time_ms: outgoing_time.unwrap_or_else(|| n(movie, "/displayedVideoTimeMs").max(0) as u64),
        fps: 24,
        bounds: Rect::new(
            n(video, "/x"),
            n(video, "/y"),
            n(video, "/width").max(0) as u32,
            n(video, "/height").max(0) as u32,
        ),
    });
    if phase == "subtitles"
        && let Some(index) = movie["displayedSubtitle"].as_u64()
    {
        let caption = &rules["subtitles"][usize::from(b(st, "/victory"))][index as usize];
        let segment = &rules["segments"][n(caption, "/segment").max(0) as usize];
        text(
            f,
            "ending-subtitle",
            s(caption, "/text"),
            clip(&rules["subtitleRect"]),
            color(s(segment, "/color")),
        );
        let text = f.texts.last_mut().unwrap();
        text.font = TextFont::Gdi {
            size: n(rules, "/fontSize").max(1) as u32,
            bold: true,
        };
        text.spacing = n(rules, "/characterSpacing");
        text.line_height = n(rules, "/fontSize").max(1) as u32;
        // 004525A6 passes DT_CENTER (1) to DrawTextA at 004525BD.
        text.centered = true;
        text.clip = Some(text.bounds);
    }
    timed_sound(
        f,
        "ending-movie-music",
        s(rules, "/music"),
        n(movie, "/clockMs").max(0) as u64,
        true,
    );
    if b(movie, "/narrationStarted") {
        timed_sound(
            f,
            "ending-narration",
            s(&rules["narration"][usize::from(b(st, "/victory"))], ""),
            n(movie, "/clockMs")
                .saturating_sub(n(movie, "/narrationStartedMs"))
                .max(0) as u64,
            false,
        );
    }
    control(
        f,
        "ending-movie-skip",
        "跳过结局影片",
        Rect::new(-1, -1, 0, 0),
        game("endingAction", "escape", None),
        &["Escape:up"],
    );
}

fn credits(f: &mut SceneFrame, st: &Value, rules: &Value) {
    draw_credit_text(f, st, &rules["credits"]);
    key_release(
        f,
        "ending-credits-speed",
        "加速制作人员名单",
        &["KeyS"],
        "sDown",
        "sUp",
    );
    control(
        f,
        "ending-credits-skip",
        "跳过制作人员名单",
        Rect::new(-1, -1, 0, 0),
        game("endingAction", "escape", None),
        &["Escape:up"],
    );
}

fn draw_credit_text(f: &mut SceneFrame, st: &Value, credits: &Value) {
    let bounds = clip(&credits["rect"]);
    let brightness = n(st, "/brightness").clamp(0, 224) as u8;
    let rgba = [brightness, brightness, brightness, 255];
    for (index, paragraph) in a(credits, "/paragraphs").iter().enumerate() {
        let y = bounds.y + n(paragraph, "/y") + n(st, "/offset");
        let height = n(paragraph, "/height").max(0) as u32;
        if y >= bounds.y + bounds.height as i32 || y + height as i32 <= bounds.y {
            continue;
        }
        text(
            f,
            &format!("ending-credit-{index}"),
            s(paragraph, "/text"),
            Rect::new(bounds.x, y, bounds.width, height),
            rgba,
        );
        let text = f.texts.last_mut().unwrap();
        text.font = TextFont::Gdi {
            size: n(credits, "/fontSize").max(1) as u32,
            bold: true,
        };
        text.spacing = n(credits, "/characterSpacing");
        text.line_height = height / s(paragraph, "/text").lines().count().max(1) as u32;
        text.centered = true;
        text.clip = Some(bounds);
    }
}

fn reincarnation(f: &mut SceneFrame, rules: &Value, ui: &PresentationState) {
    f.hold_on_exit = true;
    f.hold_while_loading = true;
    // 0041c040 constructs end_mouse before entering its input loop. Keep it
    // resident even before the first mouse move places the cursor on screen;
    // loading it during that press would clear the captured choice input.
    if let Some(resource) = rules["cursor"]["resource"].as_str() {
        f.required_resources.push(resource.into());
    }
    if let Some(index) = image(f, "ending-choice-background", &rules["background"], 0) {
        f.camera = CameraState::new("choice");
        f.sprites[index].role = Role::Backdrop;
        // 00458F99 uses DDBLTFAST_WAIT without a source color key.
        f.sprites[index].transparent = Transparency::Opaque;
    }
    for (index, (id, meta)) in REINCARNATION_BUTTONS
        .into_iter()
        .zip(a(rules, "/buttons"))
        .enumerate()
    {
        let mut meta = meta.clone();
        meta["transparent"] = json!(1);
        button(
            f,
            id,
            &meta,
            game("endingAction", "choose", Some(index)),
            if index == 0 {
                "再次轮回"
            } else {
                "结束人生"
            },
            1,
            ui,
        );
        f.controls
            .last_mut()
            .unwrap()
            .keys
            .push(if index == 0 { "KeyY" } else { "KeyN" }.into());
    }
    {
        if let Some(index) = image(f, REINCARNATION_CURSOR, &rules["cursor"], 10) {
            let sprite = &mut f.sprites[index];
            sprite.x = ui.pointer.0;
            sprite.y = ui.pointer.1;
            sprite.transparent = Transparency::Index(1);
            sprite.frame_count = Some(2);
            sprite.height = sprite.height.map(|height| height / 2);
            sprite.frame = 0;
            sprite.playback = Some(Playback {
                interval_ms: 250,
                once: false,
                max_advances: 1,
                immediate: true,
            });
            if !(0..640).contains(&ui.pointer.0) || !(0..480).contains(&ui.pointer.1) {
                sprite.x = -1000;
                sprite.y = -1000;
            }
            f.requests.push(SceneRequest::CursorHidden(true));
        }
    }
}

#[cfg(all(test, framework_regression))]
crate::regression!("presentation/ending");
