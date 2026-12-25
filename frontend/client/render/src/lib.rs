//! Bevy render graph, shared layout and style selection.
#[cfg(any(feature = "gpu", test))]
use std::{collections::HashMap, sync::Arc};
pub use virtual_life_render_common::*;
#[cfg(feature = "gpu")]
#[path = "gpu.rs"]
mod graph;
#[cfg(feature = "gpu")]
pub use graph::GameRenderPlugin;
#[cfg(any(feature = "gpu", test))]
mod compose;
#[cfg(any(feature = "gpu", test))]
mod layout;
#[cfg(feature = "gpu")]
mod loader;
#[cfg(feature = "gpu")]
pub use loader::{StyleLoader, StyleLoading};
