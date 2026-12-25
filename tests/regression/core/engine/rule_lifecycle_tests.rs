//! Lifecycle boundaries recovered from the original new-game and native loops.
use super::*;

fn started() -> GameSession {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |name: &str| -> Value {
        serde_json::from_slice(
            &virtual_life_integration::read(root.join(format!("assets/catalog/{name}.json")))
                .unwrap(),
        )
        .unwrap()
    };
    let mut content = read("maps");
    for name in ["events", "rules", "questionnaires"] {
        content[name] = read(name);
    }
    let mut session = GameSession::from_content(content).unwrap();
    let response = session.send(GameCommand::NewGame {
        seq: 0,
        seed: 1,
        length_preset: None,
        profile: Profile {
            name: "生命周期".into(),
            sex: "male".into(),
            birth_month: 1,
            birth_day: 1,
            blood_type: "A".into(),
        },
    });
    assert!(response.ok, "{:?}", response.error);
    session
}

fn choose(session: &mut GameSession, index: usize) {
    let response = session.send(GameCommand::ChooseOption { seq: 0, index });
    assert!(response.ok, "{:?}", response.error);
    assert_ne!(
        session.state.phase, "blocked",
        "{:?}",
        session.state.blockers
    );
}

#[test]
fn starting_another_life_clears_all_persistent_cheat_selectors() {
    for (code, selector) in [("workstar", 0), ("longlife", 2), ("ilovework", 9)] {
        let mut session = started();
        assert!(
            session
                .send(GameCommand::Cheat {
                    seq: 0,
                    code: code.into()
                })
                .ok
        );
        assert_eq!(session.cheat_mode, Some(selector));
        let response = session.send(GameCommand::NewGame {
            seq: 0,
            seed: 2,
            length_preset: None,
            profile: session.state.player.clone().unwrap(),
        });
        assert!(response.ok, "{:?}", response.error);
        assert_eq!(session.cheat_mode, None, "{code}");
        assert!(!session.can_choose_die());
        assert!(session.validate_roll(Some(8)).is_err());
    }
}

#[test]
fn leaving_career_consumes_only_ilovework_and_counts_original_visits() {
    for (code, retained) in [
        ("workstar", Some(0)),
        ("longlife", Some(2)),
        ("ilovework", None),
    ] {
        let mut session = started();
        assert!(
            session
                .send(GameCommand::Cheat {
                    seq: 0,
                    code: code.into()
                })
                .ok
        );
        session.begin_career(false).unwrap();
        assert_eq!(session.snapshot().native_view.unwrap()["visits"], 0);
        choose(&mut session, 24);
        assert_eq!(session.cheat_mode, retained, "{code}");
        assert_eq!(session.career_visit_count(), 1);
        session.begin_career(false).unwrap();
        assert_eq!(session.snapshot().native_view.unwrap()["visits"], 1);
        choose(&mut session, 24);
        assert_eq!(
            session.career_visit_count(),
            1,
            "unemployed repeat exits retain one visit"
        );
    }
    let mut session = started();
    assert!(
        session
            .send(GameCommand::Cheat {
                seq: 0,
                code: "ilovework".into()
            })
            .ok
    );
    session.begin_career(false).unwrap();
    choose(&mut session, 0);
    assert_eq!(session.cheat_mode, None);
    assert_eq!(
        session
            .state
            .legacy_player
            .as_ref()
            .unwrap()
            .life()
            .profession,
        0
    );
    assert_eq!(session.career_visit_count(), 1);
    for (before, after) in [(1, 2), (2, 3), (2, 3)] {
        session.begin_career(false).unwrap();
        assert_eq!(session.snapshot().native_view.unwrap()["visits"], before);
        choose(&mut session, 24);
        assert_eq!(session.career_visit_count(), after);
    }
}

#[test]
fn declined_school_exam_is_remembered_on_the_next_visit() {
    let mut session = started();
    session.begin_school_exam().unwrap();
    assert_eq!(session.snapshot().native_view.unwrap()["visited"], false);
    choose(&mut session, 1);
    assert!(session.has_visited_school_exam());
    // Declining enters adulthood and its mandatory career selector.
    if matches!(
        session.state.host_activity,
        Some(HostActivity::Career { .. })
    ) {
        choose(&mut session, 24);
    }
    session.begin_school_exam().unwrap();
    assert_eq!(session.snapshot().native_view.unwrap()["visited"], true);
    let saved = session.save();
    let mut restored = started();
    assert!(restored.restore(&saved).ok);
    assert_eq!(restored.save(), saved);
    assert_eq!(restored.snapshot().native_view.unwrap()["visited"], true);
}

#[test]
fn visit_history_round_trips_native_and_browser_saves_with_old_capture_fallback() {
    let mut bytes = started().export_native_save().unwrap();
    bytes[0x1dd8] = 2;
    bytes[0x1dd9] = 1;
    let mut session = started();
    assert!(session.restore_native_save(&bytes).ok);
    assert_eq!(session.state.career_visits, Some(2));
    assert_eq!(session.state.school_exam_visited, Some(true));

    // Old browser captures only retained these bytes in the native backing.
    session.state.career_visits = None;
    session.state.school_exam_visited = None;
    let old_capture = session.save();
    let raw: Value = serde_json::from_str(&old_capture).unwrap();
    assert!(raw["state"].get("careerVisits").is_none());
    assert!(raw["state"].get("schoolExamVisited").is_none());
    let mut restored = started();
    assert!(restored.restore(&old_capture).ok);
    assert_eq!(restored.career_visit_count(), 2);
    assert!(restored.has_visited_school_exam());
    assert_eq!(
        restored.save(),
        old_capture,
        "read-only fallback must not rewrite old captures"
    );
    assert_eq!(
        &restored.export_native_save().unwrap()[0x1dd8..0x1dda],
        &[2, 1]
    );

    restored.choose_career(0).unwrap();
    restored.begin_career(false).unwrap();
    choose(&mut restored, 24);
    let saved = restored.save();
    assert!(session.restore(&saved).ok);
    assert_eq!(session.career_visit_count(), 3);
    assert_eq!(
        &session.export_native_save().unwrap()[0x1dd8..0x1dda],
        &[3, 1]
    );
    assert_eq!(session.save(), saved);

    let response = session.send(GameCommand::NewGame {
        seq: 0,
        seed: 3,
        length_preset: None,
        profile: session.state.player.clone().unwrap(),
    });
    assert!(response.ok);
    assert_eq!(
        &session.export_native_save().unwrap()[0x1dd8..0x1dda],
        &[0, 0]
    );
}

#[test]
fn old_career_capture_clamps_backing_count_before_exit() {
    for (employed, expected) in [(false, 2), (true, 3)] {
        let mut bytes = started().export_native_save().unwrap();
        bytes[0x1dd8] = 3;
        let mut session = started();
        assert!(session.restore_native_save(&bytes).ok);
        if employed {
            session.choose_career(0).unwrap();
        }
        session.begin_career(false).unwrap();
        // Earlier builds retained native visit bytes without domain fields,
        // including captures made while the career selector was already open.
        session.state.career_visits = None;
        session.state.school_exam_visited = None;
        let old_capture = session.save();
        let mut restored = started();
        assert!(restored.restore(&old_capture).ok);
        assert_eq!(restored.save(), old_capture);
        assert_eq!(restored.career_visit_count(), 3);
        choose(&mut restored, 24);
        assert_eq!(restored.career_visit_count(), expected);
        assert!(restored.validate_save(&restored.save()).is_ok());
        assert_eq!(restored.export_native_save().unwrap()[0x1dd8], expected);
    }
}

#[test]
fn low_hp_warning_uses_integer_threshold_after_leveling_and_before_recovery() {
    for (max_hp, hp, experience, expected_hp, expected_max_hp, warns) in [
        (100, 10, 0, 10, 100, false),
        (109, 10, 0, 10, 109, false),
        (109, 9, 0, 9, 109, true),
        (100, 1, 200, 118, 118, false),
        (100, 0, 200, 0, 118, true),
    ] {
        let mut session = started();
        let player = session.state.legacy_player.as_mut().unwrap();
        for (address, value) in [(0x4b6484, max_hp), (0x4b6486, hp), (0x4b6488, experience)] {
            player.set_i16(address, value).unwrap();
        }
        session.state.turn_in_progress = true;
        let mut events = vec![];
        session.finish_turn(&mut events);
        let warning = events
            .iter()
            .position(|event| event["type"] == "lowHpWarning");
        assert_eq!(
            warning.is_some(),
            warns,
            "max={max_hp}, hp={hp}, exp={experience}: {events:?}"
        );
        if let Some(index) = warning {
            let event = &events[index];
            assert_eq!(event["hp"], expected_hp);
            assert_eq!(event["maxHp"], expected_max_hp);
            assert_eq!(event["context"]["stats"]["hp"], expected_hp);
            assert!(
                index
                    < events
                        .iter()
                        .position(|event| event["type"] == "turnCompleted")
                        .unwrap()
            );
            if experience > 0 {
                assert!(
                    events
                        .iter()
                        .position(|event| event["type"] == "experienceLevelChanged")
                        .unwrap()
                        < index
                );
            }
        }
        assert_eq!(
            session.state.stats.hp,
            Some(if hp == 0 {
                expected_max_hp
            } else {
                expected_hp
            })
        );
    }
}

#[test]
fn movement_after_passing_payday_captures_salary_skill_changes() {
    let mut session = started();
    let map = session.maps.iter().find(|map| map.id == "social").unwrap();
    let payday = map
        .chips
        .iter()
        .position(|tile| tile.event_id == 0x5dda)
        .unwrap();
    let salary_tile = &map.chips[payday];
    let from = map
        .chips
        .iter()
        .position(|tile| {
            tile.next
                .iter()
                .any(|next| next.row == salary_tile.row && next.column == salary_tile.column)
        })
        .unwrap();
    let to = map.tile_index(&salary_tile.next[0]).unwrap();
    let facing = map.facing_between(from, payday);
    session.state.map_id = Some("social".into());
    session.state.tile_id = Some(from);
    session.state.map_facing = facing;
    session.state.entry_step_pending = false;
    session.state.spirits = Spirits::default();
    session
        .state
        .legacy_player
        .as_mut()
        .unwrap()
        .set_i16(0x4b649e, 6)
        .unwrap();
    session.choose_career(0).unwrap();
    let player = session.state.legacy_player.as_mut().unwrap();
    player.set_i16(0x4b6486, 50).unwrap();
    player.set_i16(0x4b6508, 1).unwrap();
    player.set_i16(0x4b6508 + 20 * 2, 1).unwrap();
    session.sync_player();
    assert!(
        session
            .send(GameCommand::Cheat {
                seq: 0,
                code: "workstar".into()
            })
            .ok
    );
    let response = session.send(GameCommand::RollDice {
        seq: 0,
        value: Some(2),
    });
    assert!(response.ok, "{:?}", response.error);
    let events: Vec<Value> = response
        .events
        .into_iter()
        .map(|event| serde_json::to_value(event).unwrap())
        .collect();
    let payday_index = events
        .iter()
        .position(|event| event["type"] == "payday")
        .unwrap();
    let payday_event = &events[payday_index];
    assert_eq!(payday_event["landed"], false);
    let before_payday = events[..payday_index]
        .iter()
        .find(|event| event["type"] == "moved")
        .unwrap();
    assert_eq!(before_payday["landed"], false);
    let after_money = payday_event["afterContext"]["stats"]["money"]
        .as_i64()
        .unwrap();
    assert_eq!(payday_event["afterContext"]["stats"]["hp"], 50);
    let following = events
        .iter()
        .skip(payday_index + 1)
        .find(|event| event["type"] == "moved")
        .unwrap();
    assert_eq!(following["fromTileId"], payday);
    assert_eq!(following["tiles"], json!([to]));
    assert_eq!(following["landed"], true);
    assert_eq!(following["context"]["tileId"], payday);
    assert_eq!(following["context"]["mapFacing"], facing.unwrap());
    assert_eq!(following["context"]["stats"]["hp"], 55);
    assert_eq!(
        following["context"]["stats"]["money"],
        after_money * 110 / 100
    );
}

#[test]
fn travel_warning_precedes_zero_hp_recovery_and_return() {
    for hp in [1, 0] {
        let mut session = started();
        session.enter_travel(&mut vec![]).unwrap();
        session
            .state
            .legacy_player
            .as_mut()
            .unwrap()
            .set_i16(0x4b6486, hp)
            .unwrap();
        let before_turn = session
            .state
            .legacy_player
            .as_ref()
            .unwrap()
            .i16(0x4b64aa)
            .unwrap();
        session.state.turn_in_progress = true;
        let mut events = vec![];
        session.finish_turn(&mut events);
        let warning = events
            .iter()
            .position(|event| event["type"] == "lowHpWarning")
            .unwrap();
        assert_eq!(events[warning]["context"]["life"]["traveling"], true);
        assert_eq!(events[warning]["context"]["stats"]["hp"], hp);
        assert_eq!(
            session
                .state
                .legacy_player
                .as_ref()
                .unwrap()
                .i16(0x4b64aa)
                .unwrap(),
            before_turn
        );
        if hp == 0 {
            assert!(
                warning
                    < events
                        .iter()
                        .position(|event| event["type"] == "travelEnded")
                        .unwrap()
            );
            assert!(
                !session
                    .state
                    .legacy_player
                    .as_ref()
                    .unwrap()
                    .life()
                    .traveling
            );
        } else {
            assert!(
                session
                    .state
                    .legacy_player
                    .as_ref()
                    .unwrap()
                    .life()
                    .traveling
            );
        }
    }
}

#[test]
fn accepting_a_mission_waits_for_map_return_and_spirit_departure() {
    let mut session = started();
    session.transition_stage(3, &mut vec![]).unwrap();
    session.refresh_spirit_positions(&mut vec![]).unwrap();
    let player = session.state.legacy_player.as_mut().unwrap();
    player.set_i16(0x4b6488, 450).unwrap();
    player.set_i16(0x4b64d6, 1).unwrap();
    session.state.spirits.active = Some(1);
    session.state.spirits.expires_turn = 0;
    session.sync_player();
    session.state.turn_in_progress = true;
    session.state.vm = Some(LegacyVm::new(23730)); // Original mission native opcode.
    let mut events = vec![];
    session.advance_vm(&mut events);
    for _ in 0..16 {
        if session.state.phase == "playing" {
            break;
        }
        // A restored notice must take exactly the same acceptance path.
        let saved = session.save();
        let restored = session.restore(&saved);
        assert!(restored.ok, "{:?}", restored.error);
        assert_eq!(session.save(), saved);
        let response = session.send(GameCommand::AdvanceEvent { seq: 0 });
        assert!(response.ok, "{:?}", response.error);
        events.extend(
            response
                .events
                .into_iter()
                .map(|event| serde_json::to_value(event).unwrap()),
        );
    }
    assert_eq!(
        session.state.phase, "playing",
        "{:?}",
        session.state.blockers
    );
    let position = |kind: &str| {
        events
            .iter()
            .position(|event| event["type"] == kind)
            .unwrap()
    };
    assert!(position("eventSceneLeft") < position("spiritDeparted"));
    assert!(position("spiritDeparted") < position("missionAccepted"));
    assert!(position("missionAccepted") < position("experienceLevelChanged"));
    let accepted = &events[position("missionAccepted")];
    assert!(accepted["context"]["spirits"]["active"].is_null());
    assert_eq!(accepted["context"]["life"]["lifeLevel"], 1);
    assert_eq!(
        accepted["letter"],
        serde_json::to_value(session.mission_letter_view(false).unwrap()).unwrap()
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| event["type"] == "missionAccepted")
            .count(),
        1
    );
    assert!(session.state.pending_mission_letter.is_none());
}

#[test]
fn deferred_mission_letter_round_trips_and_emits_only_once() {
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
    session.state.active_condition = Some(
        ActiveCondition::from_setup(&setup, &|address| {
            if address == 0x4b648a {
                player.i32(address).ok()
            } else {
                player.i16(address).ok().map(i32::from)
            }
        })
        .unwrap(),
    );
    session.state.active_mission = Some(ActiveMission {
        index: 0,
        words,
        multiplier: 1,
    });
    let letter = session.mission_letter_view(true).unwrap();
    session.state.pending_mission_letter = Some(letter.clone());
    session.state.turn_in_progress = true;
    assert!(!session.can_native_save());
    let saved = session.save();
    let mut restored = started();
    assert!(restored.restore(&saved).ok);
    assert_eq!(restored.save(), saved);
    let mut events = vec![];
    restored.finish_turn(&mut events);
    restored.finish_turn(&mut events);
    let letters: Vec<_> = events
        .iter()
        .filter(|event| event["type"] == "missionAccepted")
        .collect();
    assert_eq!(letters.len(), 1);
    assert_eq!(letters[0]["letter"], serde_json::to_value(letter).unwrap());
    assert!(restored.state.pending_mission_letter.is_none());
    assert!(restored.can_native_save());
    assert!(
        !serde_json::from_str::<Value>(&restored.save()).unwrap()["state"]
            .as_object()
            .unwrap()
            .contains_key("pendingMissionLetter")
    );
}

#[test]
fn study_return_event_uses_the_restored_school_position() {
    for first_result in [1, 2] {
        let mut session = started();
        session.transition_stage(3, &mut vec![]).unwrap();
        let school = session.current_map().unwrap();
        let origin_tile = (0..school.chips.len())
            .find(|tile| Some(*tile) != session.state.tile_id)
            .unwrap();
        session.state.tile_id = Some(origin_tile);
        session.state.map_facing = Some(3);
        let mut events = vec![];
        session
            .complete_school_exam(first_result, &mut events)
            .unwrap();
        if first_result == 1 {
            assert_eq!(session.state.map_id.as_deref(), Some("lost"));
            events.clear();
            session.complete_school_exam(2, &mut events).unwrap();
        }
        assert_eq!(session.state.map_id.as_deref(), Some("study"));
        assert_eq!(session.state.tile_id, Some(origin_tile));
        assert_eq!(session.state.map_facing, Some(3));
        let changed = events
            .iter()
            .find(|event| event["type"] == "stageChanged")
            .unwrap();
        assert_eq!(changed["tileId"], origin_tile);
        assert_eq!(changed["afterContext"]["tileId"], origin_tile);
        assert_eq!(changed["afterContext"]["mapFacing"], 3);
        assert_eq!(changed["afterContext"]["life"]["stage"], 4);
    }
}

#[test]
fn mission_level_loss_waits_after_spirit_departure_and_pending_level_gain() {
    for pending_experience in [450, 850] {
        let mut session = started();
        session.transition_stage(6, &mut vec![]).unwrap();
        choose(&mut session, 24);
        let player = session.state.legacy_player.as_mut().unwrap();
        for (address, value) in [
            (0x4b6488, pending_experience),
            (0x4b64a4, 3),
            (0x4b6484, 136),
            (0x4b6486, 136),
            (0x4b64d6, 1),
        ] {
            player.set_i16(address, value).unwrap();
        }
        session.state.spirits.active = Some(1);
        session.state.spirits.expires_turn = 0;
        session.state.turn_in_progress = true;
        let before_career = session.presentation_context();
        session.choose_career(3).unwrap();
        let mut events = vec![];
        session.career_change_event(3, 4, before_career, &mut events);
        let words =
            serde_json::from_value(session.rules.as_ref().unwrap()["missions"][7]["words"].clone())
                .unwrap();
        session.state.active_mission = Some(ActiveMission {
            index: 7,
            words,
            multiplier: 1,
        });
        session.resolve_mission(false, &mut events).unwrap();
        assert!(
            events
                .iter()
                .all(|event| event["type"] != "experienceLevelChanged")
        );
        assert_eq!(
            session
                .state
                .legacy_player
                .as_ref()
                .unwrap()
                .life()
                .life_level,
            2
        );
        assert_eq!(session.state.pending_level_loss, Some([3, 2]));
        let saved = session.save();
        let restored = session.restore(&saved);
        assert!(restored.ok, "{:?}", restored.error);
        assert_eq!(session.save(), saved);
        session.finish_turn(&mut events);
        let departed = events
            .iter()
            .position(|event| event["type"] == "spiritDeparted")
            .unwrap();
        let lost = events
            .iter()
            .position(|event| {
                event["type"] == "experienceLevelChanged" && event["cause"] == "mission"
            })
            .unwrap();
        let career = events
            .iter()
            .position(|event| event["type"] == "careerChanged")
            .unwrap();
        assert!(departed < lost && lost < career);
        assert_eq!(events[lost]["beforeLevel"], 3);
        assert_eq!(events[lost]["afterLevel"], 2);
        let expected_level = if pending_experience == 850 { 4 } else { 2 };
        assert_eq!(events[lost]["context"]["life"]["lifeLevel"], expected_level);
        assert!(events[lost]["context"]["spirits"]["active"].is_null());
        if pending_experience == 850 {
            let gained = events
                .iter()
                .position(|event| {
                    event["type"] == "experienceLevelChanged" && event["cause"] == "turn"
                })
                .unwrap();
            assert!(departed < gained && gained < lost);
        }
        assert!(session.state.pending_level_loss.is_none());
    }
}

#[test]
fn only_timed_nonfinal_stages_depart_before_their_next_activity() {
    for stage in [0, 1, 2, 3, 4, 6] {
        let mut session = started();
        session.transition_stage(stage, &mut vec![]).unwrap();
        if stage == 6 {
            choose(&mut session, 24);
        }
        let limit = session.stage_turn_limit(stage).unwrap();
        session
            .state
            .legacy_player
            .as_mut()
            .unwrap()
            .set_i16(0x4b64a8, (limit - 1) as i16)
            .unwrap();
        session.state.turn_in_progress = true;
        let origin = session.presentation_context();
        let mut events = vec![];
        session.finish_turn(&mut events);
        let departures: Vec<_> = events
            .iter()
            .enumerate()
            .filter(|(_, event)| event["type"] == "mapDeparture")
            .collect();
        assert_eq!(
            departures.len(),
            usize::from(stage != 6),
            "stage {stage}: {events:?}"
        );
        if stage != 6 {
            let (index, departure) = departures[0];
            assert_eq!(departure["context"]["life"]["stage"], stage);
            assert_eq!(departure["context"]["tileId"], origin["tileId"]);
            if stage == 3 {
                assert!(matches!(
                    session.state.host_activity,
                    Some(HostActivity::SchoolExam { .. })
                ));
            } else {
                assert!(
                    index
                        < events
                            .iter()
                            .position(|event| event["type"] == "stageChanged")
                            .unwrap()
                );
            }
        }
    }
    let mut session = started();
    session.transition_stage(5, &mut vec![]).unwrap();
    session
        .state
        .legacy_player
        .as_mut()
        .unwrap()
        .set_i16(0x4b64b4, 1)
        .unwrap();
    session.state.turn_in_progress = true;
    let mut events = vec![];
    session.finish_turn(&mut events);
    assert!(matches!(
        session.state.host_activity,
        Some(HostActivity::SchoolExam { .. })
    ));
    assert!(events.iter().all(|event| event["type"] != "mapDeparture"));
}
