use serde_json::Value;
use serde_json::json;
use virtual_life_core::rng::ReplayRng;
use virtual_life_core::status::*;
#[test]
fn native_status_first_draw_starts_back_clock_and_save_keeps_strict_deadline() {
    let mut rng = ReplayRng::new(42);
    let mut panel = StatusPanel::default();
    panel.tick(0, &mut rng);
    assert!(
        panel
            .back_tracks
            .iter()
            .all(|track| !track.first && track.frame == 0 && track.last_tick == 0)
    );
    panel.tick(114, &mut rng);
    assert_eq!(panel.back_tracks[0].frame, 0);
    let mut restored: StatusPanel =
        serde_json::from_str(&serde_json::to_string(&panel).unwrap()).unwrap();
    restored.tick(1, &mut rng);
    assert!(
        restored
            .back_tracks
            .iter()
            .all(|track| !track.first && track.frame == 1 && track.last_tick == 115)
    );
    restored.tick(1000, &mut rng);
    assert!(
        restored
            .back_tracks
            .iter()
            .all(|track| track.frame == 2 && track.last_tick == 1115),
        "Long intervals advance once without catch-up"
    );
}
#[test]
fn status_overview_back_tracks_survive_child_panels_and_saved_timeouts() {
    let overview = json!({"canInspectHouse":true,"canInspectInvestment":true});
    for page in [
        StatusPage::House,
        StatusPage::Investment,
        StatusPage::CareerHistory,
        StatusPage::Skills,
    ] {
        let mut rng = ReplayRng::new(42);
        let mut panel = StatusPanel::default();
        panel.tick(115, &mut rng);
        panel.tick(115, &mut rng);
        let expected = panel.back_tracks.clone();
        assert_eq!(expected[0].frame, 1);
        panel.page(page, &overview, &mut rng).unwrap();
        assert!(panel.back_tracks[0].first);
        panel.tick(1000, &mut rng);
        let mut restored: StatusPanel =
            serde_json::from_str(&serde_json::to_string(&panel).unwrap()).unwrap();
        let mut restored_rng = rng.clone();
        assert!(!restored.close());
        assert_eq!(restored.page, StatusPage::Overview);
        assert_eq!(restored.back_tracks, expected);
        assert_eq!(restored.clock_ms, 1230);
        assert_eq!(
            restored.uses_map_cursor,
            matches!(page, StatusPage::CareerHistory | StatusPage::Skills)
        );
        // A native GetTickCount clock keeps advancing inside the child;
        // returning advances one frame on the next draw, without catch-up.
        restored.tick(0, &mut restored_rng);
        assert_eq!(restored.back_tracks[0].frame, 2);
        assert_eq!(restored.back_tracks[1].frame, 2);
        assert_eq!(restored.back_tracks[0].last_tick, 1230);
        if matches!(page, StatusPage::House | StatusPage::Investment) {
            panel.tick(7001, &mut rng);
            assert_eq!(panel.page, StatusPage::Overview);
            assert_eq!(panel.back_tracks, expected);
            assert_eq!(panel.clock_ms, 8231);
            panel.tick(0, &mut rng);
            assert_eq!(panel.back_tracks[0].frame, 2);
        }
    }
}
#[test]
fn restored_map_cursor_survives_a_property_preview_and_its_save() {
    let overview = json!({"canInspectHouse": true, "canInspectInvestment": true});
    let mut rng = ReplayRng::new(42);
    for page in [StatusPage::House, StatusPage::Investment] {
        let mut panel = StatusPanel::default();
        panel.page(StatusPage::Skills, &overview, &mut rng).unwrap();
        assert!(!panel.close());
        panel.page(page, &overview, &mut rng).unwrap();
        let mut restored: StatusPanel = serde_json::from_value(json!(panel)).unwrap();
        assert!(!restored.close());
        assert!(restored.uses_map_cursor);
    }
}
#[test]
fn overview_investment_display_matches_original_x86() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../fixtures/original-status.json")).unwrap();
    let rules: Value = serde_json::from_str(include_str!(
        "../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    for case in fixture["investments"].as_array().unwrap() {
        assert_eq!(
            investment_return(
                case["stage"].as_u64().unwrap() as u8,
                &rules["statusRendering"]["investmentRows"]
            )
            .unwrap(),
            case["value"].as_i64().unwrap() as i32,
            "{case}"
        );
    }
}
