//! Export reproducible native files for tests/tools/original/original-save-vectors.py --check-native-dir.
//! Each output is subsequently loaded and re-saved by the actual original x86 routines.
use serde_json::Value;
use std::{fs, path::PathBuf};
use virtual_life_core::{GameCommand, GameSession, Profile};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("research/native-save-roundtrip"));
    fs::create_dir_all(&out)?;
    let read = |name: &str| -> Value {
        serde_json::from_str(
            &virtual_life_integration::read_to_string(
                root.join(format!("assets/catalog/{name}.json")),
            )
            .unwrap(),
        )
        .unwrap()
    };
    let mut content = read("maps");
    for name in ["events", "rules", "questionnaires"] {
        content[name] = read(name);
    }
    for preset in [130, 150, 210, 250, 290] {
        let mut session = GameSession::from_content(content.clone())?;
        let response = session.send(GameCommand::NewGame {
            seq: 0,
            profile: Profile {
                name: "存档回归".into(),
                sex: "female".into(),
                birth_month: 3,
                birth_day: 7,
                blood_type: "B".into(),
            },
            seed: 532,
            length_preset: Some(preset),
        });
        assert!(response.ok, "{:?}", response.error);
        let bytes = session
            .export_native_save_with_camera([-125, 721])
            .map_err(|e| e.message)?;
        fs::write(out.join(format!("fresh-{preset}.n2")), bytes)?;
    }
    let fixtures: Value = serde_json::from_str(&virtual_life_integration::read_to_string(
        root.join("tests/fixtures/original-save.json"),
    )?)?;
    for case in fixtures["cases"].as_array().unwrap() {
        let hex = case["bytesHex"].as_str().unwrap();
        let bytes = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect::<Vec<_>>();
        let mut session = GameSession::from_content(content.clone())?;
        let response = session.restore_native_save(&bytes);
        assert!(response.ok, "{}: {:?}", case["name"], response.error);
        let cam = &case["afterLoad"]["camera"];
        let camera = [
            cam[0].as_i64().unwrap() as i32,
            cam[1].as_i64().unwrap() as i32,
        ];
        let exported = session
            .export_native_save_with_camera(camera)
            .map_err(|e| e.message)?;
        assert_eq!(exported, bytes, "{}", case["name"]);
        fs::write(
            out.join(format!("imported-{}.n2", case["name"].as_str().unwrap())),
            exported,
        )?;
    }
    println!("Exported 19 native files to {}", out.display());
    Ok(())
}
