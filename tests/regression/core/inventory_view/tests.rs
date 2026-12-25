use serde_json::Value;
use virtual_life_core::inventory::InventoryRules;
use virtual_life_core::inventory_view::*;
use virtual_life_core::original_rules::EquipmentSlot;

fn rules() -> InventoryRules {
    serde_json::from_value(
        serde_json::from_str::<Value>(include_str!(
            "../../../../framework/data/catalog/rules.json"
        ))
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
