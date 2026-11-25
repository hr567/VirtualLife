use super::*;
use std::{path::PathBuf, sync::OnceLock};

#[path = "sequence_tests.rs"]
mod sequence_tests;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn catalogs() -> &'static (Value, Value, Value) {
    static C: OnceLock<(Value, Value, Value)> = OnceLock::new();
    C.get_or_init(|| {
        let read = |path: &str| {
            serde_json::from_slice::<Value>(&std::fs::read(root().join(path)).unwrap()).unwrap()
        };
        let mut manifest = read("assets/manifest.json");
        let index = manifest["objects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|object| {
                (
                    object["sha256"].as_str().unwrap().to_owned(),
                    object.clone(),
                )
            })
            .collect::<serde_json::Map<_, _>>();
        manifest["_objects"] = Value::Object(index);
        for (key, file) in [
            ("_nativeUi", "native-ui"),
            ("_nativeHousing", "native-housing"),
            ("_nativeFortune", "native-fortune"),
            ("_nativeSchool", "native-school"),
            ("_nativeAllocation", "native-allocation"),
            ("_nativeProfile", "native-profile"),
        ] {
            manifest[key] = read(&format!("assets/catalog/{file}.json"));
        }
        (
            manifest,
            read("assets/catalog/maps.json"),
            read("assets/catalog/rules.json"),
        )
    })
}
fn content() -> SceneContent<'static> {
    let (m, mp, r) = catalogs();
    SceneContent {
        manifest: m,
        maps: mp,
        rules: r,
    }
}

#[test]
fn eight_save_positions_preserve_original_rows_and_modal_hit_targets() {
    let c = content();
    let mut ui = PresentationState {
        screen: Screen::Saves,
        ..Default::default()
    };
    ui.saves.parent_return = Screen::Options;
    ui.saves.mode = NativeSaveMode::Save;
    ui.saves.ready = true;
    ui.saves.can_save = true;
    ui.saves.slots=json!((0..8).map(|slot|json!({"occupied":true,"valid":true,"name":format!("存档角色{slot}"),"title":format!("存档角色{slot} 2026年11月13日"),"savedAt":"2026-11-02T01:00:00.000Z"})).collect::<Vec<_>>());
    let frame = compose(&c, &Value::Null, &ui);
    for back in a(&c.rules["optionsRendering"]["save"], "/back") {
        assert!(
            frame
                .required_resources
                .iter()
                .any(|resource| resource == s(back, "/resource"))
        );
    }
    assert_eq!(
        frame
            .controls
            .iter()
            .filter(|control| control.id == "save-import")
            .count(),
        1
    );
    assert_eq!(
        frame
            .controls
            .iter()
            .filter(|control| control.id == "save-export")
            .count(),
        1
    );
    for slot in 0..8 {
        let row = frame
            .controls
            .iter()
            .find(|control| control.id == format!("save-slot-{slot}"))
            .unwrap();
        assert_eq!(row.bounds.y, 71 + slot * 36);
        assert_eq!(
            frame
                .texts
                .iter()
                .find(|text| text.id == format!("save-slot-{slot}-text"))
                .unwrap()
                .text,
            format!("存档角色{slot} 2026年11月13日")
        );
    }
    let enabled: Vec<_> = frame
        .controls
        .iter()
        .filter(|control| control.enabled)
        .collect();
    for (index, left) in enabled.iter().enumerate() {
        for right in enabled.iter().skip(index + 1) {
            let a = left.bounds;
            let b = right.bounds;
            assert!(
                a.x + a.width as i32 <= b.x
                    || b.x + b.width as i32 <= a.x
                    || a.y + a.height as i32 <= b.y
                    || b.y + b.height as i32 <= a.y,
                "overlapping controls: {} and {}",
                left.id,
                right.id
            );
        }
    }
    ui.saves.selected = 0;
    let automatic = compose(&c, &Value::Null, &ui);
    assert!(
        automatic
            .controls
            .iter()
            .find(|control| control.id == "save-selected")
            .unwrap()
            .enabled
    );
    ui.saves.confirm = true;
    let modal = compose(&c, &Value::Null, &ui);
    assert_eq!(
        modal
            .controls
            .iter()
            .filter(|control| control.enabled)
            .count(),
        2
    );
    if let Some(directory) = std::env::var_os("VIRTUAL_LIFE_QA_IMAGE_DIR") {
        let directory = std::path::PathBuf::from(directory);
        std::fs::create_dir_all(&directory).unwrap();
        let mut bank = crate::pixels::ImageBank::default();
        let bytes = |resource: &str| {
            let sha = s(&c.manifest["resources"][resource], "/sha256");
            let object = c.manifest["objects"]
                .as_array()
                .unwrap()
                .iter()
                .find(|object| object["sha256"] == sha)
                .unwrap();
            std::fs::read(root().join(s(object, "/path"))).unwrap()
        };
        for sprite in &frame.sprites {
            bank.insert(sprite.resource_id.clone(), bytes(&sprite.resource_id));
        }
        let metadata: Value = serde_json::from_slice(
            &std::fs::read(root().join("assets/catalog/glyphs.json")).unwrap(),
        )
        .unwrap();
        let mut glyphs: crate::pixels::GlyphAtlas = serde_json::from_value(metadata).unwrap();
        glyphs
            .set_pixels(bytes(crate::font::UI_FONT_RESOURCE))
            .unwrap();
        bank.glyphs = Some(glyphs);
        for (name, frame) in [("save-slots.bmp", frame), ("save-confirm.bmp", modal)] {
            let mut canvas = crate::pixels::PixelCanvas::default();
            canvas.compose(&frame, &mut bank);
            let mut bmp = vec![0; 54];
            bmp[0..2].copy_from_slice(b"BM");
            bmp[2..6].copy_from_slice(&(54 + canvas.rgba.len() as u32).to_le_bytes());
            bmp[10..14].copy_from_slice(&54u32.to_le_bytes());
            bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
            bmp[18..22].copy_from_slice(&640i32.to_le_bytes());
            bmp[22..26].copy_from_slice(&(-480i32).to_le_bytes());
            bmp[26..28].copy_from_slice(&1u16.to_le_bytes());
            bmp[28..30].copy_from_slice(&32u16.to_le_bytes());
            for pixel in canvas.rgba.chunks_exact(4) {
                bmp.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
            }
            std::fs::write(directory.join(name), bmp).unwrap();
        }
    }
}
fn fixture(name: &str) -> Value {
    let v: Value = serde_json::from_slice(
        &std::fs::read(root().join(format!("tests/fixtures/browser-{name}.json"))).unwrap(),
    )
    .unwrap();
    let mut snapshot = v["state"].clone();
    snapshot["life"] = json!({"stage":2,"profession":-1});
    snapshot["statusOverview"] = snapshot["pending"]["overview"].clone();
    snapshot["statusDetails"] = snapshot["pending"]["details"].clone();
    snapshot
}

#[test]
fn inventory_selected_name_colour_precedes_equipped_colour_in_every_tab() {
    let c = content();
    let original: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/original-map-lifecycle.json"
    )).unwrap();
    let ui = PresentationState { screen: Screen::Game, ..Default::default() };
    for (tab_index, tab) in ["ordinary", "special", "equipment"].iter().enumerate() {
        let mut snapshot = fixture("inventory");
        snapshot["pending"]["state"]["tab"] = json!(tab);
        snapshot["pending"]["state"]["entries"] = json!([
            {"id":0,"frame":0,"equipped":true},
            {"id":3,"frame":0,"equipped":false},
            {"id":6,"frame":0,"equipped":true},
        ]);
        snapshot["pending"]["equipped"] = json!([0,-1,6,-1,-1,-1]);
        for selected in 0..3 {
            snapshot["pending"]["state"]["selectedIndex"] = json!(selected);
            let frame = compose(&c, &snapshot, &ui);
            for row in 0..3 {
                let label = frame.texts.iter().find(|text| text.id == format!("inventory-name-{row}")).unwrap();
                let expected = if row == selected {
                    original["inventoryNameColours"]["selectedPaletteIndices"][tab_index].as_u64().unwrap() as u8
                } else if *tab == "equipment" && row != 1 { 211 } else { 255 };
                assert_eq!(label.palette_index, Some(expected), "{tab}: selected {selected}, row {row}");
                assert!(matches!(label.font, TextFont::Original));
            }
        }
    }
}
#[test]
fn inventory_confirmation_uses_native_yes_no_keys_without_activating_the_panel_behind_it() {
    let c = content();
    let ui = PresentationState { screen: Screen::Game, ..Default::default() };
    let mut snapshot = fixture("inventory");
    snapshot["pending"]["state"]["confirmDrop"] = json!(true);
    let frame = compose(&c, &snapshot, &ui);
    for (id, keys, action) in [
        ("inventory-confirm-yes", ["KeyY", "Enter"], "confirmDrop"),
        ("inventory-confirm-no", ["KeyN", "Escape"], "cancelDrop"),
    ] {
        let control = frame.controls.iter().find(|control| control.id == id).unwrap();
        assert!(control.enabled);
        assert_eq!(control.keys, keys);
        assert_eq!(control.action, game("inventoryAction", action, None));
    }
    assert!(frame.controls.iter().filter(|control| !control.id.starts_with("inventory-confirm-")).all(|control| !control.enabled));
}
fn check_resources(c: &SceneContent<'_>, frame: &SceneFrame, case: &str) {
    for resource in frame
        .sprites
        .iter()
        .map(|v| v.resource_id.as_str())
        .chain(frame.sounds.iter().map(|v| v.resource_id.as_str()))
    {
        let resolved = c.resolve(resource);
        assert!(
            c.manifest["resources"].get(&resolved).is_some(),
            "{case}: unknown original resource {resource}"
        );
    }
    for ctrl in &frame.controls {
        if let Action::Game(value) = &ctrl.action {
            let mut value = value.clone();
            value["seq"] = json!(0);
            serde_json::from_value::<virtual_life_core::GameCommand>(value)
                .unwrap_or_else(|error| panic!("{case}: invalid command {}: {error}", ctrl.id));
        }
    }
}

#[test]
fn native_scene_fixtures_reference_only_verified_original_resources() {
    let c = content();
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    for name in [
        "battle",
        "competition",
        "controlled-dice",
        "ending-loss",
        "ending-win",
        "final-battle",
        "final-combat",
        "final-shop",
        "fire",
        "firebee",
        "fist",
        "gas",
        "inventory",
        "relationship",
        "spirit-slots",
        "status",
    ] {
        let snapshot = fixture(name);
        update_presentation(&c, &snapshot, &mut ui, 16);
        let frame = compose(&c, &snapshot, &ui);
        assert!(!frame.sprites.is_empty(), "empty {name} scene");
        check_resources(&c, &frame, name);
    }
}

#[test]
fn all_spirit_encounter_backdrops_and_older_save_paths_resolve_to_original_art() {
    let c = content();
    let ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    for (spirit, number) in [3, 2, 1, 4, 5].into_iter().enumerate() {
        let original = format!("cd/data/spirit/sen-{number:02}.bmp");
        for resource in [
            original.clone(),
            format!("cd/data/spirit/sen_{number:02}.bmp"),
        ] {
            let snapshot = json!({"scene":{"backgroundResource":resource},"pending":{"kind":"choice","spirit":spirit,"options":[{"index":0,"text":"继续"}]}});
            assert_eq!(c.resolve(&resource), original);
            let frame = compose(&c, &snapshot, &ui);
            check_resources(&c, &frame, &resource);
            let backdrop = frame
                .sprites
                .iter()
                .find(|sprite| sprite.id == "spirit-description")
                .expect("spirit backdrop");
            assert_eq!(backdrop.resource_id, original);
            let bitmap = original_bitmap(&c, &original);
            assert_eq!((bitmap.width, bitmap.height), (374, 348));
            assert_eq!((backdrop.x, backdrop.y), (133, 66));
            assert_eq!(backdrop.transparent, Transparency::Index(1));
            assert!(
                !frame
                    .sprites
                    .iter()
                    .any(|sprite| sprite.id == "event-talk" || sprite.id == "event-frame")
            );
            assert_eq!(frame.controls.len(), 1);
            assert_eq!(frame.controls[0].bounds, Rect::new(0, 0, 640, 480));
        }
    }
    assert_eq!(
        c.resolve("cd/data/spirit/sen_99.bmp"),
        "cd/data/spirit/sen_99.bmp"
    );
}

#[test]
fn native_games_retain_their_original_ready_screens_and_input_regions() {
    let c = content();
    let ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    for (name, background, help) in [
        ("gas", "install/gas/bg01.bmp", "install/gas/bg01_1.bmp"),
        (
            "fist",
            "install/fistgame/fistbg.bmp",
            "install/fistgame/fisthelp.bmp",
        ),
        ("fire", "install/fire/yao7.bmp", "install/fire/help.bmp"),
        (
            "firebee",
            "install/firebee/bg06.bmp",
            "install/firebee/bg06_1.bmp",
        ),
    ] {
        let snapshot = fixture(name);
        let frame = compose(&c, &snapshot, &ui);
        assert!(
            frame.sprites.iter().any(|sp| sp.resource_id == background),
            "{name} background"
        );
        assert!(
            frame.sprites.iter().any(|sp| sp.resource_id == help),
            "{name} original help"
        );
        assert!(
            frame
                .controls
                .iter()
                .any(|v| v.keys.iter().any(|key| key == if name == "gas" { "Enter:up" } else { "Enter" })),
            "{name} start input"
        );
    }
}

#[test]
fn floaters_keep_numeric_draw_order_on_entry_and_after_restoring_old_state() {
    let c = content();
    let snapshot = json!({"mapId":"business","mapDecorations":{"loadSerial":1}});
    let mut ui = PresentationState { screen: Screen::Game, ..Default::default() };
    clocks::initialize_map(&c, &snapshot, &mut ui);

    let order = |map: &MapAnimationState| {
        map.decorations.iter().filter(|item| item.foreground)
            .map(|item| item.id.rsplit_once('_').unwrap().1.parse::<usize>().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(order(&ui.runtime.map), (0..40).collect::<Vec<_>>());

    ui.runtime.map.decorations.sort_by(|a, b| a.id.cmp(&b.id));
    let mut restored: PresentationState = serde_json::from_value(serde_json::to_value(&ui).unwrap()).unwrap();
    clocks::initialize_map(&c, &snapshot, &mut restored);
    assert_eq!(order(&restored.runtime.map), (0..40).collect::<Vec<_>>());
    let scene = compose(&c, &snapshot, &restored);
    let lamps = scene.sprites.iter()
        .filter(|sprite| ["map-decoration-Floater_6", "map-decoration-Floater_28"].contains(&sprite.id.as_str()))
        .map(|sprite| sprite.id.as_str()).collect::<Vec<_>>();
    assert_eq!(lamps, ["map-decoration-Floater_6", "map-decoration-Floater_28"]);
}

#[test]
fn map_decorations_pause_offscreen_and_advance_once_after_a_long_frame() {
    let manifest = json!({"resources":{"cd/data/map/test/art.flc":{"sha256":"a"}},"objects":[{"sha256":"a","media":{"frames":5,"width":20,"height":20,"speedRaw":100}}]});
    let maps = json!({"maps":[{"id":"test","sourceResource":"cd/data/map/test/test.mmi","chips":[{"row":0,"column":0}],"chipOrigin":{"x":320,"y":245},"chipSize":{"width":0,"height":0},"legacySections":{"Spirit_0":{"File":"art.flc","Pos":{"signed":[10,10]},"Speed":{"signed":[10]},"Repeat":{"signed":[1]}}}}]});
    let c = SceneContent {
        manifest: &manifest,
        maps: &maps,
        rules: &Value::Null,
    };
    let mut snapshot = json!({"mapId":"test","tileId":0,"pending":null,"mapDecorations":{"mapId":"test","loadSerial":1,"delaysMs":[5000]}});
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    update_presentation(&c, &snapshot, &mut ui, 16);
    assert_eq!(ui.runtime.map.decorations[0].displayed_frame, 0);
    update_presentation(&c, &snapshot, &mut ui, 5000);
    assert_eq!(ui.runtime.map.decorations[0].displayed_frame, 1);
    ui.camera = (1000, 1000);
    update_presentation(&c, &snapshot, &mut ui, 5000);
    assert_eq!(ui.runtime.map.decorations[0].displayed_frame, 1);
    ui.camera = (0, 0);
    snapshot["pending"] = json!({"kind":"dialogue"});
    update_presentation(&c, &snapshot, &mut ui, 5000);
    assert_eq!(ui.runtime.map.decorations[0].displayed_frame, 1);
}

#[test]
fn original_bitmap_animation_metadata_and_fli_jiffy_units_are_normalized() {
    let manifest = json!({"resources":{"a.fli":{"sha256":"x"}},"objects":[{"sha256":"x","media":{"magic":"af11","frames":9,"speedRaw":5}}]});
    let c = SceneContent {
        manifest: &manifest,
        maps: &Value::Null,
        rules: &Value::Null,
    };
    let m = c.media("a.fli");
    assert_eq!(m["frameCount"], 9);
    assert_eq!(m["frameDelayMs"], 72);
}

#[test]
fn dice_and_each_original_walk_segment_have_explicit_display_frames() {
    let c = content();
    let mut snapshot = fixture("controlled-dice");
    snapshot["pending"] = Value::Null;
    let map = a(c.maps, "/maps")
        .iter()
        .find(|map| map["id"] == snapshot["mapId"])
        .unwrap();
    let from = n(&snapshot, "/tileId").max(0) as usize;
    let next = &map["chips"][from]["next"][0];
    let target = a(map, "/chips")
        .iter()
        .position(|tile| tile["row"] == next["row"] && tile["column"] == next["column"])
        .unwrap();
    let events = [
        json!({"type":"diceRolled","rolled":3}),
        json!({"type":"moved","fromTileId":from,"tiles":[target]}),
    ];
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    accept_response(&c, &snapshot, &snapshot, &events, &mut ui);
    let poses: Vec<_> = ui.runtime.sequence.as_ref().unwrap().cues.iter()
        .filter_map(|cue| cue.motion.as_ref())
        .flat_map(|motion| &motion.frames)
        .collect();
    let die = n(&c.media("install/ani/pm06a17.flc"), "/frameCount") as usize;
    assert_eq!(
        poses.iter()
            .filter(|frame| frame.die.is_some())
            .count(),
        die
    );
    let moving = poses.iter()
        .filter(|frame| frame.actor_position.is_some())
        .count();
    assert!(moving == 24 || moving == 34);
    let roll = compose(&c, &snapshot, &ui);
    assert!(roll.controls.iter().all(|control| !control.enabled));
    assert_eq!(roll.key, "map-motion");
    assert!(roll.hold_while_loading);

    advance_sequence(&mut ui);
    let movement = compose(&c, &snapshot, &ui);
    assert_eq!(movement.key, "map-motion");
    assert!(movement.hold_while_loading);
}

fn original_bitmap(c: &SceneContent<'_>, resource: &str) -> virtual_life_core::bmp::Image {
    let hash = c.manifest["resources"][resource]["sha256"]
        .as_str()
        .unwrap();
    let object = &c.manifest["_objects"][hash];
    virtual_life_core::bmp::decode(
        &std::fs::read(root().join(object["path"].as_str().unwrap())).unwrap(),
    )
    .unwrap()
}

#[test]
fn hud_geometry_and_three_frame_crops_match_cutouts_measured_from_original_artwork() {
    let c = content();
    let panel = original_bitmap(&c, "install/bmp/pm06a012.bmp");
    let indices = panel.indices.as_ref().unwrap();
    let width = panel.width as usize;
    let at = |x: usize, y: usize| indices[y * width + x];
    let mut slots = vec![];
    let mut y = 240;
    while y < 398 {
        if at(72, y) != 1 {
            y += 1;
            continue;
        }
        let top = y;
        let mut left = width;
        let mut right = 0;
        while y < 398 && at(72, y) == 1 {
            for x in 14..width {
                if at(x, y) == 1 {
                    left = left.min(x);
                    right = right.max(x);
                }
            }
            y += 1;
        }
        slots.push(Rect::new(
            512 + left as i32,
            top as i32,
            (right - left + 1) as u32,
            (y - top) as u32,
        ));
    }
    assert_eq!(slots.len(), 4);
    let snapshot = fixture("controlled-dice");
    for state in 0..3 {
        for (index, expected) in slots.iter().enumerate() {
            let id = format!("hud-{index}");
            let mut ui = PresentationState {
                screen: Screen::Game,
                ..Default::default()
            };
            if state > 0 {
                ui.hover = Some(id.clone())
            }
            if state == 2 {
                ui.pressed = Some(id.clone())
            }
            let frame = compose(&c, &snapshot, &ui);
            assert!(
                frame
                    .required_resources
                    .iter()
                    .any(|resource| resource == "install/bmp/help.bmp"),
                "HUD hover tooltip must be ready before pointer down"
            );
            let control = frame.controls.iter().find(|v| v.id == id).unwrap();
            assert_eq!(control.bounds, *expected);
            let sprite = frame.sprites.iter().find(|v| v.id == id).unwrap();
            let artwork = original_bitmap(&c, &sprite.resource_id);
            assert_eq!(artwork.width as u32, expected.width);
            assert_eq!(artwork.height as u32, expected.height * 3);
            assert_eq!(sprite.width, Some(expected.width));
            assert_eq!(sprite.height, Some(expected.height));
            assert_eq!(sprite.frame_count, Some(3));
            assert_eq!(sprite.frame, state);
        }
    }
}

#[test]
fn every_native_game_phase_and_panel_tab_keeps_valid_original_assets_and_commands() {
    let c = content();
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    let variants: [(&str, &[&str]); 7] = [
        (
            "gas",
            &[
                "ready", "help", "playing", "hit", "miss", "won", "wonWait", "lost", "lostFall",
                "reward",
            ],
        ),
        (
            "fist",
            &[
                "ready",
                "help",
                "playing",
                "resultPause",
                "won",
                "lost",
                "lostShake",
                "lostWait",
                "reward",
            ],
        ),
        ("fire", &["ready", "playing"]),
        ("firebee", &["ready", "help", "playing", "reward"]),
        (
            "relationship",
            &[
                "main",
                "meet",
                "question",
                "notice",
                "dates",
                "dateConfirm",
                "marriages",
                "marriageConfirm",
            ],
        ),
        ("inventory", &["ordinary", "special", "equipment"]),
        (
            "status",
            &["overview", "skills", "careerHistory", "house", "investment"],
        ),
    ];
    for (name, phases) in variants {
        for phase in phases {
            let mut snapshot = fixture(name);
            let field = if name == "status" {
                "page"
            } else if name == "inventory" {
                "tab"
            } else {
                "phase"
            };
            snapshot["pending"]["state"][field] = json!(phase);
            if name == "relationship" && *phase == "question" {
                snapshot["pending"]["question"] =
                    json!({"prompt":"问题","answers":["甲","乙","丙"]});
            }
            if name == "inventory" {
                snapshot["pending"]["state"]["entries"] = json!([{ "id":0,"frame":0 }]);
            }
            update_presentation(&c, &snapshot, &mut ui, 16);
            let frame = compose(&c, &snapshot, &ui);
            check_resources(&c, &frame, &format!("{name}/{phase}"));
        }
    }
}

#[test]
fn held_controls_and_hammer_strikes_preserve_pointer_down_and_release_semantics() {
    let c = content();
    let ui = PresentationState {
        screen: Screen::Game,
        pointer: (230, 150),
        ..Default::default()
    };
    for name in ["fist", "firebee"] {
        let mut snapshot = fixture(name);
        snapshot["pending"]["state"]["phase"] = json!("playing");
        let frame = compose(&c, &snapshot, &ui);
        for side in ["left", "right"] {
            let ctrl = frame
                .controls
                .iter()
                .find(|v| v.id == format!("{name}-{side}"))
                .unwrap();
            assert!(ctrl.on_press.is_some());
            assert!(ctrl.on_release.is_some());
        }
    }
    let snapshot = json!({"pending":{"kind":"minigame","game":"hammer","state":{"phase":"playing","targets":[{"x":100,"y":100,"phase":0,"kind":0,"impactUntil":null,"scoreFrame":null}]}}});
    let frame = compose(&c, &snapshot, &ui);
    for id in ["hammer-field", "hammer-hole-0"] {
        assert!(
            frame
                .controls
                .iter()
                .find(|v| v.id == id)
                .unwrap()
                .on_press
                .is_some(),
            "{id}"
        );
    }
}

#[test]
fn longest_original_n1_dialogue_draws_all_five_bitmap_rows_without_clipping() {
    let c = content();
    let events: Value =
        serde_json::from_slice(&std::fs::read(root().join("assets/catalog/events.json")).unwrap())
            .unwrap();
    let raw = a(&events, "/dialogues/records")
        .iter()
        .find(|v| n(v, "/id") == 13110)
        .unwrap();
    let parsed = virtual_life_core::legacy_vm::split_dialogue(s(raw, "/text"));
    let speaker = match parsed.speaker {
        Some(virtual_life_core::legacy_vm::DialogueSpeaker::Player) => "测试".into(),
        Some(virtual_life_core::legacy_vm::DialogueSpeaker::Named { name }) => name,
        None => String::new(),
    };
    let snapshot = json!({"scene":{},"pending":{
        "kind":"dialogue","text":parsed.text,"speaker":speaker,"leftPortraitId":0
    }});
    let mut frame = SceneFrame::default();
    map::event(&mut frame, &c, &snapshot, &PresentationState::default(), None);
    let lines: Vec<_> = frame
        .texts
        .iter()
        .filter(|t| t.id.starts_with("event-text-"))
        .collect();
    assert_eq!(lines.len(), 5);
    assert_eq!(lines[4].bounds.y, 396);
    for line in &lines {
        assert!(matches!(line.font, TextFont::N1Bytes(_)));
        assert!(line.bounds.y + 16 <= 416);
    }
    let mut bank = crate::pixels::ImageBank::default();
    for resource in [
        "install/font/ascfont.16",
        "install/font/stdfont.16",
        "install/bmp/frame.bmp",
    ] {
        let sha = &c.manifest["resources"][resource]["sha256"];
        let object = a(c.manifest, "/objects")
            .iter()
            .find(|object| object["sha256"] == *sha)
            .unwrap();
        bank.insert(
            resource.into(),
            std::fs::read(root().join(s(object, "/path"))).unwrap(),
        );
    }
    let ascii = bank.bytes("install/font/ascfont.16").unwrap();
    let chinese = bank.bytes("install/font/stdfont.16").unwrap();
    let palette = bank.palette("install/bmp/frame.bmp").unwrap();
    // Independent oracle follows original byte slicing and bitmap bit loops;
    // it does not use the scene's text layout or its glyph renderer.
    let mut expected = vec![0; 640 * 480 * 4];
    for alpha in expected.iter_mut().skip(3).step_by(4) {
        *alpha = 255;
    }
    let mut draw = |bytes: &[u8], mut x: usize, y: usize, color: [u8; 4]| {
        let mut i = 0;
        while i < bytes.len() {
            let (font, start, width, row_bytes) = if bytes[i] < 0xa1 {
                (&ascii[..], bytes[i] as usize * 16, 8, 1)
            } else {
                let a = bytes[i] as usize;
                let b = bytes[i + 1] as usize;
                (&chinese[..], ((a - 0xa1) * 94 + b - 0xa1) * 32, 16, 2)
            };
            for gy in 0..16 {
                for gx in 0..width {
                    if font[start + gy * row_bytes + gx / 8] & (128 >> (gx % 8)) != 0 {
                        let p = ((y + gy) * 640 + x + gx) * 4;
                        expected[p..p + 4].copy_from_slice(&color);
                    }
                }
            }
            i += row_bytes;
            x += width;
        }
    };
    let (body, _, bad) = encoding_rs::GBK.encode(s(&snapshot, "/pending/text"));
    assert!(!bad);
    assert_eq!(body.len(), 160);
    for (row, start) in [0, 32, 68, 104, 140].into_iter().enumerate() {
        let count = if row == 0 { 32 } else { 36 };
        draw(
            &body[start..(start + count).min(body.len())],
            if row == 0 { 204 } else { 172 },
            if row == 0 { 324 } else { 324 + row * 18 },
            palette[255],
        );
    }
    if !speaker.is_empty() {
        let (bytes, _, bad) = encoding_rs::GBK.encode(&speaker);
        assert!(!bad);
        draw(&bytes, 172, 306, palette[1]);
    }
    frame.sprites.clear();
    frame.sounds.clear();
    frame.controls.clear();
    let mut canvas = crate::pixels::PixelCanvas::default();
    canvas.compose(&frame, &mut bank);
    assert_eq!(
        canvas.rgba, expected,
        "The longest real dialogue, including its final row, must match the original bitmap glyph pixels"
    );
}

#[test]
fn n1_dialogue_raster_matches_optical_executable_at_gbk_boundaries() {
    use sha2::{Digest, Sha256};

    let c = content();
    let events: Value = serde_json::from_str(include_str!("../../../../assets/catalog/events.json")).unwrap();
    let mut bank = crate::pixels::ImageBank::default();
    for resource in ["install/font/ascfont.16", "install/font/stdfont.16", "install/bmp/frame.bmp"] {
        let hash = c.manifest["resources"][resource]["sha256"].as_str().unwrap();
        let path = c.manifest["_objects"][hash]["path"].as_str().unwrap();
        bank.insert(resource.into(), std::fs::read(root().join(path)).unwrap());
    }
    let palette = bank.palette("install/bmp/frame.bmp").unwrap();
    let mut canvas = crate::pixels::PixelCanvas::default();
    // SHA-256 of the index pixels in the 308×112 surface after executing
    // optical EXE 00409D70 and 0040E580 with a cleared surface and 流程回归.
    for (id, expected) in [
        (203, "db9c260645fc2f77026ba8c2b67ceb07ba85e2bfef518f4ef835b5fa1f40d552"),
        (1362, "f24a08efe99af637d6e94b72a2afd3c59f527f9cae61faee04432fcddeffb526"),
        (13244, "0928280c04d01c12260df9ca5f638aa59e063a6bf7d9ef1d79b29be16bec53f2"),
        (850, "1a1c8c2d160a48d949ddc65a76397c34133a4f4c2c57ee2df94720759901a431"),
    ] {
        let raw = a(&events, "/dialogues/records").iter().find(|v| n(v, "/id") == id).unwrap();
        let parsed = virtual_life_core::legacy_vm::split_dialogue(s(raw, "/text"));
        let speaker = match parsed.speaker {
            Some(virtual_life_core::legacy_vm::DialogueSpeaker::Player) => "流程回归".into(),
            Some(virtual_life_core::legacy_vm::DialogueSpeaker::Named { name }) => name,
            None => String::new(),
        };
        let snapshot = json!({"scene":{},"pending":{
            "kind":"dialogue","text":parsed.text,"speaker":speaker,"leftPortraitId":0
        }});
        let mut frame = SceneFrame::default();
        map::event(&mut frame, &c, &snapshot, &PresentationState::default(), None);
        frame.sprites.clear();
        canvas.compose(&frame, &mut bank);
        let mut mask = Vec::with_capacity(308 * 112);
        for y in 304..416 {
            let start = (y * 640 + 166) * 4;
            mask.extend(canvas.rgba[start..start + 308 * 4].chunks_exact(4).map(|pixel| {
                if pixel == palette[255] { 255 }
                else if pixel == palette[1] { 1 }
                else { 0 }
            }));
        }
        let actual: String = Sha256::digest(mask).iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(actual, expected, "dialogue {id}");
    }
}

#[test]
fn public_n1_choice_draws_and_submits_the_real_selected_branch() {
    let c = content();
    let fixture: Value = serde_json::from_slice(
        &std::fs::read(root().join("tests/fixtures/bevy-n1-choice.json")).unwrap(),
    )
    .unwrap();
    let save = fixture["save"].as_str().unwrap();
    let mut catalog = c.maps.clone();
    catalog["rules"] = c.rules.clone();
    for name in ["events", "questionnaires"] {
        catalog[name] = serde_json::from_slice::<Value>(
            &std::fs::read(root().join(format!("assets/catalog/{name}.json"))).unwrap(),
        )
        .unwrap();
    }
    let mut actual = virtual_life_core::GameSession::from_content(catalog.clone()).unwrap();
    assert!(actual.restore(save).ok);
    let mut expected = virtual_life_core::GameSession::from_content(catalog).unwrap();
    assert!(expected.restore(save).ok);
    let snapshot = serde_json::to_value(actual.snapshot()).unwrap();
    let options = a(&snapshot, "/pending/options");
    assert!(options.len() >= 2 && options.iter().all(|v| v["nodeId"].is_i64()));
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    let render = |ui: &PresentationState| {
        let mut f = SceneFrame::default();
        map::event(&mut f, &c, &snapshot, ui, None);
        f
    };
    let (scope, previous) = map::event_choice_selection(&snapshot, &ui, options.len());
    assert_eq!(previous, 0);
    ui.runtime.n1_choice_arrow_row = Some(previous);
    ui.profile["_eventChoice"] = map::event_choice_value(&scope, 1);
    let previous_frame = render(&ui);
    assert_eq!(previous_frame.sprites.iter().find(|s| s.id == "event-selector").unwrap().y, 320);
    assert_eq!(
        actual.save(),
        expected.save(),
        "Cycling the cursor cannot consume a game command or RNG draw"
    );
    let restored_ui: PresentationState =
        serde_json::from_value(serde_json::to_value(&ui).unwrap()).unwrap();
    let frame = render(&restored_ui);
    let arrow = frame
        .sprites
        .iter()
        .find(|s| s.id == "event-selector")
        .unwrap();
    assert_eq!((arrow.x, arrow.y), (176, 344));
    assert_eq!(arrow.resource_id, "install/ani/select.flc");
    assert!(frame.requests.iter().any(|r| matches!(r, SceneRequest::CursorHidden(true))));
    for (i, option) in options.iter().enumerate() {
        let text = frame
            .texts
            .iter()
            .find(|v| v.id == format!("choice-{i}"))
            .unwrap();
        assert_eq!((text.bounds.x, text.bounds.y), (210, 324 + i as i32 * 24));
        assert_eq!(text.text, s(option, "/text"));
        assert!(matches!(text.font, TextFont::Original));
        assert!(frame.controls.iter().find(|c| c.id == format!("choice-{i}")).unwrap().touch_only);
    }
    let submit = frame
        .controls
        .iter()
        .find(|v| v.id == "event-choice-submit")
        .unwrap();
    assert!(submit.keys.is_empty());
    let Action::Game(mut command) = submit.action.clone() else {
        panic!("Enter must submit a real core command")
    };
    command["seq"] = json!(0);
    let response = actual.send(serde_json::from_value(command).unwrap());
    assert!(response.ok, "N1 UI submission failed: {:?}", response.error);
    let expected = expected.send(virtual_life_core::GameCommand::ChooseOption {
        seq: 0,
        index: n(&options[1], "/index") as usize,
    });
    assert!(expected.ok);
    assert_eq!(
        serde_json::to_value(response.snapshot).unwrap(),
        serde_json::to_value(expected.snapshot).unwrap(),
        "The cursor must commit the same original branch as its real option index"
    );
}

#[test]
fn public_minigame_reward_skip_finishes_its_original_counting_panels() {
    let c = content();
    let fixture: Value = serde_json::from_slice(
        &std::fs::read(root().join("tests/fixtures/bevy-battle-controls.json")).unwrap(),
    )
    .unwrap();
    let mut catalog = c.maps.clone();
    catalog["rules"] = c.rules.clone();
    for name in ["events", "questionnaires"] {
        catalog[name] = serde_json::from_slice::<Value>(
            &std::fs::read(root().join(format!("assets/catalog/{name}.json"))).unwrap(),
        )
        .unwrap();
    }
    let mut session = virtual_life_core::GameSession::from_content(catalog).unwrap();
    assert!(
        session
            .restore(fixture["cases"]["gasReward"]["save"].as_str().unwrap())
            .ok
    );
    let mut count = 0;
    for _ in 0..8 {
        let snapshot = serde_json::to_value(session.snapshot()).unwrap();
        if s(&snapshot, "/pending/kind") != "minigame"
            || s(&snapshot, "/pending/state/phase") != "reward"
        {
            break;
        }
        for _ in 0..3 {
            if n(
                &serde_json::to_value(session.snapshot()).unwrap(),
                "/pending/state/reward/valuePhase",
            ) == 2
            {
                break;
            }
            assert!(
                session
                    .frame(virtual_life_core::FrameStep { elapsed_ms: 1601 })
                    .ok
            );
        }
        let snapshot = serde_json::to_value(session.snapshot()).unwrap();
        assert_eq!(n(&snapshot, "/pending/state/reward/valuePhase"), 2);
        let mut frame = SceneFrame::default();
        minigames::compose(&mut frame, &c, &snapshot, &PresentationState::default());
        let control = frame
            .controls
            .iter()
            .find(|v| v.id == "minigame-finish-reward")
            .unwrap();
        assert!(control.keys.iter().any(|key| key == "Escape:up"));
        assert!(control.keys.iter().any(|key| key == "MouseRight"));
        let Action::Game(mut command) = control.action.clone() else {
            panic!("Reward input must dispatch to the core")
        };
        command["seq"] = json!(0);
        let response = session.send(serde_json::from_value(command).unwrap());
        assert!(
            response.ok,
            "Minigame reward input rejected: {:?}",
            response.error
        );
        assert!(
            session
                .frame(virtual_life_core::FrameStep { elapsed_ms: 16 })
                .ok
        );
        assert_eq!(
            n(
                &serde_json::to_value(session.snapshot()).unwrap(),
                "/pending/state/reward/valuePhase"
            ),
            3
        );
        assert!(
            session
                .frame(virtual_life_core::FrameStep { elapsed_ms: 1501 })
                .ok
        );
        count += 1;
    }
    let snapshot = serde_json::to_value(session.snapshot()).unwrap();
    assert!(count > 0);
    assert!(
        s(&snapshot, "/pending/game") != "gas" || s(&snapshot, "/pending/state/phase") != "reward"
    );
}

#[test]
fn native_light_columns_draw_only_terrain_and_player_with_original_first_and_last_frames() {
    let c = content();
    let snapshot = json!({"mapId":"park","tileId":0,"life":{"stage":0,"profession":-1},"player":{"sex":"male"},"stats":{"maxHp":100}});
    let ui = PresentationState::default();
    for (kind, steps) in [
        (
            "light-enter",
            vec![
                (0, None, None),
                (1, Some(-200), Some(0)),
                (2, Some(-168), Some(1)),
                (12, Some(96), Some(11)),
                (33, Some(96), None),
            ],
        ),
        (
            "light-leave",
            vec![
                (0, Some(96), None),
                (1, Some(96), Some(0)),
                (8, Some(96), Some(7)),
                (9, Some(88), Some(8)),
                (10, Some(79), Some(9)),
            ],
        ),
    ] {
        for (frame, y, animation) in steps {
            let cue = NativeCue {
                kind: kind.into(),
                frame,
                data: json!({"snapshot":snapshot}),
                ..Default::default()
            };
            let mut f = SceneFrame::default();
            assert!(native_interstitial::compose(&mut f, &c, &ui, &cue));
            assert!(f.controls.is_empty() && f.texts.is_empty());
            assert!(!f.sprites.iter().any(|sp| sp.id.starts_with("hud-")
                || sp.id.starts_with("spirit-")
                || sp.id.starts_with("map-decoration-")
                || sp.id == "portrait"));
            assert_eq!(
                f.sprites
                    .iter()
                    .find(|sp| sp.id == "map-player")
                    .map(|sp| sp.y),
                y
            );
            assert_eq!(
                f.sprites
                    .iter()
                    .find(|sp| sp.id == "map-light-column")
                    .map(|sp| sp.frame),
                animation
            );
            if frame > 0 {
                assert!(
                    f.palette_sections
                        .iter()
                        .any(|(_, first, last)| (*first, *last) == (202, 254))
                );
            }
        }
    }
    let mut last = NativeCue {
        kind: "light-enter".into(),
        frame: 33,
        data: json!({"snapshot":snapshot,"clockStarted":true}),
        ..Default::default()
    };
    assert!(!native_interstitial::update(&mut last, 99));
    assert!(native_interstitial::update(&mut last, 1));
}

#[test]
fn map_transition_palette_pixels_preserve_terrain_actor_and_original_copy_boundaries() {
    let c = content();
    let shell = native_shell::data();
    assert_eq!(
        shell["light"]["enter"]["paletteRange"]["instructionBytes"],
        "68fe00000068ca00000056e830cd0300"
    );
    assert_eq!(
        shell["light"]["leave"]["paletteRange"]["instructionBytes"],
        "68fe00000068ca00000056e880ca0300"
    );
    assert_eq!(
        shell["transformation"]["paletteRange"]["instructionBytes"],
        "68fe00000068de00000056e870d30300"
    );
    assert_eq!(
        shell["actorPaletteRange"]["instructionBytes"],
        "68c900000068a2000000518b0d54644b00e8ad5b0500"
    );
    let before = json!({"mapId":"park","tileId":0,"life":{"stage":4,"profession":1},"player":{"sex":"male"},"stats":{"maxHp":100}});
    let mut after = before.clone();
    after["life"]["profession"] = json!(2);
    let ui = PresentationState::default();
    let read = |id: &str| {
        let hash = s(&c.manifest["resources"][id], "/sha256");
        std::fs::read(root().join(s(&c.manifest["_objects"][hash], "/path"))).unwrap()
    };
    // One opaque pixel per possible index makes both endpoints and untouched
    // ranges observable through the actual SceneFrame/PixelCanvas palette path.
    let mut probe = vec![0u8; 1078 + 256];
    probe[..2].copy_from_slice(b"BM");
    probe[2..6].copy_from_slice(&1334u32.to_le_bytes());
    probe[10..14].copy_from_slice(&1078u32.to_le_bytes());
    probe[14..18].copy_from_slice(&40u32.to_le_bytes());
    probe[18..22].copy_from_slice(&256u32.to_le_bytes());
    probe[22..26].copy_from_slice(&1u32.to_le_bytes());
    probe[26..28].copy_from_slice(&1u16.to_le_bytes());
    probe[28..30].copy_from_slice(&8u16.to_le_bytes());
    probe[46..50].copy_from_slice(&256u32.to_le_bytes());
    for i in 0..256 {
        probe[1078 + i] = i as u8;
    }
    let mut old_actor = String::new();
    for (kind, step, overlay, first) in [
        ("light-enter", 1, "install/ani/light01.flc", 202usize),
        ("light-leave", 1, "install/ani/light02.flc", 202),
        ("career-transformation", 1, "install/ani/light03.flc", 222),
        ("career-transformation", 36, "install/ani/light03.flc", 222),
    ] {
        let cue = NativeCue {
            kind: kind.into(),
            frame: step,
            data: json!({"snapshot":before,"before":before,"after":after}),
            ..Default::default()
        };
        let mut frame = SceneFrame::default();
        assert!(
            native_interstitial::compose(&mut frame, &c, &ui, &cue)
                || native_transformation::compose(&mut frame, &c, &ui, &cue)
        );
        let actor = frame
            .sprites
            .iter()
            .find(|sp| sp.id == "map-player")
            .unwrap()
            .resource_id
            .clone();
        if kind == "career-transformation" {
            if step == 1 {
                old_actor = actor.clone();
            } else {
                assert_ne!(actor, old_actor);
            }
        }
        let terrain = frame.palette.clone().unwrap();
        let mut bank = crate::pixels::ImageBank::default();
        for id in [&terrain, &actor, &overlay.to_owned()] {
            bank.insert(id.clone(), read(id));
        }
        let terrain_colors = bank.palette(&terrain).unwrap();
        let actor_colors = bank.palette(&actor).unwrap();
        let effect_colors = bank.palette(overlay).unwrap();
        assert_ne!(terrain_colors[162..202], actor_colors[162..202]);
        bank.insert("palette-boundary-probe".into(), probe.clone());
        frame.sprites = vec![SceneSprite {
            resource_id: "palette-boundary-probe".into(),
            transparent: Transparency::Opaque,
            ..Default::default()
        }];
        frame.texts.clear();
        frame.fills.clear();
        let mut canvas = crate::pixels::PixelCanvas::default();
        canvas.compose(&frame, &mut bank);
        for index in 0..256 {
            let expected = if (162..=201).contains(&index) {
                actor_colors[index]
            } else if (first..=254).contains(&index) {
                effect_colors[index]
            } else {
                terrain_colors[index]
            };
            assert_eq!(
                &canvas.rgba[index * 4..index * 4 + 4],
                &expected,
                "{kind}/{step} palette index {index}"
            );
        }
    }
}

#[test]
fn n1_return_zoom_expands_the_same_captured_frame_across_domain_responses() {
    let c = content();
    let mut ui = PresentationState {
        screen: Screen::Game,
        camera: (219, 1148),
        ..Default::default()
    };
    let before = json!({"mapId":"park","tileId":0,"lastSeq":1,"phase":"playing","life":{"stage":0,"profession":-1},"player":{"sex":"male"},"stats":{"money":5,"maxHp":100}});
    events::accept(
        &c,
        &before,
        &before,
        &[json!({"type":"eventSceneEntered","context":before})],
        &mut ui,
    );
    events::update(&c, &mut ui, 0);
    assert!(ui.runtime.event_map_frame.is_some());
    let terrain = |frame: &SceneFrame| {
        frame.sprites.iter().filter(|sprite| {
            sprite.id.strip_prefix("map-").is_some_and(|index| index.parse::<usize>().is_ok())
        }).map(|sprite| (sprite.id.clone(), sprite.x, sprite.y)).collect::<Vec<_>>()
    };
    let mut expected_view = SceneFrame::default();
    map::compose(&mut expected_view, &c, &before, &ui);
    assert!(!terrain(&expected_view).is_empty());
    assert_eq!(terrain(ui.runtime.event_map_frame.as_ref().unwrap()), terrain(&expected_view));
    let old_money = ui
        .runtime
        .event_map_frame
        .as_ref()
        .unwrap()
        .texts
        .iter()
        .find(|text| text.id == "money")
        .unwrap()
        .text
        .clone();
    assert_eq!(old_money, "5");
    events::advance(&mut ui);
    let mut after = before.clone();
    after["stats"]["money"] = json!(1000);
    after["lastSeq"] = json!(2);
    events::accept(
        &c,
        &after,
        &after,
        &[json!({"type":"eventSceneLeft","context":after})],
        &mut ui,
    );
    events::update(&c, &mut ui, 0);
    let mut f = SceneFrame::default();
    assert!(events::compose(&mut f, &c, &ui));
    assert_eq!(terrain(&f), terrain(&expected_view));
    assert_eq!(
        f.texts.iter().find(|text| text.id == "money").unwrap().text,
        "5"
    );
    for _ in 0..42 {
        events::update(&c, &mut ui, 1000);
    }
    assert!(!events::blocking(&ui));
    assert!(ui.runtime.event_map_frame.is_none());
}

#[test]
fn native_cursors_leave_no_partial_bitmap_at_negative_pointer_sentinels() {
    let c = content();
    let mut ui = PresentationState::default();
    for screen in [
        Screen::Menu,
        Screen::MainOptions,
        Screen::Saves,
        Screen::Options,
    ] {
        ui.screen = screen;
        for point in [(-1, -1), (-1, 50), (50, -1), (640, 50), (50, 480)] {
            ui.pointer = point;
            let f = compose(&c, &Value::Null, &ui);
            assert!(
                f.sprites
                    .iter()
                    .filter(|sp| sp.id.ends_with("cursor"))
                    .all(|sp| (sp.x, sp.y) == (-1000, -1000))
            );
        }
    }
}

#[test]
fn overview_marker_and_border_pixels_use_hud_colours_without_changing_other_indices() {
    let c = content();
    let read = |id: &str| {
        let hash = s(&c.manifest["resources"][id], "/sha256");
        std::fs::read(root().join(s(&c.manifest["_objects"][hash], "/path"))).unwrap()
    };
    // Read the original BMP table directly; ImageBank's selected palette is
    // the subject under test, not the colour oracle. FLC indices still use
    // the existing decoder, so this does not certify an original GUI capture.
    let original_palette = |id: &str| -> [[u8; 4]; 256] {
        let bytes = read(id);
        assert_eq!(&bytes[..2], b"BM");
        assert_eq!(u16::from_le_bytes(bytes[28..30].try_into().unwrap()), 8);
        let start = 14 + u32::from_le_bytes(bytes[14..18].try_into().unwrap()) as usize;
        std::array::from_fn(|index| {
            let at = start + index * 4;
            [bytes[at + 2], bytes[at + 1], bytes[at], 255]
        })
    };
    let hud_id = "install/bmp/pm06a010.bmp";
    let hud = original_palette(hud_id);
    let terrain_id = s(&c.rules["mapOverview"]["maps"][0]["tiles"][0], "/resource");
    let terrain = original_palette(terrain_id);
    let gdi: Value = serde_json::from_slice(
        &std::fs::read(root().join("tests/fixtures/original-native-overview-gdi.json")).unwrap(),
    )
    .unwrap();
    let original_context = &gdi["maps"]["park"]["characters"][0];
    let shared: Vec<[u8; 4]> = a(
        &gdi["palettes"][n(original_context, "/palette") as usize],
        "/rgba",
    )
    .chunks_exact(4)
    .map(|color| std::array::from_fn(|i| color[i].as_u64().unwrap() as u8))
    .collect();
    assert_eq!(shared.len(), 256);
    assert_ne!(hud[242..247], terrain[242..247]);
    assert_eq!(
        hud[242..247]
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        5
    );
    let snapshot = json!({
        "mapId":"park", "tileId":0, "phase":"playing",
        "life":{"stage":0,"traveling":false},
        "spirits":{"active":null,"positions":[
            {"column":1,"row":2},{"column":3,"row":4},
            {"column":5,"row":6},{"column":7,"row":8},
            {"column":9,"row":10}
        ]}
    });
    let mut ui = PresentationState {
        screen: Screen::MapOverview,
        camera: (300, 240),
        ..Default::default()
    };
    let mut bank = crate::pixels::ImageBank::default();
    bank.insert(hud_id.into(), read(hud_id));
    bank.insert(terrain_id.into(), read(terrain_id));
    let palette_frame = compose(&c, &snapshot, &ui);
    for id in palette_frame
        .palette
        .iter()
        .chain(palette_frame.palette_sections.iter().map(|(id, _, _)| id))
    {
        if !bank.has(id) {
            bank.insert(id.clone(), read(id));
        }
    }
    for marker in a(&c.rules["mapOverview"], "/markers") {
        let id = s(marker, "/resource");
        bank.insert(id.into(), read(id));
        assert_eq!(bank.frame_count(id), Some(13));
    }
    let marker_ids = [
        "overview-player",
        "overview-spirit-0",
        "overview-spirit-1",
        "overview-spirit-2",
        "overview-spirit-3",
        "overview-spirit-4",
    ];
    let mut colored_pixels = [0usize; 6];
    for number in 0..13 {
        ui.runtime.overview_frame = number;
        let frame = compose(&c, &snapshot, &ui);
        for (marker_number, id) in marker_ids.iter().enumerate() {
            let sprite = frame
                .sprites
                .iter()
                .find(|sprite| sprite.id == *id)
                .unwrap();
            assert_eq!(sprite.frame, number);
            assert_eq!(sprite.transparent, Transparency::FirstPixel);
            let decoded = bank.image(&sprite.resource_id, number).unwrap();
            let indices = decoded.indices.as_ref().unwrap();
            assert_eq!(indices[0], 1);
            // Preserve the actual composed sprite and palette settings, but
            // isolate and move it to expose every pixel without occlusion.
            let mut isolated = frame.clone();
            isolated.sprites.retain(|sprite| sprite.id == *id);
            isolated.sprites[0].x = 80;
            isolated.sprites[0].y = 80;
            isolated.fills.clear();
            isolated.texts.clear();
            let mut canvas = crate::pixels::PixelCanvas::default();
            canvas.compose(&isolated, &mut bank);
            for y in 0..decoded.height as usize {
                for x in 0..decoded.width as usize {
                    let index = indices[y * decoded.width as usize + x] as usize;
                    if index == 1 {
                        continue;
                    }
                    assert!(index == 0 || index == 255 || (222..=254).contains(&index));
                    let at = ((80 + y) * 640 + 80 + x) * 4;
                    assert_eq!(
                        &canvas.rgba[at..at + 4],
                        &hud[index],
                        "{id} frame {number}, pixel {x},{y}, palette index {index}"
                    );
                    colored_pixels[marker_number] += usize::from((222..=254).contains(&index));
                }
            }
        }
    }
    assert!(colored_pixels.into_iter().all(|count| count > 0));
    for color in 0..5 {
        ui.runtime.overview_color = color;
        let mut frame = compose(&c, &snapshot, &ui);
        frame.sprites.clear();
        frame.texts.clear();
        assert_eq!(frame.fills.len(), 4);
        let mut canvas = crate::pixels::PixelCanvas::default();
        canvas.compose(&frame, &mut bank);
        for edge in &frame.fills {
            assert_eq!(edge.palette_index, Some(242 + color));
            for y in edge.bounds.y..edge.bounds.y + edge.bounds.height as i32 {
                for x in edge.bounds.x..edge.bounds.x + edge.bounds.width as i32 {
                    assert!((0..640).contains(&x) && (0..480).contains(&y));
                    let at = (y as usize * 640 + x as usize) * 4;
                    assert_eq!(&canvas.rgba[at..at + 4], &hud[242 + color as usize]);
                }
            }
        }
    }
    // Probe all 256 entries against the independently recorded shared palette,
    // including both actor/portrait boundaries and the reserved 0, 1 and 255.
    let mut probe = vec![0u8; 1078 + 256];
    probe[..2].copy_from_slice(b"BM");
    probe[2..6].copy_from_slice(&1334u32.to_le_bytes());
    probe[10..14].copy_from_slice(&1078u32.to_le_bytes());
    probe[14..18].copy_from_slice(&40u32.to_le_bytes());
    probe[18..22].copy_from_slice(&256u32.to_le_bytes());
    probe[22..26].copy_from_slice(&1u32.to_le_bytes());
    probe[26..28].copy_from_slice(&1u16.to_le_bytes());
    probe[28..30].copy_from_slice(&8u16.to_le_bytes());
    probe[46..50].copy_from_slice(&256u32.to_le_bytes());
    for index in 0..256 {
        probe[1078 + index] = index as u8;
    }
    bank.insert("overview-palette-boundaries".into(), probe);
    let mut frame = compose(&c, &snapshot, &ui);
    frame.sprites = vec![SceneSprite {
        resource_id: "overview-palette-boundaries".into(),
        transparent: Transparency::Opaque,
        ..Default::default()
    }];
    frame.fills.clear();
    frame.texts.clear();
    let mut canvas = crate::pixels::PixelCanvas::default();
    canvas.compose(&frame, &mut bank);
    for index in 0..256 {
        assert_eq!(
            &canvas.rgba[index * 4..index * 4 + 4],
            &shared[index],
            "overview palette index {index}"
        );
    }
}
