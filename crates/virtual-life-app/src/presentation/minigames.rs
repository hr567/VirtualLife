use super::*;
fn bmp(
    f: &mut SceneFrame,
    id: &str,
    dir: &str,
    name: &str,
    x: i32,
    y: i32,
    z: i32,
    source: Option<Rect>,
) -> usize {
    let i = sprite(f, id, format!("install/{dir}/{name}.bmp"), x, y, z);
    if let Some(source) = source {
        f.sprites[i].width = Some(source.width);
        f.sprites[i].height = Some(source.height);
        f.sprites[i].source = Some(source);
    }
    i
}
struct Playfield {
    scene: &'static str,
    folder: &'static str,
    artwork: [&'static str; 2],
    origin: (i32, i32),
}
impl Playfield {
    fn draw(&self, f: &mut SceneFrame, show_board: bool, shake: i32, crop: Option<Rect>) {
        f.camera = CameraState::new(self.scene);
        let [background, board] = self.artwork;
        for (part, file, x, y, z, role, source) in [
            ("background", background, 0, shake, 0, Role::Backdrop, crop),
            (
                "board",
                board,
                self.origin.0,
                self.origin.1 + shake,
                1,
                Role::Board,
                None,
            ),
        ]
        .into_iter()
        .take(1 + usize::from(show_board))
        {
            let index = bmp(
                f,
                &format!("{}-{part}", self.scene),
                self.folder,
                file,
                x,
                y,
                z,
                source,
            );
            f.sprites[index].transparent = Transparency::Opaque;
            f.sprites[index].role = role;
        }
    }
}
fn flc(
    f: &mut SceneFrame,
    id: &str,
    dir: &str,
    name: &str,
    x: i32,
    y: i32,
    z: i32,
    frame: u32,
) -> usize {
    let i = sprite(f, id, format!("install/{dir}/{name}.flc"), x, y, z);
    f.sprites[i].frame = frame;
    i
}
fn gas_animation(f: &mut SceneFrame, id: &str, v: &Value, z: i32, clip: Option<Rect>) {
    let frame = v["decodedFrame"]
        .as_i64()
        .unwrap_or_else(|| i64::from(n(v, "/frame")));
    let i = sprite(f, id, s(v, "/resource"), n(v, "/x"), n(v, "/y"), z);
    // Show the prepared first frame while the animation's own clock is waiting.
    f.sprites[i].frame = frame.max(0) as u32;
    f.sprites[i].clip = clip;
}
fn action(
    f: &mut SceneFrame,
    id: &str,
    label: &str,
    r: Rect,
    name: &str,
    index: Option<usize>,
    keys: &[&str],
) {
    control(f, id, label, r, game("minigameAction", name, index), keys)
}
fn start(f: &mut SceneFrame, name: &str, keys: &[&str], mouse_press: bool) {
    action(
        f,
        "minigame-start",
        name,
        Rect::new(0, 0, 640, 480),
        "start",
        None,
        keys,
    );
    if mouse_press {
        let control = f.controls.last_mut().unwrap();
        control.on_press = Some(control.action.clone());
        control.native_held = true;
        control.keys.push("MouseLeft".into());
    }
}
fn held(f: &mut SceneFrame, id: &str, label: &str, r: Rect, side: &str, keys: &[&str], st: &Value) {
    let pressed = Action::Game(
        json!({"type":"minigameAction","action":"input","left":side=="left"||b(st,"/left"),"right":side=="right"||b(st,"/right"),"fire":b(st,"/fire")}),
    );
    control(f, id, label, r, pressed.clone(), keys);
    let ctrl = f.controls.last_mut().unwrap();
    ctrl.on_press = Some(pressed);
    ctrl.on_release = Some(Action::Game(
        json!({"type":"minigameAction","action":"input","left":side!="left"&&b(st,"/left"),"right":side!="right"&&b(st,"/right"),"fire":b(st,"/fire")}),
    ));
}
fn score(f: &mut SceneFrame, id: &str, value: i32, x: i32, y: i32) {
    text(f, id, value.to_string(), Rect::new(x, y, 120, 16), [255; 4]);
    f.texts.last_mut().unwrap().font = TextFont::Ascii;
}

pub(super) fn compose(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
) {
    let state = &snapshot["pending"]["state"];
    let name = s(snapshot, "/pending/game");
    f.hold_on_exit |= matches!(name, "gas" | "tracking" | "firebee" | "fire" | "hammer");
    match name {
        "tracking" => tracking(f, c, state, ui),
        "hammer" => hammer(f, state, ui),
        "fist" => fist(f, state),
        "gas" => gas(f, state),
        "fire" => fire(f, state),
        "firebee" => firebee(f, state),
        "spiritSlots" => {
            super::map::compose(f, c, snapshot, ui);
            f.controls.clear();
            let first = f.sprites.len();
            let palette = ui
                .runtime
                .spirit_slot_palette
                .clone()
                .or_else(|| slot_palette(f));
            slots(f, c, state);
            for sprite in &mut f.sprites[first..] {
                sprite.bitmap_palette.clone_from(&palette);
            }
        }
        _ => {}
    }
    if name != "spiritSlots"
        && (s(state, "/phase") == "reward" || name == "fire" && b(state, "/rewardStarted"))
    {
        // The fire loop drains keyboard records at 0044FBDA before the
        // bonus polls again. The held right mouse button survives both polls.
        let keys: &[&str] = if name == "fire" {
            &["MouseRight"]
        } else {
            &["Escape:up", "MouseRight"]
        };
        action(
            f,
            "minigame-finish-reward",
            "完成小游戏奖励",
            // 00453B79..00453B8D accepts Escape or the right mouse button.
            // A normal left click and Enter/Space do not skip the counter.
            Rect::new(0, 0, 0, 0),
            "finishRewardAnimation",
            None,
            keys,
        );
        f.controls.last_mut().unwrap().native_held = true;
    }
    f.tick = Some(json!({"type":"minigameTick"}));
}

fn bonus_at(f: &mut SceneFrame, kind: &str, state: &Value, _clock: u64) {
    if !b(state, "/visible") || b(state, "/finished") {
        return;
    }
    let (x, y) = match kind {
        "ham" | "fire" => (191, 142),
        "targ" => (213, 125),
        "fly" => (133, 96),
        _ => (173, 96),
    };
    bmp(
        f,
        "bonus-description",
        "public/bonus",
        &format!("{kind}desc"),
        x,
        y,
        100,
        None,
    );
    let i = flc(
        f,
        "bonus-animation",
        "public/bonus",
        &format!("{kind}bns"),
        x + 51,
        y + 62,
        101,
        0,
    );
    f.sprites[i].playback = Some(Playback {
        interval_ms: 40,
        once: true,
        max_advances: 1,
        immediate: true,
    });
    for (key, units, dy) in [
        ("value", "valueUnits", 7),
        ("increment", "incrementUnits", 70),
    ] {
        let value = n(state, &format!("/{key}"));
        let mut digits = value
            .unsigned_abs()
            .to_string()
            .chars()
            .map(|ch| ch.to_digit(10).unwrap_or(0))
            .collect::<Vec<_>>();
        if let Some(unit) = state[units].as_u64()
            && let Some(last) = digits.last_mut()
        {
            *last = unit as u32;
        }
        let width = n(state, "/digitCount").max(0) as usize;
        for index in 0..width {
            if index + digits.len() < width {
                continue;
            }
            let digit = digits[index + digits.len() - width];
            bmp(
                f,
                &format!("bonus-{key}-{index}"),
                "public/bonus",
                &format!("{kind}fig"),
                x + 157 + index as i32 * 28,
                y + dy,
                102,
                Some(Rect::new(digit as i32 * 26, 0, 26, 38)),
            );
        }
    }
}

fn tracking(f: &mut SceneFrame, c: &SceneContent<'_>, st: &Value, ui: &PresentationState) {
    let phase = s(st, "/phase");
    let sampled = super::native_tracking::current(st, ui);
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
        if super::native_tracking::idle_finished_before_draw(st, ui, i) {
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
                elapsed_ms: if super::native_tracking::idle_finished(st, ui, i) {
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
fn tracking_cursor(f: &mut SceneFrame, st: &Value, ui: &PresentationState, choose: bool) {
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
fn tracking_sound(f: &mut SceneFrame, _st: &Value, phase: &str) {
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
fn hammer(f: &mut SceneFrame, st: &Value, ui: &PresentationState) {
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
fn loss_y(frame: i32) -> i32 {
    [
        -100, -100, -100, -100, -100, -100, -100, -100, -100, -100, -100, -100, -100, -100, -100,
        -100, -100, -100, -100, -100, -50, 0, 50, 120, 200, 200, 120, 80, 120, 200, 200, 120, 200,
    ]
    .get(frame.max(0) as usize)
    .copied()
    .unwrap_or(200)
}
fn fist(f: &mut SceneFrame, st: &Value) {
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
fn gas(f: &mut SceneFrame, st: &Value) {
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
pub(super) fn valid_reward_frame(cue: &NativeCue) -> bool {
    use virtual_life_core::{
        fire::FireGame, firebee::FirebeeGame, fist::FistGame, gas::GasGame, hammer::HammerGame,
        minigames::TrackingGame,
    };
    let pending = &cue.data["snapshot"]["pending"];
    let state = &pending["state"];
    if cue.frame != 0
        || cue.motion.is_some()
        || cue.audio.is_some()
        || s(pending, "/kind") != "minigame"
        || s(state, "/phase") != "finished"
        || !b(state, "/reward/finished")
        || n(state, "/reward/valuePhase") != 3
        || !(1..=10).contains(&n(state, "/reward/digitCount"))
    {
        return false;
    }
    // Validate the typed completed state before allowing a restored cue to
    // select resources. Only the already-completed draw is retained; it never
    // returns to the domain or consumes RNG.
    match s(pending, "/game") {
        "fire" => serde_json::from_value::<FireGame>(state.clone())
            .is_ok_and(|game| game.reward_started && game.finished),
        "firebee" => serde_json::from_value::<FirebeeGame>(state.clone()).is_ok(),
        "fist" => serde_json::from_value::<FistGame>(state.clone()).is_ok(),
        "gas" => serde_json::from_value::<GasGame>(state.clone()).is_ok(),
        "hammer" => {
            serde_json::from_value::<HammerGame>(state.clone()).is_ok()
                && cue.data["pressed"].is_boolean()
                && cue.data["pointer"].as_array().is_some_and(|point| {
                    point.len() == 2
                        && point
                            .iter()
                            .all(|value| value.as_i64().is_some_and(|n| i32::try_from(n).is_ok()))
                })
        }
        "tracking" => serde_json::from_value::<TrackingGame>(state.clone()).is_ok(),
        _ => false,
    }
}

pub(super) fn compose_reward_frame(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    cue: &NativeCue,
    ui: &PresentationState,
) {
    let mut snapshot = cue.data["snapshot"].clone();
    // 00453C65 returns without drawing its description/animation/digits, but
    // every caller still submits the surface drawn in this last iteration.
    // Fire and hammer retain their updated actors, fist retains its frozen
    // playfield, and the other three use only a full background. This is a
    // presentation projection, not a domain phase.
    let fire = s(&snapshot, "/pending/game") == "fire";
    snapshot["pending"]["state"]["phase"] = json!(if fire { "playing" } else { "reward" });
    if s(&snapshot, "/pending/game") == "hammer" {
        let mut sampled_ui = ui.clone();
        sampled_ui.pointer = (n(&cue.data, "/pointer/0"), n(&cue.data, "/pointer/1"));
        sampled_ui.pressed = b(&cue.data, "/pressed").then(|| "hammer-terminal".into());
        compose(f, c, &snapshot, &sampled_ui);
    } else {
        compose(f, c, &snapshot, ui);
    }
    f.controls.clear();
    f.tick = None;
}

pub(super) fn valid_hammer_loss_frame(cue: &NativeCue) -> bool {
    use virtual_life_core::hammer::{HammerGame, HammerPhase};
    let pending = &cue.data["snapshot"]["pending"];
    cue.frame == 0
        && cue.motion.is_none()
        && cue.audio.is_none()
        && s(pending, "/kind") == "minigame"
        && s(pending, "/game") == "hammer"
        && serde_json::from_value::<HammerGame>(pending["state"].clone()).is_ok_and(|game| {
            game.phase == HammerPhase::Finished
                && game.loss_frame == 33
                && game.score < HammerGame::PASS_SCORE
                && game.reward.is_none()
        })
        && cue.data["pressed"].is_boolean()
        && cue.data["pointer"].as_array().is_some_and(|point| {
            point.len() == 2
                && point
                    .iter()
                    .all(|value| value.as_i64().is_some_and(|n| i32::try_from(n).is_ok()))
        })
}

pub(super) fn valid_fire_loss_frame(cue: &NativeCue) -> bool {
    use virtual_life_core::fire::{FireGame, FirePhase};
    let pending = &cue.data["snapshot"]["pending"];
    cue.frame == 0
        && cue.motion.is_none()
        && cue.audio.is_none()
        && s(pending, "/kind") == "minigame"
        && s(pending, "/game") == "fire"
        && serde_json::from_value::<FireGame>(pending["state"].clone()).is_ok_and(|game| {
            game.phase == FirePhase::Finished
                && game.finished
                && game.failed
                && game.loss_banner
                && game.loss_frame == 33
                && !game.loss_animation
                && !game.reward_started
                && game.reward.is_none()
        })
}

pub(super) fn compose_fire_loss_frame(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    cue: &NativeCue,
    ui: &PresentationState,
) {
    compose(f, c, &cue.data["snapshot"], ui);
    f.controls.clear();
    f.tick = None;
}

pub(super) fn compose_hammer_loss_frame(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    cue: &NativeCue,
    ui: &PresentationState,
) {
    let mut snapshot = cue.data["snapshot"].clone();
    snapshot["pending"]["state"]["phase"] = json!("lost");
    let mut sampled_ui = ui.clone();
    sampled_ui.pointer = (n(&cue.data, "/pointer/0"), n(&cue.data, "/pointer/1"));
    sampled_ui.pressed = b(&cue.data, "/pressed").then(|| "hammer-terminal".into());
    compose(f, c, &snapshot, &sampled_ui);
    f.controls.clear();
    f.tick = None;
}

pub(super) fn valid_firebee_frame(cue: &NativeCue) -> bool {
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

fn firebee(f: &mut SceneFrame, st: &Value) {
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
fn fire(f: &mut SceneFrame, st: &Value) {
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
fn slot_palette(frame: &SceneFrame) -> Option<BitmapPalette> {
    Some(BitmapPalette {
        base: frame.palette.clone()?,
        sections: frame.palette_sections.clone(),
        overrides: frame.palette_overrides.clone(),
        effect: None,
    })
}

pub(crate) fn prepare_spirit_slot_palette(
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &mut PresentationState,
) {
    if s(snapshot, "/pending/game") != "spiritSlots" {
        ui.runtime.spirit_slot_palette = None;
    } else if ui.screen == Screen::Game
        && !super::events::blocking(ui)
        && ui.runtime.spirit_slot_palette.is_none()
        && let Some(map) = super::native_terrain::map(c, snapshot)
    {
        // 0041F7E4 constructs the board before 0041F9E5 redraws the map.
        // Later palette cycles recolor those same indexed surfaces.
        let mut frame = SceneFrame::default();
        super::native_terrain::palette(
            &mut frame,
            c,
            snapshot,
            super::native_terrain::Phase::Ready,
        );
        frame
            .palette_overrides
            .extend(super::map::cycle_overrides(map, &ui.runtime.map.cycles));
        ui.runtime.spirit_slot_palette = slot_palette(&frame);
    }
}

fn slots(f: &mut SceneFrame, c: &SceneContent<'_>, st: &Value) {
    f.camera = CameraState::new("spiritSlots");
    let spirit = n(st, "/spirit");
    let name = if spirit == 2 {
        if b(st, "/positiveMoney") { "l1" } else { "l2" }
    } else if spirit == 3 {
        "l4"
    } else {
        "l3"
    };
    sprite(
        f,
        "spirit-panel",
        c.resolve(&format!("spirit/{name}.bmp")),
        191,
        141,
        200,
    );
    if spirit != 2 {
        let i = sprite(
            f,
            "spirit-attribute",
            c.resolve("spirit/l6.bmp"),
            216,
            186,
            201,
        );
        f.sprites[i].source = Some(Rect::new(0, n(st, "/attribute/value") * 21, 49, 21));
    }
    for index in if spirit == 2 { 0 } else { 1 }..4 {
        let i = sprite(
            f,
            &format!("spirit-digit-{index}"),
            c.resolve("spirit/l5.bmp"),
            303 + index * 32,
            185,
            201,
        );
        f.sprites[i].source = Some(Rect::new(
            0,
            n(st, &format!("/digits/{index}/value")) * 21,
            11,
            21,
        ));
    }
    if s(st, "/phase") == "spinning" {
        action(
            f,
            "spirit-stop",
            "停止神灵转盘",
            Rect::new(0, 0, 640, 480),
            "stop",
            None,
            &["Enter", "Space", "Escape"],
        );
    }
}

#[cfg(test)]
mod original_input_tests {
    use super::*;
    use virtual_life_core::{
        fire::{FireGame, FireInput},
        rng::ReplayRng,
    };

    fn frame(name: &str, state: Value) -> SceneFrame {
        let content = SceneContent {
            manifest: &Value::Null,
            maps: &Value::Null,
            rules: &Value::Null,
        };
        let mut frame = SceneFrame::default();
        compose(
            &mut frame,
            &content,
            &json!({"pending":{"kind":"minigame","game":name,"state":state}}),
            &PresentationState::default(),
        );
        frame
    }

    #[test]
    fn minigame_help_controls_match_original_scan_codes_and_edges() {
        let evidence: Value = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/original-minigame-input.json"
        ))
        .unwrap();
        for (name, state) in [
            ("fire", serde_json::to_value(FireGame::new(1000)).unwrap()),
            (
                "hammer",
                serde_json::to_value(virtual_life_core::hammer::HammerGame::new()).unwrap(),
            ),
            (
                "fist",
                serde_json::to_value(virtual_life_core::fist::FistGame::new(1000)).unwrap(),
            ),
            (
                "gas",
                serde_json::to_value(virtual_life_core::gas::GasGame::new(1000)).unwrap(),
            ),
            (
                "firebee",
                serde_json::to_value(virtual_life_core::firebee::FirebeeGame::new(1000)).unwrap(),
            ),
            (
                "tracking",
                serde_json::to_value(virtual_life_core::minigames::TrackingGame::new(
                    &mut ReplayRng::new(42),
                ))
                .unwrap(),
            ),
        ] {
            let frame = frame(name, state);
            let control = frame
                .controls
                .iter()
                .find(|control| control.id == "minigame-start")
                .unwrap();
            let help = &evidence["help"][name];
            let mut expected: Vec<String> = help["keyEvents"]
                .as_array()
                .unwrap()
                .iter()
                .map(|event| {
                    let key = match event["scanCode"].as_u64().unwrap() {
                        1 => "Escape",
                        28 => "Enter",
                        57 => "Space",
                        code => panic!("Unexpected original scan code {code}"),
                    };
                    format!("{key}{}", if event["edge"] == "up" { ":up" } else { "" })
                })
                .collect();
            if help["rightMouse"] == true {
                expected.push("MouseRight".into());
            }
            if help["leftMouseHeld"] == true {
                expected.push("MouseLeft".into());
            }
            let mut actual = control.keys.clone();
            actual.sort();
            expected.sort();
            assert_eq!(
                actual, expected,
                "{name} must retain its own original help bindings"
            );
            assert_eq!(control.bounds, Rect::new(0, 0, 640, 480));
            assert_eq!(
                control.on_press.is_some(),
                help["rightMouse"] == true,
                "fire/hammer poll held mouse buttons; the other help dialogs wait for left release"
            );
        }
    }

    #[test]
    fn fire_reward_uses_the_public_skip_control_while_its_phase_is_playing() {
        let mut game = FireGame::new(1000);
        let mut rng = ReplayRng::new(42);
        game.start().unwrap();
        for _ in 0..2000 {
            if game.reward_started {
                break;
            }
            if game.win_stage == 0 {
                game.input(if game.hand {
                    FireInput::Right
                } else {
                    FireInput::Left
                })
                .unwrap();
            }
            game.tick(17, &mut rng).unwrap();
        }
        assert!(game.reward_started);
        for _ in 0..3 {
            if game.reward.as_ref().unwrap().value_phase == 2 {
                break;
            }
            game.tick(1601, &mut rng).unwrap();
        }
        assert_eq!(game.reward.as_ref().unwrap().value_phase, 2);
        assert!(game.reward.as_ref().unwrap().remaining_delta > 0);
        let scene = frame("fire", serde_json::to_value(&game).unwrap());
        let control = scene
            .controls
            .iter()
            .find(|control| control.id == "minigame-finish-reward")
            .expect("fire keeps phase=playing while its original bonus counter is visible");
        let Action::Game(command) = &control.action else {
            panic!("Reward must dispatch to the core")
        };
        assert_eq!(command["action"], "finishRewardAnimation");
        assert_eq!(control.keys, ["MouseRight"]);
        assert_eq!(control.bounds, Rect::new(0, 0, 0, 0));
        assert!(control.native_held);
        game.finish_reward_animation().unwrap();
        game.tick(17, &mut rng).unwrap();
        assert_eq!(game.reward.as_ref().unwrap().value_phase, 3);
        assert_eq!(game.reward.as_ref().unwrap().value, 1100);
        game.tick(1501, &mut rng).unwrap();
        assert_eq!(game.final_charm().unwrap(), 1100);
    }

    #[test]
    fn gas_f1_and_throw_follow_original_key_release() {
        let mut game = virtual_life_core::gas::GasGame::new(1000);
        game.start().unwrap();
        let scene = frame("gas", serde_json::to_value(game).unwrap());
        assert_eq!(
            scene
                .controls
                .iter()
                .find(|control| control.id == "gas-help")
                .unwrap()
                .keys,
            ["F1:up"]
        );
        assert_eq!(
            scene
                .controls
                .iter()
                .find(|control| control.id == "gas-throw")
                .unwrap()
                .keys,
            ["Space:up", "Enter:up"]
        );
    }

    #[test]
    fn lightning_covers_the_upper_board_and_owns_its_dark_frames() {
        for (active, frame_number, expected) in [
            (true, 0, Some(([51, 254], [1.35; 3]))),
            (true, 1, None),
            (true, 2, Some(([51, 254], [1.35; 3]))),
            (true, 3, None),
            (false, 0, Some(([63, 254], [2.5, 1.2, 0.5]))),
        ] {
            let scene = frame(
                "fire",
                json!({"phase":"playing", "winStage":1, "fireFlash":true,
                "lightningActive":active, "lightningFrame":frame_number}),
            );
            assert_eq!(scene.color_scale, expected);
        }
    }

    #[test]
    fn tracking_memorize_allows_pressing_enter_or_clicking_the_canvas() {
        let mut rng = ReplayRng::new(42);
        let mut game = virtual_life_core::minigames::TrackingGame::new(&mut rng);
        game.start(&mut rng).unwrap();
        for _ in 0..320 {
            game.tick(17, &mut rng).unwrap();
        }
        let scene = frame("tracking", serde_json::to_value(game).unwrap());
        let control = scene
            .controls
            .iter()
            .find(|control| control.id == "tracking-next")
            .unwrap();
        assert_eq!(control.bounds, Rect::new(0, 0, 640, 480));
        assert_eq!(control.keys, ["Enter"]);
        assert!(control.on_press.is_some());
        assert!(control.native_held);
        assert!(
            scene
                .texts
                .iter()
                .any(|text| text.id == "tracking-memorize-instruction")
        );
        assert!(
            scene
                .sprites
                .iter()
                .all(|sprite| sprite.id != "tracking-prompt")
        );
    }

    #[test]
    fn native_minigame_music_starts_and_ends_at_the_original_call_sites() {
        let mut gas = virtual_life_core::gas::GasGame::new(1000);
        let ready = frame("gas", serde_json::to_value(&gas).unwrap());
        assert!(
            ready
                .sounds
                .iter()
                .any(|sound| sound.resource_id.ends_with("gbsa03.wav"))
        );
        assert!(
            !ready
                .sounds
                .iter()
                .any(|sound| sound.resource_id.ends_with("gbsb07.wav"))
        );
        gas.start().unwrap();
        gas.show_help().unwrap();
        let help = frame("gas", serde_json::to_value(gas).unwrap());
        assert!(
            help.sounds
                .iter()
                .any(|sound| sound.resource_id.ends_with("gbsb07.wav"))
        );
        assert!(
            !help
                .sounds
                .iter()
                .any(|sound| sound.resource_id.ends_with("gbsa03.wav"))
        );
        let reward = frame("firebee", json!({"phase":"reward"}));
        for resource in ["gbsg01.wav", "gbsg09.wav"] {
            assert!(
                reward
                    .sounds
                    .iter()
                    .any(|sound| sound.resource_id.ends_with(resource))
            );
        }
    }

    #[test]
    fn tracking_draws_original_help_feedback_and_summary_without_a_next_round_button() {
        use virtual_life_core::minigames::{TrackingGame, TrackingPhase};
        let mut rng = ReplayRng::new(42);
        let mut game = TrackingGame::new(&mut rng);
        let ready = frame("tracking", serde_json::to_value(&game).unwrap());
        assert!(
            ready
                .sprites
                .iter()
                .any(|sprite| sprite.resource_id == "install/gbs/bg02_1.bmp"
                    && sprite.x == 131
                    && sprite.y == 51)
        );
        assert!(
            !ready
                .sprites
                .iter()
                .any(|sprite| sprite.id.starts_with("tracking-object-"))
        );
        game.start(&mut rng).unwrap();
        for _ in 0..320 {
            game.tick(17, &mut rng).unwrap();
        }
        game.start_shuffle(&mut rng).unwrap();
        for _ in 0..500 {
            if game.phase == TrackingPhase::Choose {
                break;
            }
            game.tick(17, &mut rng).unwrap();
        }
        game.choose(game.target).unwrap();
        let choice = frame("tracking", serde_json::to_value(&game).unwrap());
        assert!(
            !choice
                .sprites
                .iter()
                .any(|sprite| sprite.id == "tracking-feedback")
        );
        game.tick(17, &mut rng).unwrap();
        let feedback = frame("tracking", serde_json::to_value(&game).unwrap());
        assert!(
            feedback
                .sprites
                .iter()
                .any(|sprite| sprite.resource_id == "install/gbs/gbs05.flc")
        );
        assert!(!feedback.controls.iter().any(|control| matches!(&control.action, Action::Game(command) if command["action"] == "nextRound")));
        assert!(
            feedback
                .controls
                .iter()
                .any(|control| control.keys == ["F1"])
        );
        game.round = 3;
        game.next_round(&mut rng).unwrap();
        let summary = frame("tracking", serde_json::to_value(&game).unwrap());
        assert!(
            summary
                .sprites
                .iter()
                .any(|sprite| sprite.resource_id == "install/gbs/wina.flc"
                    && sprite.x == 192
                    && sprite.y == 137)
        );
        assert_eq!(summary.controls.len(), 1);
        assert_eq!(summary.controls[0].keys, ["Enter"]);
        assert_eq!(summary.controls[0].bounds, Rect::new(0, 0, 0, 0));
    }

    #[test]
    fn tracking_feedback_clocks_match_the_untouched_original_flc_headers() {
        let manifest: Value = serde_json::from_slice(
            &std::fs::read(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        let game = virtual_life_core::minigames::TrackingGame::new(&mut ReplayRng::new(42));
        for (name, animation) in [
            "gbs05", "gbn01", "gbn07", "gbn04", "change_n", "gbn05", "gbn06", "wina",
        ]
        .into_iter()
        .zip(&game.animations)
        {
            let resource = format!("install/gbs/{name}.flc");
            let sha = &manifest["resources"][resource]["sha256"];
            let object = manifest["objects"]
                .as_array()
                .unwrap()
                .iter()
                .find(|object| &object["sha256"] == sha)
                .unwrap();
            assert_eq!(
                object["media"]["frames"].as_u64(),
                Some(u64::from(animation.frames))
            );
            assert_eq!(
                object["media"]["speedRaw"].as_u64(),
                Some(u64::from(animation.interval))
            );
        }
        let content = SceneContent {
            manifest: &manifest,
            maps: &Value::Null,
            rules: &Value::Null,
        };
        let snapshot = json!({"pending":{"kind":"minigame","game":"tracking","state":{"phase":"shuffle","objects":[{"sprite":3},{"sprite":4}]}}});
        let mut ui = PresentationState {
            screen: Screen::Game,
            ..Default::default()
        };
        let scene = super::super::compose(&content, &snapshot, &ui);
        for (index, name) in ["gbu03", "gbu10"].into_iter().enumerate() {
            let sprite = scene
                .sprites
                .iter()
                .find(|sprite| sprite.id == format!("tracking-object-{index}"))
                .unwrap();
            assert_eq!(sprite.resource_id, format!("install/gbs/{name}.flc"));
            assert_eq!(content.media(&sprite.resource_id)["frameDelayMs"], 14);
            assert_eq!(
                sprite.playback.as_ref().unwrap().interval_ms,
                14,
                "preserve the original 14ms FLC header without a 16ms clamp"
            );
        }
        super::super::clocks::update_animations(&content, &snapshot, &mut ui, 0);
        super::super::clocks::update_animations(&content, &snapshot, &mut ui, 14);
        assert_eq!(ui.runtime.animations["tracking-object-0"].frame, 0);
        assert_eq!(ui.runtime.animations["tracking-object-1"].frame, 0);
        super::super::clocks::update_animations(&content, &snapshot, &mut ui, 1);
        assert_eq!(ui.runtime.animations["tracking-object-0"].frame, 1);
        assert_eq!(ui.runtime.animations["tracking-object-1"].frame, 1);
        super::super::clocks::update_animations(&content, &snapshot, &mut ui, 16);
        assert_eq!(ui.runtime.animations["tracking-object-0"].frame, 2);
        assert_eq!(ui.runtime.animations["tracking-object-1"].frame, 2);
    }

    #[test]
    fn tracking_summary_draws_the_last_wina_frame_at_the_original_two_second_exit() {
        use virtual_life_core::minigames::{TrackingGame, TrackingPhase};
        let mut rng = ReplayRng::new(42);
        let mut game = TrackingGame::with_intelligence(&mut rng, 1000);
        game.phase = TrackingPhase::Summary;
        game.correct = 3;
        game.tick(1999, &mut rng).unwrap();
        game.tick(1, &mut rng).unwrap();
        assert_eq!(game.phase, TrackingPhase::Summary);
        assert!(game.summary_finished);
        let boundary = frame("tracking", serde_json::to_value(&game).unwrap());
        let win = boundary
            .sprites
            .iter()
            .find(|sprite| sprite.resource_id == "install/gbs/wina.flc")
            .expect("00429513 still draws WINA before the final flip");
        assert_eq!(win.frame, game.animations[7].frame);
        assert!(
            !boundary
                .sprites
                .iter()
                .any(|sprite| sprite.id == "bonus-description")
        );
        game.tick(1, &mut rng).unwrap();
        assert_eq!(game.phase, TrackingPhase::Reward);
        let next = frame("tracking", serde_json::to_value(&game).unwrap());
        assert!(
            !next
                .sprites
                .iter()
                .any(|sprite| sprite.resource_id == "install/gbs/wina.flc")
        );
        assert!(
            next.controls
                .iter()
                .any(|control| control.id == "minigame-finish-reward")
        );
        for correct in [0, 3] {
            game = TrackingGame::with_intelligence(&mut rng, 1000);
            game.phase = TrackingPhase::Summary;
            game.correct = correct;
            game.finish_summary().unwrap();
            game.tick(1, &mut rng).unwrap();
            let enter_frame = frame("tracking", serde_json::to_value(&game).unwrap());
            assert_eq!(game.phase, TrackingPhase::Summary);
            assert!(game.summary_finished);
            assert!(enter_frame.sprites.iter().any(|sprite| sprite.id
                == if correct == 0 {
                    "tracking-loss"
                } else {
                    "tracking-win"
                }));
            assert!(
                !enter_frame
                    .controls
                    .iter()
                    .any(|control| control.id == "minigame-finish-reward")
            );
            game.tick(1, &mut rng).unwrap();
            assert_eq!(
                game.phase,
                if correct == 0 {
                    TrackingPhase::Finished
                } else {
                    TrackingPhase::Reward
                }
            );
        }
        game.phase = TrackingPhase::SummaryShake;
        game.correct = 0;
        game.summary_y = 200;
        for shake in [0, 8, 15] {
            game.shake_frame = shake;
            let result = frame("tracking", serde_json::to_value(&game).unwrap());
            assert_eq!(result.offset, (0, 0));
            assert!(
                result
                    .sprites
                    .iter()
                    .any(|sprite| sprite.id == "tracking-loss")
            );
            assert!(result.controls.is_empty());
        }
    }

    #[test]
    fn tracking_help_and_original_sleep_preserve_clocks_and_resume_one_frame() {
        let manifest = json!({"resources":{"install/gbs/gbu01.flc":{"sha256":"idle"}},"objects":[{"sha256":"idle","media":{"frames":6,"speedRaw":100}}]});
        let content = SceneContent {
            manifest: &manifest,
            maps: &Value::Null,
            rules: &Value::Null,
        };
        let mut snapshot = json!({"pending":{"kind":"minigame","game":"tracking","state":{"phase":"memorize","round":1,"objects":[{"x":140,"y":220,"sprite":0}]}}});
        let mut ui = PresentationState {
            screen: Screen::Game,
            ..Default::default()
        };
        super::super::clocks::update_animations(&content, &snapshot, &mut ui, 10);
        super::super::clocks::update_animations(&content, &snapshot, &mut ui, 101);
        assert_eq!(ui.runtime.animations["tracking-object-0"].frame, 1);
        snapshot["pending"]["state"]["phase"] = json!("help");
        super::super::clocks::update_animations(&content, &snapshot, &mut ui, 5000);
        assert_eq!(ui.runtime.animations["tracking-object-0"].frame, 1);
        snapshot["pending"]["state"]["phase"] = json!("memorize");
        super::super::clocks::update_animations(&content, &snapshot, &mut ui, 1);
        assert_eq!(
            ui.runtime.animations["tracking-object-0"].frame, 2,
            "original updater advances at most once after a long help dialog"
        );
        snapshot["pending"]["state"]["phase"] = json!("shuffleWait");
        super::super::clocks::update_animations(&content, &snapshot, &mut ui, 1000);
        assert_eq!(ui.runtime.animations["tracking-object-0"].frame, 2);
        snapshot["pending"]["state"]["phase"] = json!("choose");
        for (pointer, source_x) in [((140, 220), 0), ((141, 221), 29), ((210, 300), 0)] {
            ui.pointer = pointer;
            let scene = super::super::compose(&content, &snapshot, &ui);
            let cursor = scene
                .sprites
                .iter()
                .find(|sprite| sprite.id == "tracking-cursor")
                .unwrap();
            assert_eq!(cursor.source, Some(Rect::new(source_x, 0, 28, 35)));
            assert_eq!(cursor.transparent, Transparency::Index(1));
        }
    }

    #[test]
    fn hammer_repeated_shared_sound_calls_keep_one_unfinished_player() {
        let manifest = json!({"_audioDurations":{"install/hammer/sound/gbsd03.wav":1000,"install/hammer/sound/gbsd02.wav":1000}});
        let content = SceneContent {
            manifest: &manifest,
            maps: &Value::Null,
            rules: &Value::Null,
        };
        let mut hammer = virtual_life_core::hammer::HammerGame::new();
        hammer.start().unwrap();
        hammer.targets[0].phase = 2;
        hammer.targets[0].kind = 1;
        hammer.targets[1].phase = 2;
        let snapshot = |game: &virtual_life_core::hammer::HammerGame| json!({"pending":{"kind":"minigame","game":"hammer","state":game}});
        let mut ui = PresentationState {
            screen: Screen::Game,
            ..Default::default()
        };
        ui.runtime.previous_snapshot = snapshot(&hammer);
        hammer.strike_index(0).unwrap();
        hammer.tick(1, &mut ReplayRng::new(42)).unwrap();
        assert!(
            hammer.sound_events.is_empty(),
            "normal app scheduling ticks after applying the strike"
        );
        super::super::clocks::update_presentation(&content, &snapshot(&hammer), &mut ui, 0);
        assert_eq!(
            ui.runtime.one_shots.len(),
            1,
            "the two target misses share one native sound object"
        );
        ui.runtime.one_shots[0].position_ms = Some(120);
        ui.runtime.one_shots[0].paused = true;
        hammer.strike_index(0).unwrap();
        super::super::clocks::update_presentation(&content, &snapshot(&hammer), &mut ui, 0);
        assert_eq!(ui.runtime.one_shots.len(), 1);
        assert_eq!(ui.runtime.one_shots[0].position_ms, Some(120));
        assert!(!ui.runtime.one_shots[0].paused);
        hammer.strike_index(0).unwrap();
        super::super::clocks::update_presentation(&content, &snapshot(&hammer), &mut ui, 0);
        assert_eq!(
            ui.runtime.one_shots.len(),
            2,
            "the armour score and other target's miss use different sound objects"
        );
    }
}
