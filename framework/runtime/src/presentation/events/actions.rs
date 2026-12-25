use super::*;

pub fn accept(
    c: &SceneContent<'_>,
    previous: &Value,
    next: &Value,
    effects: &[Value],
    ui: &mut PresentationState,
) {
    // StartGame receives its successful response while still in Profile.
    // Keep that entry behind the prologue which the caller prepends afterward.
    // Rejected profiles have no newGameStarted event and retain the old screen.
    let new_game = effects
        .iter()
        .any(|effect| s(effect, "/type") == "newGameStarted");
    if ui.screen != Screen::Game && !new_game {
        return;
    }
    migrate_motion(ui);
    // 00419d20 recreates the map buffer even when the map ID is unchanged.
    // Decoration serials record each actual load, including multi-effect replies.
    let old_generation = ui.runtime.map_music_generation;
    let old_load = previous
        .pointer("/mapDecorations/loadSerial")
        .and_then(Value::as_u64);
    let new_load = next
        .pointer("/mapDecorations/loadSerial")
        .and_then(Value::as_u64);
    let reloads = if new_game {
        1
    } else {
        match (old_load, new_load) {
            (Some(old), Some(new)) if old != new => new.checked_sub(old).unwrap_or(1),
            _ => 0,
        }
    };
    ui.runtime.map_music_generation = old_generation.wrapping_add(reloads);
    let mut cues = VecDeque::new();
    let mut n1_palettes = super::super::n1_palette::N1PalettePlan::new(c, previous, ui);
    let mut visible = context(previous, &Value::Null);
    let mut map_music_stopped = ui.runtime.map_music_stopped;
    if let Some(draws) = super::super::competition::quiz_exit_cues(previous, next, effects, ui) {
        cues.extend(
            draws
                .into_iter()
                .map(|cue| with_map_music(cue, map_music_stopped)),
        );
    }
    let mut allocation_return = false;
    let mut last_walk = None;
    let mut payday_walk = None;
    let mut entry_walk = false;
    let new_competition = super::super::competition::is_arrival(next)
        && !super::super::competition::is_arrival(previous);
    let mut arrival_map = false;
    for effect in effects {
        let kind = s(effect, "/type");
        n1_palettes.opcode(c, effect, next);
        if kind == "statsAllocated" {
            allocation_return = true;
        }
        if kind == "diceRolled" {
            map_music_stopped = false;
        } else if matches!(
            kind,
            "newGameStarted"
                | "reincarnated"
                | "eventSceneEntered"
                | "eventSceneLeft"
                | "spiritAttached"
                | "spiritEncounterFinished"
                | "spiritDeparted"
                | "experienceLevelChanged"
                | "careerChanged"
                | "lowHpWarning"
                | "birthday"
                | "lifeNotice"
                | "missionAccepted"
                | "stageChanged"
                | "mapDeparture"
                | "travelStarted"
                | "travelEnded"
                | "studyStarted"
                | "studyEnded"
        ) || matches!(kind, "tileTriggered" | "payday") && b(effect, "/landed")
        {
            // These native calls run after 004159a0's final-tile Stop, or
            // before the first map Play during startup. Manual map panels and
            // re-reading a mission never enter this event path.
            map_music_stopped = true;
        }
        if effect["context"].is_object() {
            visible = context(&visible, &effect["context"]);
        }
        if matches!(kind, "diceRolled" | "moved") {
            last_walk = None;
            payday_walk = None;
            if kind == "diceRolled" {
                entry_walk = b(effect, "/entryStep");
            }
            let first_entry_step = kind == "moved" && std::mem::take(&mut entry_walk);
            if let Some(cue) = super::super::clocks::motion_cue(
                c,
                &visible,
                effect,
                !next["pending"].is_null(),
                first_entry_step,
            ) {
                if kind == "moved"
                    && std::mem::take(&mut allocation_return)
                    && let Some(motion) = &cue.motion
                {
                    // 00415A39 submits the settled map and cursor
                    // before 00415A57 advances the walker.
                    cues.push_back(with_map_music(
                        NativeCue {
                            kind: "allocation-return".into(),
                            data: json!({"snapshot":motion.snapshot}),
                            ..Default::default()
                        },
                        false,
                    ));
                }
                if let Some(pose) = cue
                    .motion
                    .as_ref()
                    .and_then(|motion| motion.frames.last())
                    .filter(|pose| pose.walking)
                    && let Some(tile) = a(effect, "/tiles").last()
                {
                    last_walk = Some((visible["mapId"].clone(), tile.clone(), pose.clone()));
                }
                cues.push_back(with_map_music(cue, false));
            }
            if kind == "moved" {
                if let Some(tile) = a(effect, "/tiles").last() {
                    visible["tileId"] = tile.clone();
                }
                if !effect["facing"].is_null() {
                    visible["mapFacing"] = effect["facing"].clone();
                }
                if b(effect, "/landed") {
                    map_music_stopped = true;
                }
            }
            continue;
        }
        for mut cue in super::super::native_interstitial::cues(previous, next, effect)
            .into_iter()
            .chain(super::super::native_map_events::cues(
                c, previous, next, effect,
            ))
            .chain(super::super::native_transformation::cues(
                previous, next, effect,
            ))
        {
            match cue.kind.as_str() {
                "zoom-enter" => {
                    let snapshot = &mut cue.data["snapshot"];
                    if let Some((_, _, pose)) = last_walk.as_ref().filter(|(map, tile, _)| {
                        *map == snapshot["mapId"] && *tile == snapshot["tileId"]
                    }) {
                        map::apply_pose(snapshot, pose);
                    }
                }
                "career-transformation" => {
                    let before = &mut cue.data["before"];
                    if let Some((_, _, pose)) = last_walk.as_ref().filter(|(map, tile, _)| {
                        *map == before["mapId"] && *tile == before["tileId"]
                    }) {
                        map::apply_pose(before, pose);
                    } else if cues.iter().any(|cue| cue.kind == "zoom-leave")
                        && let Some(actor) =
                            ui.runtime.event_map_frame.as_ref().and_then(|frame| {
                                frame.sprites.iter().find(|sp| sp.id == "map-player")
                            })
                    {
                        // The lander's animation survives the event window and the return zoom.
                        // 0041991F draws that old object before 00419AB0 creates its replacement.
                        before["_actorFrame"] = json!(actor.frame);
                    }
                }
                _ => {}
            }
            cues.push_back(with_map_music(cue, map_music_stopped));
        }
        if kind != "payday" && effect["afterContext"].is_object() {
            visible = context(&visible, &effect["afterContext"]);
        }
        let mut cue = NativeCue {
            scene: effect["scene"].clone(),
            data: effect.clone(),
            ..Default::default()
        };
        match kind {
            "skillApplied" if rewards::valid_skill(&effect["effect"]) => {
                cue.kind = "skill-award".into();
                cue.data["stage"] = visible["life"]["stage"].clone();
            }
            "missionResolved" if has_mission_multiplier(effect) => {
                cue.kind = "mission-multiplier".into();
                cue.scene = previous["scene"].clone();
            }
            "turnCompleted" if new_competition => {
                arrival_map = true;
                if b(effect, "/outcome/recoveredFromZeroHp") {
                    // 00415F0D redraws after recovery, before the birthday check.
                    let mut snapshot = next.clone();
                    snapshot["stats"]["age"] = previous["stats"]["age"].clone();
                    snapshot["life"]["year"] = previous["life"]["year"].clone();
                    cues.push_back(with_map_music(
                        NativeCue {
                            kind: super::super::competition::ARRIVAL_MAP.into(),
                            data: json!({"snapshot":snapshot,"recovery":true}),
                            ..Default::default()
                        },
                        map_music_stopped,
                    ));
                }
                continue;
            }
            "turnCompleted" if effect["recoveryContext"]["mapId"].is_string() => {
                cue.kind = "health-recovery".into();
                cue.data["snapshot"] = context(&visible, &effect["recoveryContext"]);
            }
            "travelStarted" if effect["beforeContext"]["mapId"].is_string() => {
                cue.kind = "travel-flight".into();
                cue.data["snapshot"] = context(&visible, &effect["beforeContext"]);
            }
            "reincarnated"
                if s(previous, "/pending/kind") == "ending"
                    && s(previous, "/pending/state/phase") == "movie"
                    && !b(previous, "/pending/state/victory") =>
            {
                // 00452258 clears the front before the caller paints the next life.
                cue.kind = "ending-movie-clear".into();
                cues.push_front(with_map_music(cue, true));
                continue;
            }
            "minigameCompleted" if effect["rewardFrame"].is_object() => {
                cue.kind = "minigame-reward-frame".into();
                let mut snapshot = previous.clone();
                snapshot["pending"] =
                    json!({"kind":"minigame","game":effect["game"],"state":effect["rewardFrame"]});
                cue.data = json!({"snapshot":snapshot});
                if effect["game"] == "hammer" {
                    cue.data["pointer"] = json!([ui.pointer.0, ui.pointer.1]);
                    cue.data["pressed"] = json!(ui.pressed.is_some());
                }
                if !super::super::minigames::valid_reward_frame(&cue) {
                    continue;
                }
            }
            "minigameCompleted"
                if effect["game"] == "hammer" && effect["lossFrame"].is_object() =>
            {
                cue.kind = "hammer-loss-frame".into();
                let mut snapshot = previous.clone();
                snapshot["pending"] =
                    json!({"kind":"minigame","game":"hammer","state":effect["lossFrame"]});
                cue.data = json!({"snapshot":snapshot,"pointer":[ui.pointer.0,ui.pointer.1],"pressed":ui.pressed.is_some()});
                if !super::super::minigames::valid_hammer_loss_frame(&cue) {
                    continue;
                }
            }
            "minigameCompleted" if effect["game"] == "fire" && effect["lossFrame"].is_object() => {
                cue.kind = "fire-loss-frame".into();
                let mut snapshot = previous.clone();
                snapshot["pending"] =
                    json!({"kind":"minigame","game":"fire","state":effect["lossFrame"]});
                cue.data = json!({"snapshot":snapshot});
                if !super::super::minigames::valid_fire_loss_frame(&cue) {
                    continue;
                }
            }
            "finalBattleCompleted" => {
                cue = super::super::final_ending::cue(c, previous, effect, ui);
                if !super::super::final_ending::valid(&cue) {
                    continue;
                }
            }
            "firebeeGameplayFrame" => {
                cue.kind = "firebee-gameplay-frame".into();
                let mut snapshot = previous.clone();
                snapshot["pending"] =
                    json!({"kind":"minigame","game":"firebee","state":effect["drawnState"]});
                snapshot["pending"]["state"]["phase"] = json!("playing");
                cue.data = json!({"snapshot":snapshot,"completed":effect["completed"]});
                if !super::super::minigames::valid_firebee_frame(&cue) {
                    continue;
                }
            }
            "competitionPodiumFrame" => {
                let Some(frame) = super::super::competition::podium_end_cue(previous, effect)
                else {
                    continue;
                };
                cue = frame;
            }
            "competitionAwardFrame" => {
                cue.kind = "competition-award-frame".into();
                let mut snapshot = previous.clone();
                let state = &mut snapshot["pending"]["state"];
                state["phase"] = effect["phase"].clone();
                state["animation"] = effect["animation"].clone();
                state["clockMs"] = effect["clockMs"].clone();
                cue.data = json!({"snapshot":snapshot,"completed":effect["completed"]});
            }
            "competitionCompleted" => {
                if n(effect, "/prize") <= 0 {
                    // Without a money fade, the module still clears both surfaces at 0044C800.
                    cues.push_back(with_map_music(
                        NativeCue {
                            kind: super::super::competition::CLEAR_RETURN.into(),
                            data: json!({"snapshot":previous}),
                            ..Default::default()
                        },
                        map_music_stopped,
                    ));
                }
                // 00416003 draws a fresh map before the normal map loop can dispatch buttons.
                cue.kind = super::super::competition::RETURN_MAP.into();
                cue.data = json!({"snapshot":next});
                if super::super::competition::valid_return_map(&cue) {
                    cues.push_back(with_map_music(cue, false));
                }
                continue;
            }
            "battleHelpReturned" => {
                cue.kind = "battle-help-frame".into();
                let mut after = previous.clone();
                after["pending"] =
                    json!({"kind":"battle","game":"ordinary","state":effect["drawnState"]});
                let mut snapshot = after.clone();
                let state = &mut snapshot["pending"]["state"];
                state["help"] = json!(true);
                state["helpBackdrop"] = Value::Null;
                state["drawnScene"] = Value::Null;
                state["sounds"] = json!([]);
                state["soundStops"] = json!([]);
                state["soundSerial"] = previous["pending"]["state"]["soundSerial"].clone();
                cue.data = json!({"snapshot":snapshot,"afterSnapshot":after});
            }
            "battleCompleted" if effect["drawnState"].is_object() => {
                cue.kind = "battle-frame".into();
                let mut snapshot = previous.clone();
                snapshot["pending"] =
                    json!({"kind":"battle","game":"ordinary","state":effect["drawnState"]});
                cue.data = json!({"snapshot":snapshot});
            }
            "background" => {
                cue.kind = "background".into();
                cue.data["frames"] = json!(45);
            }
            "portraits" => {
                cue.kind = "portraits".into();
                let (mut x, mut speed) = (0, 24);
                let mut xs = Vec::new();
                loop {
                    xs.push(x);
                    x += speed / 2;
                    speed = (speed - 1).max(2);
                    if x > 69 {
                        break;
                    }
                }
                xs.extend(std::iter::repeat_n(70, 50));
                cue.data["positions"] = json!(xs);
                cue.data["frames"] = json!(xs.len());
            }
            "clearPortraits" => {
                if n(effect, "/holdFrames") == 0 {
                    continue;
                }
                cue.kind = "background".into();
                cue.data["frames"] = effect["holdFrames"].clone();
            }
            "birthday" | "lifeNotice" => {
                cue.kind = kind.into();
                let mut snapshot = visible.clone();
                if !effect["context"].is_object() {
                    snapshot["stats"] = next["stats"].clone();
                    snapshot["life"]["year"] = next["life"]["year"].clone();
                }
                if let Some((view, pose)) = &payday_walk
                    && same_payday_actor(view, &snapshot)
                {
                    map::apply_pose(&mut snapshot, pose);
                }
                cue.data["snapshot"] = snapshot;
            }
            "lowHpWarning" => {
                cue.kind = "low-hp-warning".into();
                cue.data["snapshot"] = visible.clone();
            }
            "payday" => {
                let payroll_owner = n(next, "/lastSeq") as u64 * 1024 + cues.len() as u64;
                cue.data["payrollOwner"] = json!(payroll_owner);
                let outcome = &effect["outcome"];
                let mut before = context(&visible, &effect["beforeContext"]);
                let mut after = context(&before, &effect["afterContext"]);
                let hud_money = before["stats"]["money"].clone();
                if !effect["afterContext"].is_object() {
                    // Compatibility with historical effect recordings; current
                    // domain responses provide both original-time contexts.
                    after["stats"]["money"] =
                        json!(n(&before, "/stats/money") + n(outcome, "/total"));
                    after["life"]["professionLevel"] = outcome["level"].clone();
                }
                let mut pay_map = after.clone();
                let mut return_map = context(&after, &effect["returnContext"]);
                let walk = last_walk
                    .as_ref()
                    .filter(|(map, tile, _)| *map == after["mapId"] && *tile == after["tileId"]);
                if let Some((_, _, pose)) = walk {
                    // The salary draw and the immediate caller redraw reuse
                    // the animation object selected by the last walking step.
                    map::apply_pose(&mut before, pose);
                    map::apply_pose(&mut pay_map, pose);
                    map::apply_pose(&mut return_map, pose);
                    if b(effect, "/landed") {
                        payday_walk = Some((return_map.clone(), pose.clone()));
                    }
                }
                cue.data["snapshot"] = pay_map.clone();
                cue.data["hudMoney"] = hud_money.clone();
                if outcome["level"] != outcome["previousLevel"] {
                    let mode = if n(outcome, "/level") > n(outcome, "/previousLevel") {
                        1
                    } else {
                        2
                    };
                    let mut change = cue.clone();
                    change.data["snapshot"] = before;
                    change.kind = "payroll".into();
                    change.data["mode"] = json!(mode);
                    change.data["steps"] = json!(payroll_steps(c, mode));
                    cues.push_back(with_map_music(change, map_music_stopped));
                }
                cue.kind = "payroll".into();
                cue.data["mode"] = json!(0);
                cue.data["steps"] = json!(payroll_steps(c, 0));
                cues.push_back(with_map_music(cue, map_music_stopped));
                if b(outcome, "/mastered") {
                    let count = n(
                        &c.media(s(&data()["payroll"], "/masteredAnimation")),
                        "/frameCount",
                    );
                    let mut steps: Vec<_> = (0..count).map(|_| json!({"delayMs":25})).collect();
                    steps.push(json!({"delayMs":500}));
                    cues.push_back(with_map_music(
                        NativeCue {
                            kind: "mastered".into(),
                            data: json!({"steps":steps,"snapshot":pay_map,"landed":effect["landed"],
                            "payrollOwner":payroll_owner,"hudMoney":hud_money}),
                            ..Default::default()
                        },
                        map_music_stopped,
                    ));
                }
                if walk.is_some() {
                    cues.push_back(with_map_music(
                        NativeCue {
                            kind: "payroll-return".into(),
                            data: json!({"snapshot":return_map,"landed":b(effect,"/landed")}),
                            ..Default::default()
                        },
                        map_music_stopped,
                    ));
                }
                visible = context(&after, &effect["returnContext"]);
                continue;
            }
            _ => continue,
        }
        if matches!(cue.kind.as_str(), "background" | "portraits") {
            n1_palettes.record_cue(&mut cue);
        }
        cues.push_back(with_map_music(cue, map_music_stopped));
    }
    ui.runtime.n1_surfaces = n1_palettes.surfaces;
    if arrival_map {
        // 00415FF2 redraws after the turn notices and before loading the balloon.
        cues.push_back(with_map_music(
            NativeCue {
                kind: super::super::competition::ARRIVAL_MAP.into(),
                data: json!({"snapshot":next,"recovery":false}),
                ..Default::default()
            },
            map_music_stopped,
        ));
    }
    if let Some(cue) = super::super::competition::frame_boundary_cue(previous, next) {
        cues.push_back(with_map_music(cue, map_music_stopped));
    }
    // A settled domain response can precede its final visible cues. Those cues
    // retain the stopped state above; only their exhausted queue exposes Play.
    ui.runtime.map_music_stopped = map_music_stopped && s(next, "/phase") != "playing";
    if cues.is_empty() {
        return;
    }
    for (i, cue) in cues.iter_mut().enumerate() {
        cue.serial = n(next, "/lastSeq") as u64 * 1024 + i as u64;
        let snapshot = cue
            .motion
            .as_ref()
            .map(|motion| &motion.snapshot)
            .unwrap_or(&cue.data["snapshot"]);
        let load = snapshot
            .pointer("/mapDecorations/loadSerial")
            .and_then(Value::as_u64);
        let elapsed = if new_game {
            reloads
        } else {
            match (old_load, load) {
                (Some(old), Some(current)) => current.saturating_sub(old).min(reloads),
                _ => 0,
            }
        };
        cue.map_music_generation = Some(old_generation.wrapping_add(elapsed));
    }
    // Retain the legacy sequence-level background for old recordings. New map
    // cues own their snapshot, including every intermediate passing payday.
    let mut snapshot = previous.clone();
    snapshot["stats"] = next["stats"].clone();
    if snapshot["life"].is_object() {
        snapshot["life"]["year"] = next["life"]["year"].clone();
    }
    for effect in effects {
        if s(effect, "/type") == "moved"
            && let Some(tile) = a(effect, "/tiles").last()
        {
            snapshot["tileId"] = tile.clone();
        }
    }
    snapshot["pending"] = Value::Null;
    snapshot["scene"] = Value::Null;
    if let Some(sequence) = &mut ui.runtime.sequence {
        sequence.cues.extend(cues);
    } else {
        ui.runtime.sequence = Some(NativeSequence { snapshot, cues });
    }
    super::super::native_payroll::prepare(c, ui);
}
