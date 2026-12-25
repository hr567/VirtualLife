use super::*;

pub(super) fn fist(f: &mut SceneFrame, st: &Value) {
    let phase = s(st, "/phase");
    Playfield {
        scene: "fist",
        folder: "fistgame",
        artwork: ["fistbg", "back"],
        origin: (101, 51),
    }
    .draw(f, true, 0, None);
    if phase != "ready" {
        let i = flc(
            f,
            "fist-target",
            "fistgame",
            &format!("boss0{}", n(st, "/targetState") / 2 + 1),
            n(st, "/targetX"),
            145,
            2,
            if n(st, "/targetFrame") < 0 {
                // 0040D924 can skip SetFrame after a collision. The selected
                // native FLC still contains its last decoded image, not zero.
                st["targetFrames"]
                    .get((n(st, "/targetState") / 2) as usize)
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as u32
            } else {
                n(st, "/targetFrame") as u32
            },
        );
        f.sprites[i].clip = Some(Rect::new(101, 51, 433, 348));
        if n(st, "/targetState") == 6 && n(st, "/targetFrame") == 0 {
            bmp(
                f,
                "fist-hit",
                "fistgame",
                "ping",
                n(st, "/targetX") + 50,
                199,
                3,
                None,
            );
        }
        bmp(f, "fist-front", "fistgame", "back1", 101, 51, 4, None);
        if n(st, "/playerState") == 3 {
            flc(
                f,
                "fist-punch",
                "fistgame",
                "shut",
                n(st, "/playerX"),
                219,
                6,
                st["strikeSurfaceFrame"]
                    .as_u64()
                    .unwrap_or_else(|| n(st, "/strikeFrame").max(0) as u64) as u32,
            );
        } else {
            bmp(
                f,
                "fist-gun",
                "fistgame",
                "gun0",
                n(st, "/playerX"),
                309,
                6,
                None,
            );
        }
        bmp(f, "fist-time", "fistgame", "time", 290, 56, 7, None);
        bmp(
            f,
            "fist-tens",
            "fistgame",
            &(n(st, "/remainingSeconds") / 10).to_string(),
            290,
            83,
            8,
            None,
        );
        bmp(
            f,
            "fist-ones",
            "fistgame",
            &(n(st, "/remainingSeconds") % 10).to_string(),
            316,
            83,
            8,
            None,
        );
        let value = n(st, "/score") as i16 as i32;
        score(
            f,
            "fist-score",
            value,
            527 - value.to_string().len() as i32 * 8,
            437,
        );
    }
    bmp(f, "fist-goal", "fistgame", "zhong", 0, 172, 5, None);
    if phase == "ready" || phase == "help" {
        bmp(f, "fist-help", "fistgame", "fisthelp", 133, 46, 200, None);
        start(
            f,
            if phase == "ready" {
                "开始拳击"
            } else {
                "继续拳击"
            },
            &["Enter", "Space", "Escape"],
            false,
        );
    }
    if phase == "won" && n(st, "/winFrame") % 2 == 0 {
        bmp(f, "fist-win", "fistgame", "win", 101, 197, 90, None);
    }
    if ["lost", "lostShake", "lostWait"].contains(&phase) {
        bmp(
            f,
            "fist-loss",
            "fistgame",
            "lost",
            154,
            n(st, "/lossY"),
            90,
            None,
        );
    }
    if phase == "playing" {
        let first = f.controls.len();
        held(
            f,
            "fist-left",
            "向左移动",
            Rect::new(101, 260, 180, 147),
            "left",
            &["ArrowLeft"],
            st,
        );
        held(
            f,
            "fist-right",
            "向右移动",
            Rect::new(354, 260, 180, 147),
            "right",
            &["ArrowRight"],
            st,
        );
        control(
            f,
            "fist-fire",
            "出拳",
            Rect::new(281, 260, 73, 147),
            Action::Game(
                json!({"type":"minigameAction","action":"input","left":b(st,"/left"),"right":b(st,"/right"),"fire":true}),
            ),
            &["Space"],
        );
        action(
            f,
            "fist-help",
            "拳击说明",
            Rect::new(0, 172, 96, 140),
            "help",
            None,
            &["F1"],
        );
        for control in &mut f.controls[first..] {
            control.touch_only = true;
        }
    }
    if phase == "reward" {
        bonus_at(f, "targ", &st["reward"], n(st, "/clockMs") as u64);
    }
    if ["ready", "help", "playing", "resultPause"].contains(&phase) {
        sound(f, "fist-music", "install/fistgame/gbsf11.wav", true, 0);
    }
}
