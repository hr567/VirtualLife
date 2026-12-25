use super::*;
use serde_json::json;

fn program(nodes: Vec<[u16; 6]>) -> LegacyProgram {
    let words = nodes
        .into_iter()
        .map(|words| json!({"words":words}))
        .collect::<Vec<_>>();
    LegacyProgram::from_json(&json!({"program":{"nodes":words},"dialogues":{"records":[{"id":1,"text":"／０／你好"},{"id":2,"text":"选择甲"},{"id":3,"text":"选择乙"}]},"backgrounds":{"records":[{"id":9,"text":"bg222.bmp"}]},"abc":{"records":[{"words":[120,10,11,65535,65535]}]}}).to_string()).unwrap()
}

#[test]
fn original_first_duplicate_node_wins_and_dialogue_waits() {
    let p = program(vec![
        [1, 11, 2, 0, 0, 0],
        [2, 4, 3, 1, 1001, 0],
        [2, 0, 0, 0, 0, 0],
        [3, 12, 0, 0, 0, 0],
    ]);
    assert_eq!(p.duplicate_node_count, 1);
    let mut vm = LegacyVm::new(1);
    let batch = vm
        .advance(&p, &mut || panic!("no randomness expected"))
        .unwrap();
    assert!(
        matches!(&batch.effects[0],VmEffect::Dialogue{content,..} if content.speaker==Some(DialogueSpeaker::Player)&&content.text=="你好")
    );
    assert!(!batch.finished);
    vm.resume(VmInput::Continue).unwrap();
    assert!(vm.advance(&p, &mut || 0).unwrap().finished);
}

#[test]
fn original_missing_dialogue_waits_with_empty_text_and_retains_the_next_node() {
    let p = LegacyProgram::from_json(include_str!(
        "../../../../framework/data/catalog/events.json"
    ))
    .unwrap();
    for (node, dialogue, next) in [
        (4676, 13312, 4677),
        (4704, 13321, 4705),
        (5011, 13617, 5012),
        (11291, 10058, 21033),
        (11646, 3278, 23034),
        (12381, 10073, 10893),
        (13599, 1566, 13600),
        (15564, 93, 15566),
        (22917, 13200, 22918),
        (31815, 3343, 31816),
        (31828, 3343, 31829),
    ] {
        assert!(p.dialogue(dialogue).is_none());
        let mut vm = LegacyVm::new(node);
        let batch = vm
            .advance(&p, &mut || panic!("dialogue consumed RNG"))
            .unwrap();
        assert!(
            matches!(batch.effects.as_slice(), [VmEffect::Dialogue { dialogue_id, content, .. }]
            if *dialogue_id == dialogue && content.text.is_empty() && content.speaker.is_none())
        );
        assert_eq!(vm.pending, Some(VmPending::Dialogue { next_node: next }));
        vm.resume(VmInput::Continue).unwrap();
        assert_eq!(vm.program_counter, next);
    }
}

#[test]
fn original_missing_results_apply_the_final_physical_record() {
    let p = LegacyProgram::from_json(include_str!(
        "../../../../framework/data/catalog/events.json"
    ))
    .unwrap();
    let tail = p.result_delta(6002).unwrap();
    assert_eq!(
        tail.changes
            .iter()
            .map(|change| (change.name.as_str(), change.delta))
            .collect::<Vec<_>>(),
        [("charm", -100), ("morality", -70)]
    );
    for (node, missing) in [(21390, 1063), (25903, 1368), (16344, 2176)] {
        assert!(!p.results.contains_key(&missing));
        let batch = LegacyVm::new(node)
            .advance(&p, &mut || panic!("result consumed RNG"))
            .unwrap();
        assert!(matches!(&batch.effects[0], VmEffect::ApplyResult { result } if *result == tail));
        assert!(batch.finished);
    }

    let mut first = vec![0; 59];
    first[0] = 1;
    let mut higher = first.clone();
    higher[0] = 9;
    let mut last = first.clone();
    last[10] = 8;
    let p = LegacyProgram::from_json(
        &json!({"program":{},"results":{"records":[
            {"words":first},{"words":higher},{"words":last}
        ]}})
        .to_string(),
    )
    .unwrap();
    assert_eq!(p.result_delta(1).unwrap().original_words[10], 0);
    assert_eq!(p.result_delta(2).unwrap().original_words, last);
}

#[test]
fn original_opcode_zero_loops_are_reported_without_repairing_the_catalog() {
    let p = LegacyProgram::from_json(include_str!(
        "../../../../framework/data/catalog/events.json"
    ))
    .unwrap();
    let observed: serde_json::Value = serde_json::from_str(include_str!(
        "../../../fixtures/original-dispatch-boundaries.json"
    ))
    .unwrap();
    for case in observed["cases"].as_array().unwrap() {
        let entry = case["entry"].as_i64().unwrap() as i32;
        let loop_node = case["loopNode"].as_i64().unwrap() as i32;
        let mut vm = LegacyVm::new(entry);
        let error = loop {
            match vm.advance(&p, &mut || {
                panic!("opcode-zero path must not consume randomness")
            }) {
                Err(error) => break error,
                Ok(batch) => {
                    assert!(matches!(batch.pending, Some(VmPending::Dialogue { .. })));
                    vm.resume(VmInput::Continue).unwrap();
                }
            }
        };
        assert_eq!(vm.program_counter, loop_node);
        assert_eq!(p.node_words(loop_node).unwrap()[1], 0);
        assert_eq!(
            vm.instructions_executed,
            case["loads"].as_array().unwrap().len() as u64 - 7
        );
        assert!(error.contains(&format!("节点 {loop_node} 的操作码 0")));
        assert!(!vm.finished);
    }
    // ABC2026's second answer reaches the malformed original record;
    // its apparent intended next node 26289 is stored in argument 1.
    let mut vm = LegacyVm::new(26272);
    vm.advance(&p, &mut || 0).unwrap();
    vm.resume(VmInput::Choose { index: 1 }).unwrap();
    assert_eq!(vm.program_counter, 26283);
    assert_eq!(p.node_words(26288).unwrap(), [26288, 3, 0, 26289, 1, 607]);
}

#[test]
fn selection_jumps_to_option_next_and_preserves_original_group120_side_effect() {
    let p = program(vec![
        [1, 7, 0, 0, 0, 120],
        [10, 4, 20, 2, 0, 0],
        [11, 4, 21, 3, 0, 0],
        [20, 12, 0, 0, 0, 0],
        [21, 12, 0, 0, 0, 0],
    ]);
    let mut vm = LegacyVm::new(1);
    let batch = vm.advance(&p, &mut || 0).unwrap();
    assert!(
        matches!(&batch.pending,Some(VmPending::Choice{options,..}) if options.len()==2&&options[1].next_node==21)
    );
    assert!(vm.resume(VmInput::Choose { index: 2 }).is_err());
    vm.resume(VmInput::Choose { index: 1 }).unwrap();
    let batch = vm.advance(&p, &mut || 0).unwrap();
    assert!(batch.effects.contains(&VmEffect::SetValue {
        address: 0x004b64c6,
        value: 0
    }));
    assert!(batch.finished);
}

#[test]
fn inclusive_random_branch_consumes_one_draw_except_singleton_ranges() {
    let p = program(vec![
        [1, 14, 0, 10, 12, 0],
        [10, 12, 0, 0, 0, 0],
        [11, 12, 0, 0, 0, 0],
        [12, 12, 0, 0, 0, 0],
    ]);
    let mut vm = LegacyVm::new(1);
    let mut calls = 0;
    vm.advance(&p, &mut || {
        calls += 1;
        5
    })
    .unwrap();
    assert_eq!(vm.program_counter, 12);
    assert_eq!(calls, 1);
    let p = program(vec![[1, 14, 0, 10, 10, 0], [10, 12, 0, 0, 0, 0]]);
    LegacyVm::new(1)
        .advance(&p, &mut || panic!("singleton must not advance RNG"))
        .unwrap();
}

#[test]
fn native_gameplay_waits_for_an_explicit_host_result() {
    let p = program(vec![[1, 24, 2, 0, 0, 0], [2, 12, 0, 0, 0, 0]]);
    let mut vm = LegacyVm::new(1);
    assert!(!vm.advance(&p, &mut || 0).unwrap().finished);
    assert!(
        vm.resume(VmInput::HostReturned { next_node: None })
            .is_err()
    );
    vm.resume(VmInput::HostReturned { next_node: Some(2) })
        .unwrap();
    assert!(vm.advance(&p, &mut || 0).unwrap().finished);
}

#[test]
fn relationship_story_queue_roundtrips_and_advances_only_after_result_nodes() {
    let p = program(vec![
        [1, 24, 2, 0, 0, 0],
        [2, 12, 0, 0, 0, 0],
        [10, 4, 11, 1, 0, 0],
        [11, 12, 0, 0, 0, 0],
        [20, 4, 21, 2, 0, 0],
        [21, 12, 0, 0, 0, 0],
        [30, 4, 31, 3, 0, 0],
        [31, 12, 0, 0, 0, 0],
    ]);
    let mut vm = LegacyVm::new(1);
    vm.advance(&p, &mut || 0).unwrap();
    vm.resume_relationship(vec![10, 20, 30], 1).unwrap();
    for expected in 1..=3 {
        let batch = vm.advance(&p, &mut || 0).unwrap();
        assert!(!batch.finished);
        assert!(batch.effects.iter().any(
            |effect| matches!(effect,VmEffect::Dialogue {dialogue_id,..} if *dialogue_id==expected)
        ));
        vm = serde_json::from_str(&serde_json::to_string(&vm).unwrap()).unwrap();
        vm.resume(VmInput::Continue).unwrap();
    }
    let batch = vm.advance(&p, &mut || 0).unwrap();
    assert!(batch.finished);
    assert_eq!(
        batch
            .effects
            .iter()
            .filter(|effect| matches!(effect, VmEffect::Finished))
            .count(),
        1
    );
}

#[test]
fn relationship_cancel_uses_original_next_and_nested_dates_keep_remaining_stories() {
    let p = program(vec![
        [1, 24, 2, 0, 0, 0],
        [2, 12, 0, 0, 0, 0],
        [10, 24, 11, 0, 0, 0],
        [11, 12, 0, 0, 0, 0],
        [20, 4, 21, 2, 0, 0],
        [21, 12, 0, 0, 0, 0],
        [30, 4, 31, 3, 0, 0],
        [31, 12, 0, 0, 0, 0],
    ]);
    let mut vm = LegacyVm::new(1);
    vm.advance(&p, &mut || 0).unwrap();
    vm.resume_relationship(vec![], 0).unwrap();
    assert!(vm.advance(&p, &mut || 0).unwrap().finished);
    let mut vm = LegacyVm::new(1);
    vm.advance(&p, &mut || 0).unwrap();
    vm.resume_relationship(vec![10, 20], 1).unwrap();
    vm.advance(&p, &mut || 0).unwrap();
    vm.resume_relationship(vec![30], 2).unwrap();
    vm.advance(&p, &mut || 0).unwrap();
    vm.resume(VmInput::Continue).unwrap();
    let batch = vm.advance(&p, &mut || 0).unwrap();
    assert!(
        batch
            .effects
            .iter()
            .any(|effect| matches!(effect, VmEffect::Dialogue { dialogue_id: 2, .. }))
    );
    assert!(!batch.finished);
}

#[test]
fn result_sentinels_stat_scaling_and_store_then_clamp_match_executable() {
    let mut words = vec![0xf000; 59];
    words[0] = 1;
    words[8] = 0xffff;
    words[32] = 0xffff;
    words[15] = 0;
    assert!(ResultDelta::from_words(1, &words).changes.is_empty());
    words[9] = 5;
    words[10] = (-3_i16) as u16;
    words[7] = 1000;
    words[8] = 0;
    words[31] = 2;
    words[32] = 0;
    words[15] = 21;
    let result = ResultDelta::from_words(1, &words);
    assert_eq!(result.unlock_career, Some(24));
    assert_eq!(
        result
            .changes
            .iter()
            .find(|d| d.address == 0x004b6492)
            .unwrap()
            .delta,
        50
    );
    assert_eq!(
        result
            .changes
            .iter()
            .find(|d| d.address == 0x004b6494)
            .unwrap()
            .apply(20),
        0
    );
    assert_eq!(
        VariableDelta {
            address: 0,
            name: String::new(),
            delta: 50,
            wrapping_bits: 16,
            minimum: 0,
            maximum: 9999
        }
        .apply(32760),
        0
    );
}

#[test]
fn real_catalog_first_event_runs_to_original_dialogue_and_roundtrips_pending_state() {
    let data = include_str!("../../../../framework/data/catalog/events.json");
    let p = LegacyProgram::from_json(data).unwrap();
    assert_eq!(p.source_node_count, 13913);
    assert_eq!(p.duplicate_node_count, 44);
    let mut vm = LegacyVm::new(31);
    let batch = vm.advance(&p, &mut || 0).unwrap();
    assert!(batch.effects.iter().any(|effect| matches!(
        effect,
        VmEffect::Background {
            background_id: 9,
            ..
        }
    )));
    assert!(matches!(batch.pending, Some(VmPending::Dialogue { .. })));
    let restored: LegacyVm = serde_json::from_str(&serde_json::to_string(&vm).unwrap()).unwrap();
    assert_eq!(restored, vm);
}

#[test]
fn condition_captures_target_and_succeeds_on_the_deadline_turn() {
    let mut words = vec![0u16; 29];
    words[2] = 30;
    words[3] = 50;
    words[23] = 2;
    let setup = ConditionSetup::from_words(1, &words);
    assert_eq!(
        setup.stat_target,
        Some(ConditionTarget {
            base_address: 0x4b6492,
            delta: 30
        })
    );
    let mut memory = BTreeMap::from([(0x4b64aa, 10), (0x4b6492, 100)]);
    let condition =
        ActiveCondition::from_setup(&setup, &|address| memory.get(&address).copied()).unwrap();
    assert_eq!(condition.deadline, 13);
    assert_eq!(condition.stat_threshold, Some(130));
    assert_eq!(
        condition
            .evaluate(&|address| memory.get(&address).copied())
            .unwrap(),
        ConditionOutcome::Waiting
    );
    memory.insert(0x4b64aa, 12);
    assert_eq!(
        condition
            .evaluate(&|address| memory.get(&address).copied())
            .unwrap(),
        ConditionOutcome::Failed
    );
    memory.insert(0x4b6492, 130);
    assert_eq!(
        condition
            .evaluate(&|address| memory.get(&address).copied())
            .unwrap(),
        ConditionOutcome::Succeeded
    );
}

#[test]
fn money_condition_preserves_original_signed_int16_comparison() {
    let mut words = vec![0u16; 29];
    words[5] = 100;
    words[23] = 3;
    let setup = ConditionSetup::from_words(1, &words);
    let memory = BTreeMap::from([(0x4b64aa, 10), (0x4b648a, 40_000)]);
    let condition =
        ActiveCondition::from_setup(&setup, &|address| memory.get(&address).copied()).unwrap();
    assert_eq!(condition.stat_threshold, Some(40_100));
    let updated = BTreeMap::from([(0x4b64aa, 13), (0x4b648a, 40_100)]);
    assert_eq!(
        condition
            .evaluate(&|address| updated.get(&address).copied())
            .unwrap(),
        ConditionOutcome::Failed
    );
}

#[test]
fn mission_condition_reads_progress_and_uses_kind_specific_target() {
    let mut words = vec![0u16; 29];
    words[24] = 11;
    words[25] = 6;
    words[23] = 3;
    let setup = ConditionSetup::from_words(1, &words);
    assert_eq!(
        setup.mission,
        Some(MissionSetup {
            kind: 11,
            target: 6,
            progress: 0
        })
    );
    let memory = BTreeMap::from([(0x4b64aa, 10), (0x4b64d0, 0)]);
    let condition =
        ActiveCondition::from_setup(&setup, &|address| memory.get(&address).copied()).unwrap();
    assert_eq!(
        condition
            .evaluate(&|address| memory.get(&address).copied())
            .unwrap(),
        ConditionOutcome::Waiting
    );
    assert_eq!(
        condition
            .evaluate(&|address| if address == 0x4b64d0 {
                Some(1)
            } else {
                memory.get(&address).copied()
            })
            .unwrap(),
        ConditionOutcome::Succeeded
    );
}

fn event_memory() -> BTreeMap<u32, i32> {
    BTreeMap::from([
        (0x4b64a2, -1),
        (0x4b64c2, 0),
        (0x4b64ca, 1500),
        (0x4b64c6, 0),
        (0x4b649e, 2),
        (0x4b6498, 0),
        (0x4b64a6, 0),
        (0x4b648a, 10_000),
    ])
}

#[test]
fn ordinary_event_intro_and_rejection_preserve_story_writes() {
    let mut memory = event_memory();
    let event = select_ordinary_event(
        &|address| memory.get(&address).copied(),
        &|_| panic!("no table needed"),
        &mut || panic!("intro must not draw"),
    )
    .unwrap();
    assert_eq!(event.next_node, 1500);
    assert_eq!(
        event.writes,
        vec![MemoryWrite {
            address: 0x4b64ca,
            value: 1501
        }]
    );
    memory.insert(0x4b64ca, 1502);
    let mut draws = 0;
    let event = select_ordinary_event(
        &|address| memory.get(&address).copied(),
        &|_| panic!("no table needed"),
        &mut || {
            draws += 1;
            9
        },
    )
    .unwrap();
    assert_eq!(draws, 1);
    assert_eq!(event.next_node, 1507);
    assert_eq!(
        event.writes,
        vec![MemoryWrite {
            address: 0x4b64ca,
            value: 1508
        }]
    );
    memory.insert(0x4b64ca, 1511);
    let event = select_ordinary_event(
        &|address| memory.get(&address).copied(),
        &|_| None,
        &mut || 9,
    )
    .unwrap();
    assert_eq!(event.next_node, 1511);
    assert!(event.writes.contains(&MemoryWrite {
        address: 0x4b64c2,
        value: 1
    }));
}

#[test]
fn ordinary_event_random_paths_preserve_draw_count_and_exact_table_addresses() {
    let mut memory = event_memory();
    memory.insert(0x4b64c2, 1);
    let mut random = [0, 0, 26].into_iter();
    let event = select_ordinary_event(
        &|address| memory.get(&address).copied(),
        &|_| panic!("common pool needs no table"),
        &mut || random.next().unwrap(),
    )
    .unwrap();
    assert_eq!(event.next_node, 0x5e3f);
    assert_eq!(random.next(), None);
    let table = BTreeMap::from([
        (0x473904, 50_i16),
        (0x473906, 52),
        (0x4775a0, 80),
        (0x4775a2, 80),
    ]);
    let mut random = [0, 9, 1].into_iter();
    let event = select_ordinary_event(
        &|address| memory.get(&address).copied(),
        &|address| table.get(&address).copied(),
        &mut || random.next().unwrap(),
    )
    .unwrap();
    assert_eq!(event.next_node, 51);
    assert_eq!(random.next(), None);
    let mut random = [9].into_iter();
    let event = select_ordinary_event(
        &|address| memory.get(&address).copied(),
        &|address| table.get(&address).copied(),
        &mut || random.next().unwrap(),
    )
    .unwrap();
    assert_eq!(event.next_node, 80);
    assert_eq!(random.next(), None);
}

#[test]
fn career24_still_draws_before_forcing_the_career_event_table() {
    let mut memory = event_memory();
    memory.insert(0x4b64a2, 24);
    memory.insert(0x4b64a6, 1);
    let table = BTreeMap::from([(0x477780, 900_i16), (0x477782, 901)]);
    let mut random = [0, 1].into_iter();
    let event = select_ordinary_event(
        &|address| memory.get(&address).copied(),
        &|address| table.get(&address).copied(),
        &mut || random.next().unwrap(),
    )
    .unwrap();
    assert_eq!(event.next_node, 901);
    assert_eq!(random.next(), None);
}

#[test]
fn unaffordable_story1510_reenters_the_random_pool_without_advancing_story() {
    let mut memory = event_memory();
    memory.insert(0x4b64ca, 1510);
    memory.insert(0x4b648a, 500_000);
    let mut random = [9, 0, 0, 3].into_iter();
    let event = select_ordinary_event(
        &|address| memory.get(&address).copied(),
        &|_| None,
        &mut || random.next().unwrap(),
    )
    .unwrap();
    assert_eq!(event.next_node, 0x5e28);
    assert!(event.writes.is_empty());
    assert_eq!(random.next(), None);
    memory.insert(0x4b648a, 500_001);
    let mut random = [9].into_iter();
    let event = select_ordinary_event(
        &|address| memory.get(&address).copied(),
        &|_| None,
        &mut || random.next().unwrap(),
    )
    .unwrap();
    assert_eq!(event.next_node, 1510);
    assert_eq!(random.next(), None);
}

#[test]
fn skill_trigger_filters_levels_and_preserves_student_only_bonus() {
    let catalog: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    let skills: Vec<SkillDefinition> = serde_json::from_value(catalog["skills"].clone()).unwrap();
    assert_eq!(skills.len(), 26);
    let player = crate::character::LegacyPlayer::initialize();
    let read = |address| {
        if address == 0x4b648a {
            player.i32(address).ok()
        } else {
            player.i16(address).ok().map(i32::from)
        }
    };
    let mut levels = [0; 26];
    levels[2] = 2;
    levels[3] = 1;
    let effects = skill_effects(1, &skills, &levels, &read).unwrap();
    assert_eq!(
        effects
            .activations
            .iter()
            .map(|a| a.skill_id)
            .collect::<Vec<_>>(),
        [2, 3]
    );
    assert!(effects.writes.contains(&MemoryWrite {
        address: 0x4b648a,
        value: 12_000
    }));
    assert!(effects.writes.contains(&MemoryWrite {
        address: 0x4b648e,
        value: 160
    }));
    assert!(
        skill_effects(2, &skills, &levels, &read)
            .unwrap()
            .activations
            .is_empty()
    );
    levels = [0; 26];
    levels[25] = 3;
    let student_skill = &skills[25];
    let student = skill_effects(0, &skills, &levels, &read).unwrap();
    assert_eq!(student.activations[0].name, "学生");
    assert_eq!(student.activations[0].amount, 2000);
    assert_eq!(
        skill_effects(student_skill.trigger as i16, &skills, &levels, &read)
            .unwrap()
            .activations
            .len(),
        1
    );
    assert!(
        skill_effects(
            student_skill.trigger as i16,
            &skills,
            &levels,
            &|a| if a == 0x4b64a2 { Some(4) } else { read(a) }
        )
        .unwrap()
        .activations
        .is_empty()
    );
}

#[test]
fn skill_percentage_and_store_then_clamp_match_original_short_fields() {
    let mut player = crate::character::LegacyPlayer::initialize();
    player.set_i16(0x4b6486, 79).unwrap();
    let read = |address| {
        if address == 0x4b648a {
            player.i32(address).ok()
        } else {
            player.i16(address).ok().map(i32::from)
        }
    };
    let skills = vec![SkillDefinition {
        id: 0,
        trigger: 4,
        attribute: 0,
        level_values: [10, 20, 40, 0],
        name: "fixture".into(),
    }];
    let mut levels = [0; 26];
    levels[0] = 1;
    assert_eq!(
        skill_effects(4, &skills, &levels, &read).unwrap().writes,
        vec![MemoryWrite {
            address: 0x4b6486,
            value: 86
        }]
    );
    let skills = vec![SkillDefinition {
        id: 0,
        trigger: 1,
        attribute: 3,
        level_values: [100, 0, 0, 0],
        name: "fixture".into(),
    }];
    assert_eq!(
        skill_effects(1, &skills, &levels, &|a| if a == 0x4b6492 {
            Some(32760)
        } else {
            read(a)
        })
        .unwrap()
        .writes,
        vec![MemoryWrite {
            address: 0x4b6492,
            value: 0
        }]
    );
}

fn empty_result() -> Vec<u16> {
    let mut words = vec![0xf000; 59];
    words[8] = 0xffff;
    words[32] = 0xffff;
    words[15] = 0;
    words
}

#[test]
fn mission_positive_multiplier_does_not_scale_penalties_or_unlock_careers() {
    let player = crate::character::LegacyPlayer::initialize();
    let read = |address| {
        if address == 0x4b648a {
            player.i32(address).ok()
        } else {
            player.i16(address).ok().map(i32::from)
        }
    };
    let mut words = empty_result();
    words[7] = 100;
    words[8] = 0;
    words[9] = 5;
    words[10] = (-2_i16) as u16;
    let effects = MissionResultEffects::from_words(1, &words, 3, &read).unwrap();
    assert!(effects.amplified_positive_reward);
    assert!(!effects.lost_level);
    assert!(effects.writes.contains(&MemoryWrite {
        address: 0x4b648a,
        value: 10_300
    }));
    assert!(effects.writes.contains(&MemoryWrite {
        address: 0x4b6492,
        value: 250
    }));
    assert!(effects.writes.contains(&MemoryWrite {
        address: 0x4b6494,
        value: 80
    }));
}

#[test]
fn mission_level_penalty_reduces_max_hp_and_clamps_current_hp() {
    let mut player = crate::character::LegacyPlayer::initialize();
    player.set_i16(0x4b64a4, 3).unwrap();
    player.set_i16(0x4b6488, 450).unwrap();
    let read = |address| {
        if address == 0x4b648a {
            player.i32(address).ok()
        } else {
            player.i16(address).ok().map(i32::from)
        }
    };
    let mut words = empty_result();
    words[5] = 0;
    let effects = MissionResultEffects::from_words(1, &words, 1, &read).unwrap();
    assert!(effects.lost_level);
    for (address, value) in [
        (0x4b64a4, 2),
        (0x4b6484, 82),
        (0x4b6486, 82),
        (0x4b6488, 250),
    ] {
        assert!(effects.writes.contains(&MemoryWrite { address, value }));
    }
}

#[test]
fn mission_inventory_awards_use_original_mapping_and_capacity() {
    let player = crate::character::LegacyPlayer::initialize();
    let read = |address| {
        if address == 0x4b648a {
            player.i32(address).ok()
        } else if (0x4b9ef8..0x4b9f4a).contains(&address) {
            Some(if address == 0x4b9efa { 7 } else { 0 })
        } else {
            player.i16(address).ok().map(i32::from)
        }
    };
    let mut words = empty_result();
    words[14] = 3;
    words[15] = 2;
    let effects = MissionResultEffects::from_words(1, &words, 2, &read).unwrap();
    assert_eq!(effects.item_id, Some(9));
    assert_eq!(effects.item_quantity, 1);
    assert!(effects.writes.contains(&MemoryWrite {
        address: 0x4b9f0a,
        value: 1
    }));
    words[15] = 1;
    let effects = MissionResultEffects::from_words(1, &words, 2, &read).unwrap();
    assert_eq!(effects.item_id, Some(999));
    assert_eq!(effects.item_quantity, 3);
    assert!(effects.writes.contains(&MemoryWrite {
        address: 0x4b64e2,
        value: 3
    }));
}

#[test]
fn mission_selection_preserves_stage_pools_adult_sequence_and_draws() {
    let mut memory = BTreeMap::from([(0x4b649e, 2), (0x4b64d4, 0), (0x4b64da, 0), (0x4b64d8, 39)]);
    let selected = select_mission(&|a| memory.get(&a).copied(), &mut || 13).unwrap();
    assert_eq!(selected.mission_index, Some(1));
    assert!(selected.writes.is_empty());
    memory.insert(0x4b649e, 6);
    let mut draws = [99].into_iter();
    let selected =
        select_mission(&|a| memory.get(&a).copied(), &mut || draws.next().unwrap()).unwrap();
    assert_eq!(selected.mission_index, Some(39));
    assert_eq!(
        selected.writes,
        vec![MemoryWrite {
            address: 0x4b64d8,
            value: 40
        }]
    );
    memory.insert(0x4b64d8, 48);
    let selected = select_mission(&|a| memory.get(&a).copied(), &mut || 99).unwrap();
    assert_eq!(selected.mission_index, Some(48));
    assert!(selected.writes.contains(&MemoryWrite {
        address: 0x4b64da,
        value: 1
    }));
    memory.insert(0x4b64da, 1);
    let mut draws = [99, 26].into_iter();
    let selected =
        select_mission(&|a| memory.get(&a).copied(), &mut || draws.next().unwrap()).unwrap();
    assert_eq!(selected.mission_index, Some(38));
    assert!(selected.writes.is_empty());
    assert_eq!(draws.next(), None);
    memory.insert(0x4b64d4, 51);
    let selected = select_mission(&|a| memory.get(&a).copied(), &mut || {
        panic!("completed missions do not draw")
    })
    .unwrap();
    assert_eq!(selected.mission_index, None);
    assert_eq!(
        selected.writes,
        vec![MemoryWrite {
            address: 0x4b64d4,
            value: 50
        }]
    );
}

fn fixture_memory(value: &serde_json::Value) -> BTreeMap<u32, i32> {
    value
        .as_object()
        .unwrap()
        .iter()
        .map(|(address, value)| {
            (
                u32::from_str_radix(address.trim_start_matches("0x"), 16).unwrap(),
                value.as_i64().unwrap() as i32,
            )
        })
        .collect()
}

#[test]
fn ordinary_event_selection_matches_80_original_x86_execution_cases() {
    let vectors: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-vm.json")).unwrap();
    let catalog: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    let mut table = BTreeMap::new();
    for segment in catalog["tableSegments"].as_array().unwrap() {
        let base = u32::from_str_radix(
            segment["baseAddress"]
                .as_str()
                .unwrap()
                .trim_start_matches("0x"),
            16,
        )
        .unwrap();
        for (index, value) in segment["values"].as_array().unwrap().iter().enumerate() {
            table.insert(base + index as u32 * 2, value.as_i64().unwrap() as i16);
        }
    }
    let cases = vectors["selectors"].as_array().unwrap();
    assert_eq!(cases.len(), 80);
    for case in cases {
        let mut memory = fixture_memory(&case["fields"]);
        let mut rng = crate::rng::ReplayRng::new(case["seed"].as_u64().unwrap());
        let result = select_ordinary_event(
            &|a| memory.get(&a).copied(),
            &|a| table.get(&a).copied(),
            &mut || rng.next_rand(),
        )
        .unwrap();
        assert_eq!(
            result.next_node,
            case["nextNode"].as_i64().unwrap() as i32,
            "{} seed {}",
            case["name"],
            case["seed"]
        );
        assert_eq!(
            rng.draws,
            case["rngDraws"].as_u64().unwrap(),
            "{} seed {}",
            case["name"],
            case["seed"]
        );
        assert_eq!(rng.state, case["rngState"].as_u64().unwrap() as u32);
        for write in result.writes {
            memory.insert(write.address, write.value);
        }
        for (address, value) in fixture_memory(&case["after"]) {
            assert_eq!(memory[&address], value);
        }
    }
}

#[test]
fn mission_results_match_original_x86_execution_including_inventory_and_overflows() {
    let vectors: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-vm.json")).unwrap();
    let cases = vectors["missionResults"].as_array().unwrap();
    assert_eq!(cases.len(), 7);
    for case in cases {
        let mut memory = fixture_memory(&case["fields"]);
        let words: Vec<u16> = serde_json::from_value(case["words"].clone()).unwrap();
        let result = MissionResultEffects::from_words(
            1,
            &words,
            case["multiplier"].as_i64().unwrap() as i32,
            &|a| memory.get(&a).copied(),
        )
        .unwrap();
        assert_eq!(
            result.amplified_positive_reward,
            case["amplified"].as_bool().unwrap(),
            "{}",
            case["name"]
        );
        assert_eq!(
            result.lost_level,
            case["lostLevel"].as_bool().unwrap(),
            "{}",
            case["name"]
        );
        for write in result.writes {
            memory.insert(write.address, write.value);
        }
        assert_eq!(memory, fixture_memory(&case["after"]), "{}", case["name"]);
    }
}
