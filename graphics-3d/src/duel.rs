//! XMA01 is a full-screen animation. Its moving wing bounds and the cropped
//! skyline both make poor anchors for a hovering model on portrait screens.
use virtual_life_render_common::{Box2, Layer};

pub(super) fn placement(safe: Box2, layers: &[Layer]) -> Option<[f32; 4]> {
    let bar = |name: &str| {
        layers
            .iter()
            .find(|l| l.name == name)
            .map(|l| l.destination)
    };
    let [_, y, _, h] = bar("final-hp-start-0")?;
    let [_, lower, _, _] = bar("final-hp-start-1")?;
    let [x, _, width, _] = safe.map(|v| v as f32);
    let top = (y + h) as f32;
    let gap = lower as f32 - top;
    // Both rigs are 108 units high. Include the wing stroke, vertical bob
    // and a margin above the player's health bar in the projected envelope.
    let scale = (width / 124.).min(gap / 130.);
    (scale > 0.).then_some([x + width * 0.5, top + gap * 0.5 + 52. * scale, scale, scale])
}

#[cfg(test)]
mod tests {
    use super::*;
    use virtual_life_render_common::viewport::{Page, View};

    #[test]
    fn hover_fits_between_bars_at_both_detail_levels() {
        for size in [(1100., 820.), (390., 844.), (844., 390.), (768., 1024.)] {
            let view = View::new(Page::Battle, size, [0.; 4]);
            let bars = [(12, 0), (317, 1)].map(|(y, i)| Layer {
                name: format!("final-hp-start-{i}"),
                destination: view.parts[i].project([8, y, 4, 16]),
                ..Default::default()
            });
            let [x, base, sx, sy] = placement(view.safe, &bars).unwrap();
            let [left, _, width, _] = view.safe;
            let [_, y, _, height] = bars[0].destination;
            assert_eq!(sx, sy);
            // Extremes measured across the 12 displayed poses of both exports.
            assert!(x - sx * 56. > left as f32 && x + sx * 58. < (left + width) as f32);
            assert!(base - sy * 112. > (y + height) as f32);
            assert!(base + sy * 7. < bars[1].destination[1] as f32);
        }
    }
}
