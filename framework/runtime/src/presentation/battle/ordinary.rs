use super::*;

pub(crate) fn ordinary_versus_portrait(st: &Value) -> usize {
    let stage = n(st, "/input/stage");
    let career = n(st, "/input/career");
    if stage < 2 {
        25
    } else if stage < 4 {
        26
    } else if stage == 4 {
        27
    } else if career < 0 {
        28
    } else {
        career as usize
    }
}

pub(super) fn require_battle_art<'a>(
    f: &mut SceneFrame,
    images: impl IntoIterator<Item = &'a Value>,
) {
    f.required_resources.extend(
        images
            .into_iter()
            .filter_map(|image| image["resource"].as_str())
            .map(str::to_owned),
    );
}

pub(super) fn ordinary_versus(
    f: &mut SceneFrame,
    rules: &Value,
    snapshot: &Value,
    st: &Value,
    [enemy, sex, class]: [usize; 3],
) {
    let r = &rules["rendering"];
    f.palette = Some(s(&r["versusDoors"][0], "/resource").into());
    let left = n(st, "/openingLeftX");
    let right = n(st, "/openingRightX") - 228;
    for (side, x) in [left, 228 + right].into_iter().enumerate() {
        versus_at(
            f,
            &format!("versus-door-{side}"),
            &r["versusDoors"][side],
            x,
            0,
            1,
        );
    }
    let portrait = ordinary_versus_portrait(st);
    versus_at(
        f,
        "versus-enemy",
        &r["versusEnemyPortraits"][enemy],
        23 + left,
        24,
        2,
    );
    versus_at(
        f,
        "versus-player",
        &r["versusPlayerPortraits"][sex][portrait],
        523 + right,
        347,
        2,
    );
    let rank = n(&st["persistent"]["enemies"][enemy], "/rank");
    for (i, value, x, y) in [
        (0, s(&rules["enemyNames"][enemy], "").to_owned(), 34, 161),
        (1, (rank + 1).to_string(), 34, 213),
        (
            2,
            s(&rules["enemyDescriptions"][enemy], "").to_owned(),
            34,
            267,
        ),
        (
            3,
            if rank == 9 {
                "0".into()
            } else {
                n(st, "/enemyHp").to_string()
            },
            34,
            322,
        ),
        (4, s(snapshot, "/player/name").to_owned(), 526, 137),
        (5, n(st, "/input/lifeLevel").to_string(), 556, 189),
        (6, s(&r["classNames"][sex][class], "").to_owned(), 526, 243),
        (7, n(st, "/hp").to_string(), 504, 298),
    ] {
        label(
            f,
            &format!("versus-label-{i}"),
            value,
            x + if i < 4 { left } else { right },
            y,
            16,
            WHITE,
            false,
        );
    }
}

pub(super) fn ordinary_help_image(
    f: &mut SceneFrame,
    rendering: &Value,
    state: &Value,
    background: usize,
) {
    if background < 5 {
        image(
            f,
            "battle-foreground",
            &rendering["backgroundOverlays"][background],
            10,
        );
    }
    let track = if state["drawnHelp"].is_object() {
        &state["drawnHelp"]["animation"]
    } else {
        &state["tracks"][format!("help{}", n(state, "/helpPage"))]
    };
    ordinary_animation(f, "battle-help", track, rendering, 20);
}

pub(super) fn ordinary(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    st: &Value,
    ui: &PresentationState,
) {
    let rules = &c.rules["battle"];
    let r = &rules["rendering"];
    let phase = st
        .pointer("/drawnScene/phase")
        .and_then(Value::as_str)
        .unwrap_or_else(|| s(st, "/phase"));
    let enemy = n(st, "/enemy").max(0) as usize;
    let sex = n(st, "/input/sex").max(0) as usize;
    let class = n(st, "/playerClass").max(0) as usize;
    let background = n(st, "/background").max(0) as usize;
    let opening = b(st, "/showOpening");
    let resumed_from_help = st["helpBackdrop"].is_object();
    let intro_drawn = s(st, "/drawnScene/phase") == "intro";
    let returning_to_intro =
        intro_drawn && !b(st, "/help") && !resumed_from_help && st["drawnHelp"].is_object();
    let help =
        b(st, "/help") || st["drawnHelp"].is_object() && !resumed_from_help && !returning_to_intro;
    f.hold_while_loading = true;
    if help || opening && n(st, "/persistent/visits") == 0 {
        // Load the whole guide once so a page change cannot become a network wait.
        require_battle_art(f, a(r, "/effectOverlays").iter().take(9));
    }
    if phase != "reward" {
        // These layers must be available before a dialogue can advance or a hand can be dealt.
        for group in ["panels", "cards", "selectedCards", "hpDigits"] {
            require_battle_art(f, a(r, &format!("/{group}")));
        }
        require_battle_art(
            f,
            [
                &r["backgrounds"][background],
                &r["actors"][sex][class][0],
                &r["enemyActors"][enemy][0],
                &r["timeDigits"],
                &r["healthBar"],
                &r["attackButton"],
            ],
        );
    }
    sound(f, "battle-music", s(r, "/sounds/music"), true, 0);
    if opening {
        // The portraits are still offscreen when the doors start moving.
        require_battle_art(f, a(r, "/versusDoors"));
        require_battle_art(
            f,
            [
                &r["versusEnemyPortraits"][enemy],
                &r["versusPlayerPortraits"][sex][ordinary_versus_portrait(st)],
            ],
        );
        f.required_resources.extend(
            [
                "install/font/ascfont.16",
                "install/font/stdfont.16",
                crate::assets::UI_FONT_RESOURCE,
            ]
            .map(str::to_owned),
        );
        let handoff = phase == "intro" && (intro_drawn || st["drawnHelp"].is_object());
        if !handoff {
            ordinary_versus(f, rules, snapshot, st, [enemy, sex, class]);
            return;
        }
    }
    if let Some(i) = image(f, "battle-background", &r["backgrounds"][background], 0) {
        f.camera = CameraState::new(format!("battle-{background}"));
        f.sprites[i].role = Role::Backdrop;
    }
    f.palette = Some(s(&r["backgrounds"][background], "/resource").into());
    for (meta, first, last) in [
        (&r["panels"][2], 142, 161),
        (&r["cards"][0], 202, 254),
        (&r["enemyActors"][enemy][0], 102, 141),
        (&r["actors"][sex][class][0], 162, 201),
    ] {
        f.palette_sections
            .push((s(meta, "/resource").into(), first, last));
    }
    if phase != "intro" && !s(st, "/paletteResource").is_empty() {
        f.palette_sections
            .push((s(st, "/paletteResource").into(), 62, 101));
    }
    if phase == "reward" && !help {
        reward(f, st, &r["bonus"]);
        control(
            f,
            "battle-reward",
            "完成战斗奖励",
            Rect::new(0, 0, 0, 0),
            game("battleAction", "finishRewardAnimation", None),
            &["Escape:up", "MouseRight"],
        );
        f.controls.last_mut().unwrap().native_held = true;
        return;
    }
    // The intro, help, and combat loops all query 00459A20.
    f.sampled_mouse_release = true;
    if help {
        // 00432DE0 polls mouse input without blitting a cursor.
        f.requests.push(SceneRequest::CursorHidden(true));
        // 00432DE0 submits the page it drew before accepting the input that
        // resets the next page. The ninth page also has its own final submit.
        ordinary_help_image(f, r, st, background);
        if b(st, "/help") {
            control(
                f,
                "battle-help-next",
                "下一页战斗教学",
                Rect::new(0, 0, 640, 480),
                game("battleAction", "requestHelpNext", None),
                &["Enter"],
            );
        }
        return;
    }
    let playing = phase != "intro";
    if playing {
        for (index, panel) in a(r, "/panels").iter().enumerate() {
            image(f, &format!("battle-panel-{index}"), panel, 1);
        }
        for digit in 0..2 {
            let number = if digit == 0 {
                n(st, "/remaining") / 10
            } else {
                n(st, "/remaining") % 10
            };
            crop(
                f,
                &format!("battle-time-{digit}"),
                &r["timeDigits"],
                304 + digit * 16,
                37,
                2,
                Rect::new(0, number * 23, 16, 23),
            );
        }
        at(f, "battle-help-marker", &r["healthBar"], 620, 0, 2);
        ordinary_health(f, st, r);
    }
    let actor_resources: Vec<&str> = a(&r["actors"][sex][class], "")
        .iter()
        .chain(a(&r["enemyActors"][enemy], ""))
        .map(|v| s(v, "/resource"))
        .collect();
    let mut effects_started = false;
    for (i, layer) in a(st, "/layers").iter().enumerate() {
        let resource = s(layer, "/resource");
        let actor = actor_resources.contains(&resource);
        let ready = a(r, "/healthFlares")
            .iter()
            .any(|v| s(v, "/resource") == resource);
        if !ready && !actor {
            effects_started = true;
        }
        ordinary_animation(
            f,
            &format!("battle-layer-{i}"),
            layer,
            r,
            if ready {
                5
            } else if actor && !effects_started {
                10 + i as i32
            } else {
                40 + i as i32
            },
        );
    }
    if a(st, "/layers").is_empty() {
        for (i, name) in [
            format!("player{}", n(st, "/playerActor")),
            format!("enemy{}", n(st, "/enemyActor")),
        ]
        .iter()
        .enumerate()
        {
            ordinary_animation(
                f,
                &format!("battle-initial-{i}"),
                &st["tracks"][name],
                r,
                10 + i as i32,
            );
        }
    }
    if background < 5 {
        image(
            f,
            "battle-foreground",
            &r["backgroundOverlays"][background],
            25,
        );
    }
    for i in 5..8 {
        if playing || i == 5 {
            image(f, &format!("battle-front-panel-{i}"), &r["panels"][i], 26);
        }
    }
    // The original helpers draw before hand compaction and phase/result
    // changes. Old saves keep their former inference until their next tick.
    if !ordinary_captured_bitmaps(f, rules, st) && playing && !b(st, "/resultStarted") {
        for i in 0..n(st, "/cardCount").max(0) as usize {
            let card = &st["cards"][i];
            let is_selected = selected(&st["selected"][i]) && !b(st, "/dealing");
            let position = if is_selected {
                &r["selectedCardPositions"][i]
            } else {
                &rules["cardPositions"][i]
            };
            let x = if is_selected {
                n(position, "/0")
            } else {
                n(&st["cardX"][i], "")
            };
            at(
                f,
                &format!("battle-card-{i}"),
                &r[if is_selected {
                    "selectedCards"
                } else {
                    "cards"
                }][n(card, "/kind").max(0) as usize],
                x,
                n(position, "/1"),
                30,
            );
        }
        if b(st, "/playerAttacking") && n(st, "/attackPhase") == 0 {
            let mut slot = 0;
            for i in 0..n(st, "/cardCount").max(0) as usize {
                if selected(&st["usedSelected"][i]) {
                    let p = &r["comboCardPositions"]
                        [n(st, "/comboCount").saturating_sub(1) as usize][slot];
                    slot += 1;
                    at(
                        f,
                        &format!("battle-used-card-{i}"),
                        &r["cards"][n(&st["usedCards"][i], "/kind").max(0) as usize],
                        n(p, "/0"),
                        n(p, "/1"),
                        40,
                    );
                }
            }
        }
        if n(st, "/attackPhase") == 9 {
            for i in 0..8 {
                let word = if i < 4 {
                    i
                } else {
                    4 + n(st, "/godEffect") as usize * 4 + i - 4
                };
                at(
                    f,
                    &format!("battle-god-{i}"),
                    &r["words"][word],
                    (if i < 4 { 100 } else { 140 }) + (i % 4) as i32 * 80,
                    if i < 4 { 50 } else { 120 },
                    70,
                );
            }
        }
    }
    // A helper can draw its last glyphs before the caller changes phase or
    // starts the result. Retain that frame independently of the final flags.
    ordinary_titles(f, r, st, [background, sex, class, enemy], playing);
    if b(st, "/lost") && b(st, "/resultStarted") && n(st, "/remaining") != 0 {
        at(f, "battle-loss", &r["cross"], 163, n(st, "/lossY"), 90);
    }
    if phase == "intro" {
        control(
            f,
            "battle-start",
            "开始战斗",
            Rect::new(0, 0, 640, 480),
            game("battleAction", "requestStart", None),
            &["Enter"],
        );
    } else {
        control(
            f,
            "battle-help",
            "战斗帮助",
            Rect::new(620, 0, 19, 23),
            game("battleAction", "requestHelp", None),
            &["F1"],
        );
        if phase == "playing" {
            for i in 0..n(st, "/cardCount").max(0) as usize {
                let p = &rules["cardPositions"][i];
                enabled_control(
                    f,
                    &format!("battle-card-{i}"),
                    &format!("选择战斗卡片 {}", i + 1),
                    Rect::new(n(p, "/0"), n(p, "/1"), 48, 60),
                    game("battleAction", "selectCard", Some(i)),
                    !b(st, "/playerAttacking") && !b(st, "/dealing") && !b(st, "/resultStarted"),
                    &[],
                );
                let ctl = f.controls.last_mut().unwrap();
                ctl.on_hover = Some(game("battleAction", "hoverCard", Some(i)));
                ctl.on_leave = Some(game("battleAction", "hoverCard", None));
            }
        }
        if attack_button_visible(st) {
            let sprite_index = f.sprites.len();
            button(
                f,
                "battle-attack",
                &r["attackButton"],
                if attack_ready(st) {
                    game("battleAction", "attack", None)
                } else {
                    Action::Noop
                },
                "出招",
                80,
                ui,
            );
            // Original 0045A090 draws its pressed image on a release, before
            // starting the attack. Pointer-up has already cleared ui.pressed.
            if let Some(sprite) = f.sprites.get_mut(sprite_index) {
                if let Some(native_frame) = st["drawnHud"]["attackButtonFrame"].as_u64() {
                    sprite.frame = native_frame.min(2) as u32;
                } else if b(st, "/drawnHud/attackButtonPressed") || attack_release_visible(ui) {
                    sprite.frame = 2;
                }
            }
        }
        label(
            f,
            "battle-enemy-name",
            s(&rules["enemyNames"][enemy], ""),
            10,
            1,
            16,
            RED,
            true,
        );
        let powers = a(st, "/drawnHud/powers");
        for (index, id, path, y) in [
            (0, "battle-attack-power", "/attackPower", 426),
            (1, "battle-defense-power", "/defensePower", 441),
        ] {
            let value = if powers.len() == 2 {
                powers[index].as_i64()
            } else {
                Some(i64::from(n(st, path)))
            };
            if let Some(value) = value {
                label(f, id, value.to_string(), 478, y, 16, RED, true);
            }
        }
    }
    let talk = st
        .pointer("/drawnScene/text")
        .and_then(Value::as_str)
        .unwrap_or_else(|| s(st, "/text"));
    if !talk.is_empty() {
        label(f, "battle-talk", talk, 120, 360, 16, WHITE, true);
        f.texts.last_mut().unwrap().bounds = Rect::new(120, 360, 400, 100);
    }
    let damage_draws = a(st, "/drawnHud/damage");
    for (side, show, damage, x) in [
        (0, "/shownPlayerDamage", "/playerDamage", 420),
        (1, "/shownEnemyDamage", "/enemyDamage", 100),
    ] {
        // 00430F20 submits the old damage before 00431E10 can apply a new
        // impact. Old saves without this history retain their prior fallback.
        let value = if damage_draws.len() == 2 {
            damage_draws[side].as_i64().map(|value| value as i32)
        } else {
            b(st, show).then(|| n(st, damage))
        };
        if let Some(value) = value {
            label(
                f,
                &format!("battle-damage-{x}"),
                format!(
                    "{}{}{}",
                    s(r, "/damagePrefix"),
                    value,
                    s(r, "/damageSuffix")
                ),
                x,
                2,
                16,
                RED,
                true,
            );
        }
    }
    let drawn_hover = &st["drawnBitmaps"]["hovered"];
    let hover = drawn_hover["slot"]
        .as_u64()
        .map(|slot| (slot, &drawn_hover["card"]))
        .or_else(|| {
            st["hoveredCard"]
                .as_u64()
                .filter(|&slot| {
                    slot < n(st, "/cardCount") as u64
                        && !b(st, "/dealing")
                        && !b(st, "/resultStarted")
                })
                .map(|slot| (slot, &st["cards"][slot as usize]))
        });
    if let Some((slot, card)) = hover {
        let p = &rules["cardPositions"][slot as usize];
        if n(card, "/kind") < 4 {
            for (id, title, value, y) in [
                ("attack", s(r, "/cardAttackLabel"), n(card, "/attack"), 70),
                (
                    "defense",
                    s(r, "/cardDefenseLabel"),
                    n(card, "/defense"),
                    82,
                ),
            ] {
                label(
                    f,
                    &format!("battle-card-{id}-label"),
                    title,
                    n(p, "/0") + 10,
                    n(p, "/1") + y,
                    12,
                    RED,
                    false,
                );
                label(
                    f,
                    &format!("battle-card-{id}-value"),
                    value.to_string(),
                    n(p, "/0") + 60,
                    n(p, "/1") + y,
                    12,
                    RED,
                    false,
                );
            }
        } else {
            for (i, description) in a(
                &r["cardDescriptions"][n(card, "/kind").saturating_sub(4) as usize],
                "",
            )
            .iter()
            .enumerate()
            {
                label(
                    f,
                    &format!("battle-card-description-{i}"),
                    s(description, ""),
                    n(p, "/0") + 10,
                    n(p, "/1") + 70 + i as i32 * 12,
                    12,
                    RED,
                    false,
                );
            }
        }
    }
}
