//! Original 0045B0F0 terrain surfaces: protect every requested hit first,
//! replace the first unprotected slot on a miss, and retain all other slots.
//! Palette changes never reconstruct an already resident surface.
use super::*;
use std::{borrow::Cow, sync::OnceLock};

fn data() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../../assets/catalog/native-map-gdi.json"
        ))
        .unwrap()
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    Initial,
    NativeLoad,
    Ready,
}

fn character(snapshot: &Value) -> usize {
    ((if s(snapshot, "/player/sex") == "female" {
        31
    } else {
        0
    }) + n(snapshot, "/life/stage")
        + n(snapshot, "/life/profession").max(0))
    .clamp(0, 61) as usize
}

pub(super) fn map<'a>(c: &SceneContent<'a>, snapshot: &Value) -> Option<&'a Value> {
    a(c.maps, "/maps")
        .iter()
        .find(|map| map["id"] == snapshot["mapId"])
        .filter(|map| data()["maps"][s(map, "/id")].is_object())
}

fn load_serial(snapshot: &Value) -> i64 {
    snapshot
        .pointer("/mapDecorations/loadSerial")
        .and_then(Value::as_i64)
        .unwrap_or(-1)
}

fn matches(cache: &MapTerrainState, snapshot: &Value) -> bool {
    cache.map_id == s(snapshot, "/mapId") && cache.load_serial == load_serial(snapshot)
}

pub(super) fn construction_map(
    snapshot: &Value,
    phase: Phase,
    animation: &MapAnimationState,
) -> usize {
    let map_id = s(snapshot, "/mapId");
    if phase == Phase::Ready && map_id == "acient" {
        let mut indices = [155, 156, 157];
        if animation.map_id == map_id && animation.load_serial == load_serial(snapshot) {
            for cycle in &animation.cycles {
                for (index, source) in indices.iter_mut().enumerate() {
                    let entry = 155 + index as u8;
                    if (cycle.first..=cycle.last).contains(&entry) {
                        *source = cycle.mapping.get(entry as usize).copied().unwrap_or(entry);
                    }
                }
            }
        }
        if let Some(row) = a(data(), "/ancientCycles")
            .iter()
            .find(|row| row["sourceIndices"] == json!(indices))
        {
            return n(row, "/indexMap") as usize;
        }
    }
    let record = &data()["maps"][map_id];
    match phase {
        Phase::Initial => &record["initial"],
        Phase::NativeLoad => &record["nativeLoad"][character(snapshot)],
        Phase::Ready => &record["ready"][character(snapshot)],
    }
    .as_u64()
    .unwrap_or(0) as usize
}

fn cells(map: &Value, tiles: impl IntoIterator<Item = usize>) -> Vec<(i32, i32)> {
    let mut result = Vec::new();
    for tile in tiles {
        for cell in a(&map["chips"][tile], "/backgroundCells") {
            let point = (n(cell, "/row"), n(cell, "/column"));
            if point.0 >= 0 && point.1 >= 0 && !result.contains(&point) {
                result.push(point);
            }
        }
    }
    result
}

fn fresh(
    map: &Value,
    snapshot: &Value,
    phase: Phase,
    animation: &MapAnimationState,
) -> MapTerrainState {
    let mut cache = MapTerrainState {
        map_id: s(snapshot, "/mapId").into(),
        load_serial: load_serial(snapshot),
        ..Default::default()
    };
    let initial = a(map, "/chips").iter().position(|chip| {
        chip["row"] == map["start"]["row"] && chip["column"] == map["start"]["column"]
    });
    cache.request(
        &cells(map, initial),
        construction_map(snapshot, Phase::Initial, animation),
    );
    let current = snapshot["tileId"].as_u64().map(|tile| tile as usize);
    // Native restore always requests the saved position after installing the
    // actor, before the portrait/HUD. Stage and travel reentry requests use
    // the ready palette; a repeated initial-position request is all hits.
    if phase == Phase::NativeLoad || current != initial {
        cache.request(
            &cells(map, current),
            construction_map(snapshot, phase, animation),
        );
    }
    cache
}

pub(super) fn ensure(
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &mut PresentationState,
    phase: Phase,
) {
    if let Some(map) = map(c, snapshot)
        && !matches(&ui.runtime.terrain, snapshot)
    {
        ui.runtime.terrain = fresh(map, snapshot, phase, &ui.runtime.map);
    }
}

pub(super) fn display_phase(ui: &PresentationState) -> Phase {
    if ui
        .runtime
        .sequence
        .as_ref()
        .and_then(|sequence| sequence.cues.front())
        .is_some_and(|cue| cue.kind == "light-enter")
    {
        Phase::NativeLoad
    } else {
        Phase::Ready
    }
}

pub(super) fn surfaces<'a>(
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &'a PresentationState,
) -> Option<Cow<'a, MapTerrainState>> {
    let map = map(c, snapshot)?;
    Some(if matches(&ui.runtime.terrain, snapshot) {
        Cow::Borrowed(&ui.runtime.terrain)
    } else {
        // Pure scene composition is also used without a Bevy update by
        // callers and old captures. Production commits this same state in
        // prepare(), including frames frozen for resource loading.
        Cow::Owned(fresh(map, snapshot, display_phase(ui), &ui.runtime.map))
    })
}

pub(super) fn index_map(index: usize) -> Vec<[u8; 2]> {
    a(&data()["indexMaps"][index], "")
        .iter()
        .map(|pair| [n(pair, "/0") as u8, n(pair, "/1") as u8])
        .collect()
}

pub(super) fn floater(sprite: &mut SceneSprite) {
    let record = &data()["floaters"][&sprite.resource_id];
    if let Some(index) = record["indexMap"].as_u64() {
        sprite.index_map = index_map(index as usize);
    }
    sprite.rgb_index_map = a(record, "/rgbMap")
        .iter()
        .map(|pair| [n(pair, "/0") as u32, n(pair, "/1") as u32])
        .collect();
}

pub(super) fn palette(f: &mut SceneFrame, c: &SceneContent<'_>, snapshot: &Value, phase: Phase) {
    let Some(map) = map(c, snapshot) else {
        return;
    };
    let actor = &data()["characters"][character(snapshot)];
    f.palette = Some("install/bmp/empty.bmp".into());
    f.palette_sections.clear();
    f.palette_sections
        .push((s(&map["backgroundTiles"][0], "/resourceId").into(), 2, 161));
    if phase != Phase::Initial {
        // 00401207 always installs w1a, irrespective of current facing.
        f.palette_sections
            .push((s(actor, "/actor").into(), 162, 201));
    }
    if phase == Phase::Ready {
        f.palette_sections
            .push((s(actor, "/face").into(), 202, 221));
    }
    f.palette_sections.push((
        (if phase == Phase::Ready {
            "install/bmp/pm06a010.bmp"
        } else {
            "install/bmp/time01.bmp"
        })
        .into(),
        222,
        254,
    ));
}

pub(super) fn request_route(
    c: &SceneContent<'_>,
    snapshot: &Value,
    route: &Value,
    ui: &mut PresentationState,
) {
    let Some(map) = map(c, snapshot) else {
        return;
    };
    if !route["plannedTiles"].is_array() {
        return;
    }
    ensure(c, snapshot, ui, Phase::Ready);
    let tiles = route["fromTileId"]
        .as_u64()
        .into_iter()
        .chain(a(route, "/plannedTiles").iter().filter_map(Value::as_u64))
        .map(|tile| tile as usize);
    let index = construction_map(snapshot, Phase::Ready, &ui.runtime.map);
    ui.runtime.terrain.request(&cells(map, tiles), index);
}

/// Commit the surface lifetime for the map that this frame actually shows.
/// The settled domain snapshot may already belong to a later queued effect.
pub fn prepare(c: &SceneContent<'_>, snapshot: &Value, ui: &mut PresentationState) {
    // School/fortune result panels can cover an older birthday or departure
    // cue while the domain has already loaded the next map. Preserve the old
    // surfaces until that queued map is actually displayed.
    if super::native_result(snapshot, ui) {
        return;
    }
    let visible = if ui.screen == Screen::Game && super::motion_active(ui) {
        super::motion(ui).map(|motion| (&motion.snapshot, Phase::Ready))
    } else if matches!(ui.screen, Screen::Game | Screen::Menu) {
        match ui
            .runtime
            .sequence
            .as_ref()
            .and_then(|sequence| sequence.cues.front())
        {
            Some(cue) => {
                let fallback = &ui.runtime.sequence.as_ref().unwrap().snapshot;
                let own = if cue.data["snapshot"].is_object() {
                    &cue.data["snapshot"]
                } else {
                    fallback
                };
                match cue.kind.as_str() {
                    "career-transformation" => Some((
                        &cue.data[if cue.frame <= 35 { "before" } else { "after" }],
                        Phase::Ready,
                    )),
                    "light-enter" => Some((own, Phase::NativeLoad)),
                    "zoom-leave" if ui.runtime.event_map_frame.is_some() => None,
                    "light-leave"
                    | "zoom-enter"
                    | "zoom-leave"
                    | "birthday"
                    | "lifeNotice"
                    | "payroll"
                    | "mastered"
                    | "payroll-return"
                    | "low-hp-warning"
                    | "mission-open"
                    | "mission-paper"
                    | "mission-close"
                    | "level-change"
                    | "spirit-appear"
                    | "spirit-die-help"
                    | "spirit-leave"
                    | super::native_interstitial::NEW_GAME_MAP
                    | super::native_interstitial::NEW_GAME_GUIDE
                    | super::competition::ARRIVAL_MAP => Some((own, Phase::Ready)),
                    _ => None,
                }
            }
            None if ui.screen == Screen::Game => Some((snapshot, Phase::Ready)),
            None => None,
        }
    } else if ui.screen == Screen::Help {
        Some((snapshot, Phase::Ready))
    } else {
        None
    };
    // Only the map identity, character, current chip and decoration baseline
    // belong to surface initialization. Do not clone the full domain view on
    // every display frame just to release the immutable cue borrow.
    if let Some((snapshot, phase)) = visible.map(|(view, phase)| (json!({
        "mapId":view["mapId"],"tileId":view["tileId"],"mapDecorations":view["mapDecorations"],
        "player":{"sex":view["player"]["sex"]},
        "life":{"stage":view["life"]["stage"],"profession":view["life"]["profession"]}
    }), phase)) {
        super::clocks::initialize_map(c, &snapshot, ui);
        ensure(c, &snapshot, ui, phase);
    }
}

impl MapTerrainState {
    pub(super) fn request(&mut self, cells: &[(i32, i32)], index_map: usize) -> [bool; 9] {
        let mut protected = [false; 9];
        for &(row, column) in cells {
            if let Some(index) = self
                .slots
                .iter()
                .position(|slot| slot.is_some_and(|slot| slot.row == row && slot.column == column))
            {
                protected[index] = true;
            }
        }
        for &(row, column) in cells {
            if self
                .slots
                .iter()
                .any(|slot| slot.is_some_and(|slot| slot.row == row && slot.column == column))
            {
                continue;
            }
            if let Some(index) = protected.iter().position(|protected| !protected) {
                protected[index] = true;
                self.slots[index] = Some(MapTerrainSlot {
                    row,
                    column,
                    index_map,
                });
            }
        }
        protected
    }
}

#[cfg(test)]
#[path = "native_terrain_lifecycle_tests.rs"]
mod lifecycle_tests;

#[cfg(test)]
#[path = "native_terrain_gdi_tests.rs"]
mod gdi_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn all_86_native_cache_steps_preserve_construction_context_and_eviction_order() {
        let oracle: Value = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/original-map-cache.json"
        ))
        .unwrap();
        let groups =
            std::iter::once(&oracle["synthetic"]).chain(a(&oracle, "/realMapCellSequences"));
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
}
