//! Sample the active activity before input advances its clock. Building a scene
//! just to decide whether to tick would also allocate every draw and hit region.
use super::*;
use virtual_life_core::GameCommand;

pub(crate) fn relationship_hover(house: &Value, ui: &PresentationState) -> Option<usize> {
    if house["phase"] == "notice" && house["noticeKind"] == 1 {
        return super::panels::relationship_offer_at(ui.pointer);
    }
    if house["phase"] != "meet" || !house["selectedPerson"].is_null() {
        return None;
    }
    let index: usize = ui
        .hover
        .as_deref()?
        .strip_prefix("relationship-offer-")?
        .parse()
        .ok()?;
    (index < a(house, "/offers").iter().filter(|p| p.is_i64()).count()).then_some(index)
}

pub(crate) fn activity_tick(
    snapshot: &Value,
    ui: &PresentationState,
    elapsed_ms: u32,
) -> Option<GameCommand> {
    if ui.screen != Screen::Game
        || sequence_active(ui)
        || native_result(snapshot, ui)
        || matches!(
            s(snapshot, "/nativeView/kind"),
            "schoolExam"
                | "fortune"
                | "housing"
                | "statShop"
                | "itemShop"
                | "equipmentWorkshop"
                | "career"
        )
    {
        return None;
    }
    let state = &snapshot["pending"]["state"];
    let seq = 0; // GameSession::send assigns the next sequence.
    Some(match s(snapshot, "/pending/kind") {
        "battle" => GameCommand::BattleTick {
            seq,
            elapsed_ms,
            pointer: None,
        },
        "minigame" => GameCommand::MinigameTick {
            seq,
            elapsed_ms,
            fire_buttons: None,
        },
        "competition" => GameCommand::CompetitionTick { seq, elapsed_ms },
        "inventory" => GameCommand::InventoryTick { seq, elapsed_ms },
        "status" if state["openingMosaic"].is_null() => GameCommand::StatusTick { seq, elapsed_ms },
        "ending"
            if !matches!(
                s(state, "/phase"),
                "endImage" | "reincarnation" | "finished"
            ) =>
        {
            GameCommand::EndingTick { seq, elapsed_ms }
        }
        "relationship" => GameCommand::RelationshipTick {
            seq,
            elapsed_ms,
            hover_index: relationship_hover(state, ui),
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projected_commands_match_rendered_activity_clocks() {
        // Compare the fast path against the independently composed frame on
        // the same public saves used to prepare the browser test scenarios.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |name: &str| {
            serde_json::from_slice::<Value>(&std::fs::read(root.join(name)).unwrap()).unwrap()
        };
        let mut manifest = read("assets/manifest.json");
        for (key, file) in [
            ("_nativeUi", "ui"),
            ("_nativeHousing", "housing"),
            ("_nativeFortune", "fortune"),
            ("_nativeSchool", "school"),
            ("_nativeAllocation", "allocation"),
            ("_nativeProfile", "profile"),
        ] {
            manifest[key] = read(&format!("assets/catalog/native-{file}.json"));
        }
        let mut maps = read("assets/catalog/maps.json");
        for name in ["rules", "events", "questionnaires"] {
            maps[name] = read(&format!("assets/catalog/{name}.json"));
        }
        let mut session = virtual_life_core::GameSession::from_content(maps.clone()).unwrap();
        let content = SceneContent {
            manifest: &manifest,
            maps: &maps,
            rules: &maps["rules"],
        };
        let ui = PresentationState {
            screen: Screen::Game,
            ..Default::default()
        };
        let mut ticking = 0;
        let activities = root.join("output/life-probes/activities");
        for file in std::fs::read_dir(activities).expect("run pnpm test:fixtures first") {
            let file = file.unwrap().path();
            if !file.to_string_lossy().ends_with(".state.json") {
                continue;
            }
            let restored = session.restore(&std::fs::read_to_string(&file).unwrap());
            assert!(restored.ok, "{file:?}: {:?}", restored.error);
            let snapshot = json!(session.snapshot());
            let projected = json!(activity_tick(&snapshot, &ui, 17));
            let rendered = json!(compose(&content, &snapshot, &ui).tick);
            assert_eq!(projected["type"], rendered["type"], "{file:?}");
            assert_eq!(projected["hoverIndex"], rendered["hoverIndex"], "{file:?}");
            if !rendered.is_null() {
                ticking += 1;
                assert_eq!(projected["elapsedMs"], 17, "{file:?}");
            }
        }
        assert!(ticking > 0);
    }

    #[test]
    fn no_extra_clock_during_blocking_screens() {
        let mut ui = PresentationState {
            screen: Screen::Game,
            ..Default::default()
        };
        for pending in [
            json!(null),
            json!({"kind":"status","state":{"openingMosaic":{}}}),
            json!({"kind":"ending","state":{"phase":"endImage"}}),
            json!({"kind":"ending","state":{"phase":"reincarnation"}}),
        ] {
            assert!(activity_tick(&json!({"pending":pending}), &ui, 9).is_none());
        }
        let state =
            json!({"pending":{"kind":"relationship","state":{"phase":"meet","offers":[3,5]}}});
        ui.hover = Some("relationship-offer-1".into());
        assert!(matches!(
            activity_tick(&state, &ui, 9),
            Some(GameCommand::RelationshipTick {
                hover_index: Some(1),
                elapsed_ms: 9,
                ..
            })
        ));
        ui.profile["_nativeSchool"] = json!({"active":true});
        assert!(activity_tick(&state, &ui, 9).is_none());
    }
}
