//! Extract unscaled authoring references with the game's own codecs.
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};
use virtual_life_2d::{bmp, flic};
fn main() {
    let dir = Path::new(".cache/references");
    fs::create_dir_all(dir).unwrap();
    let manifest: Value =
        serde_json::from_slice(&fs::read("framework/data/manifest.json").unwrap()).unwrap();
    let objects = manifest["objects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| (v["sha256"].as_str().unwrap(), v))
        .collect::<BTreeMap<_, _>>();
    let mut records = BTreeMap::new();
    for (name, meta) in manifest["resources"].as_object().unwrap() {
        let hash = meta["sha256"].as_str().unwrap();
        let path = objects[hash]["path"].as_str().unwrap();
        let data = || fs::read(Path::new("graphics-2d").join(path)).unwrap();
        let (w, h, n, mut rgba) = if name.ends_with(".flc") {
            let Ok(mut d) = flic::Decoder::new(&data()) else {
                continue;
            };
            let Ok(mut rgba) = d.next_frame() else {
                continue;
            };
            let idx = d.indices();
            for (p, v) in rgba.chunks_exact_mut(4).zip(idx.iter()) {
                p[3] = if v == &idx[0] { 0 } else { 255 };
            }
            (d.width, d.height, d.frame_count, rgba)
        } else if name.ends_with(".bmp")
            || name.contains(".m")
                && name.split('.').next_back().is_some_and(|s| {
                    s.len() == 3
                        && s.starts_with('m')
                        && s.as_bytes()[1..].iter().all(u8::is_ascii_digit)
                })
        {
            let Ok(i) = bmp::decode(&data()) else {
                continue;
            };
            (i.width as usize, i.height as usize, 1, i.rgba)
        } else {
            continue;
        };
        let file = dir.join(format!("{hash}.rgba"));
        if !file.exists() {
            if !name.ends_with(".flc") {
                for p in rgba.chunks_exact_mut(4) {
                    p[3] = 255;
                }
            }
            fs::write(file, rgba).unwrap()
        }
        records.insert(name, json!({"w":w,"h":h,"frames":n,"hash":hash}));
    }
    println!("{} references", records.len());
    fs::write(
        dir.join("index.json"),
        serde_json::to_vec(&records).unwrap(),
    )
    .unwrap();
}
