use super::*;

pub(super) fn tracking(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    st: &Value,
    ui: &PresentationState,
) {
    let phase = s(st, "/phase");
    let sampled = super::super::native_tracking::current(st, ui);
    let draw_phase = if phase == "roundResult" && b(st, "/choiceDrawPending") {
        "choose"
    } else {
        sampled.map_or(phase, |draw| draw.draw_phase.as_str())
    };
    let feedback = phase == "roundResult" && draw_phase == "roundResult";
    tracking_sound(
        f,
        st,
        if phase == "help" {
            s(st, "/helpResume")
        } else {
            draw_phase
        },
    );
    // 00427550 constructs this game's complete group before displaying help.
    if let Some(resources) = c.manifest["resources"].as_object() {
        f.required_resources.extend(
            resources
                .keys()
                .filter(|resource| resource.starts_with("install/gbs/"))
                .cloned(),
        );
    }
    f.requests.push(SceneRequest::CursorHidden(true));
    Playfield {
        scene: "tracking",
        folder: "gbs",
        artwork: ["bg02", "gbs01"],
        origin: (101, 51),
    }
    .draw(f, phase != "reward", 0, None);
    if phase == "reward" {
        bonus_at(f, "alie", &st["reward"], ui.scene_ms);
        return;
    }
    bmp(f, "tracking-goal", "gbs", "yi", 0, 172, 3, None);
    for round in 0..3 {
        // The original commits a round's marker only after its feedback finishes.
        let unfinished =
            phase == "roundResult" || phase == "help" && s(st, "/helpResume") == "roundResult";
        let result = if unfinished && round + 1 == n(st, "/round") as usize {
            &Value::Null
        } else {
            &st["outcomes"][round]
        };
        bmp(
            f,
            &format!("tracking-outcome-{round}"),
            "gbs",
            if result.as_bool() == Some(true) {
                "yao2"
            } else {
                "yao1"
            },
            213 + round as i32 * 76,
            417,
            4,
            None,
        );
        if result.as_bool() == Some(false) {
            let mark = bmp(
                f,
                &format!("tracking-x-{round}"),
                "gbs",
                "x",
                219 + round as i32 * 76,
                422,
                5,
                None,
            );
            f.sprites[mark].transparent = Transparency::Index(254);
        }
    }
    if phase == "ready" || phase == "help" {
        bmp(f, "tracking-help", "gbs", "bg02_1", 131, 51, 2, None);
        start(
            f,
            if phase == "ready" {
                "开始五物追踪"
            } else {
                "继续五物追踪"
            },
            &["Enter", "Escape"],
            false,
        );
        tracking_cursor(f, st, ui, false);
        return;
    }
    if draw_phase == "summary" || phase == "summaryShake" {
        if n(st, "/correct") > 0 {
            flc(
                f,
                "tracking-win",
                "gbs",
                "wina",
                192,
                137,
                30,
                n(st, "/animations/7/frame") as u32,
            );
        } else {
            let y = st["drawnSummaryY"]
                .as_i64()
                .map_or_else(|| n(st, "/summaryY"), |y| y as i32);
            bmp(f, "tracking-loss", "gbs", "gas04", 149, y, 30, None);
        }
        if phase != "summaryShake" {
            action(
                f,
                "tracking-summary",
                "完成五物追踪",
                Rect::new(0, 0, 0, 0),
                "finishSummary",
                None,
                &["Enter"],
            );
        }
        return;
    }
    if phase == "reveal" || phase == "shuffleWait" {
        bmp(f, "tracking-prompt", "gbs", "gbs02", 252, 266, 100, None);
    }
    if feedback && (!b(st, "/feedbackExit") || b(st, "/feedbackVisible")) {
        flc(
            f,
            "tracking-feedback",
            "gbs",
            "gbs05",
            101,
            51,
            6,
            n(st, "/feedbackFrame") as u32,
        );
    }
    let sampled_objects = sampled.map(|draw| json!(draw.before));
    let objects = if let Some(value) = sampled_objects.as_ref() {
        a(value, "")
    } else if phase == "shuffleWait" && st["shuffleWaitObjects"].is_array() {
        a(st, "/shuffleWaitObjects")
    } else {
        a(st, "/objects")
    };
    for (i, obj) in objects.iter().enumerate() {
        let sprites = [
            "gbu01", "gbu02", "gbu09", "gbu03", "gbu10", "gbu07", "gbu08", "gbu04", "gbu05",
            "gbu06",
        ];
        let mut name = sprites
            .get(n(obj, "/sprite").max(0) as usize)
            .copied()
            .unwrap_or("gbu01");
        let mut y = n(obj, "/y");
        let mut x = n(obj, "/x");
        let mut native_frame = None;
        let mut once = n(obj, "/sprite") >= 5;
        if super::super::native_tracking::idle_finished_before_draw(st, ui, i) {
            name = "gbu01";
            once = false;
        }
        if draw_phase == "reveal"
            && n(st, "/revealedTarget") == i as i32
            && !sampled.map_or(ui.runtime.tracking_transformed, |draw| draw.transformed)
        {
            name = if n(obj, "/x") < 561 { "gbu12" } else { "gbn02" };
            y -= 20;
            once = name == "gbu12";
        }
        let mut z = 9 + i as i32;
        if feedback {
            if n(st, "/selected") == i as i32 {
                z = 8;
                let correct = n(st, "/target") == i as i32;
                let track = if b(st, "/feedbackExit") {
                    if correct {
                        x = n(st, "/exitDrawPosition/0");
                        y = n(st, "/exitDrawPosition/1");
                        if n(st, "/exitDirection") == 2 {
                            name = "gbn05";
                            5
                        } else {
                            name = "gbn06";
                            6
                        }
                    } else {
                        name = "gbn04";
                        3
                    }
                } else {
                    if correct {
                        name = "gbn01";
                        1
                    } else {
                        name = "gbn07";
                        2
                    }
                };
                native_frame = Some(n(st, &format!("/animations/{track}/frame")) as u32);
            } else if n(st, "/target") == i as i32 {
                z = 7;
                if !b(st, "/feedbackExit") {
                    continue;
                }
                name = "change_n";
                native_frame = Some(n(st, "/animations/4/frame") as u32);
            }
        }
        let resource = format!("install/gbs/{name}.flc");
        let meta = c.media(&resource);
        let count = n(&meta, "/frameCount").max(1) as u64;
        let delay = n(&meta, "/frameDelayMs").max(1) as u64;
        let frame = if once {
            (ui.scene_ms / delay).min(count - 1)
        } else {
            ui.scene_ms / delay % count
        };
        let k = flc(
            f,
            &format!("tracking-object-{i}"),
            "gbs",
            name,
            x,
            y,
            z,
            native_frame.unwrap_or(frame as u32),
        );
        f.sprites[k].transparent = Transparency::FirstPixel;
        f.sprites[k].playback = native_frame.is_none().then_some(Playback {
            interval_ms: delay.max(1) as u32,
            once,
            max_advances: 1,
            immediate: true,
        });
        if n(st, "/idleAnimation/0") == i as i32 && !st["idleAnimation"].is_null() {
            f.requests.push(SceneRequest::AfterAnimation {
                resource_id: format!(
                    "install/{}",
                    virtual_life_core::minigames::TrackingGame::SPRITES
                        [n(st, "/idleAnimation/1").clamp(0, 9) as usize]
                ),
                elapsed_ms: if super::super::native_tracking::idle_finished(st, ui, i) {
                    u64::MAX
                } else {
                    0
                },
                action: game("minigameAction", "finishIdleAnimation", None),
            });
        }
        if phase == "choose" && st["idleAnimation"].is_null() {
            let hit_object = a(st, "/objects").get(i).unwrap_or(obj);
            action(
                f,
                &format!("tracking-choose-{i}"),
                &format!("选择第 {} 个", i + 1),
                Rect::new(n(hit_object, "/x"), n(hit_object, "/y"), 70, 80),
                "choose",
                Some(i),
                &[],
            );
            let control = f.controls.last_mut().unwrap();
            control.on_press = Some(control.action.clone());
            control.native_held = true;
        }
    }
    if phase == "choose" && !st["idleAnimation"].is_null() {
        action(
            f,
            "tracking-cancel-idle",
            "取消闲置动作",
            Rect::new(0, 0, 640, 480),
            "cancelChoiceIdle",
            None,
            &[],
        );
        let control = f.controls.last_mut().unwrap();
        control.on_press = Some(control.action.clone());
        control.native_held = true;
    }
    if phase == "memorize" {
        f.fills.push(SceneFill {
            id: "tracking-memorize-banner".into(),
            bounds: Rect::new(182, 15, 276, 26),
            color: [23, 43, 45, 255],
            z: 100,
            ..Default::default()
        });
        text(
            f,
            "tracking-memorize-instruction",
            "记住目标，点击或按 Enter 开始",
            Rect::new(200, 20, 242, 19),
            [250, 245, 216, 255],
        );
        action(
            f,
            "tracking-next",
            "开始追踪",
            Rect::new(0, 0, 640, 480),
            "startShuffle",
            None,
            &["Enter"],
        );
        let control = f.controls.last_mut().unwrap();
        control.on_press = Some(control.action.clone());
        control.native_held = true;
    }
    if [
        "reveal",
        "memorize",
        "shuffle",
        "settle",
        "choose",
        "roundResult",
    ]
    .contains(&phase)
    {
        action(
            f,
            "tracking-help",
            "五物追踪说明",
            Rect::new(0, 0, 0, 0),
            "help",
            None,
            &["F1"],
        );
    }
    tracking_cursor(f, st, ui, draw_phase == "choose");
}
pub(super) fn tracking_cursor(
    f: &mut SceneFrame,
    st: &Value,
    ui: &PresentationState,
    choose: bool,
) {
    let hover = choose
        && a(st, "/objects").iter().any(|object| {
            let x = n(object, "/x");
            let y = n(object, "/y");
            ui.pointer.0 > x && ui.pointer.0 < x + 70 && ui.pointer.1 > y && ui.pointer.1 < y + 80
        });
    let index = bmp(
        f,
        "tracking-cursor",
        "gbs",
        "gbs03",
        ui.pointer.0,
        ui.pointer.1,
        1000,
        Some(Rect::new(if hover { 29 } else { 0 }, 0, 28, 35)),
    );
    f.sprites[index].transparent = Transparency::Index(1);
}
pub(super) fn tracking_sound(f: &mut SceneFrame, _st: &Value, phase: &str) {
    // 00427fb5/00428287 and 004283xx/004288xx own distinct native
    // buffers. Stop pauses at the current cursor; the next round resumes it.
    // Keep both entities while the module lives, including its silent Sleep.
    for (id, resource, playing) in [
        (
            "tracking-ambient",
            "gbsc04",
            ["reveal", "memorize", "choose"].contains(&phase),
        ),
        (
            "tracking-shuffle",
            "gbsc01",
            ["shuffle", "settle"].contains(&phase),
        ),
    ] {
        sound(f, id, format!("install/sound/gb/{resource}.wav"), true, 0);
        f.sounds.last_mut().unwrap().paused = !playing;
    }
}
