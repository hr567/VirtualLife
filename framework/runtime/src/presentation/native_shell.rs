//! Original shell metadata, recovered from the reference executable.
use super::*;
use std::sync::OnceLock;
pub(super) fn data() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../../../data/catalog/native-shell.json")).unwrap()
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
}
const CURSOR_INTERVAL_MS: u32 = 250;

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
        || events::blocking(ui)
            && f.controls.is_empty()
            && !quiz_submission
            && !quiz_exit
            && f.submission != Some(super::NEW_GAME_MAP_FRONT)
        || b(&ui.profile, "/_nameDialog")
    {
        return;
    }
    let cursors = &data()["cursors"];
    let kind = s(snapshot, "/pending/kind");
    let status_page = s(snapshot, "/pending/state/page");
    let game = s(snapshot, "/pending/game");
    let native = s(snapshot, "/nativeView/kind");
    let phase = s(snapshot, "/pending/state/phase");
    let quiz_feedback = kind == "competition" && phase == "quizFeedback";
    let final_battle = ui.screen == Screen::Game && game == "final";
    let final_combat = final_battle && ["playing", "finished"].contains(&phase);
    let shop_farewell = final_battle
        && phase == "opening"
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
            if (f.controls.is_empty() && !shop_farewell && !quiz_feedback && !quiz_submission)
                || motion_active(ui)
            {
                return;
            }
            if cursors[native].is_object() {
                &cursors[native]
            } else {
                match kind {
                    "status" if matches!(status_page, "skills" | "careerHistory") => {
                        &cursors["history"]
                    }
                    "status" => &cursors["status"],
                    "inventory" => &cursors["inventory"],
                    "relationship" => &cursors["relationship"],
                    "competition" => &cursors["competition"],
                    "battle" if final_intro => {
                        // 00443B40 loads Mouse10 before the introduction and shop.
                        static INTRO_CURSOR: OnceLock<Value> = OnceLock::new();
                        INTRO_CURSOR.get_or_init(|| {
                            json!({"resource":"install/public/mouse10.bmp",
                            "width":24,"height":48,"transparent":1,"static":true})
                        })
                    }
                    "battle" if final_combat => {
                        // 004445E9 loads public\\e2mouse.bmp from00497F30.
                        static FINAL_CURSOR: OnceLock<Value> = OnceLock::new();
                        FINAL_CURSOR.get_or_init(|| {
                            json!({"resource":"install/public/e2mouse.bmp",
                            "width":24,"height":24,"transparent":1,"static":true})
                        })
                    }
                    "battle" if s(snapshot, "/pending/state/mode") != "final" => &cursors["battle"],
                    "minigame" | "battle" | "ending" => return,
                    _ => &cursors["map"],
                }
            }
        }
        _ => return,
    };
    let sample = (quiz_submission || quiz_exit)
        .then(|| {
            let cue = ui.runtime.sequence.as_ref()?.cues.front()?;
            serde_json::from_value::<CompetitionPointerSample>(cue.data["pointer"].clone()).ok()
        })
        .flatten()
        .unwrap_or(CompetitionPointerSample {
            point: ui.pointer,
            held: ui.runtime.mouse_left_down,
        });
    if let Some(index) = image(f, "shell-cursor", record, 12000) {
        let sp = &mut f.sprites[index];
        sp.x = sample.point.0;
        sp.y = sample.point.1;
        sp.transparent = Transparency::Index(1);
        if matches!(kind, "competition" | "relationship")
            || kind == "status" && status_page == "overview"
        {
            sp.palette = Some(sp.resource_id.clone());
        }
        if b(record, "/static") {
            sp.source = Some(Rect::new(0, if sample.held { 24 } else { 0 }, 24, 24));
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
    if let Some(i) = image(f, "main-options-background", &r["background"], 0) {
        f.camera = CameraState::new("main-options");
        f.sprites[i].role = Role::Backdrop;
    }
    f.palette = r["background"]["resource"].as_str().map(str::to_owned);
    let chosen = ui.profile["_lengthPreset"].as_u64().unwrap_or(150);
    for (index, v) in a(r, "/buttons").iter().enumerate() {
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
        let control = f.controls.last_mut().unwrap();
        // On a shared release edge, the first enabled option wins.
        control.z = -(index as i32);
        if n(v, "/length") as u64 == chosen {
            f.sprites.last_mut().unwrap().frame = 2;
            control.enabled = false;
        }
    }
    image(f, "main-volume-track", &r["track"], 1);
    let mut thumb = r["thumb"].clone();
    let travel = (n(r, "/track/width") - n(&thumb, "/width")).max(1);
    thumb["x"] = json!(
        247 + ui
            .runtime
            .volume_thumb_pixel
            .unwrap_or(travel * i32::from(ui.volume) / 100)
            .clamp(0, travel)
    );
    thumb["y"] = json!(321 - (n(&thumb, "/height") - n(r, "/track/height")) / 2);
    image(f, "main-volume-thumb", &thumb, 2);
    for x in 0..n(r, "/track/width") {
        control(
            f,
            &format!("main-volume-{x}"),
            "总音量",
            Rect::new(
                247 + x,
                n(&thumb, "/y") + 1,
                1,
                (n(&thumb, "/height") - 1).max(1) as u32,
            ),
            Action::Ui(UiAction::SetVolumeAt {
                level: (x * 100 / travel).clamp(0, 100),
                pixel: x.min(travel),
            }),
            &[],
        );
        f.controls.last_mut().unwrap().on_press = Some(f.controls.last().unwrap().action.clone());
    }
    shell::graphics_selector(f, ui, 204, 205);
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

#[cfg(all(test, framework_regression))]
crate::regression!("presentation/native_shell");
