//! Pure data shared by the simulation, input mapping and presentation adapters.
use serde::{Deserialize, Serialize};
use serde_json::Value;
pub mod assets;
pub mod viewport;

mod geometry;
pub use geometry::*;
mod drawing;
pub use drawing::*;
mod input;
pub use input::*;
mod audio;
pub use audio::*;
mod scene;
pub use scene::*;
mod platform;
pub use platform::*;
mod frame;
pub use frame::*;
