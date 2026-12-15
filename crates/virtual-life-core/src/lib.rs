pub mod battle;
mod binary;
pub mod bmp;
pub mod bonus;
pub mod character;
pub mod competition;
pub mod competition_run;
pub mod corrections;
pub mod ending_summary;
pub mod engine;
pub mod epilogue;
pub mod equipment;
pub mod final_battle;
pub mod fire;
pub mod firebee;
pub mod fist;
pub mod flic;
pub mod fortune;
pub mod gas;
pub mod hammer;
pub mod inventory;
pub mod inventory_view;
pub mod legacy_vm;
pub mod minigames;
pub mod original_rules;
pub mod pcx;
pub mod relationships;
pub mod rng;
pub mod shops;
pub mod spirits;
pub mod status;
pub mod transition;

pub use engine::{
    FrameStep, GameCommand, GameEffect, GameEffectKind, GameError, GameResponse, GameSession,
    GameSnapshot, Profile,
};

/// Shared original staggered grid projection, including the one-pixel column correction.
pub fn chip_center(origin: [i32; 2], size: [i32; 2], column: i32, row: i32) -> [i32; 2] {
    let col = column + 1;
    [
        origin[0] + (size[0] * col).div_euclid(2) - col.div_euclid(2),
        origin[1] + (size[1] * (row + 1)).div_euclid(2),
    ]
}
