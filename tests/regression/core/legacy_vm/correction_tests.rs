use super::*;
#[test]
fn repaired_nodes_restore_dialogue_and_complete_the_government_branch() {
    let source = include_str!("../../../../framework/data/catalog/events.json");
    let original = LegacyProgram::from_json(source).unwrap();
    let corrected = LegacyProgram::from_json(source).unwrap().with_corrections();
    for (before, after) in crate::corrections::EVENT_NODE_CORRECTIONS {
        assert_eq!(original.node_words(i32::from(before[0])), Some(before));
        assert_eq!(corrected.node_words(i32::from(before[0])), Some(after));
    }
    for (node, dialogue) in [(21897, 5504), (22327, 5053), (26343, 8231), (26289, 8217)] {
        let mut vm = LegacyVm::new(node);
        let batch = vm
            .advance(&corrected, &mut || panic!("no random operation"))
            .unwrap();
        assert!(batch.effects.iter().any(
            |effect| matches!(effect,VmEffect::Dialogue{dialogue_id,..} if *dialogue_id==dialogue)
        ));
    }
    let mut vm = LegacyVm::new(26272);
    vm.advance(&corrected, &mut || 0).unwrap();
    vm.resume(VmInput::Choose { index: 1 }).unwrap();
    let mut dialogues = vec![];
    let mut results = vec![];
    for _ in 0..16 {
        let batch = vm
            .advance(&corrected, &mut || panic!("no random operation"))
            .unwrap();
        for effect in batch.effects {
            match effect {
                VmEffect::Dialogue { dialogue_id, .. } => dialogues.push(dialogue_id),
                VmEffect::ApplyResult { result } => results.push(result),
                _ => {}
            }
        }
        if batch.finished {
            break;
        }
        vm.resume(VmInput::Continue).unwrap();
    }
    assert!(vm.finished);
    assert_eq!(dialogues, vec![8215, 8216, 8217, 11250]);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].result_id, 1417);
    assert!(
        results[0]
            .changes
            .iter()
            .any(|change| change.address == 0x4b6490 && change.delta == -100)
    );
}
