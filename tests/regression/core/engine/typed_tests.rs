//! Typed Bevy integration contracts and fresh-save boundaries.
use super::*;

fn content() -> Value {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |name: &str| {
        serde_json::from_str::<Value>(
            &virtual_life_integration::read_to_string(
                root.join(format!("assets/catalog/{name}.json")),
            )
            .unwrap(),
        )
        .unwrap()
    };
    let mut content = read("maps");
    for name in ["events", "rules", "questionnaires"] {
        content[name] = read(name);
    }
    content
}
fn started() -> GameSession {
    let mut session = GameSession::from_content(content()).unwrap();
    let response = session.send(GameCommand::NewGame {
        length_preset: None,
        seq: 0,
        profile: Profile {
            name: "Bevy序列".into(),
            sex: "male".into(),
            birth_month: 1,
            birth_day: 1,
            blood_type: "A".into(),
        },
        seed: 1,
    });
    assert!(response.ok, "{:?}", response.error);
    session
}
#[test]
fn typed_inputs_preserve_strict_sequence_and_automatic_ui_sequence() {
    let mut session = started();
    let before = session.save();
    let rejected = session.dispatch(GameCommand::RollDice {
        seq: 90,
        value: None,
    });
    assert!(!rejected.ok);
    assert_eq!(rejected.error.unwrap().code, "out_of_order");
    assert_eq!(before, session.save());
    let response = session.send(GameCommand::RollDice {
        seq: 0,
        value: None,
    });
    assert!(response.ok, "{:?}", response.error);
    assert_eq!(response.snapshot.last_seq, 2);
    assert!(
        response
            .events
            .iter()
            .any(|effect| effect.kind == GameEffectKind::DiceRolled)
    );
    assert_eq!(
        serde_json::to_value(response.snapshot).unwrap(),
        serde_json::to_value(session.snapshot()).unwrap()
    );
}
#[test]
fn save_validation_and_normal_or_controlled_roll_preflight_do_not_change_state() {
    let mut session = started();
    let before = session.save();
    assert!(session.validate_save(&before).is_ok());
    assert!(session.validate_save("{}").is_err());
    assert!(session.validate_roll(None).is_ok());
    assert!(session.validate_roll(Some(1)).is_err());
    assert_eq!(session.save(), before);
    session.state.spirits.active = Some(0);
    let before = session.save();
    for value in 1..=8 {
        assert!(session.validate_roll(Some(value)).is_ok());
    }
    assert!(session.validate_roll(Some(0)).is_err());
    assert!(session.validate_roll(Some(9)).is_err());
    assert_eq!(session.save(), before);
}
#[test]
fn typed_frames_and_restored_frames_preserve_native_rng_and_timers() {
    let mut original = started();
    original.program=Some(LegacyProgram::from_json(r#"{"program":{"nodes":[{"words":[30000,23,30001,0,0,0]},{"words":[30001,12,0,0,0,0]}]}}"#).unwrap());
    original.state.rng = ReplayRng::new(
        (0..100)
            .find(|seed| ReplayRng::new(*seed).next_rand() % 6 == 2)
            .unwrap(),
    );
    original.state.vm = Some(LegacyVm::new(30000));
    original.advance_vm(&mut Vec::new());
    let response = original.send(GameCommand::MinigameAction {
        seq: 0,
        action: "start".into(),
        index: None,
        x: None,
        y: None,
        left: None,
        right: None,
        fire: None,
    });
    assert!(response.ok);
    for elapsed_ms in [16, 71, 101, 500] {
        assert!(original.frame(FrameStep { elapsed_ms }).ok);
    }
    let saved = original.save();
    let mut resumed = GameSession::from_content(content()).unwrap();
    // The synthetic VM program is evidence setup, not persisted content or browser data.
    resumed.program = original.program.clone();
    assert!(resumed.restore(&saved).ok);
    assert_eq!(saved, resumed.save());
    // A pause runs no frames, including while reading the snapshot or saving.
    for _ in 0..3 {
        let _ = resumed.snapshot();
        assert_eq!(saved, resumed.save());
    }
    for elapsed_ms in [1, 16, 101, 999, 5000, 16] {
        let a = original.frame(FrameStep { elapsed_ms });
        let b = resumed.frame(FrameStep { elapsed_ms });
        assert_eq!(
            serde_json::to_value(a).unwrap(),
            serde_json::to_value(b).unwrap()
        );
        assert_eq!(original.state.rng, resumed.state.rng);
        assert_eq!(original.save(), resumed.save());
    }
}
#[test]
fn fresh_save_uses_sha256_and_rejects_legacy_browser_saves_atomically() {
    let mut session = started();
    let saved = session.save();
    let envelope: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(envelope["format"], "virtual-life-bevy-save");
    assert_eq!(envelope["version"], 1);
    assert_eq!(envelope["contentHash"].as_str().unwrap().len(), 64);
    assert_eq!(envelope["checksum"].as_str().unwrap().len(), 64);
    assert_eq!(
        digest(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let legacy = include_str!("../../../fixtures/browser-battle.json");
    assert!(!session.restore(legacy).ok);
    assert_eq!(saved, session.save());
    let mut tampered = envelope;
    tampered["state"]["rng"]["draws"] = json!(999999);
    assert_eq!(
        session.restore(&tampered.to_string()).error.unwrap().code,
        "save_checksum"
    );
    assert_eq!(saved, session.save());
}

fn assert_native_view_is_read_only_and_restores(session: &mut GameSession, kind: &str) -> Value {
    let saved = session.save();
    let rng = session.state.rng.clone();
    let snapshot = session.snapshot();
    let view = snapshot.native_view.unwrap();
    assert_eq!(view["kind"], kind);
    assert_eq!(view["options"], snapshot.pending.unwrap()["options"]);
    for _ in 0..3 {
        assert_eq!(session.snapshot().native_view.as_ref(), Some(&view));
        assert_eq!(session.state.rng, rng);
        assert_eq!(session.save(), saved);
    }
    let envelope: Value = serde_json::from_str(&saved).unwrap();
    assert!(envelope["state"].get("nativeView").is_none());
    let mut restored = GameSession::from_content(content()).unwrap();
    assert!(restored.restore(&saved).ok);
    assert_eq!(restored.snapshot().native_view.as_ref(), Some(&view));
    assert_eq!(restored.save(), saved);
    view
}

#[test]
fn stat_shop_restores_previously_bought_slots_and_counts_repeat_purchases() {
    let mut session = started();
    let player = session.state.legacy_player.as_mut().unwrap();
    player.set_i32(0x4b648a, 100_000).unwrap();
    session.state.stats = player.stats();
    session.begin_stat_shop().unwrap();
    let purchase = GameCommand::ChooseOption { seq: 0, index: 0 };
    assert!(session.send(purchase.clone()).ok);
    let option = &mut session.state.pending.as_mut().unwrap()["options"][0];
    option["disabled"] = json!(true);
    let old_save = session.save();
    for legacy in [false, true] {
        let result = if legacy {
            session.restore_legacy_save(&old_save)
        } else {
            session.restore(&old_save)
        };
        assert!(result.ok, "{:?}", result.error);
        let view = result.snapshot.native_view.unwrap();
        let price = view["offers"][0]["price"].as_i64().unwrap();
        assert_eq!(view["offers"][0]["bought"], true);
        assert_eq!(view["offers"][0]["disabled"], false);
        let rng = session.state.rng.clone();
        assert!(session.send(purchase.clone()).ok);
        let third = session.send(purchase.clone());
        assert!(third.ok);
        let view = third.snapshot.native_view.unwrap();
        assert_eq!(view["purchases"], 3);
        assert_eq!(view["offers"][0]["disabled"], true);
        assert_eq!(session.state.stats.money, Some(100_000 - 3 * price));
        assert_eq!(session.state.rng, rng);
        assert!(!session.send(purchase.clone()).ok);
        assert_eq!(session.state.stats.money, Some(100_000 - 3 * price));
    }
}

#[test]
fn all_six_native_panel_views_preserve_state_rng_and_fresh_save_round_trips() {
    let mut session = started();
    session.begin_stat_shop().unwrap();
    let view = assert_native_view_is_read_only_and_restores(&mut session, "statShop");
    assert_eq!(view["offers"].as_array().unwrap().len(), 8);
    assert_eq!(view["exitIndex"], 8);

    let mut session = started();
    session.begin_item_shop().unwrap();
    let view = assert_native_view_is_read_only_and_restores(&mut session, "itemShop");
    for (index, offer) in view["offers"].as_array().unwrap().iter().enumerate() {
        assert_eq!(offer["index"], index);
        assert_eq!(offer["available"], true);
        assert!(offer["resource"].as_str().is_some());
    }

    let mut session = started();
    session.begin_career(false).unwrap();
    let view = assert_native_view_is_read_only_and_restores(&mut session, "career");
    assert_eq!(view["careers"].as_array().unwrap().len(), 24);
    for career in view["careers"].as_array().unwrap() {
        let index = career["index"].as_u64().unwrap() as usize;
        let option = session.state.pending.as_ref().unwrap()["options"]
            .as_array()
            .unwrap()
            .iter()
            .find(|option| option["index"] == index)
            .unwrap();
        assert_eq!(career["disabled"], option["disabled"]);
    }

    let mut session = started();
    session.begin_equipment_workshop().unwrap();
    let view = assert_native_view_is_read_only_and_restores(&mut session, "equipmentWorkshop");
    assert_eq!(view["mode"], "purchase");
    assert_eq!(view["entries"].as_array().unwrap().len(), 1);
    assert_eq!(view["entries"][0]["index"], 0);
    assert_eq!(view["entries"][0]["id"], view["offeredId"]);

    let mut session = started();
    session.begin_housing().unwrap();
    let view = assert_native_view_is_read_only_and_restores(&mut session, "housing");
    assert_eq!(view["catalog"]["styles"].as_array().unwrap().len(), 4);
    assert_eq!(view["exitIndex"], 4);
    assert!(view["nextInvestment"].is_null());

    let mut session = started();
    session.begin_fortune().unwrap();
    let view = assert_native_view_is_read_only_and_restores(&mut session, "fortune");
    assert_eq!(view["phase"], "question");
    assert!(view.get("record").is_none());
    assert!(view["currentQuestion"].get("scores").is_none());
    let response = session.send(GameCommand::ChooseOption { seq: 0, index: 0 });
    assert!(response.ok, "{:?}", response.error);
    let view = assert_native_view_is_read_only_and_restores(&mut session, "fortune");
    assert_eq!(view["phase"], "explanation");
    assert_eq!(view["selectedAnswer"], 0);
    assert_eq!(view["continueIndex"], 0);
}

#[test]
fn native_shop_purchases_keep_original_noncontiguous_choice_indices() {
    let mut session = started();
    session.begin_item_shop().unwrap();
    let view = session.snapshot().native_view.unwrap();
    let money = session.state.stats.money.unwrap();
    let index = view["offers"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .find(|offer| offer["price"].as_i64().is_some_and(|price| price <= money))
        .unwrap()["index"]
        .as_u64()
        .unwrap() as usize;
    let response = session.send(GameCommand::ChooseOption { seq: 0, index });
    assert!(response.ok, "{:?}", response.error);
    let view = assert_native_view_is_read_only_and_restores(&mut session, "itemShop");
    assert_eq!(view["offers"][index]["index"], index);
    assert_eq!(view["offers"][index]["purchased"], true);
    assert_eq!(view["offers"][index]["available"], false);
    assert!(
        !view["options"]
            .as_array()
            .unwrap()
            .iter()
            .any(|option| option["index"] == index)
    );
}

#[test]
fn normal_map_and_animated_minigames_do_not_duplicate_native_activity_state() {
    let mut session = started();
    assert!(session.snapshot().native_view.is_none());
    assert!(
        serde_json::to_value(session.snapshot())
            .unwrap()
            .get("nativeView")
            .is_none()
    );
    session.state.host_activity = Some(HostActivity::Fist {
        game: FistGame::new(100),
    });
    session.refresh_host_activity();
    assert!(session.snapshot().native_view.is_none());
    assert_eq!(session.snapshot().pending.unwrap()["game"], "fist");
}

#[test]
fn school_and_allocation_views_expose_only_public_display_data_without_saving_a_projection() {
    let mut session = started();
    session.begin_school_exam().unwrap();
    let view = assert_native_view_is_read_only_and_restores(&mut session, "schoolExam");
    assert_eq!(view["started"], false);
    assert!(view.get("correct").is_none());
    assert!(view["currentQuestion"].get("correct").is_none());
    assert_eq!(
        view["currentQuestion"]["options"].as_array().unwrap().len(),
        4
    );
    assert!(
        session
            .send(GameCommand::ChooseOption { seq: 0, index: 0 })
            .ok
    );
    let view = assert_native_view_is_read_only_and_restores(&mut session, "schoolExam");
    assert_eq!(view["started"], true);
    assert_eq!(view["options"], view["currentQuestion"]["options"]);
    let mut session = started();
    let reward =
        StudentReward::calculate(session.state.legacy_player.as_ref().unwrap(), false).unwrap();
    session.state.pending = Some(
        json!({"kind":"allocation","points":reward.points,"money":reward.money,"defaults":reward.default_allocation()}),
    );
    session.state.phase = "event".into();
    session.state.pending_allocation = Some(reward);
    let view = assert_native_view_is_read_only_and_restores(&mut session, "allocation");
    assert_eq!(view["battles"], 0);
    assert_eq!(view["wins"], 0);
    assert_eq!(view["winPercent"], 0);
    assert_eq!(
        view["points"],
        session.state.pending.as_ref().unwrap()["points"]
    );
}

#[test]
fn original_length_presets_drive_adult_years_and_final_boundary() {
    for (preset, per_year) in [(130, 4), (150, 5), (210, 8), (250, 10), (290, 12)] {
        let mut session = GameSession::from_content(content()).unwrap();
        let response = session.send(GameCommand::NewGame {
            seq: 0,
            profile: Profile {
                name: "测试".into(),
                sex: "male".into(),
                birth_month: 1,
                birth_day: 1,
                blood_type: "A".into(),
            },
            seed: 1,
            length_preset: Some(preset),
        });
        assert!(response.ok, "{:?}", response.error);
        assert_eq!(session.stage_turn_limit(6), Some(per_year * 20));
        let player = session.state.legacy_player.as_mut().unwrap();
        player.set_i16(0x4b649e, 6).unwrap();
        player.set_i16(0x4b64a2, 0).unwrap();
        player.set_i16(0x4b64a6, 1).unwrap();
        let initial_age = player.i16(0x4b649a).unwrap();
        for turn in 1..=per_year * 20 {
            let outcome = player.settle_turn_numbers().unwrap();
            assert_eq!(outcome.aged, turn % per_year == 0);
            assert_eq!(
                player.i16(0x4b649a).unwrap(),
                initial_age + (turn / per_year) as i16
            );
        }
        player
            .set_i16(0x4b64a8, (per_year * 20 - 1) as i16)
            .unwrap();
        session.state.turn_in_progress = true;
        let mut events = vec![];
        session.finish_turn(&mut events);
        assert!(
            matches!(
                session.state.host_activity,
                Some(HostActivity::FinalBattle { .. })
            ),
            "preset {preset}: {:?}",
            session.state.pending
        );
    }
    assert!(crate::corrections::adult_turns_per_year(151).is_err());
}

#[test]
fn application_rng_is_seeded_once_and_new_lives_continue_it() {
    let mut left = started();
    let mut right = started();
    let first = left.state.rng.clone();
    left.initialize_rng(999);
    assert_eq!(left.state.rng, first);
    let profile = left.state.player.clone().unwrap();
    for (session, seed) in [(&mut left, 999), (&mut right, 1)] {
        assert!(
            session
                .send(GameCommand::NewGame {
                    seq: 0,
                    profile: profile.clone(),
                    seed,
                    length_preset: None
                })
                .ok
        );
    }
    assert_eq!(left.state.rng, right.state.rng);
    assert!(left.state.rng.draws > first.draws);
    assert_eq!(
        left.state
            .legacy_player
            .as_ref()
            .unwrap()
            .i16(0x4b64e6)
            .unwrap(),
        5
    );
}

#[test]
fn original_ten_cheats_have_one_selector_and_native_battle_scope() {
    let mut session = started();
    for (code, address, amount) in [
        ("dollarok", 0x4b648a, 10_000),
        ("myexp", 0x4b6488, 100),
        ("ethicok", 0x4b6490, 100),
        ("addint", 0x4b6492, 100),
        ("mycharm", 0x4b6494, 100),
        ("strengthhigh", 0x4b648e, 100),
    ] {
        let player = session.state.legacy_player.as_ref().unwrap();
        let before = if address == 0x4b648a {
            player.i32(address).unwrap()
        } else {
            i32::from(player.i16(address).unwrap())
        };
        let response = session.send(GameCommand::Cheat {
            seq: 0,
            code: code.into(),
        });
        assert!(response.ok, "{code}: {:?}", response.error);
        let player = session.state.legacy_player.as_ref().unwrap();
        let after = if address == 0x4b648a {
            player.i32(address).unwrap()
        } else {
            i32::from(player.i16(address).unwrap())
        };
        assert_eq!(after, before + amount);
        assert_eq!(session.cheat_mode, None);
    }
    session
        .state
        .legacy_player
        .as_mut()
        .unwrap()
        .set_i16(0x4b6486, 1)
        .unwrap();
    assert!(
        session
            .send(GameCommand::Cheat {
                seq: 0,
                code: "hpisok".into()
            })
            .ok
    );
    assert_eq!(session.state.stats.hp, session.state.stats.max_hp);
    assert!(
        session
            .send(GameCommand::Cheat {
                seq: 0,
                code: "workstar".into()
            })
            .ok
    );
    assert!(session.can_choose_die());
    assert!(session.validate_roll(Some(8)).is_ok());
    session
        .state
        .legacy_player
        .as_mut()
        .unwrap()
        .set_i16(0x4b64ac, 1)
        .unwrap();
    assert!(session.can_choose_die());
    session
        .state
        .legacy_player
        .as_mut()
        .unwrap()
        .set_i16(0x4b64ac, 0)
        .unwrap();
    assert!(
        session
            .send(GameCommand::Cheat {
                seq: 0,
                code: "longlife".into()
            })
            .ok
    );
    assert!(!session.can_choose_die());
    session.program=Some(LegacyProgram::from_json(r#"{"program":{"nodes":[{"words":[30000,15,30001,0,0,0]},{"words":[30001,12,0,0,0,0]}]}}"#).unwrap());
    session.state.vm = Some(LegacyVm::new(30000));
    session.advance_vm(&mut vec![]);
    let Some(HostActivity::Battle { mut game }) = session.state.host_activity.take() else {
        panic!("battle expected")
    };
    assert!(game.input.invulnerable);
    let hp = game.hp;
    game.bank_enemy_attack = 500;
    game.bank_player_defense = 0;
    game.damage_player();
    assert_eq!(game.hp, hp);
    game.return_code = Some(0);
    session.finish_battle(game, &mut vec![]).unwrap();
    assert_eq!(session.cheat_mode, None);
    assert!(
        session
            .send(GameCommand::Cheat {
                seq: 0,
                code: "ilovework".into()
            })
            .ok
    );
    let careers: Vec<CareerRule> =
        serde_json::from_value(session.rules.as_ref().unwrap()["careers"].clone()).unwrap();
    session
        .state
        .legacy_player
        .as_mut()
        .unwrap()
        .set_i16(0x4b64a2, 0)
        .unwrap();
    session.state.career_levels[1] = 5;
    assert!(!session.career_eligible(&careers[0]));
    assert!(!session.career_eligible(&careers[1]));
    assert!(
        careers
            .iter()
            .filter(|career| (2..24).contains(&career.id))
            .all(|career| session.career_eligible(career))
    );
    session.state.phase = "event".into();
    let before = session.state.stats.clone();
    assert!(
        !session
            .send(GameCommand::Cheat {
                seq: 0,
                code: "dollarok".into()
            })
            .ok
    );
    assert_eq!(before, session.state.stats);
}

#[test]
fn new_names_obey_gbk_bytes_without_rejecting_historical_names() {
    for name in ["丁马克", "四个汉字", "12345678", "Bevy序列", "        "] {
        assert!(Profile::validate_new_name(name).is_ok(), "{name}");
    }
    for name in [
        "五个汉字哦",
        "123456789",
        "😀",
        "name
",
    ] {
        assert!(Profile::validate_new_name(name).is_err(), "{name}");
    }
    let mut session = started();
    let mut profile = session.state.player.clone().unwrap();
    profile.name.clear();
    let response = session.send(GameCommand::NewGame {
        seq: 0,
        profile,
        seed: 999,
        length_preset: None,
    });
    assert!(response.ok);
    assert_eq!(response.snapshot.player.unwrap().name, "丁马克");
    let mut historical = session.state.player.clone().unwrap();
    historical.name = "历史存档长名字".into();
    assert!(historical.validate().is_ok());
    assert!(historical.validate_new().is_err());
    let mut spaces = session.state.player.clone().unwrap();
    spaces.name = "   ".into();
    let response = session.send(GameCommand::NewGame {
        seq: 0,
        profile: spaces,
        seed: 999,
        length_preset: None,
    });
    assert!(response.ok);
    assert_eq!(response.snapshot.player.unwrap().name, "   ");
    let old = session.save();
    assert!(session.restore_legacy_save(&old).ok);
    let native = session.export_native_save().unwrap();
    assert_eq!(session.validate_native_save(&native).unwrap().name, "   ");
}

#[test]
fn mission_letter_is_read_only_and_level_events_have_transition_context() {
    let mut session = started();
    let words: Vec<i16> =
        serde_json::from_value(session.rules.as_ref().unwrap()["missions"][0]["words"].clone())
            .unwrap();
    let setup = session
        .program
        .as_ref()
        .unwrap()
        .condition_setup(i32::from(words[6]))
        .unwrap();
    let player = session.state.legacy_player.as_ref().unwrap();
    let condition = ActiveCondition::from_setup(&setup, &|address| {
        if address == 0x4b648a {
            player.i32(address).ok()
        } else {
            player.i16(address).ok().map(i32::from)
        }
    })
    .unwrap();
    session.state.active_condition = Some(condition);
    session.state.active_mission = Some(ActiveMission {
        index: 0,
        words,
        multiplier: 1,
    });
    let before = session.save();
    let rng = session.state.rng.clone();
    let letter = session.mission_letter_view(false).unwrap();
    assert!(!letter.text.is_empty());
    assert_eq!(
        session.mission_letter_view(true).unwrap().remaining_turns,
        letter.remaining_turns - 1
    );
    for _ in 0..5 {
        assert_eq!(session.mission_letter_view(false).unwrap(), letter);
    }
    assert_eq!(session.save(), before);
    assert_eq!(session.state.rng, rng);
    session.state.active_condition = None;
    session.state.active_mission = None;
    session
        .state
        .legacy_player
        .as_mut()
        .unwrap()
        .set_i16(0x4b6488, 450)
        .unwrap();
    session.state.turn_in_progress = true;
    let mut events = vec![];
    session.finish_turn(&mut events);
    let event = events
        .iter()
        .find(|event| event["type"] == "experienceLevelChanged")
        .unwrap();
    assert_eq!(event["beforeLevel"], 1);
    assert_eq!(event["afterLevel"], 3);
    assert_eq!(event["context"]["life"]["lifeLevel"], 3);
    assert_eq!(event["cause"], "turn");
    let source = content();
    let result = source["events"]["results"]["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|record| record["words"][5] != 61440)
        .unwrap()["words"][0]
        .as_i64()
        .unwrap() as i16;
    session.state.active_mission = Some(ActiveMission {
        index: 0,
        words: vec![0, 0, 0, 0, 0, 0, 0, 0, result, 0, 0],
        multiplier: 1,
    });
    let mut events = vec![];
    session.resolve_mission(false, &mut events).unwrap();
    let event = events
        .iter()
        .find(|event| event["type"] == "experienceLevelChanged")
        .unwrap();
    assert_eq!(event["beforeLevel"], 3);
    assert_eq!(event["afterLevel"], 2);
    assert_eq!(event["cause"], "mission");
}

#[test]
fn career_visual_waits_for_settlement_and_survives_intermediate_save() {
    let mut s = started();
    s.state.turn_in_progress = true;
    let before = s.presentation_context();
    let mut effects = vec![];
    s.choose_career(3).unwrap();
    s.career_change_event(3, -1, before.clone(), &mut effects);
    assert!(effects.is_empty());
    assert_eq!(s.state.deferred_map_effects.len(), 1);
    let first_before = s.state.deferred_map_effects[0]["beforeContext"].clone();
    s.choose_career(4).unwrap();
    s.career_change_event(4, 3, s.presentation_context(), &mut effects);
    assert_eq!(s.state.deferred_map_effects.len(), 1);
    assert_eq!(
        s.state.deferred_map_effects[0]["beforeContext"],
        first_before
    );
    assert_eq!(s.state.deferred_map_effects[0]["beforeCareer"], -1);
    assert_eq!(s.state.deferred_map_effects[0]["afterCareer"], 4);
    s.state
        .legacy_player
        .as_mut()
        .unwrap()
        .set_i16(0x4b6488, 450)
        .unwrap();
    s.sync_player();
    let serialized = s.save();
    let mut restored = started();
    assert!(restored.restore(&serialized).ok);
    assert_eq!(
        restored.state.deferred_map_effects,
        s.state.deferred_map_effects
    );
    restored.finish_turn(&mut effects);
    let kinds = effects
        .iter()
        .map(|v| v["type"].as_str().unwrap())
        .collect::<Vec<_>>();
    let exp = kinds
        .iter()
        .position(|v| *v == "experienceLevelChanged")
        .unwrap();
    let career = kinds.iter().position(|v| *v == "careerChanged").unwrap();
    assert!(exp < career);
    assert!(restored.state.deferred_map_effects.is_empty());
}

#[test]
fn reincarnation_drops_previous_native_only_fields_and_deferred_visuals() {
    let s = started();
    let mut bytes = s.export_native_save().unwrap();
    bytes[0x1dd8] = 2;
    bytes[0x1dd9] = 1;
    bytes[0x1dcc..0x1dd0].copy_from_slice(&0i32.to_le_bytes());
    bytes[0x1e54 + 8 * 4..0x1e56 + 8 * 4].copy_from_slice(&2i16.to_le_bytes());
    bytes[0x1e56 + 8 * 4..0x1e58 + 8 * 4].copy_from_slice(&3i16.to_le_bytes());
    let mut target = started();
    assert!(target.restore_native_save(&bytes).ok);
    assert!(target.state.native_save_backing.is_some());
    target.state.deferred_map_effects = vec![json!({"type":"careerChanged"})];
    target.reincarnate(&mut vec![]).unwrap();
    assert!(target.state.native_save_backing.is_none());
    assert!(target.state.deferred_map_effects.is_empty());
    assert!(target.can_native_save());
    let after = target.export_native_save().unwrap();
    assert_eq!(&after[0x1dcc..0x1dd0], &1i32.to_le_bytes());
    assert_eq!(&after[0x1dd8..0x1dda], &[0, 0]);
    for slot in [8, 9] {
        let p = 0x1e54 + slot * 4;
        assert_eq!(&after[p..p + 4], &[255, 255, 0, 0]);
    }
}
#[test]
fn travel_effects_keep_each_intermediate_map_context() {
    let mut s = started();
    let initial = s.presentation_context();
    let mut events = vec![];
    s.enter_travel(&mut events).unwrap();
    let travel = s.presentation_context();
    s.return_from_travel(&mut events).unwrap();
    assert_eq!(events[0]["type"], "travelStarted");
    assert_eq!(events[1]["type"], "travelEnded");
    assert_eq!(events[0]["beforeContext"], initial);
    assert_eq!(events[0]["afterContext"], travel);
    assert_eq!(events[1]["beforeContext"], travel);
    assert_eq!(events[1]["afterContext"]["mapId"], initial["mapId"]);
    assert_eq!(events[0]["afterContext"]["life"]["traveling"], true);
    assert_eq!(events[1]["afterContext"]["life"]["traveling"], false);
}
