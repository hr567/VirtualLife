//! Evaluation scroll, timed movies, credits and original reincarnation controls.
use super::*;

fn color(value: &str) -> [u8; 4] {
    let hex = value.trim_start_matches('#');
    if hex.len() == 6 {
        if let Ok(value) = u32::from_str_radix(hex, 16) {
            return [(value >> 16) as u8, (value >> 8) as u8, value as u8, 255];
        }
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
    if let Some(last) = f.sounds.last_mut() {
        if last.id == id {
            last.position_ms = Some(time_ms);
        }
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
    if st["credits"]["beforeRotation"].is_object() {
        let mut old = SceneFrame::default();
        draw_credit_text(&mut old, &st["credits"]["beforeRotation"], &rules["credits"]);
        f.credits_before_rotation = Some(old.texts);
    }
    match phase {
        "summary" => {
            palette_exit(f, 0x0044E7C6, true);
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
                f.palette_ops.extend([NativePaletteOp::Darken, NativePaletteOp::Restore]);
                f.palette_exit = Some(END_IMAGE_PALETTE_EXIT);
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
        scanlines: b(video, "/scanlines"),
    });
    if phase == "subtitles" {
        if let Some(index) = movie["displayedSubtitle"].as_u64() {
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
    f.palette_exit = Some(REINCARNATION_PALETTE_EXIT);
    // 0041c040 constructs end_mouse before entering its input loop. Keep it
    // resident even before the first mouse move places the cursor on screen;
    // loading it during that press would clear the captured choice input.
    if let Some(resource) = rules["cursor"]["resource"].as_str() {
        f.required_resources.push(resource.into());
    }
    if let Some(index) = image(f, "ending-choice-background", &rules["background"], 0) {
        // 00458F99 uses DDBLTFAST_WAIT without a source color key.
        f.sprites[index].transparent = Transparency::Opaque;
    }
    for (index, (id, meta)) in REINCARNATION_BUTTONS.into_iter().zip(a(rules, "/buttons")).enumerate() {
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn end_image_accepts_both_original_held_mouse_buttons_and_keys() {
        let evidence: Value = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/original-ending-subtitle.json"
        ))
        .unwrap();
        assert!(
            a(&evidence, "/endImageInput")
                .iter()
                .any(|row| row["address"] == "00452D90" && row["bytes"] == "8b411c")
        );
        assert!(
            a(&evidence, "/mouseButtonState")
                .iter()
                .any(|row| row["address"] == "0045989C" && row["bytes"] == "894e1c")
        );
        let rules: Value =
            serde_json::from_str(include_str!("../../../../assets/catalog/rules.json")).unwrap();
        let empty = Value::Null;
        let content = SceneContent {
            manifest: &empty,
            maps: &empty,
            rules: &rules,
        };
        let mut frame = SceneFrame::default();
        compose(
            &mut frame,
            &content,
            &json!({"pending":{"state":{"phase":"endImage"}}}),
            &PresentationState::default(),
        );
        let control = frame
            .controls
            .iter()
            .find(|control| control.id == "ending-end-continue")
            .unwrap();
        assert_eq!(
            control.keys,
            ["Enter", "Space", "Escape", "MouseLeft", "MouseRight"]
        );
        assert!(control.native_held);
        assert_eq!(control.action, game("endingAction", "continue", None));
    }
    #[test]
    fn movie_subtitles_follow_the_original_drawtext_alignment_and_rectangle() {
        let evidence: Value = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/original-ending-subtitle.json"
        ))
        .unwrap();
        assert_eq!(evidence["subtitle"]["flags"], 1);
        assert_eq!(evidence["subtitle"]["imported"]["name"], "DrawTextA");
        let rules: Value =
            serde_json::from_str(include_str!("../../../../assets/catalog/rules.json")).unwrap();
        let rules = &rules["epilogue"];
        let bounds = clip(&evidence["subtitle"]["rect"]);
        assert_eq!(rules["subtitleRect"], evidence["subtitle"]["rect"]);
        for victory in [false, true] {
            for (index, caption) in a(rules, &format!("/subtitles/{}", usize::from(victory)))
                .iter()
                .enumerate()
            {
                let mut frame = SceneFrame::default();
                let state = json!({"phase":"movie","victory":victory,"movie":{"phase":"subtitles","displayedSubtitle":index}});
                movie(&mut frame, &state, rules);
                let text = frame
                    .texts
                    .iter()
                    .find(|text| text.id == "ending-subtitle")
                    .unwrap();
                assert_eq!(text.text, s(caption, "/text"));
                assert!(
                    text.centered,
                    "Original DT_CENTER applies to both ending routes"
                );
                assert_eq!(text.bounds, bounds);
                assert_eq!(text.clip, Some(bounds));
            }
        }
    }
    #[test]
    fn reincarnation_loads_its_original_cursor_before_the_first_pointer_input() {
        let rules: Value =
            serde_json::from_str(include_str!("../../../../assets/catalog/rules.json")).unwrap();
        let mut frame = SceneFrame::default();
        reincarnation(
            &mut frame,
            &rules["epilogue"]["choice"],
            &PresentationState::default(),
        );
        assert!(
            frame
                .required_resources
                .contains(&"install/bmp/end_mouse.bmp".into())
        );
        assert_eq!(frame.sprites[0].transparent, Transparency::Opaque);
        let cursor = frame
            .sprites
            .iter()
            .find(|sprite| sprite.id == "ending-cursor")
            .unwrap();
        assert_eq!((cursor.x, cursor.y), (-1000, -1000));
        assert_eq!(
            frame
                .controls
                .iter()
                .find(|control| control.id == "ending-choice-1")
                .unwrap()
                .action,
            game("endingAction", "choose", Some(1))
        );
    }
    #[test]
    fn movie_frame_uses_saved_display_time_and_native_scanlines() {
        let mut frame = SceneFrame::default();
        let rules = json!({"movie":"movie.webm","outro":"outro.webm","lossOutro":"loss.webm","music":"music.wav","video":{"x":0,"y":60,"width":640,"height":360,"scanlines":true}});
        let state = json!({"phase":"movie","victory":true,"movie":{"phase":"outro","clockMs":4000,"displayedVideoTimeMs":1234}});
        movie(&mut frame, &state, &rules);
        let video = frame.video.unwrap();
        assert_eq!(video.resource_id, "outro.webm");
        assert_eq!(video.time_ms, 1234);
        assert_eq!(video.bounds, Rect::new(0, 60, 640, 360));
        assert!(video.scanlines);
        let mut loss = state.clone();
        loss["victory"] = json!(false);
        let mut frame = SceneFrame::default();
        movie(&mut frame, &loss, &rules);
        assert_eq!(frame.video.unwrap().resource_id, "loss.webm");
    }
    #[test]
    fn summary_uses_wrapped_gbk_and_dynamic_palette() {
        for (background, index_map) in [
            ("cd/data/evaluate/bg/edw05.bmp", &[[1, 0]][..]),
            ("cd/data/evaluate/bg/edm02.bmp", &[][..]),
        ] {
            let mut frame = SceneFrame::default();
            summary(
                &mut frame,
                &json!({"background":background,"showText":true,"scrollY":2,"palette":[[12,13,14]],"paragraphs":[{"text":"ignored annotation","bytes":[65,10,66],"x":110,"y":20,"height":40}]}),
                &json!({"clip":[100,10,500,450],"fontSize":16,"lineHeight":20}),
            );
            assert_eq!(frame.sprites[0].transparent, Transparency::Opaque);
            assert_eq!(frame.sprites[0].index_map, index_map);
            assert_eq!(frame.palette_rgba, Some(vec![12, 13, 14, 255]));
            assert_eq!(frame.texts[0].text, "A\nB");
            assert_eq!(frame.texts[0].bounds.y, 22);
            assert!(frame.texts[0].edge_palette);
        }
    }
    #[test]
    fn summary_requires_both_actor_images_before_they_are_visible() {
        let mut frame = SceneFrame::default();
        summary(
            &mut frame,
            &json!({"background":"summary.bmp","actor":{"resource":"actor.flc"},"portrait":"portrait.bmp","showActor":false}),
            &Value::Null,
        );
        assert!(frame.summary.is_none());
        assert_eq!(frame.required_resources, ["actor.flc", "portrait.bmp"]);
    }
}
