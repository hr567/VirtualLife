use super::*;

pub(super) fn payroll_hud_money(cue: &NativeCue, snapshot: &Value) -> Option<i64> {
    // 00424ACF writes the new balance, but the caller still draws its old HUD
    // until it rebuilds the surface at 00415A30 or 00415BE7.
    cue.data["hudMoney"]
        .as_i64()
        .or_else(|| {
            cue.data
                .pointer("/beforeContext/stats/money")
                .and_then(Value::as_i64)
        })
        .or_else(|| {
            // Older queues store a postpayday snapshot for ordinary salary,
            // and use the same settled snapshot as fallback for rank changes.
            if cue.kind != "payroll" || cue.data["mode"] != 0 && cue.data["snapshot"].is_object() {
                return None;
            }
            let balance = snapshot.pointer("/stats/money")?.as_i64()?;
            balance.checked_sub(cue.data.pointer("/outcome/total")?.as_i64()?)
        })
}

pub(super) fn clip_payroll_capture(f: &mut SceneFrame) {
    fn within_viewport(rect: Rect) -> Rect {
        let left = rect.x.clamp(0, 640);
        let top = rect.y.clamp(0, 480);
        let right = (i64::from(rect.x) + i64::from(rect.width)).clamp(0, 640);
        let bottom = (i64::from(rect.y) + i64::from(rect.height)).clamp(0, 480);
        Rect::new(
            left,
            top,
            (right - i64::from(left)).max(0) as u32,
            (bottom - i64::from(top)).max(0) as u32,
        )
    }
    let viewport = Rect::new(0, 0, 640, 480);
    for sprite in &mut f.sprites {
        sprite.clip = Some(within_viewport(sprite.clip.unwrap_or(viewport)));
    }
    for text in &mut f.texts {
        text.clip = Some(within_viewport(text.clip.unwrap_or(text.bounds)));
    }
    for fill in &mut f.fills {
        fill.bounds = within_viewport(fill.bounds);
    }
}

pub(super) fn payroll(f: &mut SceneFrame, c: &SceneContent<'_>, cue: &NativeCue, snapshot: &Value) {
    let r = &data()["payroll"];
    let mode = n(&cue.data, "/mode") as usize;
    let panel = s(&r["panels"][mode], "");
    let (x, y) = if mode == 0 { (175, 66) } else { (153, 13) };
    // The 25ms counter delay and following 500ms wait have no intervening
    // native submission; retain the visible last counter throughout both.
    let step = payroll_held_counter(cue).unwrap_or(&cue.data["steps"][cue.frame as usize]);
    if s(step, "/kind") == "map" {
        return;
    }
    if s(step, "/kind") == "bounce" {
        f.offset.1 = n(step, "/offsetY");
    }
    // Ordinary salary animation replaces its panel; promotion keeps it.
    if mode != 0 || s(step, "/kind") != "animation" {
        let i = sprite(f, "payroll-panel", panel, x, y, 220);
        f.sprites[i].transparent = Transparency::Index(1);
        if s(step, "/kind") == "open" {
            f.sprites[i].clip = Some(Rect::new(
                x,
                y + n(step, "/top"),
                n(&c.media(panel), "/width").max(0) as u32,
                n(step, "/height").max(0) as u32,
            ));
        }
        let outcome = &cue.data["outcome"];
        if mode == 0 {
            for (i, key) in ["salary", "spouseSalary", "total"].iter().enumerate() {
                let v = n(outcome, &format!("/{key}")).to_string();
                original_text(
                    f,
                    &format!("payroll-value-{i}"),
                    &v,
                    x + 176 - v.len() as i32 * 4,
                    y + 118 + i as i32 * 22,
                    panel,
                );
            }
        } else {
            let career = n(&cue.data, "/career").max(0) as usize;
            let rank = (n(outcome, "/previousLevel") - 1).clamp(0, 4) as usize;
            for (i, row) in a(&r["rankPanels"][career][rank][mode - 1], "")
                .iter()
                .enumerate()
            {
                let mut value = s(row, "/text");
                let mut left = n(row, "/x");
                if value == "__NAME__" {
                    value = s(snapshot, "/player/name");
                    left += 4 * (8 - encoding_rs::GBK.encode(value).0.len() as i32);
                }
                original_text(
                    f,
                    &format!("payroll-rank-{i}"),
                    value,
                    x + left,
                    y + n(row, "/y"),
                    panel,
                );
            }
        }
        // Opening clipping also applies to text written onto the original panel.
        if let Some(clip) = f.sprites[i].clip {
            for t in &mut f.texts {
                if t.id.starts_with("payroll-") {
                    t.clip = Some(clip);
                }
            }
        }
    }
    if ["counter", "animation"].contains(&s(step, "/kind")) {
        let counter = s(step, "/kind") == "counter";
        let resource = if counter {
            s(r, "/counter")
        } else {
            s(&r["animations"][mode], "")
        };
        let position = &r[if counter {
            "counterPositions"
        } else {
            "animationPositions"
        }][mode];
        let i = sprite(
            f,
            "payroll-animation",
            resource,
            n(position, "/0"),
            n(position, "/1"),
            222,
        );
        f.sprites[i].frame = n(step, "/frame").max(0) as u32;
        // Both FLC objects in 00423B70 are assigned source colour key 1.
        f.sprites[i].transparent = Transparency::Index(1);
    }
    if s(step, "/kind") == "fall" {
        sprite(
            f,
            "payroll-demotion",
            s(r, "/demotionImage"),
            235,
            n(step, "/y"),
            223,
        );
    }
    if mode == 2
        && (s(step, "/kind") == "bounce"
            || s(step, "/kind") == "panel"
                && cue.frame.checked_sub(1).is_some_and(|previous| {
                    s(&cue.data["steps"][previous as usize], "/kind") == "fall"
                }))
    {
        // 004103D5 captures only the original 640x480 viewport. Clip before
        // translating so offscreen map pixels cannot enter its exposed band.
        // The independent bounce animation below is outside this capture.
        clip_payroll_capture(f);
    }
    if s(step, "/kind") == "bounce" && step["sprite"].is_object() {
        let resource = s(&r["animations"][mode], "");
        let i = sprite(
            f,
            "payroll-bounce",
            resource,
            n(step, "/sprite/x"),
            n(step, "/sprite/y") - f.offset.1,
            222,
        );
        f.sprites[i].frame = cue.data["bounceActorFrame"].as_u64().map_or_else(
            || n(step, "/sprite/frame").max(0) as u32,
            |frame| (frame % 16) as u32,
        );
        f.sprites[i].transparent = Transparency::Index(1);
    }
}
