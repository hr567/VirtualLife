//! The overview uses each terrain BMP's own palette and the HUD palette for
//! its markers and camera outline.
use super::*;

pub(super) fn draw_border(f: &mut SceneFrame, x: i32, y: i32, width: i32, height: i32) {
    let w = width as u32 + 1;
    let h = height as u32 + 1;
    for (edge, bounds) in [
        ("top", Rect::new(x, y, w, 1)),
        ("bottom", Rect::new(x, y + height, w, 1)),
        ("left", Rect::new(x, y, 1, h)),
        ("right", Rect::new(x + width, y, 1, h)),
    ] {
        f.fills.push(SceneFill {
            id: format!("overview-box-{edge}"),
            bounds,
            z: 1,
            palette_index: Some(242),
            ..Default::default()
        });
    }
}

#[cfg(all(test, framework_regression))]
crate::regression!("presentation/native_overview");
