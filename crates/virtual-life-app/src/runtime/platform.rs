use super::*;

pub fn receive_platform(
    mut events: ResMut<PlatformEvents>,
    mut host: ResMut<GameHost>,
    mut bank: ResMut<ImageBank>,
    mut requests: ResMut<PlatformRequests>,
    current: Res<CurrentScene>,
    mut actions: ResMut<Actions>,
    #[cfg(feature = "test-api")] audio: Res<TestAudioState>,
) {
    if !host.init_sent {
        host.init_sent = true;
        host.request(
            &mut requests,
            "init",
            json!({"testApi":cfg!(feature="test-api")}),
        );
    }
    while let Some(PlatformEvent {
        id,
        operation,
        mut value,
        error,
        bytes,
    }) = events.0.pop_front()
    {
        if host.receive_storage(id, &operation, &value, error.as_deref(), &mut requests) {
            continue;
        }
        if let Some(error) = error {
            if ["asset", "videoFrame"].contains(&operation.as_str())
                && value["generation"]
                    .as_u64()
                    .is_some_and(|generation| generation != u64::from(host.generation))
            {
                if operation == "asset"
                    && let Some(resource) = value["resourceId"].as_str()
                {
                    // The obsolete download must stop owning this id, or
                    // revisiting its scene would wait forever on a request
                    // whose error was deliberately discarded.
                    bank.requested.remove(resource);
                }
                continue;
            }
            if [
                "save",
                "load",
                "import",
                "export",
                "settingsSet",
                "audioUnlock",
                "audioUnlocked",
            ]
            .contains(&operation.as_str())
            {
                host.notice = error;
                continue;
            }
            if operation == "asset"
                && let Some(resource) = value["resourceId"].as_str()
            {
                bank.requested.remove(resource);
                bank.failures.insert(resource.into(), error.clone());
            }
            host.error = Some(error);
            continue;
        }
        match operation.as_str() {
            "init" => {
                host.cancel_die_choice();
                host.audio_device_available = value["audioDeviceAvailable"].as_bool();
                let mut content = value["maps"].clone();
                content["rules"] = value["rules"].clone();
                // Only rules and maps are also read by scene composition.
                content["events"] = value["events"].take();
                content["questionnaires"] = value["questionnaires"].take();
                match GameSession::from_content(content) {
                    Ok(mut session) => {
                        session.initialize_rng(value["seed"].as_u64().unwrap_or(1));
                        host.snapshot = serde_json::to_value(session.snapshot()).unwrap();
                        host.session = Some(session);
                        host.seed = value["seed"].as_u64().unwrap_or(1);
                        host.ui.graphics_style =
                            serde_json::from_value(value["settings"]["graphicsStyle"].clone())
                                .unwrap_or_default();
                        host.ui.volume =
                            value["settings"]["volume"].as_u64().unwrap_or(50).min(100) as u8;
                        host.ui.profile["_lengthPreset"] = value["settings"]["lengthPreset"]
                            .as_u64()
                            .filter(|v| [130, 150, 210, 250, 290].contains(v))
                            .map_or(json!(150), |v| json!(v));
                        host.error = None;
                        host.notice.clear();
                        host.catalogs = value;
                        if host.catalogs["manifest"]["resources"]
                            .get("derived/video/n2open.webm")
                            .is_some()
                        {
                            presentation::start_movie(&mut host.ui, "opening", Value::Null);
                        }
                    }
                    Err(error) => host.error = Some(error),
                }
                if !host.catalogs["glyphs"].is_null() {
                    match serde_json::from_value::<GlyphAtlas>(host.catalogs["glyphs"].take()) {
                        Ok(atlas) => bank.glyphs = Some(atlas),
                        Err(error) => host.error = Some(format!("点阵字体目录无效：{error}")),
                    }
                }
            }
            "asset" => {
                if let Some(id) = value["resourceId"].as_str() {
                    if let Some(wave) = crate::audio::WaveInfo::parse(&bytes) {
                        host.catalogs["manifest"]["_audioDurations"][id] = json!(
                            wave.duration().as_millis() as u64
                                + u64::from(wave.duration().subsec_nanos() % 1_000_000 != 0)
                        );
                    }
                    if id == crate::font::UI_FONT_RESOURCE {
                        if let Some(glyphs) = bank.glyphs.as_mut()
                            && let Err(error) = glyphs.set_pixels(bytes)
                        {
                            host.error = Some(error);
                            continue;
                        }
                        bank.insert(id.into(), Vec::new());
                    } else {
                        bank.insert(id.into(), bytes);
                    }
                }
            }
            "audioUnlock" | "audioUnlocked" => {
                if let Some(available) = value["audioDeviceAvailable"].as_bool() {
                    host.audio_device_available = Some(available);
                }
            }
            "webVolume" => {
                if !host.hidden
                    && !SceneDiagnostics::loading(&host)
                    && host.error.is_none()
                    && SceneDiagnostics::volume(&host, &current.0).is_some()
                    && value["generation"].as_u64() == Some(u64::from(host.generation))
                    && let Some(level @ 0..=100) = value["level"].as_u64()
                {
                    actions
                        .0
                        .push_back(Action::Ui(UiAction::SetVolume(level as i32)));
                }
            }
            "webControl" => {
                if !host.hidden
                    && !SceneDiagnostics::loading(&host)
                    && host.error.is_none()
                    && value["generation"].as_u64() == Some(u64::from(host.generation))
                    && let Some(selected) = current.0.controls.iter().find(|control| {
                        browser_control(control) && control.enabled && value["id"] == control.id
                    })
                    && !actions.0.contains(&selected.action)
                {
                    actions.0.push_back(selected.action.clone());
                }
            }
            "visibility" => {
                let hidden = value["hidden"].as_bool().unwrap_or(false);
                if host.hidden != hidden {
                    host.discard_next_frame = true;
                }
                host.hidden = hidden;
                host.frame_ms = 0;
                host.ui.pressed = None;
                host.ui.hover = None;
                if host.hidden {
                    host.cancel_die_choice();
                    if matches!(
                        host.snapshot["pending"]["game"].as_str(),
                        Some("fist" | "firebee")
                    ) {
                        host.send(json!({"type":"minigameAction","action":"input","left":false,"right":false,"fire":false}));
                    }
                    if host.snapshot["pending"]["game"] == "fire" {
                        let rest = host.snapshot["pending"]["state"]["bodyRest"]
                            .as_i64()
                            .unwrap_or(0);
                        if rest == 1 || rest == 2 {
                            host.send(json!({"type":"minigameAction","action":if rest==1{"releaseLeft"}else{"releaseRight"}}));
                        }
                    }
                }
            }
            "ime" => {
                if value["generation"]
                    .as_u64()
                    .is_some_and(|generation| generation != u64::from(host.generation))
                {
                    continue;
                }
                if host.ui.profile["_nameDialog"] != true {
                    continue;
                }
                if !value["composing"].as_bool().unwrap_or(false)
                    && let Some(text) = value["text"].as_str()
                {
                    host.ui.profile["_nameDraft"] =
                        json!(text.chars().take(NAME_DIALOG_LIMIT).collect::<String>());
                }
                match value["action"].as_str() {
                    Some("confirm") => host.finish_name(true, &mut requests),
                    Some("cancel") => host.finish_name(false, &mut requests),
                    _ => {}
                }
            }

            "videoFrame" => {
                let resource = value["resourceId"].as_str().unwrap_or("").to_owned();
                let frame = value["frame"].as_u64().unwrap_or(0);
                if value["generation"].as_u64() == Some(host.generation as u64) {
                    let width = value["width"].as_u64().unwrap_or(0) as u32;
                    let height = value["height"].as_u64().unwrap_or(0) as u32;
                    if bytes.len() == width as usize * height as usize * 4 {
                        bank.video = Some((
                            resource,
                            frame,
                            std::sync::Arc::new(PixelImage {
                                width,
                                height,
                                rgba: bytes,
                                indices: None,
                            }),
                        ));
                        bank.revision = bank.revision.wrapping_add(1);
                    }
                    host.video_request = None;
                }
            }
            #[cfg(feature = "test-api")]
            "testInspect" => {
                // Map animation sentinels include u64::MAX. Keep their exact
                // JSON bytes out of serde-wasm-bindgen's JS Number transport.
                let payload = json!({"id":value["id"],"domain":host.session.as_ref().map(GameSession::save),"presentationJson":serde_json::to_string(&host.ui).unwrap(),"audio":audio.tracks,"audioStops":audio.stops});
                host.request(&mut requests, "testInspection", payload);
            }
            #[cfg(feature = "test-api")]
            "testInput" => {
                if let Some(ms) = value["frameMs"].as_u64() {
                    host.test_clock = true;
                    host.manual_frame = Some(ms.min(u32::MAX as u64) as u32);
                }
                if let Some(control) = value["controlId"].as_str() {
                    host.ui.profile["_testControl"] = json!(control);
                }
                if value["key"].is_string() {
                    host.ui.profile["_testKey"] = value;
                }
            }
            _ => {}
        }
    }
}
