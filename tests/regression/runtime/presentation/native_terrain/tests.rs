use super::*;
use std::collections::BTreeMap;

#[test]
fn all_86_native_cache_steps_preserve_construction_context_and_eviction_order() {
    let oracle: Value =
        serde_json::from_str(include_str!("../../../../fixtures/original-map-cache.json")).unwrap();
    let groups = std::iter::once(&oracle["synthetic"]).chain(a(&oracle, "/realMapCellSequences"));
    let mut count = 0;
    for group in groups {
        let mut cache = MapTerrainState::default();
        let mut contexts = BTreeMap::new();
        let mut serials = BTreeMap::new();
        for step in a(group, "/steps") {
            count += 1;
            let id = contexts.len();
            let index_map = *contexts.entry(s(step, "/context").to_owned()).or_insert(id);
            if s(step, "/kind") == "reset" {
                cache = MapTerrainState::default();
                serials.clear();
            } else {
                let cells = a(step, "/requested")
                    .iter()
                    .map(|cell| (n(cell, "/row"), n(cell, "/column")))
                    .collect::<Vec<_>>();
                let old = cache.clone();
                let protected = cache.request(&cells, index_map);
                for (index, expected) in a(step, "/slots").iter().enumerate() {
                    assert_eq!(
                        protected[index],
                        b(expected, "/protected"),
                        "{} slot {index}",
                        s(step, "/label")
                    );
                    if cache.slots[index] == old.slots[index]
                        && let Some(serial) = serials.get(&index)
                    {
                        assert_eq!(
                            expected["serial"], *serial,
                            "hit must keep the native surface"
                        );
                    }
                    serials.insert(index, expected["serial"].clone());
                }
            }
            for (index, expected) in a(step, "/slots").iter().enumerate() {
                match cache.slots[index] {
                    None => assert_eq!((n(expected, "/row"), n(expected, "/column")), (-1, -1)),
                    Some(slot) => {
                        assert_eq!(
                            (slot.row, slot.column),
                            (n(expected, "/row"), n(expected, "/column")),
                            "{} slot {index}",
                            s(step, "/label")
                        );
                        assert_eq!(
                            slot.index_map,
                            contexts[s(expected, "/constructionContext")],
                            "a palette-only change must not recreate a hit"
                        );
                    }
                }
            }
        }
    }
    assert_eq!(count, 86);
}
