use super::*;

pub(super) fn fire(f: &mut SceneFrame, st: &Value) {
    let phase = s(st, "/phase");
    let shake = n(st, "/shakeOffset");
    const BACKGROUND_SPLIT: i32 = 416;
    if !b(st, "/lossAnimation") && !b(st, "/lossBanner") {
        let upper = (phase != "ready").then(|| Rect::new(0, 0, 640, BACKGROUND_SPLIT as u32));
        Playfield {
            scene: "fire",
            folder: "fire",
            artwork: ["yao7", "yao4"],
            origin: (104, 69),
        }
        .draw(f, true, shake, upper);
    }
    if b(st, "/lossBanner") {
        bmp(
            f,
            "fire-loss",
            "fire",
            "yao13",
            156,
            loss_y(n(st, "/lossFrame")),
            100,
            None,
        );
        return;
    }
    if b(st, "/lossAnimation") {
        flc(
            f,
            "fire-loss",
            "fire",
            "yao14",
            214,
            189,
            100,
            n(st, "/tracks/2/frame") as u32,
        );
        return;
    }
    let body = n(st, "/bodyState");
    let frame = n(st, "/bodyFrame");
    let body_frame = match body {
        0 => 0,
        1 => 2,
        2 => 1,
        3 => 3 + frame % 2,
        4 => 5 + frame % 2,
        _ => 7 + frame.min(3),
    };
    bmp(
        f,
        "fire-body",
        "fire",
        "yao3",
        254,
        284 + shake,
        2,
        Some(Rect::new(0, body_frame * 102, 73, 102)),
    );
    if phase == "ready" {
        bmp(f, "fire-help", "fire", "help", 133, 66, 100, None);
        start(f, "开始钻木取火", &["Enter", "Space", "MouseRight"], true);
        return;
    }
    bmp(f, "fire-goal", "fire", "zhuan", 0, 172, 1, None);
    let win = n(st, "/winStage");
    if win != 0 {
        flc(
            f,
            "fire-victory",
            "fire",
            if win == 1 { "1" } else { "2" },
            173,
            186,
            3,
            n(
                st,
                &format!("/tracks/{}/frame", if win == 1 { 0 } else { 1 }),
            ) as u32,
        );
    }
    let spark = match n(st, "/sparksState") {
        1 => Some(if n(st, "/sparksFrame") == 0 { 4 } else { 3 }),
        2 => Some(n(st, "/sparksFrame") % 2),
        3 => Some(2),
        _ => None,
    };
    if let Some(spark) = spark {
        bmp(
            f,
            "fire-sparks",
            "fire",
            "yao6",
            248,
            346,
            4,
            Some(Rect::new(spark * 34, 0, 34, 20)),
        );
    }
    bmp(
        f,
        "fire-actor",
        "fire",
        "yao5",
        n(st, "/actorX"),
        n(st, "/actorY"),
        5,
        Some(Rect::new(n(st, "/actorType") * 259, 0, 259, 160)),
    );
    bmp(f, "fire-meter", "fire", "yao8", 129, 269, 6, None);
    let lines = (67 * n(st, "/gauge") / 1000).max(0);
    if lines > 0 {
        bmp(
            f,
            "fire-gauge-head",
            "fire",
            "yao9",
            140,
            341 - lines,
            7,
            Some(Rect::new(0, 0, 4, 1)),
        );
        let i = bmp(
            f,
            "fire-gauge",
            "fire",
            "yao9",
            140,
            342 - lines,
            7,
            Some(Rect::new(0, 1, 4, 1)),
        );
        f.sprites[i].height = Some(lines as u32);
        f.sprites[i].repeat = true;
    }
    if !b(st, "/rewardStarted") {
        let elapsed = if win != 0 {
            n(st, "/wonAtElapsed")
        } else {
            n(st, "/elapsed")
        };
        let remaining = if b(st, "/failed") {
            0
        } else {
            ((n(st, "/duration") as u32).wrapping_sub(elapsed as u32) / 1000) % 100
        };
        bmp(f, "fire-time", "fire", "time", 298, 82, 8, None);
        for (id, x, digit) in [
            ("fire-tens", 305, remaining / 10),
            ("fire-ones", 321, remaining % 10),
        ] {
            bmp(
                f,
                id,
                "fire",
                "yao10",
                x,
                97,
                8,
                Some(Rect::new(digit as i32 * 16, 0, 16, 23)),
            );
        }
    }
    bmp(
        f,
        "fire-bottom",
        "fire",
        "yao7",
        0,
        BACKGROUND_SPLIT + shake,
        9,
        Some(Rect::new(
            0,
            BACKGROUND_SPLIT,
            640,
            (480 - BACKGROUND_SPLIT) as u32,
        )),
    );
    if b(st, "/winBanner") && !b(st, "/rewardStarted") {
        flc(
            f,
            "fire-win",
            "fire",
            "yao13",
            214,
            189,
            10,
            n(st, "/tracks/3/frame") as u32,
        );
    }
    if !b(st, "/winBanner") {
        for (key, name, track, z) in [("intro", "yao01", 4, 11), ("randomOverlay", "yao02", 5, 12)]
        {
            if b(st, &format!("/{key}")) {
                flc(
                    f,
                    key,
                    "fire",
                    name,
                    429,
                    169,
                    z,
                    n(st, &format!("/tracks/{track}/frame")) as u32,
                );
            }
        }
    }
    if !b(st, "/failed") && b(st, "/lightningActive") {
        if matches!(n(st, "/lightningFrame"), 0 | 2) {
            // Light the whole play area, including the upper-right board colors.
            f.color_scale = Some(([51, 254], [1.35; 3]));
        }
    } else if win != 0 && b(st, "/fireFlash") {
        f.color_scale = Some(([63, 254], [2.5, 1.2, 0.5]));
    }
    if n(st, "/actorType") == 1 {
        let fade = (500 - (n(st, "/clockMs") - n(st, "/fadeAt"))).max(0) as f32 / 500.0;
        f.color_scale = Some(([0, 255], [fade; 3]));
    }
    if n(st, "/helpState") != 0 {
        bmp(
            f,
            "fire-help",
            "fire",
            "help",
            n(st, "/helpX"),
            n(st, "/helpY"),
            200,
            None,
        );
    }
    if b(st, "/rewardStarted") {
        bonus_at(f, "fire", &st["reward"], n(st, "/clockMs") as u64);
    }
    for (side, x, key, release, label) in [
        ("left", 104, "ArrowLeft", "releaseLeft", "左手生火"),
        ("right", 320, "ArrowRight", "releaseRight", "右手生火"),
    ] {
        action(
            f,
            &format!("fire-{side}"),
            label,
            Rect::new(x, 69, 216, 347),
            side,
            None,
            &[key],
        );
        let ctrl = f.controls.last_mut().unwrap();
        ctrl.on_press = Some(game("minigameAction", side, None));
        ctrl.on_release = Some(game("minigameAction", release, None));
        ctrl.touch_only = true;
    }
    if win == 2 {
        sound(f, "fire-burning", "install/fire/sound/gbse07.wav", true, 0);
    }
}
