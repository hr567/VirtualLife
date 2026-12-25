//! Equipment purchase and research in FUN_0043d130 (native opcode 27).
use crate::{
    original_rules::{EquipmentKnowledge, EquipmentSlot},
    rng::ReplayRng,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct EquipmentDefinition {
    pub id: usize,
    pub name: String,
    pub price: i32,
    pub icon: String,
    pub description: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum EquipmentOutcome {
    Purchased,
    Upgraded,
    InsufficientMoney,
    CapacityReached,
    MaximumLevel,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EquipmentWorkshop {
    pub offered_id: usize,
    pub force_purchase: bool,
    pub mode: Option<String>,
    pub outcome: Option<EquipmentOutcome>,
}

impl EquipmentWorkshop {
    pub fn new(
        known: &[EquipmentKnowledge],
        carried: &[EquipmentSlot],
        first_visit: bool,
        rng: &mut ReplayRng,
    ) -> Result<Self, String> {
        check_storage(known, carried)?;
        if known.iter().all(|item| item.learned) {
            return Err(
                "Original equipment selector would loop forever when all eighteen items are owned"
                    .into(),
            );
        }
        // The original selects an unowned offer before the player chooses
        // purchase/research, even when they immediately cancel.
        let mut offered_id = rng.next_rand() as usize % 18;
        while known[offered_id].learned {
            offered_id = rng.next_rand() as usize % 18;
        }
        let force_purchase = first_visit || carried.iter().all(|item| item.id == -1);
        Ok(Self {
            offered_id,
            force_purchase,
            mode: if force_purchase {
                Some("purchase".into())
            } else {
                None
            },
            outcome: None,
        })
    }

    pub fn set_mode(&mut self, mode: &str) -> Result<(), String> {
        if self.outcome.is_some() {
            return Err("The equipment visit has already completed".into());
        }
        if !matches!(mode, "purchase" | "research") || (self.force_purchase && mode != "purchase") {
            return Err("Invalid equipment workshop mode".into());
        }
        self.mode = Some(mode.into());
        Ok(())
    }

    pub fn purchase(
        &mut self,
        definition: &EquipmentDefinition,
        known: &mut [EquipmentKnowledge],
        carried: &[EquipmentSlot],
        first_visit: &mut bool,
        money: &mut i32,
    ) -> Result<EquipmentOutcome, String> {
        check_storage(known, carried)?;
        if self.mode.as_deref() != Some("purchase")
            || self.outcome.is_some()
            || definition.id != self.offered_id
            || definition.price < 0
        {
            return Err("Invalid equipment purchase".into());
        }
        if known[definition.id].learned {
            return Err("Offered equipment is already owned".into());
        }
        let outcome = if *money < definition.price {
            EquipmentOutcome::InsufficientMoney
        } else {
            // 0x0043d8c1 clears first-visit BEFORE testing the eight-item limit.
            *first_visit = false;
            if known.iter().filter(|item| item.learned).count() >= 8 {
                EquipmentOutcome::CapacityReached
            } else {
                *money -= definition.price;
                known[definition.id].learned = true;
                // No carried-slot insertion here: new equipment is retrieved
                // separately through native opcode 17's equipment tab.
                EquipmentOutcome::Purchased
            }
        };
        self.outcome = Some(outcome);
        Ok(outcome)
    }

    pub fn research(
        &mut self,
        definition: &EquipmentDefinition,
        known: &mut [EquipmentKnowledge],
        carried: &mut [EquipmentSlot],
        money: &mut i32,
    ) -> Result<EquipmentOutcome, String> {
        check_storage(known, carried)?;
        if self.mode.as_deref() != Some("research")
            || self.outcome.is_some()
            || definition.id >= 18
            || definition.price < 0
            || !carried.iter().any(|item| item.id == definition.id as i16)
        {
            return Err("Invalid equipment research selection".into());
        }
        let outcome = if known[definition.id].level >= 4 {
            EquipmentOutcome::MaximumLevel
        } else if *money < definition.price / 2 {
            EquipmentOutcome::InsufficientMoney
        } else {
            *money -= definition.price / 2;
            known[definition.id].level += 1;
            // Research upgrades the selected carried item, even when all slots
            // are occupied. ID zero is an ordinary valid equipment identifier.
            let slot = carried
                .iter_mut()
                .find(|item| item.id == definition.id as i16)
                .unwrap();
            slot.level = i16::from(known[definition.id].level);
            EquipmentOutcome::Upgraded
        };
        self.outcome = Some(outcome);
        Ok(outcome)
    }
}

fn check_storage(known: &[EquipmentKnowledge], carried: &[EquipmentSlot]) -> Result<(), String> {
    if known.len() != 18
        || carried.len() != 8
        || carried.iter().any(|slot| !(-1..18).contains(&slot.id))
    {
        return Err(
            "Original equipment storage requires eighteen ownership records and eight fixed slots"
                .into(),
        );
    }
    Ok(())
}
