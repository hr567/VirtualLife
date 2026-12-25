use super::*;

pub(in crate::presentation) fn valid_firebee_frame(cue: &NativeCue) -> bool {
    use virtual_life_core::firebee::FirebeeGameplayFrame;
    let snapshot = &cue.data["snapshot"];
    let state = &snapshot["pending"]["state"];
    let Some(completed) = cue.data["completed"].as_bool() else {
        return false;
    };
    let Ok(frame) = serde_json::from_value::<FirebeeGameplayFrame>(state.clone()) else {
        return false;
    };
    cue.frame == 0
        && cue.motion.is_none()
        && cue.audio.is_none()
        && s(snapshot, "/pending/kind") == "minigame"
        && s(snapshot, "/pending/game") == "firebee"
        && s(state, "/phase") == "playing"
        && completed == (frame.score == 0)
        && frame.player_state <= 2
        && frame.death.frame < 20
        && (!frame.failed || frame.death.x == frame.player_x && frame.death.y == 350)
        && (frame.failed && frame.death.frame == 19
            || frame.sounds.contains(&5) && frame.drawn_enemies.iter().any(|enemy| enemy.row == 15))
        && frame.drawn_enemies.len() <= 112
        && frame
            .drawn_enemies
            .iter()
            .all(|enemy| enemy.row <= 15 && enemy.frame < 24)
        && frame.drawn_enemy_shots.len() <= 104
        && frame.drawn_player_shots.len() <= 100
        && frame.drawn_explosions.len() <= 100
        && frame
            .drawn_explosions
            .iter()
            .all(|explosion| explosion.frame < 10)
        && frame.sounds.len() <= 512
        && frame.sounds.iter().all(|sound| (3..=7).contains(sound))
}

pub(super) fn firebee(f: &mut SceneFrame, st: &Value) {
    let phase = s(st, "/phase");
    Playfield {
        scene: "firebee",
        folder: "firebee",
        artwork: ["bg06", "back"],
        origin: (103, 66),
    }
    .draw(f, phase != "reward", 0, None);
    // 00446C7C calls the reward counter before 00446CDB destroys its sounds.
    sound(f, "firebee-music", "install/sound/gb/gbsg01.wav", true, 0);
    sound(f, "firebee-engine", "install/sound/gb/gbsg09.wav", true, 0);
    if phase == "reward" {
        bonus_at(f, "fly", &st["reward"], n(st, "/clockMs") as u64);
        return;
    }
    for (i, enemy) in a(st, "/drawnEnemies").iter().enumerate() {
        let row = n(enemy, "/row");
        let name = if row == 15 {
            "xma01".into()
        } else {
            format!("mos{:02}a", row + 1)
        };
        let k = flc(
            f,
            &format!("firebee-enemy-{i}"),
            "firebee",
            &name,
            n(enemy, "/x"),
            n(enemy, "/y"),
            2,
            n(enemy, "/frame").max(0) as u32,
        );
        f.sprites[k].clip = Some(Rect::new(103, 66, 433, 348));
    }
    for (key, name, z) in [
        ("drawnEnemyShots", "shut02", 3),
        ("drawnPlayerShots", "shut01", 4),
    ] {
        for (i, shot) in a(st, &format!("/{key}")).iter().enumerate() {
            bmp(
                f,
                &format!("{key}-{i}"),
                "firebee",
                name,
                n(shot, "/0"),
                n(shot, "/1"),
                z,
                None,
            );
        }
    }
    for (i, v) in a(st, "/drawnExplosions").iter().enumerate() {
        flc(
            f,
            &format!("firebee-explosion-{i}"),
            "firebee",
            "bomb",
            n(v, "/x"),
            n(v, "/y"),
            5,
            n(v, "/frame").max(0) as u32,
        );
    }
    bmp(
        f,
        "firebee-player",
        "firebee",
        ["plane", "plane1", "plane2"]
            .get(n(st, "/playerState").max(0) as usize)
            .copied()
            .unwrap_or("plane"),
        n(st, "/playerX"),
        350,
        6,
        None,
    );
    if b(st, "/failed") {
        flc(
            f,
            "firebee-death",
            "firebee",
            "jb",
            n(st, "/death/x"),
            n(st, "/death/y"),
            7,
            n(st, "/death/frame").max(0) as u32,
        );
    }
    let drawn_score = st["drawnScore"]
        .as_i64()
        .map(|value| value as i32)
        .unwrap_or_else(|| n(st, "/score"));
    score(f, "firebee-score", drawn_score, 480, 432);
    if phase == "ready" || phase == "help" {
        bmp(f, "firebee-help", "firebee", "bg06_1", 131, 51, 8, None);
        start(
            f,
            if phase == "ready" {
                "开始射击"
            } else {
                "继续射击"
            },
            &["Enter", "Escape"],
            false,
        );
    } else if phase == "playing" {
        let first = f.controls.len();
        held(
            f,
            "firebee-left",
            "向左飞行",
            Rect::new(103, 66, 125, 348),
            "left",
            &["ArrowLeft"],
            st,
        );
        held(
            f,
            "firebee-right",
            "向右飞行",
            Rect::new(411, 66, 125, 348),
            "right",
            &["ArrowRight"],
            st,
        );
        control(
            f,
            "firebee-fire",
            "发射",
            Rect::new(228, 66, 183, 348),
            Action::Game(
                json!({"type":"minigameAction","action":"input","left":b(st,"/left"),"right":b(st,"/right"),"fire":true}),
            ),
            &["Space"],
        );
        action(
            f,
            "firebee-help",
            "射击说明",
            Rect::new(536, 66, 100, 50),
            "help",
            None,
            &["F1"],
        );
        for control in &mut f.controls[first..] {
            control.touch_only = true;
        }
    }
}
