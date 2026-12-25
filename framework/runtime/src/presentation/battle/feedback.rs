use super::*;

pub(super) fn ordinary_health(f: &mut SceneFrame, st: &Value, r: &Value) {
    let images = &r["hpDigits"];
    for side in 0..2 {
        let width = n(st, if side == 1 { "/maxHp" } else { "/enemyMaxHp" }).min(270);
        let fallback_hp = n(
            st,
            if side == 1 {
                "/displayedHp"
            } else {
                "/displayedEnemyHp"
            },
        );
        let hp = st
            .pointer(if side == 1 {
                "/drawnHud/hp/0"
            } else {
                "/drawnHud/hp/1"
            })
            .and_then(Value::as_i64)
            .map_or(fallback_hp, |hp| hp as i32);
        let band = hp / 270;
        let remainder = hp % 270;
        let x = if side == 1 { 621 - width } else { 16 };
        at(
            f,
            &format!("hp-start-{side}"),
            &images[if side == 1 { 8 } else { 0 }],
            if side == 1 { 617 - width } else { 10 },
            20,
            3,
        );
        at(
            f,
            &format!("hp-end-{side}"),
            &images[if side == 1 { 9 } else { 2 }],
            if side == 1 { 621 } else { width + 16 },
            20,
            3,
        );
        strip(f, &format!("hp-border-{side}"), &images[1], x, 20, width, 3);
        if band > 0 {
            strip(
                f,
                &format!("hp-under-{side}"),
                &images[(band + 2).min(7) as usize],
                x,
                23,
                width,
                4,
            );
        } else if side == 0 {
            // Original clears the enemy interior before its colored strips.
            // Equal z would put fills after all sprites and erase the HP.
            // The player's reversed native fill rectangles write no pixels.
            fill(f, &format!("hp-empty-{side}"), x, 23, width, 10, 3);
        }
        strip(
            f,
            &format!("hp-full-{side}"),
            &images[(band + 3).clamp(0, 7) as usize],
            if side == 1 { 622 - remainder } else { 16 },
            23,
            remainder,
            4,
        );
    }
    for (name, numerator, denominator, factor, start, end) in [
        (
            "player",
            st.pointer("/drawnHud/tenths/0")
                .and_then(Value::as_i64)
                .map_or(n(st, "/playerTenths"), |value| value as i32),
            n(st, "/playerCooldown") * 10,
            148,
            474,
            623,
        ),
        (
            "enemy",
            st.pointer("/drawnHud/tenths/1")
                .and_then(Value::as_i64)
                .map_or(n(st, "/enemyTenths"), |value| value as i32),
            n(st, "/enemyCooldown") * 10,
            146,
            15,
            162,
        ),
    ] {
        if numerator < denominator && denominator > 0 {
            let x = numerator * factor / denominator + start;
            fill(f, &format!("{name}-cooldown"), x, 45, end - x, 11, 4);
        }
    }
}

pub(super) fn reward(f: &mut SceneFrame, st: &Value, r: &Value) {
    let bonus = &st["bonus"];
    if !b(bonus, "/visible") {
        return;
    }
    let loss = n(st, "/bonusKind") == 2;
    let animation_meta = &r[if loss { "loss" } else { "gain" }];
    image(
        f,
        "battle-bonus-title",
        &r[if n(st, "/bonusKind") == 1 {
            "experience"
        } else {
            "money"
        }],
        100,
    );
    let mut animation_meta = animation_meta.clone();
    animation_meta["frame"] = json!(0);
    if let Some(index) = animation(
        f,
        &format!("battle-bonus-animation-{}", n(st, "/bonusKind")),
        &animation_meta,
        101,
    ) {
        f.sprites[index].playback = Some(Playback {
            interval_ms: 40,
            once: true,
            max_advances: 1,
            immediate: true,
        });
    }
    for (name, field, units, y) in [
        ("value", "/value", "/valueUnits", 103),
        ("increment", "/increment", "/incrementUnits", 166),
    ] {
        let mut digits: Vec<u32> = n(bonus, field)
            .unsigned_abs()
            .to_string()
            .chars()
            .filter_map(|ch| ch.to_digit(10))
            .collect();
        if !bonus.pointer(units).unwrap_or(&Value::Null).is_null()
            && let Some(last) = digits.last_mut()
        {
            *last = n(bonus, units) as u32;
        }
        for (i, digit) in digits.iter().enumerate() {
            crop(
                f,
                &format!("bonus-{name}-{i}"),
                &r["digits"],
                330 + (n(bonus, "/digitCount") - digits.len() as i32 + i as i32) * 28,
                y,
                102,
                Rect::new(*digit as i32 * 26, 0, 26, 38),
            );
        }
    }
}

pub(crate) fn ordinary_cue<'a>(st: &Value, r: &'a Value, name: &str) -> &'a str {
    let sex = n(st, "/input/sex").max(0) as usize;
    let stage = n(st, "/input/stage");
    let enemy = n(st, "/enemy").max(0) as usize;
    let career = if stage < 4 {
        [29, 26, 27, 28][stage.max(0) as usize]
    } else if n(st, "/input/career") < 0 {
        25
    } else {
        n(st, "/input/career")
    } as usize;
    match name {
        "playerWeak" => s(&r["playerVoices"][sex][if stage < 3 { 0 } else { 1 }], ""),
        "playerStrong" => s(&r["playerCareerVoice"][sex][career], ""),
        "enemyDefence" => s(&r["enemyDefence"][enemy], ""),
        "shieldBounce0" => s(&r["cardSelect"][0], ""),
        "shieldBounce1" => s(&r["cardSelect"][1], ""),
        "playerHit" => s(&r["playerVoices"][sex][if stage < 3 { 2 } else { 3 }], ""),
        "enemyStrong" => s(&r["enemyAttack"][enemy][1], ""),
        "enemyDamage" => s(&r["enemyDamage"][enemy], ""),
        "playerLoss" => s(&r["playerVoices"][sex][if stage < 3 { 4 } else { 5 }], ""),
        name if name.starts_with("combo") => s(
            &r["cardCombo"][name[5..].parse::<usize>().unwrap_or(1).saturating_sub(1)],
            "",
        ),
        name => s(&r[name], ""),
    }
}
