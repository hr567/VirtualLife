use super::*;

pub(super) fn hammer(f: &mut SceneFrame, st: &Value, ui: &PresentationState) {
    let phase = s(st, "/phase");
    Playfield {
        scene: "hammer",
        folder: "hammer",
        artwork: ["pattern", "bk"],
        origin: (102, 59),
    }
    .draw(f, true, 0, None);
    if matches!(phase, "ready" | "playing") {
        // A newly exposed target or hit must not interrupt live input while its art loads.
        f.required_resources.extend(
            [
                "bow", "fig", "goal", "ham", "mouse01", "mouse02", "mouse03", "score01", "score02",
                "score03", "time",
            ]
            .into_iter()
            .map(|name| format!("install/hammer/{name}.bmp")),
        );
    }
    if phase == "ready" {
        bmp(f, "hammer-help", "hammer", "help", 133, 66, 100, None);
        start(f, "开始打地鼠", &["Enter", "Space", "MouseRight"], true);
        return;
    }
    if phase == "playing" {
        control(
            f,
            "hammer-field",
            "击打地鼠",
            Rect::new(0, 0, 640, 480),
            Action::Game(
                json!({"type":"minigameAction","action":"strike","x":ui.pointer.0.clamp(102,467),"y":ui.pointer.1.clamp(59,339)}),
            ),
            &[],
        );
        let control = f.controls.last_mut().unwrap();
        control.z = 999;
        control.on_press = Some(control.action.clone());
    }
    for (i, target) in a(st, "/targets").iter().enumerate() {
        let kind = n(target, "/kind");
        if n(target, "/phase") != 0 {
            bmp(
                f,
                &format!("hammer-target-{i}"),
                "hammer",
                &format!("mouse0{}", kind + 1),
                n(target, "/x"),
                n(target, "/y"),
                i as i32 * 2 + 2,
                Some(Rect::new(0, n(target, "/spriteY"), 124, 85)),
            );
        }
        if !target["impactUntil"].is_null() {
            bmp(
                f,
                &format!("hammer-impact-{i}"),
                "hammer",
                "bow",
                n(target, "/impactPosition/0"),
                n(target, "/impactPosition/1"),
                i as i32 * 2 + 3,
                None,
            );
        }
        if !target["scoreFrame"].is_null() {
            bmp(
                f,
                &format!("hammer-score-{i}"),
                "hammer",
                &format!("score0{}", kind + 1),
                n(target, "/x") + 35,
                n(target, "/y") - 20,
                30 + i as i32,
                Some(Rect::new(
                    0,
                    target["scoreSourceRow"]
                        .as_u64()
                        .filter(|row| *row < 2)
                        .map_or_else(|| n(target, "/scoreFrame") % 2, |row| row as i32)
                        * 25,
                    43,
                    25,
                )),
            );
        }
        if phase == "playing" {
            action(
                f,
                &format!("hammer-hole-{i}"),
                &format!("击打第 {} 个洞", i + 1),
                Rect::new(n(target, "/x") + 25, n(target, "/y") + 12, 70, 55),
                "strikeIndex",
                Some(i),
                &[&format!("Numpad{}", i + 1)],
            );
            let control = f.controls.last_mut().unwrap();
            control.on_press = Some(control.action.clone());
        }
    }
    bmp(
        f,
        "hammer-pointer",
        "hammer",
        "ham",
        ui.pointer.0.clamp(102, 467),
        ui.pointer.1.clamp(59, 339),
        19,
        Some(Rect::new(
            0,
            if (phase == "playing" && ui.runtime.hammer_strike_held)
                || (phase != "playing" && ui.pressed.is_some())
            {
                68
            } else {
                0
            },
            68,
            68,
        )),
    );
    f.requests.push(SceneRequest::CursorHidden(true));
    bmp(f, "hammer-goal", "hammer", "goal", 0, 172, 20, None);
    if phase != "reward" {
        bmp(f, "hammer-time", "hammer", "time", 293, 72, 40, None);
        for (key, x, digit) in [
            ("tens", 300, n(st, "/remainingSeconds") / 10),
            ("ones", 316, n(st, "/remainingSeconds") % 10),
        ] {
            bmp(
                f,
                key,
                "hammer",
                "fig",
                x,
                87,
                41,
                Some(Rect::new(digit * 16, 0, 16, 23)),
            );
        }
    }
    if phase == "lost" {
        let y = loss_y(n(st, "/lossFrame"));
        bmp(f, "hammer-lost", "hammer", "lost", 156, y, 100, None);
    }
    if phase == "won" {
        if st["winAnimation"].is_object() && !b(st, "/winAnimation/decoded") {
            // 00458890 -> 00458EF0 clears this 224x46 surface to index zero.
            // The first winning iteration draws it before calling the updater.
            f.fills.push(SceneFill {
                id: "hammer-win-initial".into(),
                bounds: Rect::new(213, 179, 224, 46),
                color: [0, 0, 0, 255],
                z: 50,
                palette: Some("install/hammer/bk.bmp".into()),
                palette_index: Some(0),
            });
            f.required_resources.push("install/hammer/win.flc".into());
        } else {
            let i = flc(
                f,
                "hammer-win",
                "hammer",
                "win",
                213,
                179,
                50,
                n(st, "/winAnimation/frame") as u32,
            );
            // Old captures keep their recorded presentation clock until exit.
            if !st["winAnimation"].is_object() {
                f.sprites[i].playback = Some(Playback {
                    interval_ms: 100,
                    once: false,
                    max_advances: 1,
                    immediate: false,
                });
            }
        }
    }
    score(f, "hammer-score", n(st, "/score"), 490, 437);
    f.texts.last_mut().unwrap().font = TextFont::Gdi {
        size: 20,
        bold: true,
    };
    if phase == "reward" {
        bonus_at(f, "ham", &st["reward"], ui.scene_ms);
    }
}
pub(super) fn loss_y(frame: i32) -> i32 {
    [
        -100, -100, -100, -100, -100, -100, -100, -100, -100, -100, -100, -100, -100, -100, -100,
        -100, -100, -100, -100, -100, -50, 0, 50, 120, 200, 200, 120, 80, 120, 200, 200, 120, 200,
    ]
    .get(frame.max(0) as usize)
    .copied()
    .unwrap_or(200)
}
