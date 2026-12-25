//! One generation per scene or style change. Drop late responses before decoding.
use super::*;
use bevy::prelude::*;
use serde_json::json;
use std::collections::HashSet;
use virtual_life_protocol::{PlatformEvent, PlatformRequest};

#[derive(Default, Resource)]
pub struct StyleLoader {
    started: u64,
    preview_ms: Option<u32>,
    scene: String,
    requested: GraphicsStyle,
    epoch: u32,
    pending: HashSet<String>,
    failed: HashSet<String>,
    status: Option<(u32, GraphicsStyle, &'static str)>,
}

impl StyleLoader {
    pub fn receive(&mut self, event: PlatformEvent, art: &mut Art) {
        let Some(id) = event.value["resourceId"].as_str() else {
            return;
        };
        if event.id != self.epoch || !self.pending.remove(id) {
            return;
        }
        let bytes = event.bytes;
        let ok = if event.error.is_some() {
            false
        } else if id.starts_with("model/") {
            if let Some(model) = Model::parse(&bytes) {
                art.models.insert(id.into(), Arc::new(model));
                true
            } else {
                false
            }
        } else if id.starts_with("map/") {
            if let Ok(mut layout) = serde_json::from_slice::<Layout>(&bytes)
                && layout.id == self.scene
                && layout
                    .hd
                    .as_ref()
                    .is_some_and(|s| !s.model.is_empty() && !s.keys.is_empty())
            {
                layout.model = virtual_life_3d::stage(&layout).map(str::to_owned);
                art.layouts.insert(self.scene.clone(), Arc::new(layout));
                true
            } else {
                false
            }
        } else {
            let width = event.value["width"].as_u64().unwrap_or(0) as u32;
            let height = event.value["height"].as_u64().unwrap_or(0) as u32;
            if id == "font" && bytes.len() == 4000 * 3040 {
                art.images.insert(
                    id.to_owned(),
                    Arc::new(PixelImage {
                        width: 4000,
                        height: 3040,
                        rgba: vec![],
                        indices: Some(bytes),
                    }),
                );
                true
            } else if id.starts_with("art/")
                && (id != "art/hd2d/pixels" || (width, height) == (3840, 4064))
                && width > 0
                && height > 0
                && width <= 4096
                && height <= 4096
                && bytes.len() == (width * height * 4) as usize
            {
                art.images.insert(
                    id.to_owned(),
                    Arc::new(PixelImage {
                        width,
                        height,
                        rgba: bytes,
                        indices: None,
                    }),
                );
                true
            } else {
                false
            }
        };
        if ok {
            art.generation += 1;
        } else {
            self.failed.insert(id.into());
        }
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct StyleLoading<'w> {
    display: Res<'w, DisplayFrame>,
    loader: ResMut<'w, StyleLoader>,
    art: ResMut<'w, Art>,
    receipt: Res<'w, Receipt>,
}
impl StyleLoading<'_> {
    pub fn update(self, clock: u64, mut request: impl FnMut(PlatformRequest)) {
        let Self {
            display,
            mut loader,
            mut art,
            receipt,
        } = self;
        let frame = &display.0;
        let scene = &frame.camera.scene;
        let requested = frame.style;
        if &loader.scene != scene || loader.requested != requested {
            loader.started = clock;
            loader.epoch = loader.epoch.wrapping_add(1);
            loader.scene.clone_from(scene);
            loader.requested = requested;
            loader.pending.clear();
            loader.failed.clear();
            art.layouts.retain(|k, _| k == scene);
            art.images.retain(|k, _| {
                requested != GraphicsStyle::Original
                    && matches!(k.as_str(), "font" | "art/satin" | "art/hd2d/pixels")
            });
            art.models.clear();
            art.selected = GraphicsStyle::Original;
            art.fallback = false;
            art.generation += 1;
        }
        let mut selected = requested;
        let mut needed = HashSet::new();
        if selected != GraphicsStyle::Original
            && (!scene.is_empty() || selected == GraphicsStyle::Hd)
        {
            let mut images = HashSet::from(["font".to_string()]);
            let mut models = HashSet::new();
            if let Some(layout) = art.layouts.get(scene) {
                if selected == GraphicsStyle::Diorama {
                    virtual_life_3d::resources(frame, layout, &mut images, &mut models);
                }
            } else if !scene.is_empty() {
                needed.insert(format!("map/{scene}"));
            }
            if models.iter().any(|id| loader.failed.contains(id))
                || loader.failed.contains("art/satin")
            {
                selected = GraphicsStyle::Hd;
                models.clear();
                images.retain(|id| id == "font");
            }
            if selected == GraphicsStyle::Hd {
                virtual_life_2dhd::resources(
                    frame,
                    art.layouts.get(scene).map(|item| item.as_ref()),
                    &mut images,
                    &mut models,
                );
            }
            if art.images.len() > images.len() + 8 {
                art.images.retain(|id, _| images.contains(id));
            }
            if art.models.len() > models.len() + 3 {
                art.models.retain(|id, _| models.contains(id));
            }
            needed.extend(images.into_iter().filter(|id| !art.images.contains_key(id)));
            needed.extend(models.into_iter().filter(|id| !art.models.contains_key(id)));
            if needed.iter().any(|id| loader.failed.contains(id)) {
                selected = GraphicsStyle::Original;
                needed.clear();
            }
            for id in needed {
                if loader.pending.insert(id.clone()) {
                    request(PlatformRequest {
                        id: loader.epoch,
                        operation: "styleAsset".into(),
                        payload: json!({"resourceId":id}),
                    });
                }
            }
        }
        if loader.pending.is_empty() && art.selected != selected {
            art.selected = selected;
            art.fallback = requested != selected;
            art.generation += 1;
        }
        if art.selected == GraphicsStyle::Hd {
            let time = frame
                .review_ms
                .unwrap_or_else(|| clock.saturating_sub(loader.started) as u32);
            if art.hd_ms != time {
                art.hd_ms = time;
            }
        }
        if loader.preview_ms != frame.review_ms {
            loader.preview_ms = frame.review_ms;
            art.generation += 1;
            loader.status = None;
        }
        let [_, generation, bytes, count] = *receipt.0.lock().unwrap();
        let status = if !loader.pending.is_empty() || count == 0 || generation != art.generation {
            "loading"
        } else if art.fallback || selected != requested {
            "fallback"
        } else {
            "ready"
        };
        if loader.status != Some((loader.epoch, art.selected, status)) {
            loader.status = Some((loader.epoch, art.selected, status));
            request(PlatformRequest {
                id: 0,
                operation: "graphicsStatus".into(),
                payload: json!({"requested":requested,"style":art.selected,"status":status,"scene":scene,"bytes":bytes,"time":frame.review_ms}),
            });
        }
    }
}
