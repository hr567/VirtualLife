use std::collections::HashSet;
use virtual_life_render_common::{Layout, RenderFrame, viewport};
pub fn resources(
    frame: &RenderFrame,
    layout: &Layout,
    images: &mut HashSet<String>,
    models: &mut HashSet<String>,
) {
    let scene = &frame.camera.scene;
    images.extend(frame.layers.iter().filter_map(|d| d.plate(layout)));
    if frame.camera.view.page == viewport::Page::Map {
        models.insert(frame.model_key("toolbar"));
        if scene == "spiritSlots"
            && let Some((name, _, _)) = frame.layers.iter().find_map(|d| d.board_tile())
        {
            models.insert(frame.model_key(name));
        }
    }
    if scene == "menu" {
        models.insert(frame.model_key("m27"));
    }
    if let Some(model) = layout.model.as_deref() {
        models.insert(frame.model_key(model));
    }
    models.extend(
        frame
            .layers
            .iter()
            .filter_map(|d| d.actor().map(|name| frame.model_key(name))),
    );
    if !models.is_empty() {
        images.insert("art/satin".into());
    }
}
use std::collections::HashMap;
pub fn stage(layout: &Layout) -> Option<&str> {
    static SETS: std::sync::LazyLock<HashMap<String, String>> = std::sync::LazyLock::new(|| {
        serde_json::from_str(include_str!("../assets/diorama.json")).unwrap()
    });
    SETS.get(layout.id.split('/').next()?)
        .map(String::as_str)
        .or(layout.model.as_deref())
}
