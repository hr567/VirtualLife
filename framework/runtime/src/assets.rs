use bevy::prelude::*;
pub use virtual_life_protocol::assets::UI_FONT_RESOURCE;

/// Bevy owns the resource lifecycle. The protocol store has no ECS dependency.
#[derive(Resource, Default, Deref, DerefMut)]
pub struct AssetStore(pub virtual_life_protocol::assets::AssetStore);
