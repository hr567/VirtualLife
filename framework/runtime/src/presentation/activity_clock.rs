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

#[cfg(all(test, framework_regression))]
crate::regression!("presentation/activity_clock");
