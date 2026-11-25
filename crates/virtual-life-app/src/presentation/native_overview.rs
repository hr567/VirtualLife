//! The overview constructs opaque BMP surfaces against the current shared
//! palette. Its FLC markers keep their original indices in the HUD segment.
use super::*;
use crate::pixels::{HEIGHT, WIDTH};
use std::sync::OnceLock;

fn data() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../../assets/catalog/native-overview-gdi.json"
        ))
        .unwrap()
    })
}

pub(super) fn configure(f: &mut SceneFrame, snapshot: &Value, meta: &Value) -> Vec<[u8; 2]> {
    let catalog = data();
    let character = (if s(snapshot, "/player/sex") == "female" {
        31
    } else {
        0
    } + n(snapshot, "/life/stage")
        + n(snapshot, "/life/profession").max(0))
    .clamp(0, 61) as usize;
    let actor = &catalog["characters"][character];
    f.palette = Some("install/bmp/empty.bmp".into());
    // 00401207/0040121e always take the first animation (w1a), independent
    // of facing. 004083e9 installs the HUD before 00402800 opens the overview.
    for (resource, first, last) in [
        (s(&meta["tiles"][0], "/resource"), 2, 161),
        (s(actor, "/actor"), 162, 201),
        (s(actor, "/face"), 202, 221),
        ("install/bmp/pm06a010.bmp", 222, 254),
    ] {
        f.palette_sections.push((resource.into(), first, last));
    }
    // Opening acient can inherit any palette-cycle state. The independent
    // GDI matrix checks all states: every used terrain index still resolves
    // to the same source RGB, so the fixed baseline produces identical pixels.
    let id = catalog["maps"][s(meta, "/mapId")][character]
        .as_u64()
        .unwrap() as usize;
    a(&catalog["indexMaps"][id], "")
        .iter()
        .map(|pair| [n(pair, "/0") as u8, n(pair, "/1") as u8])
        .collect()
}

pub(super) fn draw_border(f: &mut SceneFrame, x: i32, y: i32, width: i32, height: i32, index: u8) {
    let pitch = i64::from(WIDTH);
    let rows = i64::from(HEIGHT);
    let (left, top) = (i64::from(x), i64::from(y));
    let (right, bottom) = (left + i64::from(width), top + i64::from(height));
    let mut fill = |id, bounds| {
        f.fills.push(SceneFill {
            id,
            bounds,
            color: [255; 4],
            z: 1,
            palette: None,
            palette_index: Some(index),
        });
    };

    // 00458D70 addresses the 8-bit surface as y * pitch + x. Clip to
    // the entire surface after mapping that address back to a canvas row.
    for (edge, y) in [("top", top), ("bottom", bottom)] {
        let mut start = (y * pitch + left).max(0);
        let end = (y * pitch + right + 1).min(rows * pitch);
        while start < end {
            let row = start / pitch;
            let next = ((row + 1) * pitch).min(end);
            fill(
                format!("overview-box-{edge}-{row}"),
                Rect::new((start % pitch) as i32, row as i32, (next - start) as u32, 1),
            );
            start = next;
        }
    }
    for (edge, x) in [("left", left), ("right", right)] {
        let row_offset = x.div_euclid(pitch);
        let first = (top + row_offset).max(0);
        let end = (bottom + row_offset + 1).min(rows);
        if first < end {
            fill(
                format!("overview-box-{edge}"),
                Rect::new(
                    x.rem_euclid(pitch) as i32,
                    first as i32,
                    1,
                    (end - first) as u32,
                ),
            );
        }
    }
}

#[cfg(test)]
#[path = "native_overview_tests.rs"]
mod tests;
