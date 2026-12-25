//! Preserve every idle frame, including the twelve final-stage poses.
use serde_json::Value;
use std::{collections::BTreeMap, fs};
use virtual_life_2d::flic;
fn main() {
    let manifest: Value =
        serde_json::from_slice(&fs::read("framework/data/manifest.json").unwrap()).unwrap();
    let reference: Value =
        serde_json::from_slice(&fs::read("frontend/client/artwork/reference/index.json").unwrap())
            .unwrap();
    let objects = manifest["objects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| (o["sha256"].as_str().unwrap(), o["path"].as_str().unwrap()))
        .collect::<BTreeMap<_, _>>();
    let dir = ".cache/hd2d";
    fs::create_dir_all(dir).unwrap();
    for name in reference["spirits"]
        .as_array()
        .unwrap()
        .iter()
        .chain(reference["monsters"].as_array().unwrap())
        .map(|id| id.as_str().unwrap())
        .chain(["install/endfight/xma01.flc"])
    {
        let cell = if name.ends_with("xma01.flc") { 128 } else { 64 };
        let span = cell - 4;
        let bytes = fs::read(
            std::path::Path::new("graphics-2d")
                .join(objects[manifest["resources"][name]["sha256"].as_str().unwrap()]),
        )
        .unwrap();
        let mut d = flic::Decoder::new(&bytes).unwrap();
        let capacity = if cell == 128 { 12 } else { 16 };
        assert!((1..=capacity).contains(&d.frame_count), "{name}");
        let mut keys = Vec::new();
        let mut bounds = [d.width, d.height, 0, 0];
        let mut mask = None;
        for _ in 0..d.frame_count {
            let mut frame = d.next_frame().unwrap();
            let key = *mask.get_or_insert(d.indices()[0]);
            for (j, p) in frame.chunks_exact_mut(4).enumerate() {
                if d.indices()[j] == key {
                    p.fill(0);
                    continue;
                }
                let (x, y) = (j % d.width, j / d.width);
                bounds = [
                    bounds[0].min(x),
                    bounds[1].min(y),
                    bounds[2].max(x + 1),
                    bounds[3].max(y + 1),
                ];
            }
            keys.push(frame);
        }
        let [x, y, r, b] = bounds;
        assert!(r > x && b > y, "{name}");
        let mut out = vec![0u8; capacity * cell * cell * 4];
        let size = (r - x).max(b - y);
        let w = (r - x) * span / size;
        let h = (b - y) * span / size;
        for k in 0..capacity {
            let src = &keys[k % keys.len()];
            for row in 0..h {
                for col in 0..w {
                    // Integrate covered texels only. Sampling a single corner
                    // caused features thinner than the pixel pitch to flicker.
                    let mut rgba = [0u32; 4];
                    let mut total = 0;
                    for v in row * size / span..((row + 1) * size / span).max(row * size / span + 1)
                    {
                        for u in
                            col * size / span..((col + 1) * size / span).max(col * size / span + 1)
                        {
                            let i = ((y + v) * d.width + x + u) * 4;
                            total += 1;
                            if src[i + 3] == 0 {
                                continue;
                            }
                            for c in 0..3 {
                                rgba[c] += u32::from(src[i + c]);
                            }
                            rgba[3] += 1;
                        }
                    }
                    if rgba[3] * 3 < total {
                        continue;
                    }
                    let j = ((k * cell + cell - 2 - h + row) * cell + (cell - w) / 2 + col) * 4;
                    for c in 0..3 {
                        out[j + c] = (rgba[c] / rgba[3]) as u8;
                    }
                    out[j + 3] = 255;
                }
            }
        }
        fs::write(
            format!("{dir}/{}.rgba", name.rsplit('/').next().unwrap()),
            out,
        )
        .unwrap();
    }
}
