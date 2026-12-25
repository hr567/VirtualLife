// Bevy owns the entire game lifecycle. Browser services communicate through queues.
use bevy::prelude::*;
use std::collections::VecDeque;
pub use virtual_life_protocol::{PlatformEvent, PlatformRequest};

pub mod assets;
pub mod audio;
pub mod input;
pub mod prefetch;
pub mod presentation;
pub mod render;
pub mod runtime;
pub mod scene;

#[derive(Resource, Default)]
pub struct PlatformRequests(pub VecDeque<PlatformRequest>);
#[derive(Resource, Default)]
pub struct PlatformEvents(pub VecDeque<PlatformEvent>);

/// Optional, synchronous access to already verified bytes on the platform thread.
/// Cache misses still go through the asynchronous platform queue.
pub struct CachedAsset(pub Box<dyn Fn(&str) -> Option<Vec<u8>>>);

pub fn build_app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.add_plugins(runtime::GamePlugin::<render::Headless>::default());
    app
}

#[cfg(all(test, not(framework_regression)))]
mod tests {
    use super::*;
    use crate::{render::Headless, runtime::GameHost};
    use serde_json::json;

    #[test]
    fn boot_without_a_device_or_a_disc() {
        let mut app = build_app();
        app.update();
        let init = app
            .world_mut()
            .resource_mut::<PlatformRequests>()
            .0
            .pop_front()
            .unwrap();
        assert_eq!(init.operation, "init");
        let catalog = |bytes: &[u8]| serde_json::from_slice::<serde_json::Value>(bytes).unwrap();
        let value = json!({
            "seed": 73,
            "manifest": {"resources": {}, "objects": []},
            "maps": catalog(include_bytes!("../../data/catalog/maps.json")),
            "rules": catalog(include_bytes!("../../data/catalog/rules.json")),
            "events": catalog(include_bytes!("../../data/catalog/events.json")),
            "questionnaires": catalog(include_bytes!("../../data/catalog/questionnaires.json")),
            "settings": {}
        });
        app.world_mut()
            .resource_mut::<PlatformEvents>()
            .0
            .push_back(PlatformEvent {
                id: init.id,
                operation: init.operation,
                value,
                ..Default::default()
            });
        app.update();
        let host = app.world().resource::<GameHost>();
        assert!(host.error.is_none(), "{:?}", host.error);
        let session = host
            .session
            .as_ref()
            .expect("the rule catalog initializes a session");
        assert!(!session.save().is_empty());
        assert!(!host.loading);
        let menu = app.world().resource::<Headless>().last.unwrap();
        app.world_mut()
            .resource_mut::<runtime::Actions>()
            .0
            .push_back(scene::Action::Ui(scene::UiAction::MainOptions));
        app.update();
        let host = app.world().resource::<GameHost>();
        assert_eq!(host.ui.screen, scene::Screen::MainOptions);
        assert!(!host.loading);
        assert_ne!(app.world().resource::<Headless>().last.unwrap(), menu);
        assert!(
            app.world()
                .resource::<PlatformRequests>()
                .0
                .iter()
                .all(|request| !matches!(
                    request.operation.as_str(),
                    "asset" | "videoFrame" | "prefetch"
                ))
        );
    }
}
