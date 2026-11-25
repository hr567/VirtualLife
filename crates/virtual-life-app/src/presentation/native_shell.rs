//! Original shell metadata, recovered from the reference executable.
use super::*;
use std::sync::OnceLock;
pub(super) fn data() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../../../../assets/catalog/native-shell.json")).unwrap()
    })
}
fn select(field: &str, value: Value) -> Action {
    Action::Ui(UiAction::SetField {
        field: field.into(),
        value,
    })
}
pub(super) fn surfaces(f: &mut SceneFrame, ui: &PresentationState) {
    let context = match ui.screen {
        Screen::Menu if f.video.is_none() => "menu",
        Screen::MainOptions => "mainOptions",
        Screen::Profile => "profileCursor",
        Screen::Options if s(&ui.profile, "/_optionsPage") == "volume" => "volume",
        Screen::Options if s(&ui.profile, "/_optionsPage") == "exit" => "exit",
        Screen::Options => "options",
        Screen::Saves if ui.saves.parent_return == Screen::Menu => "mainLoad",
        Screen::Saves if ui.saves.mode == NativeSaveMode::Save => "save",
        Screen::Saves => "load",
        Screen::ExitConfirm if b(&ui.profile, "/_exitApplication") => "menu",
        Screen::ExitConfirm => "exit",
        _ => return,
    };
    let r = &data()["gdi"][context];
    f.palette = Some(s(r, "/palette").into());
    // 00403097 installs Back's 162..190 after constructing the system menu.
    // Child pages inherit it; save/load also install pyn02/pyn03 141..158.
    for section in a(r, "/paletteSections") {
        f.palette_sections.push((
            s(section, "/resource").into(),
            n(section, "/first") as u8,
            n(section, "/last") as u8,
        ));
    }
    for sprite in &mut f.sprites {
        let maps = if sprite.id.ends_with("cursor")
            && ["options", "volume", "save", "load", "exit"].contains(&context)
        {
            // The system cursor is constructed once on entry, before a
            // save/load confirmation adds its palette section.
            &data()["gdi"]["options"]["indexMaps"]
        } else {
            &r["indexMaps"]
        };
        if let Some(rows) = maps[&sprite.resource_id].as_array() {
            sprite.index_map = rows
                .iter()
                .filter_map(|v| Some([v[0].as_u64()? as u8, v[1].as_u64()? as u8]))
                .collect();
        }
    }
}
const CURSOR_INTERVAL_MS: u32 = 250;

pub(crate) fn update_hidden_status_cursor(
    snapshot: &Value,
    ui: &mut PresentationState,
    elapsed_ms: u32,
    polled: bool,
) -> bool {
    if ui.screen != Screen::Game
        || s(snapshot, "/pending/kind") != "status"
        || s(snapshot, "/pending/returnTo") != "overview"
        || !matches!(s(snapshot, "/pending/state/page"), "house" | "investment")
    {
        return false;
    }
    if let Some(clock) = ui.runtime.animations.get_mut("shell-cursor") {
        // 004597A0 still advances the retained cursor, except while the entrance sleeps.
        clock.elapsed_ms = clock.elapsed_ms.saturating_add(u64::from(elapsed_ms));
        if polled && (clock.initial || clock.elapsed_ms > u64::from(CURSOR_INTERVAL_MS)) {
            if !clock.initial {
                clock.frame = (clock.frame + 1) % 2;
            }
            clock.initial = false;
            clock.elapsed_ms = 0;
        }
    }
    true
}

pub(super) fn cursor(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
) {
    let quiz_submission = f.submission == Some(super::competition::QUIZ_SUBMISSION);
    let quiz_exit = f.submission == Some(super::competition::QUIZ_EXIT_SUBMISSION);
    if f.video.is_some()
        || f.requests
            .iter()
            .any(|request| matches!(request, SceneRequest::CursorHidden(true)))
        || events::blocking(ui) && f.controls.is_empty() && !quiz_submission && !quiz_exit
            && f.submission != Some(super::NEW_GAME_MAP_FRONT)
        || b(&ui.profile, "/_nameDialog")
    {
        return;
    }
    let cursors = &data()["cursors"];
    let kind = s(snapshot, "/pending/kind");
    let status_page = s(snapshot, "/pending/state/page");
    let status_map_cursor = ui.screen == Screen::Game && kind == "status" && status_page == "overview"
        && b(snapshot, "/pending/state/usesMapCursor");
    let game = s(snapshot, "/pending/game");
    let native = s(snapshot, "/nativeView/kind");
    let phase = s(snapshot, "/pending/state/phase");
    let quiz_feedback = kind == "competition" && phase == "quizFeedback";
    let quiz_palette = !quiz_exit && (quiz_submission || kind == "competition"
        && matches!(phase, "quizIntro" | "quizQuestion" | "quizFeedback" | "quizResult"));
    let final_battle = ui.screen == Screen::Game && game == "final";
    let final_combat = final_battle && ["playing", "finished"].contains(&phase);
    let shop_farewell = final_battle && phase == "opening"
        && snapshot["pending"]["state"]["shopFarewell"].is_string();
    let final_intro = final_battle && (["intro", "shop"].contains(&phase) || shop_farewell);
    let record = match ui.screen {
        Screen::Menu | Screen::ExitConfirm => &data()["menu"]["cursor"],
        Screen::Profile => &cursors["profile"],
        Screen::MainOptions => &data()["mainOptions"]["cursor"],
        Screen::Saves if ui.saves.parent_return == Screen::Menu => &data()["mainLoad"]["cursor"],
        Screen::Saves => &c.rules["optionsRendering"]["cursor"],
        Screen::Help | Screen::MapOverview => &cursors["map"],
        Screen::Game if quiz_submission || quiz_exit => &cursors["competition"],
        Screen::Game => {
            if (f.controls.is_empty() && !shop_farewell && !quiz_feedback && !quiz_submission
                && !super::native_panels::stat_shop_payment_front(&f.key))
                || motion_active(ui)
            {
                return;
            }
            if cursors[native].is_object() {
                &cursors[native]
            } else {
                match kind {
                    "status" if matches!(status_page, "skills" | "careerHistory") => &cursors["history"],
                    "status" if status_map_cursor => &cursors["map"],
                    "status" => &cursors["status"],
                    "inventory" => &cursors["inventory"],
                    "relationship" => &cursors["relationship"],
                    "competition" => &cursors["competition"],
                    "battle" if final_intro => {
                        // 00443B40 loads Mouse10 before the introduction and shop.
                        static INTRO_CURSOR: OnceLock<Value> = OnceLock::new();
                        INTRO_CURSOR.get_or_init(|| json!({"resource":"install/public/mouse10.bmp",
                            "width":24,"height":48,"transparent":1,"static":true}))
                    }
                    "battle" if final_combat => {
                        // 004445E9 loads public\\e2mouse.bmp from00497F30.
                        // 00445319..31 uses the same normal/held24px rectangles.
                        static FINAL_CURSOR: OnceLock<Value> = OnceLock::new();
                        FINAL_CURSOR.get_or_init(|| json!({"resource":"install/public/e2mouse.bmp",
                            "width":24,"height":24,"transparent":1,"static":true}))
                    }
                    "battle" if s(snapshot, "/pending/state/mode") != "final" => &cursors["battle"],
                    "minigame" | "battle" | "ending" => return,
                    _ => &cursors["map"],
                }
            }
        }
        _ => return,
    };
    let sample = (quiz_submission || quiz_exit).then(|| {
        let cue = ui.runtime.sequence.as_ref()?.cues.front()?;
        serde_json::from_value::<CompetitionPointerSample>(cue.data["pointer"].clone()).ok()
    }).flatten().unwrap_or(CompetitionPointerSample { point: ui.pointer, held: ui.runtime.mouse_left_down });
    if let Some(index) = image(f, "shell-cursor", record, 12000) {
        let sp = &mut f.sprites[index];
        sp.x = sample.point.0;
        sp.y = sample.point.1;
        sp.transparent = Transparency::Index(1);
        if quiz_palette || quiz_exit || kind == "competition" && phase == "menu" {
            let rules = &c.rules["competition"];
            let rendering = &rules["rendering"];
            // 0044C0FA maps the cursor red to index 136 at construction.
            // Quiz entry replaces that index, and quiz exit restores it.
            sp.index_map = vec![[224, 136]];
            sp.palette = Some(s(rendering, "/background/resource").into());
            let red = if quiz_palette { s(rendering, "/quizPaletteSource") }
                else { s(rules, "/openingAnimation/resource") };
            sp.palette_sections.push((red.into(), 136, 136));
        }
        if kind == "relationship" {
            sp.palette = Some(sp.resource_id.clone());
        }
        if status_map_cursor {
            static CURSOR_GDI: OnceLock<Value> = OnceLock::new();
            let catalog = CURSOR_GDI.get_or_init(|| serde_json::from_str(include_str!(
                "../../../../assets/catalog/status-map-cursor-gdi.json"
            )).unwrap());
            let variant = panels::status_palette_variant(c.rules, snapshot);
            let map = n(&catalog["paletteVariants"][variant], "").max(0) as usize;
            sp.index_map = a(&catalog["indexMaps"][map], "")
                .iter()
                .map(|pair| [n(pair, "/0") as u8, n(pair, "/1") as u8])
                .collect();
        }
        if b(record, "/static") {
            // 004596e0 receives these original source rectangles, including
            // the native held-frame rectangle beyond a 24px-wide BMP.
            let uses_mouse_sample = final_combat
                || final_intro
                || quiz_palette || quiz_exit
                || ui.screen == Screen::Game
                    && (matches!(native, "career" | "itemShop" | "statShop" | "equipmentWorkshop")
                        || kind == "relationship"
                        || game == "ordinary" && phase == "playing");
            let held = if uses_mouse_sample {
                let (x, y) = sample.point;
                sample.held && (1..640).contains(&x) && (1..480).contains(&y)
            } else {
                ui.pressed.is_some()
            };
            sp.source = Some(Rect::new(
                if held { 24 } else { 0 },
                0,
                24,
                24,
            ));
            sp.width = Some(24);
            sp.height = Some(24);
        } else {
            sp.frame_count = Some(2);
            sp.height = sp.height.map(|h| h / 2);
            sp.playback = Some(Playback {
                interval_ms: CURSOR_INTERVAL_MS,
                immediate: true,
                max_advances: 1,
                ..Default::default()
            });
        }
        f.requests.push(SceneRequest::CursorHidden(true));
        f.required_resources.push(sp.resource_id.clone());
    }
    for key in ["hoverSound", "clickSound"] {
        if let Some(path) = c.native_profile()[key].as_str() {
            f.required_resources.push(path.into());
        }
    }
}
pub(super) fn confirmation(
    f: &mut SceneFrame,
    ui: &PresentationState,
    r: &Value,
    yes: UiAction,
    no: UiAction,
) {
    for control in &mut f.controls {
        control.enabled = false;
    }
    image(f, "native-confirm-background", &r["background"], 10000);
    for (id, label, key, record, action) in [
        ("native-confirm-yes", "确定", "Enter", &r["yes"], yes),
        ("native-confirm-no", "取消", "Escape", &r["no"], no),
    ] {
        button(f, id, record, Action::Ui(action), label, 10001, ui);
        let control = f.controls.last_mut().unwrap();
        control.z = 10002;
        control.keys.push(key.into());
        control
            .keys
            .push(if id.ends_with("yes") { "KeyY" } else { "KeyN" }.into());
    }
}
pub(super) fn exit_confirm(f: &mut SceneFrame, c: &SceneContent<'_>, ui: &PresentationState) {
    if b(&ui.profile, "/_exitApplication") {
        shell::menu(f, ui);
        confirmation(
            f,
            ui,
            &data()["menu"]["confirm"],
            UiAction::ConfirmExit,
            UiAction::CancelExit,
        );
    } else {
        let mut frozen = ui.clone();
        frozen.profile["_optionsPage"] = json!("exit");
        shell::options(f, c, &frozen);
        // 004043b0 returns zero for either No or the original Back at 505,350.
        for control in &mut f.controls {
            if ["exit-no", "options-back"].contains(&control.id.as_str()) {
                control.action = Action::Ui(UiAction::CancelExit);
            }
        }
    }
    f.hold_while_loading = true;
}
pub(super) fn main_options(f: &mut SceneFrame, ui: &PresentationState) {
    f.blank_while_loading = true;
    f.sampled_mouse_release = true;
    let r = &data()["mainOptions"];
    image(f, "main-options-background", &r["background"], 0);
    f.palette = r["background"]["resource"].as_str().map(str::to_owned);
    let chosen = ui.profile["_lengthPreset"].as_u64().unwrap_or(150);
    for v in a(r, "/buttons") {
        let id = format!("length-{}", n(v, "/length"));
        button(
            f,
            &id,
            v,
            Action::Ui(UiAction::SetLengthPreset(n(v, "/length") as u16)),
            &format!("游戏长度 {}", n(v, "/length")),
            1,
            ui,
        );
        if n(v, "/length") as u64 == chosen {
            f.sprites.last_mut().unwrap().frame = 2;
        }
    }
    image(f, "main-volume-track", &r["track"], 1);
    let mut thumb = r["thumb"].clone();
    let travel = (n(r, "/track/width") - n(&thumb, "/width")).max(1);
    thumb["x"] = json!(247 + ui.runtime.volume_thumb_pixel
        .unwrap_or(travel * i32::from(ui.volume) / 100).clamp(0, travel));
    thumb["y"] = json!(321 - (n(&thumb, "/height") - n(r, "/track/height")) / 2);
    image(f, "main-volume-thumb", &thumb, 2);
    for x in 0..n(r, "/track/width") {
        control(
            f,
            &format!("main-volume-{x}"),
            "总音量",
            Rect::new(247 + x, n(&thumb, "/y") + 1, 1, (n(&thumb, "/height") - 1).max(1) as u32),
            Action::Ui(UiAction::SetVolumeAt {
                level: (x * 100 / travel).clamp(0, 100), pixel: x.min(travel),
            }),
            &[],
        );
        f.controls.last_mut().unwrap().on_press = Some(f.controls.last().unwrap().action.clone());
    }
    back(f, ui, r, "main-options-back");
}
fn back(f: &mut SceneFrame, ui: &PresentationState, r: &Value, id: &str) {
    for back in a(r, "/back") {
        f.required_resources.push(s(back, "/resource").into());
    }
    let index = usize::from(ui.hover.as_deref() == Some(id));
    let mut v = r["back"][index].clone();
    v["frame"] = json!(ui.runtime.options_frames[index]);
    animation(f, id, &v, 5);
    control(
        f,
        id,
        "返回",
        Rect::new(
            n(&v, "/x"),
            n(&v, "/y"),
            n(&v, "/width") as u32,
            n(&v, "/height") as u32,
        ),
        Action::Ui(UiAction::Back),
        &[],
    );
}
pub(super) fn help(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
) {
    map::compose(f, c, snapshot, ui);
    f.hold_while_loading = true;
    f.controls.clear();
    f.sampled_mouse_release = true;
    let r = &data()["help"];
    for item in a(r, "/items") {
        f.required_resources
            .push(s(item, "/button/resource").into());
    }
    for key in ["textPrevious", "textNext", "picturePrevious", "pictureNext"] {
        f.required_resources
            .push(s(r, &format!("/{key}/resource")).into());
    }
    image(f, "help-background", &r["background"], 200);
    let state = &ui.profile["_help"];
    let category = n(state, "/category").clamp(0, 5) as usize;
    let picture = n(state, "/picturePage").clamp(0, 4) as usize;
    let selected = n(state, "/selection").clamp(0, 2) as usize;
    let page = n(state, "/textPage").max(0) as usize;
    let change = |category: usize, picture: usize, selected: usize, page: usize| {
        select(
            "_help",
            json!({"category":category,"picturePage":picture,"selection":selected,"textPage":page}),
        )
    };
    for (i, v) in a(r, "/tabs").iter().enumerate() {
        button(
            f,
            &format!("help-category-{i}"),
            v,
            change(i, 0, 0, 0),
            &format!("帮助分类 {}", i + 1),
            201,
            ui,
        );
        if i == category {
            f.controls.last_mut().unwrap().enabled = false;
            f.sprites.last_mut().unwrap().frame = 2;
        }
    }
    let age = if b(snapshot, "/life/traveling") {
        n(
            &r["travelSpiritAges"],
            &format!("/{}", s(snapshot, "/mapId")),
        )
    } else {
        n(
            &r["spiritAges"],
            &format!("/{}", n(snapshot, "/life/stage").clamp(0, 6)),
        )
    }
    .clamp(1, 8) as usize;
    for (index, record) in a(&r["spiritAnimations"][age - 1], "").iter().enumerate() {
        let i = image(f, &format!("help-spirit-{index}"), record, 202).unwrap();
        let sprite = &mut f.sprites[i];
        let visible = category == 4 && picture == index;
        sprite.transparent = Transparency::FirstPixel;
        sprite.playback = Some(Playback {
            interval_ms: 100,
            immediate: true,
            max_advances: 1,
            ..Default::default()
        });
        // Hidden previews retain their clock without consuming the first visible draw.
        sprite.playback_paused = !visible;
        if !visible {
            sprite.x = -1000;
            sprite.y = -1000;
        }
        f.required_resources.push(sprite.resource_id.clone());
    }
    let lines = if category < 4 {
        a(&r["basics"][category], "")
    } else if category == 4 {
        a(&r["spirits"][picture], "")
    } else {
        a(&r["items"][picture * 3 + selected], "/lines")
    };
    let pages = lines.len().div_ceil(10).max(1);
    let page = page.min(pages - 1);
    if category == 5 {
        for index in 0..3 {
            let entry = &r["items"][picture * 3 + index];
            button(
                f,
                &format!("help-grid-{index}"),
                &entry["button"],
                change(category, picture, index, 0),
                &format!("格子说明 {}", picture * 3 + index + 1),
                202,
                ui,
            );
            if index == selected {
                f.controls.last_mut().unwrap().enabled = false;
                f.sprites.last_mut().unwrap().frame = 2;
            }
        }
    }
    for (row, line) in lines.iter().skip(page * 10).take(10).enumerate() {
        text(
            f,
            &format!("help-text-{row}"),
            line.as_str().unwrap_or(""),
            Rect::new(242, 175 + row as i32 * 16, 286, 16),
            [0, 0, 0, 255],
        );
        let t = f.texts.last_mut().unwrap();
        t.z = 205;
        t.font = TextFont::Original;
        t.palette = Some(s(r, "/background/resource").into());
        t.palette_index = Some(0);
        t.clip = Some(Rect::new(242, 175, 286, 160));
    }
    for (key, previous) in [("textPrevious", true), ("textNext", false)] {
        if category == 4 {
            continue;
        }
        let target = if previous {
            page.saturating_sub(1)
        } else {
            (page + 1).min(pages - 1)
        };
        if target == page {
            continue;
        }
        button(
            f,
            key,
            &r[key],
            change(category, picture, selected, target),
            if previous {
                "上一页文字"
            } else {
                "下一页文字"
            },
            203,
            ui,
        );
        f.controls.last_mut().unwrap().enabled = target != page;
    }
    if category >= 4 {
        for (key, previous) in [("picturePrevious", true), ("pictureNext", false)] {
            let target = if previous {
                picture.saturating_sub(1)
            } else {
                (picture + 1).min(4)
            };
            if target == picture {
                continue;
            }
            button(
                f,
                key,
                &r[key],
                change(category, target, 0, 0),
                if previous {
                    "上一页图示"
                } else {
                    "下一页图示"
                },
                203,
                ui,
            );
            f.controls.last_mut().unwrap().enabled = target != picture;
        }
    }
    button(
        f,
        "help-exit",
        &r["exit"],
        Action::Ui(UiAction::Back),
        "关闭帮助",
        204,
        ui,
    );
    f.controls.last_mut().unwrap().keys.push("Escape".into());
    text(
        f,
        "disc-manual",
        "光盘手册",
        Rect::new(12, 454, 88, 20),
        [255; 4],
    );
    f.texts.last_mut().unwrap().z = 205;
    control(
        f,
        "disc-manual",
        "光盘手册",
        Rect::new(8, 450, 96, 26),
        Action::Ui(UiAction::OpenManual),
        &[],
    );
    f.controls.last_mut().unwrap().native_mouse = false;
}
pub(super) fn name_dialog(f: &mut SceneFrame, ui: &PresentationState) {
    if !b(&ui.profile, "/_nameDialog") {
        return;
    }
    for control in &mut f.controls {
        control.enabled = false;
    }
    f.fills.push(SceneFill {
        id: "name-dialog".into(),
        bounds: Rect::new(174, 170, 292, 138),
        color: [212, 208, 200, 255],
        z: 10000,
        ..Default::default()
    });
    for (id, value, x, y) in [
        ("title", "请输入姓名", 188, 180),
        ("draft", s(&ui.profile, "/_nameDraft"), 190, 214),
        ("error", s(&ui.profile, "/_nameError"), 188, 239),
    ] {
        text(f, id, value, Rect::new(x, y, 266, 20), [0, 0, 0, 255]);
        f.texts.last_mut().unwrap().z = 10001;
    }
    for (id, label, x, action, key) in [
        ("name-confirm", "确定", 220, UiAction::ConfirmName, "Enter"),
        ("name-cancel", "取消", 336, UiAction::CancelName, "Escape"),
    ] {
        text(f, id, label, Rect::new(x, 273, 70, 22), [0, 0, 0, 255]);
        f.texts.last_mut().unwrap().z = 10001;
        control(
            f,
            id,
            label,
            Rect::new(x - 10, 268, 90, 28),
            Action::Ui(action),
            &[key],
        );
        f.controls.last_mut().unwrap().z = 10002;
        f.controls.last_mut().unwrap().native_mouse = false;
    }
}

#[cfg(test)]
mod help_tests {
    use super::*;

    fn content() -> SceneContent<'static> {
        static C: OnceLock<(Value, Value, Value)> = OnceLock::new();
        let (manifest, maps, rules) = C.get_or_init(|| {
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let read =
                |path| serde_json::from_slice(&std::fs::read(root.join(path)).unwrap()).unwrap();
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
        std::fs::read(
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
            "../../../../tests/fixtures/original-native-shell-gdi.json"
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
                        index_map: serde_json::from_value(
                            data()["gdi"][kind]["indexMaps"][id].clone(),
                        )
                        .unwrap(),
                        ..Default::default()
                    }],
                    ..Default::default()
                };
                let mut canvas = crate::pixels::PixelCanvas::default();
                canvas.compose(&frame, &mut bank);
                let mut checksum = 2166136261u32;
                for y in 0..n(row, "/height") as usize {
                    for byte in
                        &canvas.rgba[y * 640 * 4..y * 640 * 4 + n(row, "/width") as usize * 4]
                    {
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
            "../../../../tests/fixtures/original-native-shell-gdi.json"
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
        let maps: Value =
            serde_json::from_str(include_str!("../../../../assets/catalog/maps.json")).unwrap();
        let rules: Value =
            serde_json::from_str(include_str!("../../../../assets/catalog/rules.json")).unwrap();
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
}
