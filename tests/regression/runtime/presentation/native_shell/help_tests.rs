use super::*;

fn content() -> SceneContent<'static> {
    static C: OnceLock<(Value, Value, Value)> = OnceLock::new();
    let (manifest, maps, rules) = C.get_or_init(|| {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |path| {
            serde_json::from_slice(&virtual_life_integration::read(root.join(path)).unwrap())
                .unwrap()
        };
        (
            read("assets/manifest.json"),
            read("assets/catalog/maps.json"),
            read("assets/catalog/rules.json"),
        )
    });
    SceneContent {
        manifest,
        maps,
        rules,
    }
}

fn resource(c: &SceneContent<'_>, id: &str) -> Vec<u8> {
    let hash = &c.manifest["resources"][id]["sha256"];
    let object = a(c.manifest, "/objects")
        .iter()
        .find(|v| v["sha256"] == *hash)
        .unwrap();
    virtual_life_integration::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(s(object, "/path")),
    )
    .unwrap()
}

#[test]
fn shell_bitmaps_match_all_46_observed_gdi_constructions() {
    let c = content();
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../../fixtures/original-native-shell-gdi.json"
    ))
    .unwrap();
    let mut total = 0;
    for (kind, context) in fixture["contexts"].as_object().unwrap() {
        for (id, row) in context["images"].as_object().unwrap() {
            let mut bank = crate::pixels::ImageBank::default();
            bank.insert(id.clone(), resource(&c, id));
            let frame = SceneFrame {
                palette_rgba: Some(
                    context["targetPalette"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v.as_u64().unwrap() as u8)
                        .collect(),
                ),
                sprites: vec![SceneSprite {
                    resource_id: id.clone(),
                    transparent: Transparency::Index(1),
                    ..Default::default()
                }],
                ..Default::default()
            };
            let mut canvas = crate::pixels::PixelCanvas::default();
            canvas.compose(&frame, &mut bank);
            let mut checksum = 2166136261u32;
            for y in 0..n(row, "/height") as usize {
                for byte in &canvas.rgba[y * 640 * 4..y * 640 * 4 + n(row, "/width") as usize * 4] {
                    checksum = (checksum ^ u32::from(*byte)).wrapping_mul(16777619);
                }
            }
            assert_eq!(
                checksum,
                row["colorKeyedBlackRgbaFnv32"].as_u64().unwrap() as u32,
                "{kind}/{id}"
            );
            total += 1;
        }
    }
    assert_eq!(total, 46);
}

#[test]
fn save_and_load_confirmation_pixels_use_the_inherited_palette_and_18_installed_colors() {
    let c = content();
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../../fixtures/original-native-shell-gdi.json"
    ))
    .unwrap();
    for (mode, kind) in [
        (NativeSaveMode::Save, "save"),
        (NativeSaveMode::Load, "load"),
    ] {
        let mut ui = PresentationState {
            screen: Screen::Saves,
            pointer: (-1, -1),
            ..Default::default()
        };
        ui.saves.parent_return = Screen::Options;
        ui.saves.mode = mode;
        ui.saves.confirm = true;
        let frame = super::super::compose(&c, &json!({}), &ui);
        let id = s(
            &c.rules["optionsRendering"][kind]["confirm"],
            "/background/resource",
        );
        assert_eq!(
            frame.palette.as_deref(),
            Some(s(&c.rules["optionsRendering"], "/background/resource"))
        );
        assert_eq!(
            frame.palette_sections,
            vec![
                ("install/ani/backa.flc".into(), 162, 190),
                (id.into(), 141, 158)
            ]
        );
        let mut bank = crate::pixels::ImageBank::default();
        for sprite in &frame.sprites {
            bank.insert(
                sprite.resource_id.clone(),
                resource(&c, &sprite.resource_id),
            );
        }
        bank.insert(
            frame.palette.clone().unwrap(),
            resource(&c, frame.palette.as_ref().unwrap()),
        );
        let mut canvas = crate::pixels::PixelCanvas::default();
        canvas.compose(&frame, &mut bank);
        let raw = resource(&c, id);
        let offset = u32::from_le_bytes(raw[10..14].try_into().unwrap()) as usize;
        let target = fixture["contexts"][kind]["targetPalette"]
            .as_array()
            .unwrap();
        let mut checked = 0;
        for y in 0..149 {
            for x in 0..208 {
                let index = raw[offset + (181 - y) * 208 + x] as usize;
                if index == 1 {
                    continue;
                }
                let expected = target[index * 4..index * 4 + 4]
                    .iter()
                    .map(|v| v.as_u64().unwrap() as u8)
                    .collect::<Vec<_>>();
                let at = ((152 + y) * 640 + 212 + x) * 4;
                assert_eq!(
                    &canvas.rgba[at..at + 4],
                    expected,
                    "{kind} confirmation {x},{y}"
                );
                checked += 1;
            }
        }
        assert!(checked > 25000);
    }
}

#[test]
fn system_back_animation_pixels_preserve_the_shared_palette_in_all_five_pages() {
    let c = content();
    assert_eq!(
        data()["systemBackPaletteRange"]["instructionBytes"],
        "68be00000068a200000052e8343d0500"
    );
    for (screen, page, mode) in [
        (Screen::Options, "menu", NativeSaveMode::Save),
        (Screen::Options, "volume", NativeSaveMode::Save),
        (Screen::Saves, "", NativeSaveMode::Save),
        (Screen::Saves, "", NativeSaveMode::Load),
        (Screen::ExitConfirm, "exit", NativeSaveMode::Load),
    ] {
        let mut ui = PresentationState {
            screen,
            pointer: (-1, -1),
            ..Default::default()
        };
        ui.profile["_optionsPage"] = json!(page);
        ui.profile["_exitApplication"] = json!(false);
        ui.saves.parent_return = Screen::Options;
        ui.saves.mode = mode;
        let back_id = if screen == Screen::Saves {
            "save-back-icon"
        } else {
            "options-back"
        };
        let mut bank = crate::pixels::ImageBank::default();
        for id in [
            "install/ani/backa.flc",
            "install/ani/backb.flc",
            "install/bmp/pm06e01.bmp",
        ] {
            bank.insert(id.into(), resource(&c, id));
        }
        let mut palette = bank.palette("install/bmp/pm06e01.bmp").unwrap();
        let animation_palette = bank.palette("install/ani/backa.flc").unwrap();
        palette[162..=190].copy_from_slice(&animation_palette[162..=190]);
        assert_ne!(palette[163], [0, 0, 0, 255]);
        for (hover, count) in [(false, 6), (true, 5)] {
            ui.hover = hover.then(|| {
                if screen == Screen::Saves {
                    "save-back"
                } else {
                    "options-back"
                }
                .into()
            });
            for number in 0..count {
                ui.runtime.options_frames = [number, number];
                let frame = super::super::compose(&c, &json!({}), &ui);
                assert!(frame.palette_sections.contains(&(
                    "install/ani/backa.flc".into(),
                    162,
                    190
                )));
                for sprite in &frame.sprites {
                    bank.insert(
                        sprite.resource_id.clone(),
                        resource(&c, &sprite.resource_id),
                    );
                }
                for (id, _, _) in &frame.palette_sections {
                    bank.insert(id.clone(), resource(&c, id));
                }
                let sprite = frame.sprites.iter().find(|sp| sp.id == back_id).unwrap();
                let decoded = bank.image(&sprite.resource_id, number).unwrap();
                let indices = decoded.indices.as_ref().unwrap();
                let mut canvas = crate::pixels::PixelCanvas::default();
                canvas.compose(&frame, &mut bank);
                let mut colored = 0;
                for y in 0..decoded.height as usize {
                    for x in 0..decoded.width as usize {
                        let index = indices[y * decoded.width as usize + x] as usize;
                        if index == 1 {
                            continue;
                        }
                        let at = ((sprite.y as usize + y) * 640 + sprite.x as usize + x) * 4;
                        assert_eq!(
                            &canvas.rgba[at..at + 4],
                            &palette[index],
                            "{screen:?}/{page}/{mode:?}/{hover}/{number} {x},{y}"
                        );
                        if (162..=190).contains(&index) {
                            colored += 1;
                        }
                    }
                }
                assert!(colored > 900);
            }
        }
    }
}

#[test]
fn in_game_exit_keeps_the_original_back_sprite_and_cancel_action() {
    let c = content();
    let mut ui = PresentationState {
        screen: Screen::ExitConfirm,
        ..Default::default()
    };
    ui.profile["_exitApplication"] = json!(false);
    let frame = super::super::compose(&c, &json!({}), &ui);
    let back = frame
        .sprites
        .iter()
        .find(|sp| sp.id == "options-back")
        .unwrap();
    assert_eq!((back.x, back.y), (505, 350));
    assert_eq!(back.resource_id, "install/ani/backa.flc");
    for id in ["options-back", "exit-no"] {
        let control = frame.controls.iter().find(|v| v.id == id).unwrap();
        assert!(control.enabled);
        assert!(matches!(control.action, Action::Ui(UiAction::CancelExit)));
    }
    assert!(matches!(
        frame
            .controls
            .iter()
            .find(|v| v.id == "exit-yes")
            .unwrap()
            .action,
        Action::Ui(UiAction::ConfirmExit)
    ));
    assert!(
        !frame
            .sprites
            .iter()
            .any(|sp| sp.id == "native-confirm-background")
    );
}

#[test]
fn animated_shell_cursors_keep_two_frames_250ms_and_destination_key_one() {
    let c = content();
    for (screen, id) in [
        (Screen::Menu, "install/bmp/mpm0201.bmp"),
        (Screen::Profile, "install/bmp/mpm0301.bmp"),
        (Screen::Help, "install/bmp/mouse00.bmp"),
        (Screen::Saves, "install/bmp/mpm06e01.bmp"),
    ] {
        let mut ui = PresentationState {
            screen,
            pointer: (100, 100),
            ..Default::default()
        };
        ui.saves.parent_return = Screen::Options;
        let mut frame = SceneFrame::default();
        cursor(&mut frame, &c, &json!({}), &ui);
        let sprite = &frame.sprites[0];
        assert_eq!(sprite.resource_id, id);
        assert_eq!(sprite.frame_count, Some(2));
        assert_eq!(sprite.playback.as_ref().unwrap().interval_ms, 250);
        assert!(matches!(sprite.transparent, Transparency::Index(1)));
    }
}

#[test]
fn help_spirits_follow_original_stage_and_travel_art_and_only_available_arrows_are_drawn() {
    let maps: Value = serde_json::from_str(include_str!(
        "../../../../../framework/data/catalog/maps.json"
    ))
    .unwrap();
    let rules: Value = serde_json::from_str(include_str!(
        "../../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    let c = SceneContent {
        manifest: &Value::Null,
        maps: &maps,
        rules: &rules,
    };
    let mut ui = PresentationState {
        screen: Screen::Help,
        ..Default::default()
    };
    ui.profile["_help"] = json!({"category":4,"picturePage":0});
    for (stage, travel, map, age) in [
        (0, false, "park", 1),
        (3, false, "social", 2),
        (5, false, "lost", 4),
        (6, false, "lost", 3),
        (3, true, "desert", 8),
        (4, true, "play", 5),
        (4, true, "business", 7),
        (4, true, "acient", 6),
    ] {
        let snapshot =
            json!({"mapId":map,"life":{"stage":stage,"profession":-1,"traveling":travel}});
        let mut frame = SceneFrame::default();
        help(&mut frame, &c, &snapshot, &ui);
        let visible: Vec<_> = frame
            .sprites
            .iter()
            .filter(|sp| sp.id.starts_with("help-spirit-") && sp.x >= 0)
            .collect();
        assert_eq!(visible.len(), 1);
        assert_eq!(
            visible[0].resource_id,
            format!("cd/data/spirit/{age}sa3a.flc")
        );
        assert_eq!((visible[0].x, visible[0].y), (140, 200));
        assert_eq!(visible[0].playback.as_ref().unwrap().interval_ms, 100);
        assert!(
            !frame
                .controls
                .iter()
                .find(|ctrl| ctrl.id == "help-category-4")
                .unwrap()
                .enabled
        );
        assert!(!frame.controls.iter().any(|ctrl| {
            ["textPrevious", "textNext", "picturePrevious"].contains(&ctrl.id.as_str())
        }));
        assert!(frame.controls.iter().any(|ctrl| ctrl.id == "pictureNext"));
    }
    ui.profile["_help"] = json!({"category":0,"textPage":0});
    let mut frame = SceneFrame::default();
    help(&mut frame, &c, &json!({}), &ui);
    assert!(!frame.controls.iter().any(|ctrl| ctrl.id == "textPrevious"));
    assert!(frame.controls.iter().any(|ctrl| ctrl.id == "textNext"));
    ui.profile["_help"] = json!({"category":5,"picturePage":4,"selection":0,"textPage":0});
    let mut frame = SceneFrame::default();
    help(&mut frame, &c, &json!({}), &ui);
    assert!(!frame.controls.iter().any(|ctrl| ctrl.id == "pictureNext"));
    assert!(
        !frame
            .controls
            .iter()
            .find(|ctrl| ctrl.id == "help-grid-0")
            .unwrap()
            .enabled
    );
}
