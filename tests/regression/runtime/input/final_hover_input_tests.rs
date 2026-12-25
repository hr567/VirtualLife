//! 00443508 gates stationary-card drawing on cardsMoving. The subsequent
//! 00443651 hit -> 00443665 tick -> 0044367A hover draw has no combatState gate;
//! only click selection at 004437D8 checks that state. This uses the real final
//! scene controls with explicitly varied combat phase, not a new native vector.
use super::*;
use crate::scene::{PresentationState, SceneContent, Screen};
use std::{path::PathBuf, sync::OnceLock};

struct Data {
    manifest: Value,
    maps: Value,
    rules: Value,
    snapshot: Value,
}
fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |path: &str| {
            serde_json::from_slice::<Value>(
                &virtual_life_integration::read(root.join(path)).unwrap(),
            )
            .unwrap()
        };
        let raw = read("tests/fixtures/browser-final-combat.json");
        assert_eq!(raw["state"]["pending"]["state"]["phase"], "playing");
        assert_eq!(
            raw["state"]["pending"]["state"]["cards"]
                .as_array()
                .unwrap()
                .len(),
            5
        );
        Data {
            manifest: read("assets/manifest.json"),
            maps: read("assets/catalog/maps.json"),
            rules: read("assets/catalog/rules.json"),
            snapshot: raw["state"].clone(),
        }
    })
}
fn final_scene(combat_state: u8, moving: bool) -> SceneFrame {
    let data = data();
    let mut snapshot = data.snapshot.clone();
    // Explicit input-boundary controls only. This does not claim to replay a
    // combat route or inject these values into any live GameSession.
    snapshot["pending"]["state"]["combatState"] = json!(combat_state);
    snapshot["pending"]["state"]["cardsMoving"] = json!(moving);
    if moving {
        snapshot["pending"]["state"]["cards"][4]["x"] = json!(580);
    }
    let ui = PresentationState {
        screen: Screen::Game,
        pointer: (40, 410),
        ..Default::default()
    };
    crate::presentation::compose(
        &SceneContent {
            manifest: &data.manifest,
            maps: &data.maps,
            rules: &data.rules,
        },
        &snapshot,
        &ui,
    )
}

#[test]
fn final_stationary_cards_still_report_hover_during_the_victory_and_defeat_tracks() {
    for combat_state in [11, 12] {
        let frame = final_scene(combat_state, false);
        let card = frame
            .controls
            .iter()
            .find(|control| control.id == "final-card-0")
            .unwrap();
        assert!(
            !card.enabled,
            "native terminal tracks do not accept card selection"
        );
        let point = (card.bounds.x + 8, card.bounds.y + 18);
        // Expected BEFORE failure: hit currently rejects every disabled
        // control, even though the original stationary hover loop still runs.
        assert_eq!(
            hit(&frame, point, HitMode::MouseHover).map(|control| control.id),
            Some("final-card-0".into()),
            "original hover is independent of combatState={combat_state}"
        );
        for edge in [
            (card.bounds.x, point.1),
            (point.0, card.bounds.y),
            (card.bounds.x + card.bounds.width as i32, point.1),
            (point.0, card.bounds.y + card.bounds.height as i32),
        ] {
            assert!(
                hit(&frame, edge, HitMode::MouseHover).is_none(),
                "004599B0 uses the strict interior of the native card rectangle"
            );
        }
    }
}

#[test]
fn observing_disabled_final_controls_never_enables_activation() {
    for combat_state in [11, 12] {
        let frame = final_scene(combat_state, false);
        let card = frame
            .controls
            .iter()
            .find(|control| control.id == "final-card-0")
            .unwrap();
        let point = (card.bounds.x + 8, card.bounds.y + 18);
        for mode in [HitMode::MouseRelease, HitMode::Touch, HitMode::DoubleClick] {
            assert!(
                hit(&frame, point, mode).is_none(),
                "disabled hover must remain observational"
            );
        }
        let mut inputs = ActiveInputs::default();
        assert!(
            inputs
                .release_pointer(&Source::Mouse, point, false, &frame, "final", 10)
                .control
                .is_none()
        );
        // A touch may have begun while the card was actionable; its release
        // still must not select a card after a terminal track took ownership.
        let mut originally_enabled = card.clone();
        originally_enabled.enabled = true;
        assert!(inputs.begin(Source::Touch(7), originally_enabled, "final"));
        assert!(
            inputs
                .release_pointer(&Source::Touch(7), point, false, &frame, "final", 20)
                .control
                .is_none()
        );
        let attack = frame
            .controls
            .iter()
            .find(|control| control.id == "final-attack")
            .unwrap();
        assert!(!attack.enabled);
        let point = (attack.bounds.x + 5, attack.bounds.y + 5);
        assert_eq!(
            hit(&frame, point, HitMode::MouseHover).map(|control| control.id),
            Some("final-attack".into()),
            "0045A090 samples the button before the combat-state guard"
        );
        for mode in [
            HitMode::MousePress,
            HitMode::MouseRelease,
            HitMode::Touch,
            HitMode::DoubleClick,
        ] {
            assert!(
                hit(&frame, point, mode).is_none(),
                "visual feedback does not enable the action"
            );
        }
    }
    for combat_state in [0, 11, 12] {
        let moving = final_scene(combat_state, true);
        assert!(
            hit(&moving, (40, 410), HitMode::MouseHover).is_none(),
            "00443508 skips hover while a card is moving"
        );
    }
}

#[test]
fn final_hover_labels_and_numbers_keep_the_four_original_text_origins() {
    // 004436D8/0044372E use the literal labels atcardX+10, cardY+60/+72;
    // 00443707/00443756 independently draw numbers atcardX+60. The original
    // PE strings contain no space. Explicit controlled UI cases cover all
    // slots and both noninteractive terminal tracks, not a natural route.
    let data = data();
    for combat in [0, 11, 12] {
        for (slot, x) in [29, 94, 159, 224, 289].into_iter().enumerate() {
            let mut snapshot = data.snapshot.clone();
            snapshot["pending"]["state"]["combatState"] = json!(combat);
            snapshot["pending"]["state"]["cardsMoving"] = json!(false);
            let ui = PresentationState {
                screen: Screen::Game,
                hover: Some(format!("final-card-{slot}")),
                ..Default::default()
            };
            let frame = crate::presentation::compose(
                &SceneContent {
                    manifest: &data.manifest,
                    maps: &data.maps,
                    rules: &data.rules,
                },
                &snapshot,
                &ui,
            );
            let card = &snapshot["pending"]["state"]["cards"][slot];
            for (id, text, tx, ty) in [
                ("final-card-attack", "攻击力".to_owned(), x + 10, 452),
                ("final-card-defense", "防御力".to_owned(), x + 10, 464),
                (
                    "final-card-attack-value",
                    card["attack"].to_string(),
                    x + 60,
                    452,
                ),
                (
                    "final-card-defense-value",
                    card["defense"].to_string(),
                    x + 60,
                    464,
                ),
            ] {
                let found = frame
                    .texts
                    .iter()
                    .find(|candidate| candidate.id == id)
                    .unwrap();
                assert_eq!(
                    (&found.text, found.bounds.x, found.bounds.y),
                    (&text, tx, ty),
                    "original independent text origin {id}, slot{slot}, combat{combat}"
                );
                assert_eq!(found.palette_index, Some(81));
                assert!(
                    found.z > 12 && found.z < 30,
                    "text follows the hover border but precedes the actor animation"
                );
            }
        }
    }
}
