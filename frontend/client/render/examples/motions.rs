//! Export the exact runtime model mapping, including legacy-only animations.
use std::{collections::BTreeMap, fs, path::Path};
use virtual_life_render::Layer;

fn main() {
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read("framework/data/manifest.json").unwrap()).unwrap();
    let mut clips = BTreeMap::new();
    let mut mapped = 0;
    for asset in manifest["resources"].as_object().unwrap().keys() {
        let layer = Layer {
            asset: asset.clone(),
            ..Default::default()
        };
        let model = layer.actor();
        if let Some(id) = model {
            for suffix in ["", ".mobile"] {
                let file = format!("graphics-3d/assets/exported/{id}{suffix}.glb");
                assert!(Path::new(&file).exists(), "{asset} maps to missing {file}");
            }
            mapped += 1;
        }
        if model.is_some() || asset.ends_with(".flc") {
            clips.insert(asset, model.map(str::to_owned));
        }
    }
    fs::create_dir_all("output/style-review").unwrap();
    fs::write(
        "output/style-review/motions.json",
        serde_json::to_vec_pretty(&clips).unwrap(),
    )
    .unwrap();
    println!("{mapped} model bindings in {} resources", clips.len());
}
