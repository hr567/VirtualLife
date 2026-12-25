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
    let mut c = read("maps");
    for n in ["events", "rules", "questionnaires"] {
        c[n] = read(n);
    }
    c
}
fn started() -> GameSession {
    let mut s = GameSession::from_content(content()).unwrap();
    assert!(
        s.send(GameCommand::NewGame {
            seq: 0,
            profile: Profile {
                name: "存档测试".into(),
                sex: "male".into(),
                birth_month: 2,
                birth_day: 31,
                blood_type: "AB".into()
            },
            seed: 17,
            length_preset: None
        })
        .ok
    );
    s
}
#[test]
fn native_save_roundtrip_preserves_all_file_bytes_and_uses_current_process_rng() {
    let s = started();
    assert!(s.can_native_save());
    let bytes = s.export_native_save_with_camera([-245, 1234]).unwrap();
    assert_eq!(bytes.len(), 7980);
    let mut target = started();
    target.state.rng = ReplayRng::new(998);
    target.state.deferred_map_effects = vec![json!({"type":"careerChanged"})];
    let mut expected = target.state.rng.clone();
    let map = target.native_map("park").unwrap();
    let delays = map.decoration_delays(&mut expected);
    let before = target.save();
    let p = target.validate_native_save(&bytes).unwrap();
    assert_eq!(target.save(), before);
    assert_eq!(p.name, "存档测试");
    assert_eq!(p.camera, [-245, 1234]);
    let response = target.restore_native_save(&bytes);
    assert!(response.ok, "{:?}", response.error);
    assert_eq!(target.state.rng, expected);
    assert!(target.state.deferred_map_effects.is_empty());
    assert_eq!(
        target.state.map_decorations.as_ref().unwrap().delays_ms,
        delays
    );
    assert_eq!(target.state.player.as_ref().unwrap().birth_month, 1);
    assert_eq!(target.state.player.as_ref().unwrap().blood_type, "A");
    assert!(
        target
            .state
            .battle_persistent
            .as_ref()
            .unwrap()
            .cards
            .is_empty()
    );
    assert_eq!(
        target.export_native_save_with_camera(p.camera).unwrap(),
        bytes
    );
}
#[test]
fn native_save_keeps_unwritten_career_slots_in_the_backing_arrays() {
    let mut session = started();
    let mut input = session.export_native_save().unwrap();
    put_word(&mut input, 0x1ac, 98);
    for (offset, value) in [(0x272, 2011), (0x338, 4), (0x3fe, 3)] {
        put_word(&mut input, offset, value);
    }

    assert!(session.restore_native_save(&input).ok);
    assert_eq!(session.state.career_history.len(), 98);
    let saved = session.export_native_save().unwrap();
    assert_eq!(&saved[0x1ac..0x400], &input[0x1ac..0x400]);

    session
        .state
        .legacy_player
        .as_mut()
        .unwrap()
        .set_i16(0x4b64a2, 4)
        .unwrap();
    let career_years = session.state.life_history.as_ref().unwrap()[6].clone();
    session.choose_career(0).unwrap();

    assert_eq!(session.state.career_history.len(), 99);
    assert_eq!(
        session.state.life_history.as_ref().unwrap()[6],
        career_years
    );
    let changed = session.export_native_save().unwrap();
    assert_eq!(word(&changed, 0x1ac), 99);
    assert_eq!(&changed[0x1ae..0x400], &input[0x1ae..0x400]);
}

#[test]
fn native_save_rejects_incomplete_states_and_corrupt_records_without_mutating() {
    let mut s = started();
    let bytes = s.export_native_save().unwrap();
    let before = s.save();
    for n in [0, 1, 7979] {
        assert!(!s.restore_native_save(&bytes[..n]).ok);
        assert_eq!(s.save(), before);
    }
    for (offset, value) in [
        (0x50, 0),
        (0x110, 999),
        (0x10c, 4),
        (0x1ac, 100),
        (0x4cc, 100),
        (0x1e54, 18),
    ] {
        let mut b = bytes.clone();
        put_int(&mut b, offset, value);
        assert!(!s.restore_native_save(&b).ok, "offset {offset:x}");
        assert_eq!(s.save(), before);
    }
    s.state.pending = Some(json!({"kind":"dialogue"}));
    assert!(!s.can_native_save());
    s.state.pending = None;
    s.state.turn_in_progress = true;
    assert!(s.export_native_save().is_err());
    s.state.turn_in_progress = false;
    s.state.deferred_map_effects = vec![json!({"type":"careerChanged"})];
    assert!(!s.can_native_save());
    assert!(s.validate_save(&s.save()).is_err());
    s.state.deferred_map_effects = vec![json!({"type":"unknownCue"})];
    assert!(s.validate_save(&s.save()).is_err());
    s.state.deferred_map_effects.clear();
    s.state.life_history = Some(std::array::from_fn(|i| {
        if i == 0 { vec![2000; 100] } else { vec![] }
    }));
    assert!(s.export_native_save().is_err());
}
#[test]
fn native_save_preserves_native_only_fields_and_extra_equipment_slots() {
    let mut s = started();
    let mut bytes = s.export_native_save().unwrap();
    put_word(&mut bytes, 0x1e54 + 8 * 4, 2);
    put_word(&mut bytes, 0x1e56 + 8 * 4, 3);
    put_word(&mut bytes, 0x1e54 + 9 * 4, 17);
    put_word(&mut bytes, 0x1e56 + 9 * 4, 4);
    bytes[0x1dd8] = 2;
    bytes[0x1dd9] = 1;
    put_int(&mut bytes, 0x1dcc, 0);
    put_int(&mut bytes, 0x1dd0, 0);
    assert!(s.restore_native_save(&bytes).ok);
    assert_eq!(s.state.carried_equipment.len(), 8);
    assert_eq!(s.export_native_save().unwrap(), bytes);
}
#[test]
fn native_travel_entry_trigger_is_consumed_by_the_first_roll() {
    let vectors: Value =
        serde_json::from_str(include_str!("../../../../fixtures/original-save.json")).unwrap();
    let case = vectors["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == "travel-play")
        .unwrap();
    let hex = case["bytesHex"].as_str().unwrap();
    let mut trigger_bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    // Original 0x4159a0 leaves 0x4b64b0=1 after entering travel. The
    // save/load routines retain it; 0x4150a0 turns it into one entry step
    // and clears it before checking whether this roll reaches the end.
    put_int(&mut trigger_bytes, 0x8c, 1);
    put_int(&mut trigger_bytes, 0xc4, 0);
    let mut entry_bytes = trigger_bytes.clone();
    put_int(&mut entry_bytes, 0x8c, 0);
    put_int(&mut entry_bytes, 0xc4, 1);
    let mut trigger = started();
    let mut entry = started();
    for (session, bytes) in [(&mut trigger, &trigger_bytes), (&mut entry, &entry_bytes)] {
        let preview = session.validate_native_save(bytes).unwrap();
        assert!(session.restore_native_save(bytes).ok);
        assert_eq!(
            session
                .export_native_save_with_camera(preview.camera)
                .unwrap(),
            *bytes
        );
        assert!(
            session
                .send(GameCommand::Cheat {
                    seq: 0,
                    code: "workstar".into()
                })
                .ok
        );
        let before = session.save();
        assert!(session.validate_roll(Some(1)).is_ok());
        assert!(session.validate_roll(Some(9)).is_err());
        assert_eq!(
            session.save(),
            before,
            "validation must not consume either entry flag"
        );
    }
    for command in [
        GameCommand::RollDice {
            seq: 0,
            value: Some(1),
        },
        GameCommand::RelationshipAction {
            seq: 0,
            action: "close".into(),
            index: None,
            hover_index: None,
        },
    ] {
        let actual = trigger.send(command.clone());
        let expected = entry.send(command);
        assert!(actual.ok, "{:?}", actual.error);
        assert_eq!(
            serde_json::to_value(&actual).unwrap(),
            serde_json::to_value(&expected).unwrap()
        );
        assert_eq!(
            trigger.state.rng, entry.state.rng,
            "both original entry flags skip the first movement draw"
        );
        assert!(
            !actual
                .events
                .iter()
                .any(|event| event.kind == GameEffectKind::TravelEnded)
        );
    }
    assert_eq!(trigger.state.phase, "playing");
    assert_eq!(trigger.state.map_id.as_deref(), Some("play"));
    assert!(
        trigger
            .state
            .legacy_player
            .as_ref()
            .unwrap()
            .life()
            .traveling
    );
    assert_eq!(
        trigger
            .state
            .legacy_player
            .as_ref()
            .unwrap()
            .i32(0x4b64b0)
            .unwrap(),
        0
    );
    assert!(!trigger.state.entry_step_pending);

    // A later real endpoint must still set the same trigger and return.
    let map = trigger.current_map().unwrap();
    let end = map
        .chips
        .iter()
        .position(|tile| tile.next.is_empty())
        .unwrap();
    let before_end = map
        .chips
        .iter()
        .position(|tile| {
            tile.next
                .iter()
                .any(|next| map.tile_index(next) == Some(end))
        })
        .unwrap();
    for session in [&mut trigger, &mut entry] {
        session.state.tile_id = Some(before_end);
    }
    let actual = trigger.send(GameCommand::RollDice {
        seq: 0,
        value: Some(1),
    });
    let expected = entry.send(GameCommand::RollDice {
        seq: 0,
        value: Some(1),
    });
    assert!(actual.ok, "{:?}", actual.error);
    assert_eq!(
        serde_json::to_value(&actual).unwrap(),
        serde_json::to_value(&expected).unwrap()
    );
    assert_eq!(
        trigger.state.rng, entry.state.rng,
        "the entry rule must not repeat on the next roll"
    );
    assert!(
        actual
            .events
            .iter()
            .any(|event| event.kind == GameEffectKind::TravelEnded)
    );
    assert_eq!(actual.snapshot.map_id.as_deref(), Some("study"));
    assert!(!actual.snapshot.life.unwrap().traveling);
}
#[test]
fn native_mission_saves_keep_the_last_attribute_threshold_and_clear_settled_metadata() {
    let mut session = started();
    let mission = |session: &GameSession, index: i16| {
        let words: Vec<i16> = serde_json::from_value(
            session.rules.as_ref().unwrap()["missions"][index as usize]["words"].clone(),
        )
        .unwrap();
        let setup = session
            .program
            .as_ref()
            .unwrap()
            .condition_setup(i32::from(words[6]))
            .unwrap();
        (
            ActiveMission {
                index,
                words,
                multiplier: 3,
            },
            setup,
        )
    };

    let (attribute, setup) = mission(&session, 11);
    session.state.active_mission = Some(attribute);
    session.state.active_condition = Some(ActiveCondition {
        setup,
        deadline: 36,
        stat_threshold: Some(400),
    });
    session.resolve_mission(true, &mut Vec::new()).unwrap();
    assert_eq!(session.state.last_mission_stat_threshold, Some(400));

    let (travel, setup) = mission(&session, 37);
    let target = setup.mission.as_ref().unwrap();
    let player = session.state.legacy_player.as_mut().unwrap();
    player.set_i16(0x4b64cc, target.target as i16).unwrap();
    player.set_i16(0x4b64ce, target.kind as i16).unwrap();
    session.state.active_mission = Some(travel);
    session.state.active_condition = Some(ActiveCondition {
        setup,
        deadline: 36,
        stat_threshold: None,
    });
    let active = session.export_native_save().unwrap();
    assert_eq!(
        [
            int(&active, 0x419),
            int(&active, 0x41d),
            int(&active, 0x421),
            int(&active, 0x425),
            int(&active, 0x429)
        ],
        [36, 400, 37, 3, 1]
    );

    let mut restored = started();
    let response = restored.restore_native_save(&active);
    assert!(response.ok, "{:?}", response.error);
    assert_eq!(restored.export_native_save().unwrap(), active);
    restored.resolve_mission(true, &mut Vec::new()).unwrap();
    let finished = restored.export_native_save().unwrap();
    assert_eq!(
        [
            int(&finished, 0x419),
            int(&finished, 0x41d),
            int(&finished, 0x421),
            int(&finished, 0x425),
            int(&finished, 0x429)
        ],
        [-1, 400, -1, 1, 0]
    );
}

#[test]
fn native_save_travel_study_and_mission_keep_origins_and_conditions() {
    let mut s = started();
    let study = s.native_map("study").unwrap();
    let tile = study.tile_index(&study.start).unwrap();
    let origin = MapPosition {
        map_id: "study".into(),
        tile_id: tile,
        facing: Some(2),
    };
    s.state
        .legacy_player
        .as_mut()
        .unwrap()
        .set_i16(0x4b649e, 4)
        .unwrap();
    s.state
        .legacy_player
        .as_mut()
        .unwrap()
        .set_i32(0x4b64ac, 1)
        .unwrap();
    s.state.study_origin = Some(origin.clone());
    s.state.travel_origin = Some(origin.clone());
    s.record_travel_origin_camera([0, 0]);
    let travel = s.native_map("acient").unwrap();
    s.state.tile_id = travel.tile_index(&travel.start);
    s.state.map_id = Some("acient".into());
    s.state.map_facing = Some(1);
    let words = s.rules.as_ref().unwrap()["missions"][0]["words"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_i64().unwrap() as i16)
        .collect::<Vec<_>>();
    let setup = s
        .program
        .as_ref()
        .unwrap()
        .condition_setup(i32::from(words[6]))
        .unwrap();
    s.state.active_condition = Some(
        ActiveCondition::from_setup(&setup, &|a| {
            if a == 0x4b648a {
                s.state.legacy_player.as_ref().unwrap().i32(a).ok()
            } else {
                s.state
                    .legacy_player
                    .as_ref()
                    .unwrap()
                    .i16(a)
                    .ok()
                    .map(i32::from)
            }
        })
        .unwrap(),
    );
    s.state.active_mission = Some(ActiveMission {
        index: 0,
        words,
        multiplier: 2,
    });
    let bytes = s.export_native_save_with_camera([99, 88]).unwrap();
    assert_eq!([int(&bytes, 0x104), int(&bytes, 0x108)], [0, 0]);
    let mut t = started();
    let response = t.restore_native_save(&bytes);
    assert!(response.ok, "{:?}", response.error);
    assert_eq!(t.state.study_origin, Some(origin.clone()));
    assert_eq!(t.state.travel_origin, Some(origin));
    assert_eq!(t.state.travel_origin_camera, Some([0, 0]));
    assert_eq!(t.state.active_condition, s.state.active_condition);
    assert_eq!(t.state.active_mission, s.state.active_mission);
    assert_eq!(t.export_native_save_with_camera([99, 88]).unwrap(), bytes);
    let mut events = Vec::new();
    t.return_from_travel(&mut events).unwrap();
    assert_eq!(events[0]["camera"], json!([0, 0]));
    assert!(t.state.travel_origin_camera.is_none());
}

#[test]
fn native_save_reexam_restores_the_saved_study_camera() {
    let vectors: Value =
        serde_json::from_str(include_str!("../../../../fixtures/original-save.json")).unwrap();
    let lost = vectors["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == "stage-5")
        .unwrap();
    let hex = lost["bytesHex"].as_str().unwrap();
    let mut bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    put_int(&mut bytes, 0x198, 0);
    put_int(&mut bytes, 0x19c, 0);

    let mut session = started();
    assert!(session.restore_native_save(&bytes).ok);
    let mut events = Vec::new();
    session.complete_school_exam(2, &mut events).unwrap();
    let changed = events
        .iter()
        .find(|event| event["type"] == "stageChanged")
        .unwrap();
    assert_eq!(changed["mapId"], "study");
    assert_eq!(changed["camera"], json!([0, 0]));
}

#[test]
fn legacy_save_checks_actual_old_envelopes_and_current_serialization() {
    let mut s = started();
    let own = s.save();
    assert!(s.validate_legacy_save(&own).is_ok());
    let sorted = serde_json::from_str::<Value>(&own).unwrap().to_string();
    assert!(s.validate_legacy_save(&sorted).is_ok());
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    for name in ["bevy-n1-choice", "bevy-battle-controls"] {
        let f: Value = serde_json::from_str(
            &virtual_life_integration::read_to_string(root.join(format!("{name}.json"))).unwrap(),
        )
        .unwrap();
        fn strings(v: &Value, out: &mut Vec<String>) {
            match v {
                Value::String(s) if s.starts_with("{\"format\":\"virtual-life-bevy-save\"") => {
                    out.push(s.clone())
                }
                Value::Array(a) => {
                    for v in a {
                        strings(v, out)
                    }
                }
                Value::Object(o) => {
                    for v in o.values() {
                        strings(v, out)
                    }
                }
                _ => {}
            }
        }
        let mut records = vec![];
        strings(&f, &mut records);
        assert!(!records.is_empty());
        for record in records {
            let parsed = s.validate_legacy_save(&record);
            assert!(parsed.is_ok(), "{name}: {parsed:?}");
            let before = s.save();
            let mut bad: Value = serde_json::from_str(&record).unwrap();
            bad["state"]["turn"] = json!(12345);
            assert!(!s.restore_legacy_save(&bad.to_string()).ok);
            assert_eq!(s.save(), before);
            bad["contentHash"] = json!("e29c223560cbafc1");
            assert!(s.validate_legacy_save(&bad.to_string()).is_err());
            assert!(s.restore_legacy_save(&record).ok);
        }
    }
}

#[test]
fn legacy_blocked_event_is_preserved_without_guessing_a_branch() {
    let mut source = started();
    let unmodified = LegacyProgram::from_json(&content()["events"].to_string()).unwrap();
    let mut vm = LegacyVm::new(26288);
    let error = vm
        .advance(&unmodified, &mut || source.state.rng.next_rand())
        .unwrap_err();
    assert_eq!(vm.program_counter, 0);
    source.state.vm = Some(vm);
    source.state.turn_in_progress = true;
    source.block("event_decode", error, Value::Null);
    source
        .state
        .blockers
        .push("unresolved_custom_blocker".into());
    let old = source.save();
    let mut target = started();
    assert!(target.restore_legacy_save(&old).ok);
    assert_eq!(target.state.phase, "blocked");
    assert_eq!(target.state.pending, source.state.pending);
    assert_eq!(target.state.vm, source.state.vm);
    assert_eq!(target.state.rng, source.state.rng);
    assert_eq!(target.state.blockers, source.state.blockers);
    assert!(!target.can_native_save());
    assert!(target.export_native_save().is_err());
    assert_eq!(source.save(), old);
}
#[test]
fn legacy_active_type_two_fortune_replays_answers_with_repaired_tables() {
    let mut source = started();
    let mut record: FortuneRecord = serde_json::from_value(
        source.questionnaires.as_ref().unwrap()["fortune"]["records"][38].clone(),
    )
    .unwrap();
    record.raw_scores.clear();
    for question in &mut record.questions {
        question.scores = vec![0; question.options.len()];
    }
    record.runtime_compatible = true;
    let mut game = FortuneGame::new(record).unwrap();
    while game.phase == FortunePhase::Question {
        game.answer(0).unwrap();
    }
    source.state.phase = "event".into();
    source.state.pending = Some(json!({"kind":"fortune"}));
    source.state.host_activity = Some(HostActivity::Fortune { game: game.clone() });
    let old = source.save();
    let mut target = started();
    assert!(target.restore_legacy_save(&old).ok);
    let Some(HostActivity::Fortune { game: actual }) = &target.state.host_activity else {
        panic!("missing migrated questionnaire")
    };
    let mut expected = FortuneGame::new(
        serde_json::from_value(
            source.questionnaires.as_ref().unwrap()["fortune"]["records"][38].clone(),
        )
        .unwrap(),
    )
    .unwrap();
    for &answer in &game.answers {
        expected.answer(answer).unwrap();
    }
    assert_eq!(actual, &expected);
    assert_eq!(target.state.rng, source.state.rng);
    assert_eq!(source.save(), old);
}

#[test]
fn native_save_matches_original_x86_save_load_vectors() {
    let vectors: Value =
        serde_json::from_str(include_str!("../../../../fixtures/original-save.json")).unwrap();
    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }
    for case in vectors["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let bytes = unhex(case["bytesHex"].as_str().unwrap());
        let mut session = started();
        session.state.rng = ReplayRng::new(case["rngBefore"].as_u64().unwrap());
        let preview = session
            .validate_native_save(&bytes)
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let response = session.restore_native_save(&bytes);
        assert!(response.ok, "{name}: {:?}", response.error);
        let after = &case["afterLoad"];
        assert_eq!(
            session.state.rng.state as u64,
            case["rngAfter"].as_u64().unwrap(),
            "{name} RNG state"
        );
        assert_eq!(
            session.state.rng.draws,
            after["rngDraws"].as_u64().unwrap(),
            "{name} RNG draws"
        );
        assert_eq!(
            json!(session.state.map_decorations.as_ref().unwrap().delays_ms),
            after["mapLoads"][0]["delaysMs"],
            "{name} decoration clocks"
        );
        assert_eq!(
            &session.state.legacy_player.as_ref().unwrap().bytes()[..124],
            unhex(after["playerHex"].as_str().unwrap()),
            "{name} player globals"
        );
        assert_eq!(
            &session.state.legacy_player.as_ref().unwrap().bytes()[0x90..],
            unhex(after["skillsHex"].as_str().unwrap()),
            "{name} skills"
        );
        assert_eq!(
            json!(session.ending_history()),
            after["lifeHistory"],
            "{name} life history"
        );
        assert_eq!(
            session.state.map_id.as_deref(),
            case["input"]["position"]["mapId"].as_str(),
            "{name} map"
        );
        assert_eq!(
            session.state.map_facing.map(u64::from),
            after["facing"].as_u64(),
            "{name} facing"
        );
        assert_eq!(json!(preview.camera), after["camera"], "{name} camera");
        assert!(
            session
                .state
                .battle_persistent
                .as_ref()
                .unwrap()
                .cards
                .is_empty()
        );
        let exported = session
            .export_native_save_with_camera(preview.camera)
            .unwrap_or_else(|e| panic!("{name} export: {e:?}"));
        let differences = bytes
            .iter()
            .zip(&exported)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .take(30)
            .map(|(i, (a, b))| format!("{i:x}:{a:x}->{b:x}"))
            .collect::<Vec<_>>();
        assert!(
            differences.is_empty(),
            "{name} full 7980-byte native roundtrip: {differences:?}"
        );
    }
}
#[test]
fn native_name_padding_and_spaces_are_lossless_and_bad_gbk_is_atomic() {
    let mut s = started();
    let mut bytes = s.export_native_save().unwrap();
    bytes[0x54..0x60].copy_from_slice(b"A\0long-name!");
    assert!(s.restore_native_save(&bytes).ok);
    assert_eq!(
        &s.export_native_save().unwrap()[0x54..0x60],
        &bytes[0x54..0x60]
    );
    s.state.player.as_mut().unwrap().name = "   ".into();
    let spaces = s.export_native_save().unwrap();
    assert_eq!(s.validate_native_save(&spaces).unwrap().name, "   ");
    let before = s.save();
    let mut bad = spaces.clone();
    bad[0x54..0x60].fill(0);
    bad[0x54] = 0x81;
    bad[0x55] = 0x30;
    assert!(!s.restore_native_save(&bad).ok);
    assert_eq!(s.save(), before);
    bad[0x54..0x60].fill(b'A');
    assert!(!s.restore_native_save(&bad).ok);
    assert_eq!(s.save(), before);
    bad[0x54..0x60].copy_from_slice(b"ABCDEFGHIJK\0");
    assert_eq!(s.validate_native_save(&bad).unwrap().name, "ABCDEFGHIJK");
    for name in ["ABCDEFGHIJKL", "😀"] {
        s.state.player.as_mut().unwrap().name = name.into();
        assert!(s.export_native_save().is_err());
    }
}
