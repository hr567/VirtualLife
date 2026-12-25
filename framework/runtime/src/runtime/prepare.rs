use super::*;

pub fn prepare_scene(
    viewport: Option<Res<crate::input::CanvasViewport>>,
    cache: Option<NonSend<crate::CachedAsset>>,
    media: Option<Res<crate::render::AdapterMedia>>,
    mut host: ResMut<GameHost>,
    mut current: ResMut<CurrentScene>,
    mut bank: ResMut<AssetStore>,
    mut requests: ResMut<PlatformRequests>,
    mut actions: ResMut<Actions>,
) {
    let load_resources =
        media.is_none_or(|media| media.0 == crate::render::MediaPolicy::LoadResources);
    if host.catalogs.is_null() {
        return;
    }
    if host.die_choice_pending() && !host.valid_die_choice() {
        host.cancel_die_choice();
    }
    host.maybe_migrate(&mut requests);
    let host = &mut *host;
    if host.native_load_front.is_none()
        && host.video_resource.is_some()
        && host
            .ui
            .runtime
            .sequence
            .as_ref()
            .and_then(|sequence| sequence.cues.front())
            .is_some_and(|cue| cue.kind == "light-enter" && cue.frame == 0)
    {
        // New and restored lives share the same map and entry-light readiness.
        host.native_load_front = Some(NativeLoadFront::AwaitingMap);
    }
    let content = SceneContent {
        manifest: &host.catalogs["manifest"],
        maps: &host.catalogs["maps"],
        rules: &host.catalogs["rules"],
    };
    presentation::prepare_map_surfaces(&content, &host.snapshot, &mut host.ui);
    presentation::prepare_spirit_slot_palette(&content, &host.snapshot, &mut host.ui);
    if !host.hidden && host.error.is_none() {
        presentation::prepare_arrival_pointer(&host.snapshot, &mut host.ui);
    }
    presentation::prepare_spirit_audio(&host.snapshot, &mut host.ui);
    presentation::retain_stat_shop_description(&host.snapshot, &mut host.ui);
    let mission_paper = presentation::mission_input_phase(&host.ui) == Some("mission-paper");
    if mission_paper && let Some(point) = host.ui.runtime.mission_input.point {
        host.ui.pointer = point;
    }
    let mut frame = if let Some(poll) = &host.mission_map_poll {
        let mut ui = host.ui.clone();
        ui.pointer = poll.point;
        ui.hover.clone_from(&poll.hover);
        ui.pressed.clone_from(&poll.pressed);
        ui.runtime.mouse_left_down = false;
        let mut frame = presentation::compose(&content, &host.snapshot, &ui);
        frame.submission = Some(MISSION_MAP_POLL);
        frame.hold_while_loading = true;
        for control in &mut frame.controls {
            control.enabled = false;
        }
        frame
    } else {
        presentation::compose(&content, &host.snapshot, &host.ui)
    };
    if frame.submission == Some(N1_DIALOGUE_FIRST_FRONT) && host.n1_dialogue_input.confirmed() {
        for control in &mut frame.controls {
            control.enabled = false;
        }
    }
    let idle_map = host.ui.screen == Screen::Game && host.idle_map_available();
    if idle_map {
        if (current.0.key != frame.key || host.loading) && !host.ui.runtime.mouse_left_down {
            // Recheck hover against the restored map before drawing its first frame.
            let hover =
                crate::input::hit(&frame, host.ui.pointer, crate::input::HitMode::MouseHover)
                    .map(|control| control.id);
            if host.ui.hover != hover {
                host.ui.hover = hover;
                frame = presentation::compose(&content, &host.snapshot, &host.ui);
            }
        }
        frame.hold_while_loading = true;
    }
    if host.reincarnation_active()
        && let Some(poll) = &host.reincarnation_poll
        && let Some(button_frames) = poll.button_frames
    {
        for sprite in &mut frame.sprites {
            if let Some(index) = REINCARNATION_BUTTONS.iter().position(|id| *id == sprite.id) {
                sprite.frame = button_frames[index];
            }
        }
    }
    if host.save_completion.is_some() || host.native_load_front.is_some() {
        frame
            .controls
            .iter_mut()
            .for_each(|control| control.enabled = false);
    }
    if host.native_load_front == Some(NativeLoadFront::AwaitingMap) {
        presentation::defer_map_entry_light(&mut frame);
    }
    host.ui.runtime.n1_choice_arrow_row = None;
    if let Some(pending) = &host.pending_die_choice {
        for sprite in &mut frame.sprites {
            if let Some(index) = sprite
                .id
                .strip_prefix("dice-")
                .and_then(|index| index.parse::<i32>().ok())
            {
                let left = 120 + index * 51;
                if (0..8).contains(&index)
                    && (left..=left + 51).contains(&pending.point.0)
                    && (407..=470).contains(&pending.point.1)
                {
                    sprite.frame = 2;
                }
            }
        }
        frame
            .controls
            .iter_mut()
            .for_each(|control| control.enabled = false);
        frame.tick = None;
    }

    if let Some(viewport) = viewport.as_deref() {
        presentation::layout_scene(&mut frame, &content, &host.snapshot, &host.ui, viewport);
    }
    let mut resources = HashSet::new();
    resources.extend(
        frame
            .required_resources
            .iter()
            .map(|id| content.resolve(id)),
    );
    for sp in &frame.sprites {
        let meta = content.media(&sp.resource_id);
        let width = sp
            .width
            .unwrap_or(meta["width"].as_u64().unwrap_or(640) as u32);
        let height = sp
            .height
            .unwrap_or(meta["height"].as_u64().unwrap_or(480) as u32);
        let [left, top, w, h] = frame.camera.view.clip(&sp.role, &sp.id);
        if sp.x < left + w
            && sp.y < top + h
            && sp.x + width as i32 > left
            && sp.y + height as i32 > top
        {
            resources.insert(content.resolve(&sp.resource_id));
        }
        if let Some(p) = &sp.palette {
            resources.insert(content.resolve(p));
        }
        resources.extend(
            sp.palette_sections
                .iter()
                .map(|(id, _, _)| content.resolve(id)),
        );
        if let Some(palette) = &sp.bitmap_palette {
            resources.insert(content.resolve(&palette.base));
            resources.extend(
                palette
                    .sections
                    .iter()
                    .map(|(id, _, _)| content.resolve(id)),
            );
            resources.extend(
                palette
                    .overrides
                    .iter()
                    .map(|over| content.resolve(&over.resource_id)),
            );
        }
    }
    for (p, _, _) in &frame.palette_sections {
        resources.insert(content.resolve(p));
    }
    for over in &frame.palette_overrides {
        resources.insert(content.resolve(&over.resource_id));
    }
    if let Some(p) = &frame.palette {
        resources.insert(content.resolve(p));
    }
    if let Some(summary) = &frame.summary {
        resources.insert(content.resolve(&summary.actor_resource));
        resources.insert(content.resolve(&summary.portrait_resource));
    }
    resources.extend(
        frame
            .sounds
            .iter()
            .map(|sound| content.resolve(&sound.resource_id)),
    );
    if !frame.texts.is_empty() || host.error.is_some() {
        resources.insert("install/font/ascfont.16".into());
        resources.insert("install/font/stdfont.16".into());
        if bank.has_glyphs {
            resources.insert(crate::assets::UI_FONT_RESOURCE.into());
        }
    }
    if host.scene_key != frame.key {
        host.scene_key = frame.key.clone();
        host.ui.scene_ms = 0;
        host.generation = host.generation.wrapping_add(1);
        host.video_request = None;
    }
    let next_video = frame.video.as_ref().map(|video| video.resource_id.clone());
    let new_life_captions = frame.key.starts_with("native-presentation:prologue:")
        && content.rules["epilogue"]["movie"].as_str() == next_video.as_deref();
    if host.video_resource != next_video {
        // Decoder objects belong to the current scene/clip. In particular,
        // subtitles and the defeat/victory outro share a domain phase but
        // must not share a decoder generation or retain its old DOM video.
        if host.video_resource.is_some() {
            host.generation = host.generation.wrapping_add(1);
            if load_resources {
                host.request(&mut requests, "videoClose", Value::Null);
            }
        }
        host.video_resource = next_video;
        host.video_request = None;
        bank.video = None;
        bank.revision = bank.revision.wrapping_add(1);
    }
    let mut missing = false;
    // A headless host consumes the scene description and never waits for pixels.
    if load_resources {
        for id in &resources {
            if !bank.has(id) {
                if !bank.requested.contains(id) && !bank.failures.contains_key(id) {
                    // A verified memory hit is already available to this frame. Do
                    // not suspend the game clock for a round trip through Last.
                    if let Some(bytes) = cache.as_ref().and_then(|lookup| (lookup.0)(id)) {
                        host.install_asset(&mut bank, id, bytes);
                        continue;
                    }
                    bank.requested.insert(id.clone());
                    let generation = host.generation;
                    host.request(
                        &mut requests,
                        "asset",
                        json!({"resourceId":id,"generation":generation}),
                    );
                }
                missing = true;
            }
        }
    }
    if let Some((_, error)) = bank.failures.iter().next() {
        host.error = Some(error.clone());
    }
    if load_resources && let Some(video) = &frame.video {
        let desired = video.time_ms * u64::from(video.fps.max(1)) / 1000;
        let decoded = bank
            .video
            .as_ref()
            .filter(|(id, _, _)| *id == video.resource_id);
        let ready = decoded.is_some_and(|(_, frame, _)| *frame == desired);
        if !ready {
            // The new-life captions use their own clock once the clip has a picture.
            // A delayed decode leaves that picture in the canvas until its replacement arrives.
            let captions_can_run = new_life_captions && decoded.is_some();
            missing |= !captions_can_run;
            if host.video_request.is_none() {
                let generation = host.generation;
                host.request(&mut requests,"videoFrame",json!({"resourceId":video.resource_id,"frame":desired,"fps":video.fps,"generation":generation}));
                host.video_request = Some((video.resource_id.clone(), desired));
            }
        }
    }
    host.ui.profile["_cursorHidden"] = json!(false);
    for request in &frame.requests {
        match request {
            SceneRequest::AfterDelay {
                elapsed_ms,
                delay_ms,
                action,
            } => {
                if !host.hidden && !missing && host.error.is_none() && *elapsed_ms >= *delay_ms {
                    actions.0.push_back(action.clone());
                }
            }
            SceneRequest::Prefetch(ids) => {
                if load_resources && *ids != host.last_prefetch {
                    host.last_prefetch = ids.clone();
                    host.request(&mut requests, "prefetch", json!({"resources":ids}));
                }
            }
            SceneRequest::AfterAnimation {
                resource_id,
                elapsed_ms,
                action,
            } => {
                resources.insert(resource_id.clone());
                let duration = if !load_resources {
                    let content = SceneContent {
                        manifest: &host.catalogs["manifest"],
                        maps: &host.catalogs["maps"],
                        rules: &host.catalogs["rules"],
                    };
                    let media = content.media(resource_id);
                    media["frameCount"].as_u64().map(|count| {
                        count.saturating_mul(media["frameDelayMs"].as_u64().unwrap_or(100).max(1))
                    })
                } else {
                    bank.frame_count(resource_id)
                        .map(|count| u64::from(count) * u64::from(bank.delay(resource_id)))
                };
                if !host.hidden
                    && !missing
                    && host.error.is_none()
                    && duration.is_some_and(|ms| *elapsed_ms > ms)
                {
                    actions.0.push_back(action.clone());
                }
            }
            SceneRequest::CursorHidden(hidden) => {
                host.ui.profile["_cursorHidden"] = json!(hidden);
            }
        }
    }
    if host.ui.screen == Screen::Options && host.ui.profile["_optionsPage"] == "menu" {
        host.saves_parent_resources.clone_from(&resources);
    } else if host.ui.screen == Screen::Saves
        && host.return_screen == Screen::Options
        && host.ui.saves.mode == crate::scene::NativeSaveMode::Save
    {
        // 004030BF blits from the caller's already loaded surface on return.
        resources.extend(host.saves_parent_resources.iter().cloned());
    } else {
        host.saves_parent_resources.clear();
    }
    let uses_map_parent = matches!(host.ui.screen, Screen::MapOverview | Screen::Options)
        || host.ui.screen == Screen::Saves && host.return_screen == Screen::Options;
    if uses_map_parent {
        resources.extend(host.map_parent_resources.iter().cloned());
    }
    bank.retain_scene(&resources);
    if idle_map {
        host.map_parent_resources = resources;
    } else if !uses_map_parent {
        host.map_parent_resources.clear();
    }
    host.loading = missing;
    if !missing
        && !host.hidden
        && host.error.is_none()
        && let Some(background) = match host.ui.screen {
            Screen::Menu => Some("menu-background"),
            Screen::Profile => Some("profile-background"),
            Screen::MainOptions => Some("main-options-background"),
            _ => None,
        }
        && frame.sprites.iter().any(|sprite| sprite.id == background)
        && let Some(pointer) = host.shell_load_pointer.take()
    {
        use crate::input::{HitMode, hit};
        host.ui.pointer = pointer.point;
        host.ui.runtime.mouse_left_down = pointer.held;
        host.ui.hover = hit(&frame, pointer.point, HitMode::MouseHover).map(|control| control.id);
        let pressed = pointer
            .held
            .then(|| hit(&frame, pointer.point, HitMode::MousePress))
            .flatten();
        host.ui.pressed = pressed.as_ref().map(|control| control.id.clone());
        if let Some(SceneControl {
            action: Action::Ui(UiAction::SetVolumeAt { level, pixel }),
            ..
        }) = pressed
        {
            host.set_volume(level, Some(pixel), &mut requests);
        }
        if pointer.released
            && let Some(control) = hit(&frame, pointer.point, HitMode::MouseRelease)
        {
            match control.action {
                Action::Ui(UiAction::SetField { .. }) => {
                    host.apply_profile_field_release(&frame, pointer.point, HitMode::MouseRelease);
                }
                Action::Ui(UiAction::SetLengthPreset(length)) => {
                    host.set_length_preset(length, &mut requests);
                }
                Action::Ui(UiAction::SetGraphicsStyle(style)) => {
                    host.set_graphics_style(style, &mut requests);
                }
                Action::Ui(UiAction::EditName) => {
                    host.mark_ui_click(&control);
                    host.begin_name(&mut requests);
                }
                Action::Ui(
                    UiAction::NewProfile
                    | UiAction::Load
                    | UiAction::MainOptions
                    | UiAction::RequestExit { .. }
                    | UiAction::StartGame
                    | UiAction::MainMenu
                    | UiAction::Back,
                ) => {
                    host.mark_ui_click(&control);
                    actions.0.push_front(control.action);
                    // The buffered action is applied on the next update. Keep the
                    // current canvas and reject clicks on the departing controls.
                    frame.hold_while_loading = true;
                    host.loading = true;
                    current.0 = frame;
                    return;
                }
                _ => {}
            }
        }
        let content = SceneContent {
            manifest: &host.catalogs["manifest"],
            maps: &host.catalogs["maps"],
            rules: &host.catalogs["rules"],
        };
        presentation::update_presentation(&content, &host.snapshot, &mut host.ui, 0);
        frame = presentation::compose(&content, &host.snapshot, &host.ui);
    }
    if mission_paper && !missing && !host.hidden && host.error.is_none() {
        let input = &host.ui.runtime.mission_input;
        if input.key_confirm || input.mouse_release || input.requested {
            // 0041A964/0041AA0D flip the complete letter before dismissing it.
            frame.submission = Some(presentation::MISSION_PAPER_END);
            for control in &mut frame.controls {
                control.enabled = false;
            }
        }
    }
    if !missing
        && !host.hidden
        && host.error.is_none()
        && host.snapshot["pending"]["kind"] == "competition"
    {
        let content = SceneContent {
            manifest: &host.catalogs["manifest"],
            maps: &host.catalogs["maps"],
            rules: &host.catalogs["rules"],
        };
        if presentation::poll_arrival_map(&frame, &content, &host.snapshot, &mut host.ui) {
            // The redraw updates frame indices and palette entries in already loaded assets.
            frame = presentation::compose(&content, &host.snapshot, &host.ui);
        }
        if host.quiz_welcome_mouse_release
            && host.snapshot["pending"]["state"]["phase"] == "quizIntro"
            && let Some(Action::Game(command)) = frame
                .controls
                .iter()
                .find(|control| control.id == "competition-continue" && control.enabled)
                .map(|control| control.action.clone())
        {
            // 0044B624 polls before the first welcome draw. Use the ready frame
            // as the final welcome submission when that poll starts the quiz.
            host.quiz_welcome_mouse_release = false;
            host.send(command);
            if host.snapshot["pending"]["state"]["phase"] == "quizQuestion" {
                presentation::finish_terminal_frame(
                    &mut frame,
                    Some(presentation::QUIZ_SUBMISSION),
                );
            }
        }
    }
    if !missing
        && !host.hidden
        && host.error.is_none()
        && host.snapshot["nativeView"]["kind"] == "housing"
    {
        let content = SceneContent {
            manifest: &host.catalogs["manifest"],
            maps: &host.catalogs["maps"],
            rules: &host.catalogs["rules"],
        };
        presentation::poll_housing_preview(&mut frame, &content, &host.snapshot, &mut host.ui);
    }
    if !missing
        && !host.hidden
        && host.error.is_none()
        && host.snapshot["pending"]["kind"] == "inventory"
        && frame
            .sprites
            .iter()
            .any(|sprite| sprite.id == "inventory-background")
        && let Some(session) = host.session.as_mut()
        && session.poll_inventory_animations()
    {
        host.snapshot =
            serde_json::to_value(session.snapshot()).expect("Typed snapshot serializes");
        let inventory_content = SceneContent {
            manifest: &host.catalogs["manifest"],
            maps: &host.catalogs["maps"],
            rules: &host.catalogs["rules"],
        };
        presentation::refresh_inventory_animations(&mut frame, &inventory_content, &host.snapshot);
    }
    if missing {
        frame.description = "正在读取原版资源…".into();
    }
    if !host.notice.is_empty()
        && host.save_completion.is_none()
        && (host.migration_warning || matches!(host.ui.screen, Screen::Profile | Screen::Saves))
    {
        frame.texts.push(SceneText {
            id: "notice".into(),
            text: host.notice.clone(),
            bounds: if host.ui.screen == Screen::Game {
                Rect::new(48, 8, 540, 40)
            } else {
                Rect::new(104, 438, 500, 36)
            },
            color: [255, 230, 180, 255],
            z: 9500,
            line_height: 20,
            ..Default::default()
        });
    }
    if let Some(error) = &host.error {
        frame.fills.push(SceneFill {
            id: "error-panel".into(),
            bounds: Rect::new(80, 145, 480, 190),
            color: [0, 0, 0, 240],
            z: 10_000,
            ..Default::default()
        });
        frame.texts.push(SceneText {
            id: "error-text".into(),
            text: error.clone(),
            bounds: Rect::new(96, 162, 448, 110),
            color: [255; 4],
            z: 10_001,
            line_height: 22,
            ..Default::default()
        });
        frame.texts.push(SceneText {
            id: "retry-label".into(),
            text: "重试 / 返回".into(),
            bounds: Rect::new(232, 290, 180, 24),
            color: [255; 4],
            z: 10_001,
            line_height: 22,
            ..Default::default()
        });
        frame.controls.push(SceneControl {
            id: "retry".into(),
            label: "重试 / 返回".into(),
            bounds: Rect::new(220, 282, 200, 38),
            action: Action::Ui(UiAction::Back),
            enabled: true,
            hover_when_disabled: false,
            z: 10_002,
            keys: vec!["Escape".into(), "Enter".into()],
            on_press: None,
            on_release: None,
            on_hover: None,
            on_leave: None,
            native_mouse: false,
            native_held: false,
            touch_only: false,
            double_click_bounds: None,
            on_double_click: None,
            native_scroll: None,
        });
    }
    #[cfg(feature = "test-api")]
    if let Some(id) = host.ui.profile["_testControl"].as_str() {
        if let Some(control) = frame.controls.iter().find(|c| c.id == id && c.enabled) {
            actions.0.push_back(control.action.clone());
        }
        host.ui.profile["_testControl"] = Value::Null;
    }
    if let Some(viewport) = viewport.as_deref()
        && frame.camera.view.page == virtual_life_protocol::viewport::Page::Reference
    {
        let content = SceneContent {
            manifest: &host.catalogs["manifest"],
            maps: &host.catalogs["maps"],
            rules: &host.catalogs["rules"],
        };
        presentation::layout_scene(&mut frame, &content, &host.snapshot, &host.ui, viewport);
    }
    if host.error.is_some() {
        frame.camera.view.modal = true;
    }
    current.0 = frame;
}
