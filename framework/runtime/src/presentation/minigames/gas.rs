use super::*;

pub(super) fn gas(f: &mut SceneFrame, st: &Value) {
    let phase = match s(st, "/phase") {
        "lostShake" => "lostFall",
        phase => phase,
    };
    if phase == "ready" {
        sound(f, "gas-ready", "install/sound/gb/gbsa03.wav", true, 0);
    } else {
        // The constructor's music buffer lives until 00426150, including bonus.
        sound(f, "gas-music", "install/sound/gb/gbsb07.wav", true, 0);
    }
    Playfield {
        scene: "gas",
        folder: "gas",
        artwork: ["bg01", "gas01"],
        origin: (101, 51),
    }
    .draw(f, phase != "reward", 0, None);
    if phase == "reward" {
        bonus_at(f, "bear", &st["reward"], n(st, "/clockMs") as u64);
        return;
    }
    let an = &st["animations"];
    if phase == "ready" || phase == "help" {
        if phase == "ready" {
            f.required_resources.extend(
                [&an[0], &st["targets"][0]]
                    .into_iter()
                    .filter_map(|animation| animation["resource"].as_str().map(str::to_owned)),
            );
            f.required_resources.push("install/gas/gas02.bmp".into());
        }
        bmp(f, "gas-help", "gas", "bg01_1", 131, 51, 50, None);
        start(
            f,
            if phase == "ready" {
                "开始狗熊捕鱼"
            } else {
                "继续狗熊捕鱼"
            },
            &["Enter:up", "Escape:up"],
            false,
        );
    } else {
        let drawn_player = st["drawnPlayer"]
            .as_u64()
            .map(|value| value as i32)
            .unwrap_or_else(|| n(st, "/playerState"));
        let player = match phase {
            "playing" => Some(match drawn_player {
                0 => 0,
                1 => 1,
                _ => 2,
            }),
            "hit" => Some(4),
            "miss" => Some(5),
            "won" | "wonWait" => Some(0),
            "lost" => Some(7),
            "lostFall" => Some(8),
            _ => None,
        };
        if let Some(player) = player {
            let player_layer = if matches!(phase, "lost" | "lostFall") {
                6
            } else {
                2
            };
            gas_animation(f, "gas-player", &an[player], player_layer, None);
        }
        if phase == "playing" && drawn_player == 2 {
            gas_animation(f, "gas-smoke", &an[3], 3, None);
        }
        if phase == "won" || phase == "wonWait" {
            if phase == "won" && n(st, "/clockMs") - n(st, "/phaseLastTick") < 3000 {
                gas_animation(f, "gas-victory", &an[6], 4, None);
            } else {
                bmp(f, "gas-victory", "gas", "gas03", 192, 137, 4, None);
            }
        }
        if ["playing", "miss", "lost", "lostFall"].contains(&phase)
            || phase == "hit" && n(st, "/animations/4/frame") < 6
        {
            gas_animation(
                f,
                "gas-target",
                &st["targets"][n(st, "/targetState").max(0) as usize],
                5,
                Some(Rect::new(101, 51, 433, 348)),
            );
        }
        bmp(f, "gas-front", "gas", "gas02", 349, 303, 7, None);
        if phase == "lostFall" {
            let i = bmp(f, "gas-fall", "gas", "gas04", 149, n(st, "/fallY"), 8, None);
            f.sprites[i].clip = Some(Rect::new(101, 51, 433, 348));
        }
        if phase == "playing" {
            action(
                f,
                "gas-throw",
                "捕鱼",
                Rect::new(0, 0, 640, 480),
                "throw",
                None,
                &["Space:up", "Enter:up"],
            );
            f.controls.last_mut().unwrap().touch_only = true;
            action(
                f,
                "gas-help",
                "捕鱼说明",
                Rect::new(0, 0, 0, 0),
                "help",
                None,
                &["F1:up"],
            );
        }
    }
    bmp(f, "gas-goal", "gas", "gou", 0, 169, 60, None);
    for i in 0..3 {
        if st["results"][i].as_bool() == Some(true) {
            gas_animation(f, &format!("gas-fish-{i}"), &an[9 + i], 61, None);
        } else {
            bmp(
                f,
                &format!("gas-fish-{i}"),
                "gas",
                "fish1",
                213 + i as i32 * 76,
                417,
                61,
                None,
            );
            if i < (n(st, "/attempts").max(0) as usize) {
                let mark = bmp(
                    f,
                    &format!("gas-x-{i}"),
                    "gas",
                    "x",
                    219 + i as i32 * 76,
                    422,
                    62,
                    None,
                );
                f.sprites[mark].transparent = Transparency::Index(254);
            }
        }
    }
}
