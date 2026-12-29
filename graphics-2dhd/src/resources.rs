use std::collections::HashSet;
use virtual_life_render_common::{Layout, RenderFrame};
pub fn resources(
    frame: &RenderFrame,
    layout: Option<&Layout>,
    images: &mut HashSet<String>,
    models: &mut HashSet<String>,
) {
    let scene = &frame.camera.scene;
    images.insert("art/hd2d/pixels".to_owned());
    if let Some(shot) = layout.and_then(|l| l.hd.as_ref()) {
        if scene == "spiritSlots"
            && let Some((board, _, _)) = frame.layers.iter().find_map(|s| s.board_tile())
        {
            models.insert(frame.model_key(&format!("hd2d/{board}")));
        } else {
            models.insert(frame.model_key(&format!("hd2d/{}", shot.model)));
        }
    }
}
