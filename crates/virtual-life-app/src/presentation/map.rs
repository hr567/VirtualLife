use super::*;
use crate::input::{HitMode, contains};

const HUD_BUTTONS: [Rect; 4] = [
    Rect::new(558, 247, 52, 30),
    Rect::new(558, 284, 52, 30),
    Rect::new(558, 321, 52, 30),
    Rect::new(558, 358, 52, 30),
];

#[cfg(feature = "web-client")]
pub(crate) fn sample_motion_hud(
    ui: &mut PresentationState,
    point: (i32, i32),
    held: bool,
    released: bool,
) {
    let button = HUD_BUTTONS
        .iter()
        .position(|bounds| contains(*bounds, point, HitMode::MouseHover, true));
    let input = &mut ui.runtime.motion_hud;
    input.pressed = if held || released { button } else { None };
    input.hovered = button.filter(|_| !held || input.hovered == button);
    ui.pointer = point;
}

#[cfg(test)]
#[path = "map_actor_palette_tests.rs"]
mod actor_palette_tests;

#[cfg(test)]
#[path = "map_faceback_tests.rs"]
mod faceback_tests;

fn map_for<'a>(c: &'a SceneContent<'_>, snapshot: &Value) -> &'a Value {
    a(c.maps, "/maps")
        .iter()
        .find(|m| m["id"] == snapshot["mapId"])
        .unwrap_or(&Value::Null)
}
pub(super) fn world(map: &Value, tile: usize) -> (i32, i32) {
    let tile = &map["chips"][tile];
    virtual_life_core::chip_center(
        [n(map, "/chipOrigin/x"), n(map, "/chipOrigin/y")],
        [n(map, "/chipSize/width"), n(map, "/chipSize/height")],
        n(tile, "/column"),
        n(tile, "/row"),
    )
    .into()
}

fn camera_for_actor(ui: &PresentationState, actor: (i32, i32)) -> (i32, i32) {
    if ui.camera == (0, 0) && !b(&ui.profile, "/_cameraManual") {
        (actor.0 - 320, actor.1 - 245)
    } else {
        ui.camera
    }
}

pub(super) fn actor_position(map: &Value, snapshot: &Value) -> (i32, i32) {
    if let Ok(position) = serde_json::from_value(snapshot["_actorPosition"].clone()) {
        position
    } else {
        world(map, n(snapshot, "/tileId").max(0) as usize)
    }
}

pub(super) fn camera_for_snapshot(
    ui: &PresentationState,
    snapshot: &Value,
    actor: (i32, i32),
) -> (i32, i32) {
    serde_json::from_value(snapshot["_motionCamera"].clone())
        .unwrap_or_else(|_| camera_for_actor(ui, actor))
}

pub(super) fn motion_camera(
    c: &SceneContent<'_>,
    motion: &MotionSequence,
    pose: &MotionPose,
    anchor: (i32, i32),
) -> Option<(i32, i32)> {
    let position = pose.actor_position?;
    let map = map_for(c, &motion.snapshot);
    let origin = world(map, motion.snapshot["tileId"].as_u64()? as usize);
    // 00414BE0 shifts the viewport by each walking step. A camera from a
    // native save is the starting position, including any offset from the chip.
    Some((
        anchor.0.saturating_add(position.0.saturating_sub(origin.0)),
        anchor.1.saturating_add(position.1.saturating_sub(origin.1)),
    ))
}

pub(super) fn apply_pose(snapshot: &mut Value, pose: &MotionPose) {
    if let Some(position) = pose.actor_position {
        snapshot["_actorPosition"] = json!(position);
    }
    snapshot["_actorResource"] = json!(pose.actor_resource);
    snapshot["_actorFrame"] = json!(pose.actor_frame);
    snapshot["mapFacing"] = json!(pose.facing);
}

pub(super) fn apply_motion_pose(snapshot: &mut Value, motion: &MotionSequence, pose: &MotionPose) {
    apply_pose(snapshot, pose);
    // Older saved cues stored the old compass direction on the turn poses.
    // The turn object already selects the next direction for the spirit.
    if !pose.walking
        && pose.actor_resource.is_some()
        && let Some(walk) = motion.frames[motion.cursor..]
            .iter()
            .find(|frame| frame.walking)
    {
        snapshot["mapFacing"] = json!(walk.facing);
    }
}

pub(super) fn spirits_on_map(snapshot: &Value) -> bool {
    n(snapshot, "/life/stage") != 2 && !b(snapshot, "/life/traveling")
}

pub(crate) fn travel_departure_camera(
    c: &SceneContent<'_>,
    departure: &Value,
    ui: &PresentationState,
) -> Option<[i32; 2]> {
    let map = map_for(c, departure);
    let tile = usize::try_from(departure["tileId"].as_u64()?).ok()?;
    map["chips"].get(tile)?;
    // The last displayed step can end between integer tile centers.
    let actor = ui
        .runtime
        .sequence
        .as_ref()
        .and_then(|sequence| {
            sequence
                .cues
                .iter()
                .rev()
                .filter_map(|cue| cue.motion.as_ref())
                .filter(|motion| motion.snapshot["mapId"] == departure["mapId"])
                .find_map(|motion| {
                    motion
                        .frames
                        .iter()
                        .rev()
                        .find(|pose| pose.walking)
                        .and_then(|pose| pose.actor_position)
                })
        })
        .unwrap_or_else(|| world(map, tile));
    let (x, y) = camera_for_actor(ui, actor);
    Some([x, y])
}

pub(super) fn cycle_overrides<'a>(
    map: &'a Value,
    cycles: &'a [PaletteCycle],
) -> impl Iterator<Item = PaletteOverride> + 'a {
    let palette = s(&map["backgroundTiles"][0], "/resourceId");
    cycles.iter().flat_map(move |cycle| {
        (cycle.first..=cycle.last).map(move |index| PaletteOverride {
            resource_id: palette.into(),
            index,
            source_index: cycle.mapping[index as usize],
        })
    })
}

pub(super) fn compose(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
) {
    let map = map_for(c, snapshot);
    let competition_arrival = super::competition::is_arrival(snapshot);
    let competition_return = f.submission == Some(super::competition::RETURN_MAP_SUBMISSION);
    let sampled_pointer = if competition_arrival {
        ui.runtime.competition_arrival_pointer
    } else {
        None
    };
    let button_state = |id: &str, bounds| {
        if competition_return {
            let inside = contains(bounds, ui.pointer, HitMode::MouseHover, true);
            let released = ui.runtime.competition_return_release
                && contains(bounds, ui.pointer, HitMode::MouseRelease, true);
            let pressed = released || inside && ui.runtime.mouse_left_down;
            return if pressed {
                (2, false)
            } else {
                (u32::from(inside), inside)
            };
        }
        let (hover, pressed) = if let Some(pointer) = sampled_pointer {
            let inside = contains(bounds, pointer.point, HitMode::MouseHover, true);
            (inside, inside && pointer.held)
        } else {
            (
                ui.hover.as_deref() == Some(id),
                ui.pressed.as_deref() == Some(id),
            )
        };
        (if pressed { 2 } else { u32::from(hover) }, hover)
    };
    let terrain = native_terrain::surfaces(c, snapshot, ui);
    native_terrain::palette(f, c, snapshot, native_terrain::display_phase(ui));
    // Original map construction loads the tooltip and backing before input.
    f.required_resources.push("install/bmp/help.bmp".into());
    f.required_resources.push("install/bmp/faceback.bmp".into());
    for key in ["hoverSound", "clickSound"] {
        if let Some(resource) = c.native_profile()[key].as_str() {
            f.required_resources.push(resource.into());
        }
    }
    let (cx, cy) = camera_for_snapshot(ui, snapshot, actor_position(map, snapshot));
    f.camera = CameraState {
        x: cx,
        y: cy,
        ..CameraState::new(s(map, "/id"))
    };
    for (i, tile) in a(map, "/backgroundTiles").iter().enumerate() {
        let surface = terrain.as_ref().and_then(|terrain| {
            terrain
                .slots
                .iter()
                .flatten()
                .find(|slot| slot.row == n(tile, "/row") && slot.column == n(tile, "/column"))
        });
        if terrain.is_some() && surface.is_none() {
            continue;
        }
        // Original 004150A0 constructs the entire requested route before the
        // first step. Offscreen resident slots must be ready at that boundary.
        if surface.is_some() {
            f.required_resources.push(s(tile, "/resourceId").into());
        }
        let index = sprite(
            f,
            &format!("map-{i}"),
            s(tile, "/resourceId"),
            n(tile, "/x") - cx,
            n(tile, "/y") - cy,
            0,
        );
        let sp = &mut f.sprites[index];
        sp.role = Role::Terrain;
        sp.transparent = Transparency::Opaque;
        sp.width = Some(n(tile, "/width").max(1) as u32);
        sp.height = Some(n(tile, "/height").max(1) as u32);
        if let Some(surface) = surface {
            sp.index_map = native_terrain::index_map(surface.index_map);
        }
    }
    let stage = n(snapshot, "/life/stage");
    let profession = n(snapshot, "/life/profession");
    let character = if s(snapshot, "/player/sex") == "female" {
        31
    } else {
        0
    } + stage
        + if profession >= 0 { profession } else { 0 };
    let facing = n(snapshot, "/mapFacing").clamp(0, 3) as usize;
    let directory = c.rules["characters"]["directories"][character as usize]
        .as_str()
        .unwrap_or("");
    let suffix = c.rules["characters"]["animationSuffixes"][facing]
        .as_str()
        .unwrap_or("");
    let model = directory
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("m00");
    let resource = format!(
        "{directory}{}",
        suffix.replacen("M00", model, 1).replacen("m00", model, 1)
    );
    let actor_resource = s(snapshot, "/_actorResource");
    // 00401191 constructs the actor in viewport coordinates. Only terrain
    // and world objects are translated by the saved or moving map camera.
    let index = sprite(
        f,
        "map-player",
        if actor_resource.is_empty() {
            c.resolve(&resource)
        } else {
            actor_resource.into()
        },
        220,
        96,
        30,
    );
    f.sprites[index].role = Role::Character;
    f.sprites[index].frame = n(snapshot, "/_actorFrame").max(0) as u32;
    f.sprites[index].transparent = Transparency::FirstPixel;
    // This original animation alone stores visible indices in 0..40 rather
    // than 162..201. Preserve the approved resource-defect correction when
    // light and career transitions install a shared map palette.
    if f.sprites[index].resource_id == "cd/data/charani/w25/w25w1b.flc" {
        f.sprites[index].palette = Some(f.sprites[index].resource_id.clone());
    }
    for item in &ui.runtime.map.decorations {
        let index = sprite(
            f,
            &item.id,
            &item.resource,
            item.position.0 - cx,
            item.position.1 - cy,
            if item.foreground { 60 } else { 10 },
        );
        let sp = &mut f.sprites[index];
        sp.role = if item.foreground {
            Role::Foreground
        } else {
            Role::Decoration
        };
        sp.frame = item.displayed_frame;
        if item.foreground {
            sp.transparent = Transparency::FirstPixel;
            native_terrain::floater(sp);
        } else {
            sp.transparent = Transparency::FirstFramePixel;
        }
    }
    f.palette_overrides
        .extend(cycle_overrides(map, &ui.runtime.map.cycles));
    if spirits_on_map(snapshot) {
        let ages = [1, 1, 1, 2, 2, 4, 3];
        let age = ages.get(stage.max(0) as usize).copied().unwrap_or(1);
        for (i, cell) in a(snapshot, "/spirits/positions").iter().enumerate().take(5) {
            let attached = snapshot["spirits"]["active"].as_u64() == Some(i as u64);
            let resource = c.resolve(&format!(
                "spirit/{age}{}{}.flc",
                ["xr", "dl", "sa", "fd", "yb"][i],
                ["3a", "3b", "3c", "3d"][if attached { facing } else { 0 }]
            ));
            let width = n(&c.media(&resource), "/width");
            let (x, y) = if attached {
                (270, 90)
            } else {
                (
                    (n(map, "/chipSize/width") - width) / 2
                        + n(cell, "/column") * n(map, "/chipSize/width") / 2
                        + n(map, "/chipOrigin/x")
                        - cx,
                    n(cell, "/row") * n(map, "/chipSize/height") / 2 - 50 + n(map, "/chipOrigin/y")
                        - cy,
                )
            };
            let index = sprite(
                f,
                &format!("spirit-{i}"),
                resource,
                x,
                y,
                if attached {
                    40
                } else if y < 190 {
                    20
                } else {
                    50
                },
            );
            f.sprites[index].frame = ui
                .runtime
                .map
                .spirit_frame(i, if attached { facing } else { 0 });
            f.sprites[index].transparent = Transparency::FirstFramePixel;
        }
    }
    // 00408bd0 draws the longlife backing before the keyed HUD and portrait.
    // The original GDI surface uses shared HUD colors (source237/245 differ
    // by one channel level), even though its destination indices are unchanged.
    if snapshot["cheatMode"].as_u64() == Some(2) {
        let index = sprite(f, "hud-faceback", "install/bmp/faceback.bmp", 541, 34, 99);
        f.sprites[index].transparent = Transparency::Opaque;
        f.sprites[index].palette = Some("install/bmp/pm06a010.bmp".into());
    }
    for (resource, x, y, w, h) in [
        ("pm06a011", 0, 0, 4, 480),
        ("pm06a013", 0, 476, 640, 4),
        ("pm06a012", 512, 0, 128, 480),
        ("pm06a010", 0, 0, 640, 30),
    ] {
        let index = sprite(
            f,
            resource,
            format!("install/bmp/{resource}.bmp"),
            x,
            y,
            100,
        );
        f.sprites[index].width = Some(w);
        f.sprites[index].height = Some(h);
        f.sprites[index].role = match w {
            128 => Role::Hud,
            640 if h == 30 => Role::Status,
            _ => Role::Panel,
        };
        if resource == "pm06a011" || resource == "pm06a013" {
            f.sprites[index].transparent = Transparency::Opaque;
        }
    }
    if let Some(portrait) = c.rules["characters"]["portraits"][character as usize].as_str() {
        sprite(f, "portrait", c.resolve(portrait), 541, 35, 101);
    }
    sprite(f, "hp-frame", "install/bmp/pm06a04.bmp", 156, 4, 102);
    let hp = (n(snapshot, "/stats/hp") * 102 / n(snapshot, "/stats/maxHp").max(1)).clamp(0, 102);
    if hp > 0 {
        let i = sprite(f, "hp-bar", "install/bmp/pm06a05.bmp", 161, 7, 103);
        f.sprites[i].source = Some(Rect::new(0, 0, hp as u32, 9));
        f.sprites[i].width = Some(hp as u32);
        f.sprites[i].height = Some(9);
    }
    for (key, right) in [
        ("money", 101),
        ("intelligence", 360),
        ("morality", 452),
        ("charm", 544),
        ("stamina", 636),
    ] {
        let value = snapshot["stats"][key]
            .as_i64()
            .map(|v| v.to_string())
            .unwrap_or_else(|| "—".into());
        let x = right - value.len() as i32 * 8;
        text(f, key, value, Rect::new(x, 5, 120, 18), [255; 4]);
        f.texts.last_mut().unwrap().z = 105;
    }
    text(
        f,
        "name",
        s(snapshot, "/player/name"),
        Rect::new(537, 159, 88, 18),
        [255; 4],
    );
    f.texts.last_mut().unwrap().centered = true;
    let career = snapshot["life"]["profession"].as_u64();
    let rank = snapshot["life"]["professionLevel"]
        .as_u64()
        .filter(|rank| *rank > 0);
    let title = match (career, rank) {
        (Some(career), Some(rank)) => c.rules["statusRendering"]["careerRankNames"]
            [career as usize][rank as usize - 1]
            .as_str(),
        (None, _) => match snapshot["life"]["stage"].as_u64() {
            Some(0) => Some("幼儿"),
            Some(1) => Some("小学"),
            Some(2) => Some("初中"),
            Some(3) => Some("高中"),
            Some(4) => Some("大学"),
            Some(5 | 6) => Some("无业"),
            _ => None,
        },
        _ => None,
    };
    let mastered = career.is_some_and(|career| career < 24) && rank == Some(5);
    if mastered {
        let index = sprite(
            f,
            "hud-mastery-star",
            "install/pm0j/star.bmp",
            534,
            188,
            105,
        );
        let star = &mut f.sprites[index];
        star.width = Some(20);
        star.height = Some(17);
        star.frame_count = Some(2);
        star.transparent = Transparency::Index(1);
        star.playback = Some(Playback {
            interval_ms: 250,
            once: false,
            max_advances: 1,
            immediate: false,
        });
    }
    if let Some(title) = title {
        let x = if mastered { 554 } else { 534 };
        for (id, offset, color) in [
            ("hud-title-shadow", 1, [0, 0, 0, 255]),
            ("hud-title", 0, [255; 4]),
        ] {
            text(
                f,
                id,
                title,
                Rect::new(x + offset, 187 + offset, (632 - x) as u32, 19),
                color,
            );
            let label = f.texts.last_mut().unwrap();
            label.centered = true;
            label.z = 106;
        }
    }
    text(
        f,
        "age",
        format!("{}岁", n(snapshot, "/stats/age")),
        Rect::new(535, 216, 80, 18),
        [255; 4],
    );
    f.texts.last_mut().unwrap().centered = true;
    for (i, (label, action)) in [
        ("参数一览", Action::Game(json!({"type":"openStatus"}))),
        ("道具一览", Action::Game(json!({"type":"openInventory"}))),
        ("地图浏览", Action::Ui(UiAction::MapOverview)),
        ("系统操作", Action::Ui(UiAction::Options)),
    ]
    .into_iter()
    .enumerate()
    {
        let id = format!("hud-{i}");
        let bounds = HUD_BUTTONS[i];
        let idx = sprite(
            f,
            &id,
            format!("install/bmp/pm06a{:02}.bmp", i + 9),
            bounds.x,
            bounds.y,
            104,
        );
        let sp = &mut f.sprites[idx];
        sp.role = Role::Control(label.into());
        sp.width = Some(52);
        sp.height = Some(30);
        sp.frame_count = Some(3);
        let (frame, hovered) = if super::motion_active(ui) {
            let hovered = ui.runtime.motion_hud.hovered == Some(i);
            let pressed = ui.runtime.motion_hud.pressed == Some(i);
            (if pressed { 2 } else { u32::from(hovered) }, hovered)
        } else {
            button_state(&id, bounds)
        };
        sp.frame = frame;
        control(f, &id, label, bounds, action, &[]);
        if hovered {
            let meta = native_shell::data();
            sprite(
                f,
                "hud-tooltip",
                "install/bmp/help.bmp",
                480,
                250 + i as i32 * 37,
                150,
            );
            text(
                f,
                "hud-tooltip-text",
                s(&meta["hudTooltips"], &format!("/{i}")),
                Rect::new(491, 255 + i as i32 * 37, 120, 16),
                [0, 0, 0, 255],
            );
            f.texts.last_mut().unwrap().font = TextFont::Original;
        }
    }
    for (id, index, action, label) in [
        ("hud-help", 4, UiAction::OpenHelp, "综合帮助"),
        ("hud-mission", 5, UiAction::OpenMission, "任务信件"),
    ] {
        if index == 5 && snapshot["missionLetter"].is_null() {
            continue;
        }
        let sprite_index = f.sprites.len();
        button(
            f,
            id,
            &native_shell::data()["hud"]["buttons"][index],
            Action::Ui(action),
            label,
            104,
            ui,
        );
        if (sampled_pointer.is_some() || competition_return)
            && let Some(sp) = f.sprites.get_mut(sprite_index)
        {
            sp.frame = button_state(id, f.controls.last().unwrap().bounds).0;
        }
    }
    // 00408D50 draws the selected HUD slot. 00414E8F reselects the cannon
    // before the walking loop, while input remains blocked by the motion cue.
    let show_cannon = match super::motion(ui).and_then(|motion| motion.frames.get(motion.cursor)) {
        Some(pose) => pose.die.is_none(),
        None => {
            competition_arrival
                || snapshot["pending"].is_null() && s(snapshot, "/phase") == "playing"
        }
    };
    if show_cannon {
        let cannon = sprite(f, "dice-cannon", "install/ani/pm06a14.flc", 544, 373, 105);
        f.sprites[cannon].transparent = Transparency::FirstPixel;
        f.sprites[cannon].frame = ui.runtime.map.cannon_frame;
    }
    let controlled = b(snapshot, "/canChooseDie");
    // 00408cfd draws all eight choices whenever workstar or the native spirit
    // permits them. The cannon and Enter remain the separate random roll.
    if controlled {
        for i in 0..8 {
            let id = format!("dice-{i}");
            let index = sprite(
                f,
                &id,
                format!("install/bmp/zhan0{}.bmp", i + 1),
                120 + i * 51,
                407,
                110,
            );
            f.sprites[index].width = Some(51);
            f.sprites[index].height = Some(63);
            f.sprites[index].frame_count = Some(3);
            let bounds = Rect::new(120 + i * 51, 407, 51, 63);
            f.sprites[index].frame = button_state(&id, bounds).0;
            control(
                f,
                &id,
                &format!("选择 {} 点", i + 1),
                bounds,
                Action::Ui(UiAction::ChooseDie {
                    value: (i + 1) as u8,
                    release: None,
                }),
                &[],
            );
            // 00414fda scans choices in ascending order. Adjacent native
            // release rectangles share their edge, so the lower die wins.
            f.controls.last_mut().unwrap().z = 1000 - i;
        }
    }
    control(
        f,
        "roll",
        "掷骰子",
        Rect::new(549, 402, 73, 68),
        Action::Game(json!({"type":"rollDice"})),
        &["Enter"],
    );
    f.controls.last_mut().unwrap().enabled =
        s(snapshot, "/phase") == "playing" && snapshot["pending"].is_null();
    if matches!(ui.screen, Screen::Game | Screen::Help) && b(&ui.profile, "/_showFps") {
        text(
            f,
            "frame-rate",
            n(&ui.profile, "/_fps").to_string(),
            Rect::new(501, 26, 80, 16),
            [255, 0, 127, 255],
        );
        let fps = f.texts.last_mut().unwrap();
        fps.font = TextFont::Original;
        fps.z = 110;
    }
    music(f, c, snapshot);
    if s(snapshot, "/pending/kind") == "allocation" {
        super::native_allocation::compose(f, c, snapshot, ui);
    } else if s(snapshot, "/pending/kind") == "blocked" {
        text(
            f,
            "blocked",
            s(snapshot, "/pending/text"),
            Rect::new(160, 116, 320, 200),
            [255; 4],
        );
        control(
            f,
            "blocked-save",
            "保存进度",
            Rect::new(230, 330, 180, 40),
            Action::Ui(UiAction::Save),
            &[],
        );
    }
}
pub(super) fn music(f: &mut SceneFrame, c: &SceneContent<'_>, snapshot: &Value) {
    // 004159a0 loads the travel map's own music from 004771d4. The map
    // snapshot also keeps transitions and system pages on the visible track.
    let music = a(c.rules, "/travelMaps")
        .iter()
        .find(|rule| s(rule, "/mapPath").rsplit('/').next() == Some(s(snapshot, "/mapId")))
        .or_else(|| {
            a(c.rules, "/stages")
                .iter()
                .find(|stage| n(stage, "/id") == n(snapshot, "/life/stage"))
        });
    if let Some(music) = music {
        sound(f, "map-music", c.resolve(s(music, "/musicPath")), true, 0);
    }
}
pub(crate) fn n1_choice_options(snapshot: &Value) -> Option<&[Value]> {
    let options = a(snapshot, "/pending/options");
    (s(snapshot, "/pending/kind") == "choice"
        && options.iter().any(|option| option["nodeId"].is_i64()))
    .then_some(options)
}

pub(super) fn n1_indicator(snapshot: &Value) -> Option<(&'static str, u32)> {
    if super::native_event_dialogue(snapshot) {
        Some(("event-next", N1_DIALOGUE_FIRST_FRONT))
    } else if n1_choice_options(snapshot).is_some() {
        Some(("event-selector", N1_CHOICE_FIRST_FRONT))
    } else {
        None
    }
}

pub(crate) fn event_choice_selection(
    snapshot: &Value,
    ui: &PresentationState,
    count: usize,
) -> (String, usize) {
    let scope = json!([snapshot["revision"], snapshot["turn"], snapshot["pending"]]).to_string();
    let selection = if s(&ui.profile, "/_eventChoice/scope") == scope {
        n(&ui.profile, "/_eventChoice/selection").max(0) as usize
    } else {
        0
    };
    (scope, selection.min(count.saturating_sub(1)))
}

pub(crate) fn event_choice_value(scope: &str, selection: usize) -> Value {
    json!({"scope":scope,"selection":selection})
}

pub(super) fn event(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
    surfaces: Option<&N1Surfaces>,
) {
    if native_map_events::spirit_panel(f, c, snapshot, ui) {
        return;
    }
    let scene = &snapshot["scene"];
    let n1_choice = n1_choice_options(snapshot).is_some();
    let n1_dialogue = super::native_event_dialogue(snapshot);
    let restored =
        (surfaces.is_none() && (n1_choice || n1_dialogue)).then(|| N1Surfaces::restored(c, scene));
    let surfaces = surfaces.or(restored.as_ref());
    let background_effect = super::n1_palette::background_effect(
        n(scene, "/backgroundMode"),
        ui.runtime.background.frame,
    );
    let pattern = c.resolve(s(scene, "/patternResource"));
    if pattern == "install/bmp/missionbg.bmp" {
        f.hold_on_exit = true;
    }
    if !pattern.is_empty() {
        let media = c.media(&pattern);
        if n(&media, "/width") == 80 && n(&media, "/height") == 160 {
            let step = ui.runtime.pattern.counter;
            let x = ui.runtime.pattern.x;
            let y = ui.runtime.pattern.y;
            for row in -1..7 {
                for col in -1..9 {
                    let index = sprite(
                        f,
                        &format!("pattern-{row}-{col}"),
                        &pattern,
                        col * 80 - x % 80,
                        row * 80 - y % 80,
                        0,
                    );
                    let sp = &mut f.sprites[index];
                    sp.source = Some(Rect::new(0, if step % 3 > 1 { 80 } else { 0 }, 80, 80));
                    sp.width = Some(80);
                    sp.height = Some(80);
                    sp.transparent = Transparency::Opaque;
                }
            }
        } else {
            let i = sprite(f, "event-pattern", pattern, 0, 0, 0);
            f.sprites[i].transparent = Transparency::Opaque;
        }
    }
    sprite(f, "event-frame", "install/bmp/frame.bmp", 0, 0, 1);
    f.sprites.last_mut().unwrap().role = Role::Panel;
    let background_start = f.sprites.len();
    super::events::background(f, c, scene, ui);
    if let Some(surfaces) = surfaces {
        f.hold_while_loading = true;
        for sprite in &mut f.sprites[background_start..] {
            surfaces.bind(sprite, surfaces.background.as_ref(), &background_effect);
        }
    }
    for (side, (key, x)) in [("leftPortraitResource", 70), ("rightPortraitResource", 482)]
        .into_iter()
        .enumerate()
    {
        let path = s(scene, &format!("/{key}"));
        if !path.is_empty() {
            let i = sprite(f, key, c.resolve(path), x, 304, 10);
            if let Some(surfaces) = surfaces {
                surfaces.bind(
                    &mut f.sprites[i],
                    surfaces.portraits[side].as_ref(),
                    &background_effect,
                );
            }
        }
    }
    let body = s(snapshot, "/pending/text");
    let choice = s(snapshot, "/pending/kind") == "choice";
    let expanded_dialogue =
        !n1_dialogue && !choice && body.chars().map(dialogue_cells).sum::<usize>() > 176;
    if !expanded_dialogue {
        let i = sprite(f, "event-talk", "install/bmp/talk.bmp", 166, 304, 11);
        f.sprites[i].transparent = Transparency::Index(0);
    }
    if n1_choice || n1_dialogue {
        // The N1 draw loops submit the background, dialogue panel, portraits,
        // and selector/continuation FLC without a cursor draw.
        f.requests.push(SceneRequest::CursorHidden(true));
    }
    if choice {
        let options = a(snapshot, "/pending/options");
        // Other non-N1 host prompts still carry
        // meaningful explanatory text. N1 itself draws only its four options.
        if !n1_choice {
            text(
                f,
                "event-text",
                s(snapshot, "/pending/text"),
                Rect::new(181, 278, 278, 24),
                [255; 4],
            );
        }
        let count = options.len();
        let (scope, selection) = event_choice_selection(snapshot, ui, count);
        let select = |selection: usize| {
            Action::Ui(UiAction::SetField {
                field: "_eventChoice".into(),
                value: event_choice_value(&scope, selection),
            })
        };
        let arrow_row = ui
            .runtime
            .n1_choice_arrow_row
            .filter(|_| n1_choice)
            .unwrap_or(selection);
        let arrow = sprite(
            f,
            "event-selector",
            "install/ani/select.flc",
            176,
            320 + arrow_row as i32 * 24,
            20,
        );
        if n1_choice {
            // 00409683 installs frame.bmp on the display surfaces. The FLC
            // draw at 0040B84E copies indices without installing its palette.
            f.sprites[arrow].palette = Some("install/bmp/frame.bmp".into());
        }
        f.sprites[arrow].playback = Some(Playback {
            interval_ms: 200,
            max_advances: 1,
            ..Default::default()
        });
        for (i, option) in options.iter().enumerate() {
            let y = 324 + i as i32 * 24;
            text(
                f,
                &format!("choice-{i}"),
                s(option, "/text"),
                Rect::new(210, y, 264, 16),
                [255; 4],
            );
            let t = f.texts.last_mut().unwrap();
            t.font = TextFont::Original;
            t.palette = Some("install/bmp/frame.bmp".into());
            t.palette_index = Some(255);
            t.clip = Some(Rect::new(166, 304, 308, 112));
            control(
                f,
                &format!("choice-{i}"),
                s(option, "/text"),
                Rect::new(196, y - 4, 278, 24),
                Action::Game(json!({"type":"chooseOption","index":n(option,"/index")})),
                &[],
            );
            let control = f.controls.last_mut().unwrap();
            control.enabled = !b(option, "/disabled");
            control.touch_only = n1_choice;
            if !n1_choice {
                control.on_hover = Some(select(i));
            }
        }
        if count > 0 {
            control(
                f,
                "event-choice-submit",
                &format!("确定选择：{}", s(&options[selection], "/text")),
                Rect::new(0, 0, 0, 0),
                Action::Game(
                    json!({"type":"chooseOption","index":n(&options[selection],"/index")}),
                ),
                if n1_choice { &[] } else { &["Enter:up"] },
            );
            f.controls.last_mut().unwrap().enabled = !b(&options[selection], "/disabled");
        }
        if count > 0 && !n1_choice {
            for (id, next, keys) in [
                (
                    "up",
                    (selection + count - 1) % count,
                    ["ArrowUp:up", "WheelUp"],
                ),
                (
                    "down",
                    (selection + 1) % count,
                    ["ArrowDown:up", "WheelDown"],
                ),
            ] {
                control(
                    f,
                    &format!("event-choice-{id}"),
                    if id == "up" {
                        "上一个选项"
                    } else {
                        "下一个选项"
                    },
                    Rect::new(0, 0, 0, 0),
                    select(next),
                    &keys,
                );
            }
        }
    } else {
        let speaker = s(snapshot, "/pending/speaker");
        if expanded_dialogue {
            expanded_dialogue_text(f, body, speaker);
        } else {
            dialogue_text(f, body, speaker, n1_dialogue);
            let i = sprite(f, "event-next", "install/ani/3.flc", 446, 396, 20);
            if n1_dialogue {
                f.sprites[i].palette = Some("install/bmp/frame.bmp".into());
            }
            f.sprites[i].playback = Some(Playback {
                interval_ms: 250,
                once: false,
                max_advances: 1,
                immediate: false,
            });
        }
        control(
            f,
            "event-continue",
            "继续对话",
            Rect::new(0, 0, 640, 480),
            Action::Game(json!({"type":"advanceEvent"})),
            if n1_dialogue {
                // 0040B56B/0040B60F query DIK_RETURN (1C).
                &["Enter"]
            } else {
                &["Enter", "Space"]
            },
        );
    }
}

fn dialogue_cells(ch: char) -> usize {
    if ch.is_ascii() { 1 } else { 2 }
}

fn expanded_dialogue_text(f: &mut SceneFrame, body: &str, speaker: &str) {
    const WIDTH: u32 = 480;
    const ROW: u32 = 22;
    let mut rows = Vec::new();
    for line in body.split('\n') {
        let mut start = 0;
        let mut cells = 0;
        for (offset, ch) in line.char_indices() {
            if cells + dialogue_cells(ch) > WIDTH as usize / 8 {
                let prefix = &line[start..offset];
                let carry = prefix
                    .chars()
                    .next_back()
                    .filter(|_| "，。、！？；：）』」》…".contains(ch));
                let split = offset - carry.map_or(0, char::len_utf8);
                rows.push(&line[start..split]);
                start = split;
                cells = carry.map_or(0, dialogue_cells);
            }
            cells += dialogue_cells(ch);
        }
        rows.push(&line[start..]);
    }
    let body_height = (rows.len() as u32 * ROW).min(330);
    let heading = if speaker.is_empty() { 0 } else { 24 };
    let top = 460 - (body_height + heading + 46) as i32;
    let bounds = Rect::new(64, top, 512, body_height + heading + 46);
    f.fills.push(SceneFill {
        id: "reading-panel".into(),
        bounds,
        color: [28, 25, 22, 255],
        z: 850,
        ..Default::default()
    });
    if !speaker.is_empty() {
        text(
            f,
            "event-speaker",
            speaker,
            Rect::new(80, top + 12, WIDTH, 20),
            [236, 204, 147, 255],
        );
    }
    text(
        f,
        "event-text-expanded",
        rows.join("\n"),
        Rect::new(80, top + 12 + heading as i32, WIDTH, body_height),
        [255, 249, 236, 255],
    );
    if let Some(text) = f.texts.last_mut() {
        text.font = TextFont::Original;
        text.line_height = ROW;
    }
    text(
        f,
        "event-text-continue",
        "继续",
        Rect::new(518, 431, 42, 20),
        [236, 204, 147, 255],
    );
}

#[cfg(test)]
#[test]
fn long_web_dialogue_keeps_the_last_glyph_inside_the_reading_panel() {
    let body = "这是给下一回合准备的任务说明。".repeat(7) + "收尾线索。";
    let mut frame = SceneFrame::default();
    expanded_dialogue_text(&mut frame, &body, "任务委托人");
    let text = frame
        .texts
        .iter()
        .find(|text| text.id == "event-text-expanded")
        .unwrap();
    assert_eq!(text.text.replace('\n', ""), body);
    assert!(text.text.ends_with("收尾线索。"));
    assert!(!text.text.lines().any(|row| row.starts_with('。')));
    assert!(text.bounds.y + (text.bounds.height as i32) <= 431);
    assert!(text.bounds.height / text.line_height >= 4);
}

/// N1 opcode 4: 0040b430 -> 00409d70 -> 0040e580 uses the original
/// 8x16/16x16 bitmap font. The first line is 32 GBK bytes; the next four
/// are 36 bytes, 18 pixels apart. These offsets are relative to talk.bmp.
fn dialogue_text(f: &mut SceneFrame, body: &str, speaker: &str, n1_dialogue: bool) {
    let clip = Rect::new(166, 304, 308, 112);
    let mut line = |id: &str, value: String, bytes: &[u8], bounds: Rect, index: u8| {
        text(f, id, value, bounds, [255; 4]);
        let t = f.texts.last_mut().unwrap();
        t.font = if n1_dialogue {
            TextFont::N1Bytes(bytes.to_vec())
        } else {
            TextFont::Original
        };
        t.line_height = 16;
        t.clip = Some(clip);
        t.palette = Some("install/bmp/frame.bmp".into());
        t.palette_index = Some(index);
    };
    if !speaker.is_empty() {
        let (encoded, _, _) = encoding_rs::GBK.encode(speaker);
        line(
            "event-speaker",
            speaker.into(),
            &encoded,
            Rect::new(172, 306, 296, 16),
            1,
        );
    }
    // The optical dialogue catalog round-trips to GBK. Keep the resulting
    // slices through rasterization, including a lead byte at a row boundary.
    let (body, _, _) = encoding_rs::GBK.encode(body);
    let (first, rest) = body.split_at(body.len().min(32));
    for (row, bytes) in std::iter::once(first)
        .chain(rest.chunks(36))
        .take(5)
        .enumerate()
    {
        if bytes.is_empty() {
            break;
        }
        let (decoded, _, _) = encoding_rs::GBK.decode(bytes);
        let (x, width) = if row == 0 { (204, 256) } else { (172, 288) };
        line(
            &format!("event-text-{row}"),
            decoded.into_owned(),
            bytes,
            Rect::new(x, 324 + row as i32 * 18, width, 16),
            255,
        );
    }
}

pub(super) fn overview(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
) {
    // 00402CD8 copies a complete offscreen terrain before the first flip.
    f.hold_while_loading = true;
    let map = map_for(c, snapshot);
    // Original map construction loads the tooltip before any HUD hover.
    f.required_resources.push("install/bmp/help.bmp".into());
    for key in ["hoverSound", "clickSound"] {
        if let Some(resource) = c.native_profile()[key].as_str() {
            f.required_resources.push(resource.into());
        }
    }
    let stage = n(snapshot, "/life/stage");
    let special = b(snapshot, "/life/traveling");
    let meta = a(c.rules, "/mapOverview/maps").iter().find(|v| {
        v["mapId"] == snapshot["mapId"]
            && b(v, "/special") == special
            && (special || n(v, "/index") == stage)
    });
    if let Some(meta) = meta {
        f.palette = Some("install/bmp/empty.bmp".into());
        f.palette_sections
            .push(("install/bmp/pm06a010.bmp".into(), 222, 254));
        for (i, tile) in a(meta, "/tiles").iter().enumerate() {
            if let Some(index) = image(f, &format!("overview-{i}"), tile, 0) {
                f.sprites[index].role = Role::Terrain;
                f.sprites[index].width = Some(n(meta, "/tileWidth") as u32);
                f.sprites[index].height = Some(n(meta, "/tileHeight") as u32);
                f.sprites[index].transparent = Transparency::Opaque;
                f.sprites[index].palette = Some(f.sprites[index].resource_id.clone());
            }
        }
        let cols = n(meta, "/columns").max(1);
        let rows = n(meta, "/rows").max(1);
        f.camera = CameraState {
            columns: cols as u32,
            rows: rows as u32,
            ..CameraState::new(s(map, "/id"))
        };
        let actor = world(map, n(snapshot, "/tileId").max(0) as usize);
        let camera = if ui.camera == (0, 0) && !b(&ui.profile, "/_cameraManual") {
            (actor.0 - 320, actor.1 - 245)
        } else {
            ui.camera
        };
        let x = camera.0 / cols;
        let y = camera.1 / rows;
        let width = n(meta, "/tileWidth");
        let height = n(meta, "/tileHeight");
        native_overview::draw_border(f, x, y, width, height);
        let markers = &c.rules["mapOverview"]["markers"];
        let player = (x + width / 2 - 24, y + height / 2 - 48);
        let mut marker = markers[0].clone();
        marker["x"] = json!(player.0);
        marker["y"] = json!(player.1);
        marker["frame"] = json!(ui.runtime.overview_frame);
        marker["transparent"] = json!("firstPixel");
        animation(f, "overview-player", &marker, 7);
        if stage != 2 && !special {
            for (i, cell) in a(snapshot, "/spirits/positions").iter().enumerate().take(5) {
                let mut marker = markers[i + 1].clone();
                let attached = snapshot["spirits"]["active"].as_u64() == Some(i as u64);
                let world = (
                    (n(map, "/chipSize/width") - 100) / 2
                        + n(cell, "/column") * n(map, "/chipSize/width") / 2
                        + n(map, "/chipOrigin/x"),
                    n(cell, "/row") * n(map, "/chipSize/height") / 2 - 50 + n(map, "/chipOrigin/y"),
                );
                let position = if attached {
                    (player.0, y + height / 2 - 72)
                } else {
                    (world.0 / cols, world.1 / rows)
                };
                marker["x"] = json!(position.0);
                marker["y"] = json!(position.1);
                marker["frame"] = json!(ui.runtime.overview_frame);
                marker["transparent"] = json!("firstPixel");
                animation(f, &format!("overview-spirit-{i}"), &marker, 2 + i as i32);
            }
        }
    }
    control(
        f,
        "overview-back",
        "关闭地图浏览",
        Rect::new(0, 0, 0, 0),
        Action::Ui(UiAction::Back),
        &["Escape", "MouseRight"],
    );
}

/// Extend the visible scene only. The nine-slot palette cache and the camera
/// recorded by a save belong to the original game and must not depend on CSS.
pub(crate) fn layout_scene(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
    viewport: &crate::input::CanvasViewport,
) {
    use virtual_life_render::viewport::{Page, View, intersection};
    #[cfg(feature = "test-api")]
    if viewport.reference {
        return;
    }
    let Some(size) = viewport.size else { return };
    let id = f.camera.scene.as_str();
    let terrain = f.sprites.iter().any(|s| s.role == Role::Terrain);
    let page = if f.video.is_some() || f.transform.is_some() {
        Page::Movie
    } else if ui.screen == Screen::MapOverview {
        Page::Overview
    } else if ui.screen == Screen::Saves {
        Page::Saves
    } else if f.sprites.iter().any(|sp| sp.id == "parameters-portrait") {
        Page::Status
    } else if f.sprites.iter().any(|sp| sp.id == "inventory-background") {
        Page::Inventory
    } else if !terrain
        && (f.key.starts_with("native:")
            || f.sprites
                .iter()
                .any(|sp| sp.id == "relationship-background")
            || matches!(
                s(snapshot, "/nativeView/kind"),
                "fortune" | "school" | "housing"
            ))
        && ui.screen == Screen::Game
    {
        Page::Counter
    } else if id == "menu" && ui.screen == Screen::Menu {
        Page::Menu
    } else if id == "profile" {
        Page::Profile
    } else if matches!(id, "options" | "main-options") {
        Page::Options
    } else if matches!(
        id,
        "fire" | "fist" | "hammer" | "gas" | "firebee" | "tracking"
    ) {
        Page::Arcade
    } else if id.starts_with("battle-") || id == "final" {
        Page::Battle
    } else if id.starts_with("summary/") {
        Page::Summary
    } else if f.sprites.iter().any(|sp| sp.id == "event-frame")
        && !f.fills.iter().any(|fill| fill.id == "reading-panel")
    {
        Page::Story
    } else if terrain {
        Page::Map
    } else {
        Page::Panel
    };
    let mut view = View::new(page, size, viewport.insets);
    view.modal = (page == Page::Saves && ui.saves.confirm)
        || (page == Page::Inventory && f.sprites.iter().any(|sp| sp.id.contains("confirm")))
        || f.fills.iter().any(|a| a.id == "name-dialog")
        || (page == Page::Map
            && f.controls.iter().any(|a| {
                a.enabled
                    && a.id != "roll"
                    && !a.id.starts_with("hud-")
                    && !a.id.starts_with("dice-")
            }));
    if page == Page::Profile && view.modal {
        let [x, y, w, h] = view.safe;
        let width = w.min(456);
        view.base = virtual_life_render::viewport::Area::fit(
            [168, 164, 304, 150],
            [x + (w - width) / 2, y, width, h],
        );
    }
    if page == Page::Map && view.modal {
        // Map events are independent floating windows.
        let window = if f.sprites.iter().any(|s| s.id == "help-background") {
            [110, 48, 420, 388]
        } else {
            [48, 25, 544, 432]
        };
        view.base = virtual_life_render::viewport::Area::fit(window, view.safe);
    }
    if page == Page::Arcade && matches!(id, "tracking" | "gas") {
        // These games use three outcome markers instead of a numeric score.
        view.parts[2].src = [202, 414, 222, 66];
    }
    if f.sprites.iter().any(|s| s.id.ends_with("-cursor")) {
        view.pointer = viewport
            .cursor
            .map(|p| view.position(size, p).map(|x| x.floor() as i32));
    }
    if matches!(page, Page::Overview | Page::Map)
        && let Some(map) = a(c.maps, "/maps").iter().find(|m| m["id"] == id)
    {
        let tiles = a(map, "/backgroundTiles");
        let width = tiles
            .iter()
            .map(|t| n(t, "/x") + n(t, "/width"))
            .max()
            .unwrap_or(640);
        let height = tiles
            .iter()
            .map(|t| n(t, "/y") + n(t, "/height"))
            .max()
            .unwrap_or(480);
        let origin = if page == Page::Map {
            (f.camera.x, f.camera.y)
        } else {
            camera_for_actor(ui, actor_position(map, snapshot))
        };
        let mut window = if let Some(a) = view.world {
            a.src
        } else {
            View::new(Page::Map, size, viewport.insets)
                .world
                .unwrap()
                .src
        };
        for (i, limit, start) in [(0, width, origin.0), (1, height, origin.1)] {
            let spare = limit - window[i + 2];
            window[i] = if spare >= 0 {
                (window[i] + start).clamp(0, spare) - start
            } else {
                spare / 2 - start
            };
        }
        if let Some(world) = &mut view.world {
            world.src = window;
            for (i, tile) in tiles.iter().enumerate() {
                let b = [
                    n(tile, "/x") - origin.0,
                    n(tile, "/y") - origin.1,
                    n(tile, "/width"),
                    n(tile, "/height"),
                ];
                let clip = intersection(b, window);
                if clip[2] <= 0 || clip[3] <= 0 {
                    continue;
                }
                let key = format!("map-{i}");
                if f.sprites.iter().any(|s| s.id == key) {
                    continue;
                }
                let index = sprite(f, &key, s(tile, "/resourceId"), b[0], b[1], 0);
                let sp = &mut f.sprites[index];
                sp.role = Role::Terrain;
                sp.transparent = Transparency::Opaque;
                sp.width = Some(b[2] as u32);
                sp.height = Some(b[3] as u32);
                if map["id"] == snapshot["mapId"] {
                    sp.index_map = native_terrain::index_map(native_terrain::construction_map(
                        snapshot,
                        native_terrain::display_phase(ui),
                        &ui.runtime.map,
                    ));
                }
            }
        } else {
            let [x, y, w, h] = intersection(
                [
                    window[0] + origin.0,
                    window[1] + origin.1,
                    window[2],
                    window[3],
                ],
                [0, 0, width, height],
            );
            let (cols, rows) = (f.camera.columns.max(1) as i32, f.camera.rows.max(1) as i32);
            f.fills.retain(|s| !s.id.starts_with("overview-box-"));
            native_overview::draw_border(f, x / cols, y / rows, w / cols, h / rows);
            // The travel map has five rows but only four columns. Undo the
            // original overview squeeze without stretching the actor markers.
            if rows != cols {
                let [x, y, w, h] = view.safe;
                let available = if view.portrait() {
                    [x + 4, y, w - 8, h - 62]
                } else {
                    [x, y, w - 112, h]
                };
                view.base.dst =
                    virtual_life_render::viewport::Area::fit([0, 0, width, height], available).dst;
            }
            if let Some(back) = f.controls.iter_mut().find(|c| c.id == "overview-back") {
                let [bx, by, bw, bh] = view.parts[0].src;
                back.bounds = Rect::new(bx, by, bw as u32, bh as u32);
                text(
                    f,
                    "overview-back",
                    "返回",
                    Rect::new(bx, by + 12, bw as u32, 22),
                    [255; 4],
                );
                f.texts.last_mut().unwrap().centered = true;
            }
        }
    }
    f.camera.view = view;
}
