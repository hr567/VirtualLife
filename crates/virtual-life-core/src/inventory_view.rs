//! The three native item panels share the modal selection and preview clocks.
use crate::inventory::InventoryRules;
use crate::original_rules::EquipmentSlot;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum InventoryTab {
    Ordinary,
    Special,
    Equipment,
}
impl InventoryTab {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "ordinary" => Ok(Self::Ordinary),
            "special" => Ok(Self::Special),
            "equipment" => Ok(Self::Equipment),
            _ => Err("物品分类不存在。".into()),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InventoryEntry {
    pub id: usize,
    pub slot: Option<usize>,
    pub equipped: bool,
    pub frame: u32,
    pub last_tick: u32,
    pub first: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InventoryTrack {
    pub frame: u32,
    pub last_tick: u32,
    pub first: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PreviewOrigin {
    pub x: i32,
    pub y: i32,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InventoryPanel {
    pub tab: InventoryTab,
    pub selected_index: Option<usize>,
    pub confirm_drop: bool,
    pub clock_ms: u32,
    pub entries: Vec<InventoryEntry>,
    pub preview_origin: PreviewOrigin,
    pub back_tracks: [InventoryTrack; 2],
}
const BACK_DELAY_MS: u32 = 114;
const PREVIEW_DELAY_MS: u32 = 100;

impl InventoryPanel {
    pub fn new(
        tab: InventoryTab,
        ordinary: &[i16],
        special: &[i16],
        carried: &[EquipmentSlot],
        equipped: &[i16],
    ) -> Self {
        let mut state = Self {
            tab,
            selected_index: Some(0),
            confirm_drop: false,
            clock_ms: 0,
            entries: vec![],
            preview_origin: PreviewOrigin {
                x: if tab == InventoryTab::Equipment {
                    312
                } else {
                    302
                },
                y: 47,
            },
            back_tracks: [
                InventoryTrack {
                    frame: 0,
                    last_tick: 0,
                    first: true,
                },
                InventoryTrack {
                    frame: 0,
                    last_tick: 0,
                    first: true,
                },
            ],
        };
        state.rebuild(ordinary, special, carried, equipped);
        state
    }
    pub fn rebuild(
        &mut self,
        ordinary: &[i16],
        special: &[i16],
        carried: &[EquipmentSlot],
        equipped: &[i16],
    ) {
        self.entries.clear();
        if self.tab == InventoryTab::Equipment {
            for (slot, item) in carried.iter().enumerate() {
                if item.id >= 0 {
                    let id = item.id as usize;
                    self.entries.push(InventoryEntry {
                        id,
                        slot: Some(slot),
                        equipped: equipped.get(id / 3) == Some(&item.id),
                        frame: 0,
                        last_tick: 0,
                        first: true,
                    });
                }
            }
        } else {
            let counts = if self.tab == InventoryTab::Ordinary {
                ordinary
            } else {
                special
            };
            for (id, count) in counts.iter().enumerate() {
                for _ in 0..(*count).max(0) {
                    self.entries.push(InventoryEntry {
                        id,
                        slot: None,
                        equipped: false,
                        frame: 0,
                        last_tick: 0,
                        first: true,
                    });
                }
            }
        }
        self.selected_index = if self.entries.is_empty() {
            None
        } else {
            Some(self.selected_index.unwrap_or(0).min(self.entries.len() - 1))
        };
    }
    pub fn selected_id(&self) -> Result<usize, String> {
        self.selected_index
            .and_then(|index| self.entries.get(index))
            .map(|entry| entry.id)
            .ok_or_else(|| "请先选择一件物品。".into())
    }
    pub fn tick(&mut self, elapsed_ms: u32, rules: &InventoryRules) {
        self.clock_ms = self.clock_ms.wrapping_add(elapsed_ms);
        self.poll_animations(rules);
    }

    pub(crate) fn animation_due(&self) -> bool {
        !self.confirm_drop
            && (self.back_tracks.iter().any(|track| {
                track.first || self.clock_ms.wrapping_sub(track.last_tick) > BACK_DELAY_MS
            }) || self
                .selected_index
                .and_then(|index| self.entries.get(index))
                .is_some_and(|entry| {
                    entry.first || self.clock_ms.wrapping_sub(entry.last_tick) > PREVIEW_DELAY_MS
                }))
    }

    pub(crate) fn poll_animations(&mut self, rules: &InventoryRules) {
        if self.confirm_drop {
            return;
        }
        // FUN_004585c0 uses system uptime against an initial last_tick of zero.
        // Decode frame zero on the first visible call even with a local epoch.
        for (track, count) in self.back_tracks.iter_mut().zip([6, 5]) {
            if track.first || self.clock_ms.wrapping_sub(track.last_tick) > BACK_DELAY_MS {
                track.last_tick = self.clock_ms;
                if !std::mem::replace(&mut track.first, false) {
                    track.frame = (track.frame + 1) % count;
                }
            }
        }
        let Some(entry) = self
            .selected_index
            .and_then(|index| self.entries.get_mut(index))
        else {
            return;
        };
        let definitions = match self.tab {
            InventoryTab::Ordinary => &rules.ordinary,
            InventoryTab::Special => &rules.special,
            InventoryTab::Equipment => &rules.equipment,
        };
        if entry.first || self.clock_ms.wrapping_sub(entry.last_tick) > PREVIEW_DELAY_MS {
            entry.last_tick = self.clock_ms;
            if !std::mem::replace(&mut entry.first, false) {
                entry.frame = (entry.frame + 1) % definitions[entry.id].frame_count.max(1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn rules() -> InventoryRules {
        serde_json::from_value(
            serde_json::from_str::<Value>(include_str!("../../../assets/catalog/rules.json"))
                .unwrap()["inventory"]
                .clone(),
        )
        .unwrap()
    }

    #[test]
    fn native_inventory_first_draw_starts_clocks_before_strict_frame_deadlines() {
        let rules = rules();
        for tab in [
            InventoryTab::Ordinary,
            InventoryTab::Special,
            InventoryTab::Equipment,
        ] {
            let mut panel = InventoryPanel::new(
                tab,
                &[1, 1],
                &[1, 1],
                &[
                    EquipmentSlot { id: 0, level: 0 },
                    EquipmentSlot { id: 1, level: 0 },
                ],
                &[-1; 6],
            );
            panel.tick(16, &rules);
            assert!(
                panel
                    .back_tracks
                    .iter()
                    .all(|track| !track.first && track.frame == 0 && track.last_tick == 16)
            );
            assert!(!panel.entries[0].first);
            assert_eq!(panel.entries[0].last_tick, 16);
            assert!(
                panel.entries[1].first,
                "Unselected previews have not been drawn"
            );
            panel.tick(100, &rules);
            assert_eq!(panel.entries[0].frame, 0);
            let mut restored: InventoryPanel =
                serde_json::from_str(&serde_json::to_string(&panel).unwrap()).unwrap();
            restored.tick(1, &rules);
            assert_eq!(restored.entries[0].frame, 1);
            restored.tick(13, &rules);
            assert_eq!(restored.back_tracks[0].frame, 0);
            restored.tick(1, &rules);
            assert_eq!(restored.back_tracks[0].frame, 1);
            assert_eq!(restored.back_tracks[1].frame, 1);
            restored.selected_index = Some(1);
            restored.tick(0, &rules);
            assert!(!restored.entries[1].first);
            assert_eq!(restored.entries[1].frame, 0);
            assert_eq!(restored.entries[1].last_tick, 131);
            restored.tick(101, &rules);
            assert_eq!(restored.entries[1].frame, 1);
            restored.selected_index = Some(0);
            restored.tick(0, &rules);
            assert_eq!(
                restored.entries[0].frame, 2,
                "Returning advances one frame without resetting or catching up"
            );
        }
    }

    #[test]
    fn native_inventory_hidden_clocks_and_uptime_wrap_preserve_frame_state() {
        let rules = rules();
        let mut panel = InventoryPanel::new(InventoryTab::Ordinary, &[1], &[], &[], &[]);
        panel.confirm_drop = true;
        panel.tick(1000, &rules);
        assert!(panel.back_tracks[0].first);
        assert!(panel.entries[0].first);
        panel.confirm_drop = false;
        panel.tick(0, &rules);
        assert_eq!(panel.back_tracks[0].last_tick, 1000);
        assert_eq!(panel.entries[0].last_tick, 1000);
        panel.confirm_drop = true;
        panel.tick(1000, &rules);
        assert_eq!(panel.back_tracks[0].frame, 0);
        assert_eq!(panel.entries[0].frame, 0);
        panel.confirm_drop = false;
        panel.tick(0, &rules);
        assert_eq!(panel.back_tracks[0].frame, 1);
        assert_eq!(panel.entries[0].frame, 1);
        panel.clock_ms = u32::MAX - 50;
        for track in &mut panel.back_tracks {
            track.last_tick = panel.clock_ms;
        }
        panel.entries[0].last_tick = panel.clock_ms;
        let mut restored: InventoryPanel =
            serde_json::from_str(&serde_json::to_string(&panel).unwrap()).unwrap();
        restored.tick(115, &rules);
        assert_eq!(restored.clock_ms, 64);
        assert_eq!(restored.back_tracks[0].frame, 2);
        assert_eq!(restored.entries[0].frame, 2);
    }
}
