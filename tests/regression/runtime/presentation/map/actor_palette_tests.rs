use super::*;
use crate::pixels::{ImageBank, PixelCanvas};
use std::{path::PathBuf, sync::OnceLock};
use virtual_life_core::GameSession;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn catalogs() -> &'static (Value, Value, Value, Value) {
    static DATA: OnceLock<(Value, Value, Value, Value)> = OnceLock::new();
    DATA.get_or_init(|| {
        let read = |path: &str| {
            serde_json::from_slice::<Value>(
                &virtual_life_integration::read(root().join(path)).unwrap(),
            )
            .unwrap()
        };
        let mut manifest = read("assets/manifest.json");
        manifest["_objects"] = Value::Object(
            a(&manifest, "/objects")
                .iter()
                .map(|object| (s(object, "/sha256").to_owned(), object.clone()))
                .collect(),
        );
        manifest["_nativeProfile"] = read("assets/catalog/native-profile.json");
        let maps = read("assets/catalog/maps.json");
        let rules = read("assets/catalog/rules.json");
        let mut domain = maps.clone();
        domain["rules"] = rules.clone();
        domain["events"] = read("assets/catalog/events.json");
        domain["questionnaires"] = read("assets/catalog/questionnaires.json");
        (manifest, maps, rules, domain)
    })
}

fn imported_snapshot(profession: i16) -> Value {
    let fixture: Value = serde_json::from_slice(
        &virtual_life_integration::read(root().join("tests/fixtures/original-save.json")).unwrap(),
    )
    .unwrap();
    let record = a(&fixture, "/cases")
        .iter()
        .find(|case| case["name"] == "stage-6")
        .unwrap();
    let hex = s(record, "/bytesHex");
    let mut bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
        .collect();
    // Controlled diagnostic based on the original stage-6 record. The public
    // native decoder validates these female/career/facing edits; this is not
    // a claim that the fixture was reached through a natural playthrough.
    for (at, value) in [(0x74, 1_i16), (0x7e, profession), (0x82, 5)] {
        bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }
    bytes[0x10c..0x110].copy_from_slice(&1_i32.to_le_bytes());
    let mut session = GameSession::from_content(catalogs().3.clone()).unwrap();
    let restored = session.restore_native_save(&bytes);
    assert!(restored.ok, "{:?}", restored.error);
    let snapshot = serde_json::to_value(session.snapshot()).unwrap();
    assert_eq!(snapshot["player"]["sex"], "female");
    assert_eq!(snapshot["life"]["stage"], 6);
    assert_eq!(snapshot["life"]["profession"], profession);
    assert_eq!(snapshot["mapFacing"], 1);
    snapshot
}

fn assert_actor_pixels(label: &str, mut frame: SceneFrame) {
    let actor = frame
        .sprites
        .iter()
        .find(|sprite| sprite.id == "map-player")
        .unwrap()
        .clone();
    assert_eq!(actor.resource_id, "cd/data/charani/w25/w25w1b.flc");
    let mut bank = ImageBank::default();
    for id in std::iter::once(&actor.resource_id)
        .chain(actor.palette.iter())
        .chain(frame.palette.iter())
        .chain(frame.palette_sections.iter().map(|part| &part.0))
    {
        let manifest = &catalogs().0;
        let hash = s(&manifest["resources"][id], "/sha256");
        let bytes =
            virtual_life_integration::read(root().join(s(&manifest["_objects"][hash], "/path")))
                .unwrap();
        bank.insert(id.clone(), bytes);
    }
    let image = bank.image(&actor.resource_id, actor.frame).unwrap();
    let indices = image.indices.as_ref().unwrap();
    assert_eq!(
        indices[0], 10,
        "the anomalous original animation's transparency key"
    );
    assert!(indices.iter().all(|index| *index <= 40));
    // Keep the actual scene's shared palette and actor properties, isolating
    // the actor from overlapping map objects to inspect every visible pixel.
    frame.sprites = vec![actor.clone()];
    frame.texts.clear();
    frame.fills.clear();
    let mut canvas = PixelCanvas::default();
    canvas.compose(&frame, &mut bank);
    assert!(bank.failures.is_empty(), "{label}: {:?}", bank.failures);
    let mut visible = 0;
    for (at, &index) in indices.iter().enumerate() {
        if index == indices[0] {
            continue;
        }
        let x = actor.x + (at % image.width as usize) as i32;
        let y = actor.y + (at / image.width as usize) as i32;
        if !(0..640).contains(&x) || !(0..480).contains(&y) {
            continue;
        }
        let target = (y as usize * 640 + x as usize) * 4;
        assert_eq!(
            &canvas.rgba[target..target + 4],
            &image.rgba[at * 4..at * 4 + 4],
            "{label}: original actor index {index} at screen ({x},{y}) must keep its own colour"
        );
        visible += 1;
    }
    assert!(
        visible > 3000,
        "{label}: inspect the complete visible actor"
    );
}

#[test]
fn restored_and_walking_cameras_translate_the_map_around_the_original_actor_anchor() {
    let (manifest, maps, rules, _) = catalogs();
    let content = SceneContent {
        manifest,
        maps,
        rules,
    };
    let mut snapshot = imported_snapshot(23);
    let ui = PresentationState {
        screen: Screen::Game,
        camera: (-125, 721),
        ..Default::default()
    };
    let restored = super::super::compose(&content, &snapshot, &ui);
    let pose = MotionPose {
        actor_position: Some((850, 960)),
        actor_frame: 23,
        facing: 1,
        walking: true,
        ..Default::default()
    };
    apply_pose(&mut snapshot, &pose);
    snapshot["_motionCamera"] = json!([-57, 685]);
    let walking = super::super::compose(&content, &snapshot, &ui);
    for (frame, expected_index) in [(&restored, 0), (&walking, 23)] {
        let actor = frame
            .sprites
            .iter()
            .find(|sprite| sprite.id == "map-player")
            .unwrap();
        assert_eq!((actor.x, actor.y, actor.frame), (220, 96, expected_index));
    }
    let terrain = restored
        .sprites
        .iter()
        .find(|sprite| {
            sprite
                .id
                .strip_prefix("map-")
                .is_some_and(|index| index.parse::<usize>().is_ok())
        })
        .unwrap();
    let walked_terrain = walking
        .sprites
        .iter()
        .find(|sprite| sprite.id == terrain.id)
        .unwrap();
    assert_eq!(
        (walked_terrain.x - terrain.x, walked_terrain.y - terrain.y),
        (-68, 36)
    );
}

#[test]
fn w25_original_palette_exception_survives_native_load_and_career_cues() {
    let (manifest, maps, rules, _) = catalogs();
    let content = SceneContent {
        manifest,
        maps,
        rules,
    };
    let after = imported_snapshot(24);
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    assert_actor_pixels("ordinary map", super::super::compose(&content, &after, &ui));

    super::super::start_native_load(&mut ui, &after);
    let cue = ui
        .runtime
        .sequence
        .as_mut()
        .unwrap()
        .cues
        .front_mut()
        .unwrap();
    assert_eq!(cue.kind, "light-enter");
    cue.frame = 33; // The final loaded-map frame has no light column over the actor.
    assert_actor_pixels("native load", super::super::compose(&content, &after, &ui));

    // ApplyResult's career-24 unlock emits this typed event/context shape
    // through career_change_event. Both endpoint snapshots passed native load.
    let before = imported_snapshot(23);
    let event = json!({"type":"careerChanged", "career":24, "beforeCareer":23,
        "afterCareer":24, "beforeContext":before, "afterContext":after});
    ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    super::super::accept_response(&content, &before, &after, &[event], &mut ui);
    let cue = ui
        .runtime
        .sequence
        .as_mut()
        .unwrap()
        .cues
        .front_mut()
        .unwrap();
    assert_eq!(cue.kind, "career-transformation");
    cue.frame = 73; // The switched actor remains visible after the effect ends.
    assert_actor_pixels(
        "career change",
        super::super::compose(&content, &after, &ui),
    );

    ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    for (profession, facing) in [(23, 1), (24, 0), (24, 2), (24, 3)] {
        let mut snapshot = after.clone();
        snapshot["life"]["profession"] = json!(profession);
        snapshot["mapFacing"] = json!(facing);
        let frame = super::super::compose(&content, &snapshot, &ui);
        assert!(
            frame
                .sprites
                .iter()
                .find(|sprite| sprite.id == "map-player")
                .unwrap()
                .palette
                .is_none(),
            "unaffected actors keep the existing shared-palette policy"
        );
    }
}
