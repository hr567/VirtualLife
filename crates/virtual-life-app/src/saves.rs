//! Original eight-slot saves. Legacy envelopes are read only migration sources.
use super::*;

pub(super) struct PendingWrite {
    operation: &'static str,
    slot: usize,
    payload: Value,
}

#[derive(Clone)]
pub(super) struct Migration {
    source_slot: String,
    source_token: String,
    origin: Option<(String, String)>,
    destination: usize,
    expected: Value,
    attempted: bool,
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut result = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut result, "{byte:02x}").unwrap();
    }
    result
}
fn unhex(value: &Value) -> Result<Vec<u8>, String> {
    let data = value.as_str().ok_or("存档缺少内容。")?;
    if data.len() != 15960 || !data.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("原版存档必须为 7980 字节。".into());
    }
    (0..data.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&data[i..i + 2], 16).map_err(|_| "存档字节无效。".into()))
        .collect()
}

impl GameHost {
    fn restore_game_presentation(&mut self, mut presentation: PresentationState) {
        self.cancel_die_choice();
        // These are process/user preferences, not part of the loaded character.
        // Original 0x40f330 leaves the FPS switch intact. The web length preset
        // likewise remains the user's next-game preference across either format.
        presentation.volume = self.ui.volume;
        presentation.graphics_style = self.ui.graphics_style;
        for key in ["_lengthPreset", "_showFps"] {
            presentation.profile[key] = self.ui.profile[key].clone();
        }
        self.set_screen(Screen::Game);
        presentation.screen = Screen::Game;
        presentation.runtime.device_audio = self.ui.runtime.device_audio;
        presentation.runtime.audio_disabled = self.ui.runtime.audio_disabled;
        self.audio_epoch = self.audio_epoch.wrapping_add(1);
        self.ui = presentation;
    }
    fn content_id(&self) -> &str {
        self.session
            .as_ref()
            .map(GameSession::content_identity)
            .unwrap_or("")
    }
    pub(super) fn native_save_ready(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(GameSession::can_native_save)
            && self.ui.runtime.motion.is_none()
            && !presentation::sequence_active(&self.ui)
            && !self.hidden
            && !self.loading
            && self.error.is_none()
    }
    fn slot_request(
        &mut self,
        requests: &mut PlatformRequests,
        operation: &str,
        payload: Value,
        slot: usize,
    ) {
        let id = self.request(requests, operation, payload);
        self.storage_request = Some((id, slot));
        self.ui.saves.busy = true;
    }
    pub(super) fn refresh_saves(&mut self, requests: &mut PlatformRequests) {
        self.slot_request(
            requests,
            "listSaves",
            json!({"contentId":self.content_id()}),
            self.ui.saves.selected,
        );
    }
    pub(super) fn open_saves(&mut self, requests: &mut PlatformRequests) {
        let can_save = self.native_save_ready()
            && (self.ui.screen == Screen::Game
                || self.ui.screen == Screen::Options && self.return_screen == Screen::Game
                || self.ui.screen == Screen::Saves && self.ui.saves.can_save);
        if self.ui.screen != Screen::Saves {
            self.ui.saves.selected = 0;
            // Leaving a game can retain the system page's return target.
            // A new load from the main menu owns the main-menu layout.
            self.ui.saves.parent_return = if self.ui.screen == Screen::Menu {
                Screen::Menu
            } else {
                self.return_screen
            };
            self.return_screen = self.ui.screen;
            self.set_screen(Screen::Saves);
        }
        self.notice.clear();
        self.ui.saves.can_save = can_save;
        self.ui.saves.list = SaveListState::Loading;
        self.refresh_saves(requests);
    }
    pub(super) fn retry_saves(&mut self, requests: &mut PlatformRequests) {
        if self.ui.screen == Screen::Saves
            && !self.ui.saves.busy
            && self.ui.saves.list == SaveListState::Unavailable
        {
            self.notice.clear();
            self.ui.saves.list = SaveListState::Loading;
            self.refresh_saves(requests);
        }
    }
    pub(super) fn export_current(&mut self, requests: &mut PlatformRequests) {
        let menu = &self.ui.saves;
        if self.ui.screen != Screen::Saves
            || !menu.can_save
            || menu.busy
            || menu.confirm
            || menu.mode != NativeSaveMode::Save
        {
            return;
        }
        let slot = menu.selected;
        match self.native_payload(slot, Value::Null) {
            Ok(payload) => self.slot_request(
                requests,
                "exportCurrent",
                json!({"slot":payload["slot"], "payload":payload["payload"]}),
                slot,
            ),
            Err(error) => self.notice = error,
        }
    }
    fn confirm_or_commit(
        &mut self,
        requests: &mut PlatformRequests,
        operation: &'static str,
        slot: usize,
        payload: Value,
    ) {
        self.notice.clear();
        self.pending_write = Some(PendingWrite {
            operation,
            slot,
            payload,
        });
        if operation == "save"
            || operation == "load"
            || self.ui.saves.slots[slot]["occupied"] == true
        {
            self.ui.saves.confirm = true;
        } else {
            self.commit_slot(requests);
        }
    }
    fn native_payload(&self, slot: usize, expected: Value) -> Result<Value, String> {
        if !self.native_save_ready() {
            return Err("须在没有待处理事件、移动或演出的稳定地图上保存。".into());
        }
        let session = self.session.as_ref().ok_or("游戏尚未初始化。")?;
        let (x, y) = self.ui.camera;
        let bytes = if (x, y) == (0, 0) && self.ui.profile["_cameraManual"] != true {
            session.export_native_save()
        } else {
            session.export_native_save_with_camera([x, y])
        }
        .map_err(|e| e.message)?;
        let summary = session
            .validate_native_save(&bytes)
            .map_err(|e| e.message)?;
        let mut payload = json!({"slot":format!("native-{slot}"),"payload":hex(&bytes),
            "contentId":session.content_identity(),"expected":expected,"summary":summary});
        if let Some(migration) = &self.migration {
            payload["migration"] =
                json!({"sourceSlot":migration.source_slot,"sourceToken":migration.source_token});
            if let Some((slot, token)) = &migration.origin {
                payload["migration"]["originSlot"] = json!(slot);
                payload["migration"]["originToken"] = json!(token);
            }
        }
        Ok(payload)
    }
    pub(super) fn save_selected(&mut self, requests: &mut PlatformRequests) {
        if self.ui.screen != Screen::Saves {
            self.ui.saves.mode = NativeSaveMode::Save;
            self.open_saves(requests);
            return;
        }
        self.activate_slot(requests, self.ui.saves.selected, NativeSaveMode::Save);
    }
    pub(super) fn commit_slot(&mut self, requests: &mut PlatformRequests) {
        self.ui.saves.confirm = false;
        if let Some(write) = self.pending_write.take() {
            self.ui.saves.selected = write.slot;
            if write.operation == "load" {
                self.native_load_front = Some(NativeLoadFront::Reading);
            } else if write.operation == "save"
                && self.return_screen == Screen::Options
                && self.ui.saves.parent_return == Screen::Game
            {
                self.save_completion = Some(SaveCompletion::Writing);
            }
            self.slot_request(requests, write.operation, write.payload, write.slot);
        }
    }
    pub(super) fn cancel_slot(&mut self) {
        self.ui.saves.confirm = false;
        if let Some(write) = self.pending_write.take() {
            self.ui.saves.selected = write.slot;
        }
    }
    pub(super) fn load_selected(&mut self, requests: &mut PlatformRequests) {
        if self.ui.screen != Screen::Saves {
            self.ui.saves.mode = NativeSaveMode::Load;
            self.open_saves(requests);
            return;
        }
        self.activate_slot(requests, self.ui.saves.selected, NativeSaveMode::Load);
    }
    pub(super) fn activate_slot(
        &mut self,
        requests: &mut PlatformRequests,
        slot: usize,
        mode: NativeSaveMode,
    ) {
        let saves = &self.ui.saves;
        if self.ui.screen != Screen::Saves
            || slot >= 8
            || saves.list != SaveListState::Ready
            || saves.busy
            || saves.confirm
        {
            return;
        }
        match mode {
            NativeSaveMode::Save if saves.can_save => {
                match self.native_payload(slot, saves.slots[slot]["token"].clone()) {
                    Ok(payload) => self.confirm_or_commit(requests, "save", slot, payload),
                    Err(error) => self.notice = error,
                }
            }
            NativeSaveMode::Load if saves.slots[slot]["valid"] == true => {
                self.confirm_or_commit(requests, "load", slot,
                    json!({"slot":format!("native-{slot}"),"contentId":self.content_id(),"expected":saves.slots[slot]["token"]}));
            }
            _ => {}
        }
    }
    pub(super) fn transfer_slot(
        &mut self,
        requests: &mut PlatformRequests,
        slot: usize,
        operation: &str,
    ) {
        if slot >= 8
            || self.ui.saves.busy
            || self.ui.saves.confirm
            || self.ui.saves.list != SaveListState::Ready
        {
            return;
        }
        self.ui.saves.selected = slot;
        self.notice.clear();
        self.slot_request(requests,operation,json!({"slot":format!("native-{slot}"),"contentId":self.content_id(),"expected":self.ui.saves.slots[slot]["token"]}),slot);
    }
    pub(super) fn restore_legacy_slot(&mut self, requests: &mut PlatformRequests, autosave: bool) {
        if self.ui.saves.busy || self.ui.saves.confirm || self.ui.saves.list != SaveListState::Ready
        {
            return;
        }
        let slot = self.ui.saves.selected;
        let summary = if autosave {
            &self.ui.saves.legacy_autosave
        } else {
            &self.ui.saves.legacy[slot]
        };
        if summary["valid"] != true {
            return;
        }
        self.slot_request(requests,"loadLegacy",json!({"slot":summary["slot"],"contentId":self.content_id(),"expected":summary["token"]}),slot);
    }
    pub(super) fn maybe_migrate(&mut self, requests: &mut PlatformRequests) {
        if self.ui.screen != Screen::Game
            || self.storage_request.is_some()
            || !self.native_save_ready()
        {
            return;
        }
        let Some(migration) = self.migration.as_ref() else {
            return;
        };
        if migration.attempted || !migration.expected.is_null() {
            return;
        }
        let slot = migration.destination;
        let result = self.native_payload(slot, migration.expected.clone());
        self.migration.as_mut().unwrap().attempted = true;
        match result {
            Ok(payload) => self.slot_request(requests, "migrate", payload, slot),
            Err(error) => {
                self.migration_warning = true;
                self.notice = format!("旧档原件已保留，暂不能转换：{error}");
            }
        }
    }
    pub(super) fn begin_roll(&mut self, _requests: &mut PlatformRequests, value: Value) {
        if self.ui.screen != Screen::Game
            || self.ui.runtime.motion.is_some()
            || presentation::sequence_active(&self.ui)
        {
            return;
        }
        self.send(value);
        self.discard_next_frame = true;
    }
    fn restore_legacy_record(&mut self, record: &Value, slot: usize) -> Result<(), String> {
        let (domain, presentation) =
            decode_save(record["payload"].as_str().ok_or("旧档缺少内容。")?)?;
        let migration = Migration {
            source_slot: record["slot"].as_str().ok_or("迁移备份未建立。")?.into(),
            source_token: record["sourceToken"]
                .as_str()
                .ok_or("缺少迁移来源校验标识。")?
                .into(),
            destination: slot,
            origin: match (
                record["originSlot"].as_str(),
                record["originToken"].as_str(),
            ) {
                (Some(slot), Some(token)) => Some((slot.into(), token.into())),
                (None, None) => None,
                _ => return Err("缺少迁移原槽校验标识。".into()),
            },
            expected: self.ui.saves.slots[slot]["token"].clone(),
            attempted: false,
        };
        let session = self.session.as_mut().ok_or("游戏尚未初始化。")?;
        session
            .validate_legacy_save(&domain)
            .map_err(|e| e.message)?;
        let response = session.restore_legacy_save(&domain);
        if !response.ok {
            return Err(response
                .error
                .map(|e| e.message)
                .unwrap_or("旧档恢复失败。".into()));
        }
        self.response(response);
        self.restore_game_presentation(presentation.unwrap_or_default());
        self.migration = Some(migration);
        self.discard_next_frame = true;
        self.migration_warning = self.snapshot["phase"] == "blocked"
            || self
                .migration
                .as_ref()
                .is_some_and(|m| !m.expected.is_null());
        self.notice = if self.snapshot["phase"] == "blocked" {
            "旧档原件已保留；此进度停在旧版阻断点，无法自动转换。"
        } else if self.migration_warning {
            "已恢复旧网页进度，原件已保留。目标槽已有记录，请在稳定地图手动选择保存槽。"
        } else {
            "已恢复旧网页进度，原件已保留；将在合法保存点转换。"
        }
        .into();
        Ok(())
    }
    pub(super) fn receive_storage(
        &mut self,
        id: u32,
        operation: &str,
        value: &Value,
        error: Option<&str>,
        requests: &mut PlatformRequests,
    ) -> bool {
        if ![
            "save",
            "load",
            "listSaves",
            "import",
            "commitImport",
            "export",
            "exportCurrent",
            "download",
            "loadLegacy",
            "archiveLegacy",
            "migrate",
        ]
        .contains(&operation)
        {
            return false;
        }
        if operation == "download" {
            if let Some(error) = error {
                self.notice = error.into();
            }
            return true;
        }
        let Some((expected_id, slot)) = self.storage_request else {
            return true;
        };
        if expected_id != id {
            return true;
        }
        self.storage_request = None;
        self.ui.saves.busy = false;
        if operation == "load" {
            self.native_load_front = None;
        }
        if let Some(error) = error {
            self.save_completion = None;
            self.notice = error.into();
            if operation == "migrate" {
                self.migration_warning = true;
            }
            if operation == "listSaves" {
                self.ui.saves.list = SaveListState::Unavailable;
            }
            if self.ui.screen == Screen::Saves
                && ["save", "commitImport", "load", "export", "loadLegacy"].contains(&operation)
            {
                self.refresh_saves(requests);
            }
            return true;
        }
        match operation {
            "listSaves" => {
                self.ui.saves.slots = value["slots"].clone();
                self.ui.saves.legacy = value["legacy"].clone();
                self.ui.saves.legacy_autosave = value["legacyAutosave"].clone();
                self.ui.saves.list = SaveListState::Ready;
                if self.save_completion == Some(SaveCompletion::Refreshing) {
                    self.save_completion = Some(SaveCompletion::AwaitingFrame);
                }
            }
            "import" => {
                if value["format"] == "virtual-life-bevy-save" {
                    let validation = value["payload"]
                        .as_str()
                        .ok_or("旧档缺少内容。".to_owned())
                        .and_then(decode_save)
                        .and_then(|(domain, _)| {
                            self.session
                                .as_ref()
                                .ok_or("游戏尚未初始化。".to_owned())?
                                .validate_legacy_save(&domain)
                                .map_err(|e| e.message)
                        });
                    match validation {
                        Err(error) => self.notice = error,
                        Ok(()) => self.slot_request(
                            requests,
                            "archiveLegacy",
                            json!({"record":value,"contentId":self.content_id()}),
                            slot,
                        ),
                    }
                } else {
                    let validated = unhex(&value["payload"]).and_then(|bytes| {
                        self.session
                            .as_ref()
                            .ok_or("游戏尚未初始化。".to_owned())?
                            .validate_native_save(&bytes)
                            .map_err(|e| e.message)
                    });
                    match validated {
                        Err(error) => self.notice = error,
                        Ok(summary) => {
                            let mut record = value.clone();
                            record["summary"] = json!(summary);
                            self.confirm_or_commit(requests,"commitImport",slot,json!({"slot":format!("native-{slot}"),"record":record,
                                "contentId":self.content_id(),"expected":self.ui.saves.slots[slot]["token"]}));
                        }
                    }
                }
            }
            "loadLegacy" | "archiveLegacy" => {
                if let Err(error) = self.restore_legacy_record(value, slot) {
                    self.notice = error;
                }
            }
            "save" | "commitImport" | "migrate" => {
                if operation != "commitImport" {
                    self.migration = None;
                    self.migration_warning = false;
                }
                if operation == "save" && self.save_completion == Some(SaveCompletion::Writing) {
                    self.save_completion = Some(SaveCompletion::Refreshing);
                } else {
                    self.notice = match operation {
                        "migrate" => "旧网页进度已转换，原件仍保留。",
                        "save" => "进度已保存。",
                        _ => "存档已导入，请选择读取以继续游戏。",
                    }
                    .into();
                }
                if self.ui.screen == Screen::Saves {
                    self.refresh_saves(requests);
                }
            }
            "load" => {
                match unhex(&value["payload"]) {
                    Err(error) => self.notice = error,
                    Ok(bytes) => {
                        let map_music_generation =
                            self.ui.runtime.map_music_generation.wrapping_add(1);
                        if let Some(session) = self.session.as_mut() {
                            let camera = session
                                .validate_native_save(&bytes)
                                .map(|p| p.camera)
                                .unwrap_or([0, 0]);
                            let response = session.restore_native_save(&bytes);
                            let success = response.ok;
                            self.response(response);
                            if success {
                                let mut presentation = PresentationState {
                                    camera: (camera[0], camera[1]),
                                    ..Default::default()
                                };
                                // A native save can explicitly address the map origin.
                                presentation.profile["_cameraManual"] = json!(true);
                                // 0040F330 leaves the live map redraw sample and its window intact.
                                for key in ["_fps", "_fpsFrames", "_fpsTime"] {
                                    if let Some(value) = self.ui.profile.get(key) {
                                        presentation.profile[key] = value.clone();
                                    }
                                }
                                self.restore_game_presentation(presentation);
                                // Original 0040f330 rebuilds even the same map's
                                // music, plays 00419fa0, and only then enables it.
                                self.ui.runtime.map_music_generation = map_music_generation;
                                presentation::start_native_load(&mut self.ui, &self.snapshot);
                                self.native_load_front = Some(NativeLoadFront::AwaitingMap);
                                self.migration = None;
                                self.migration_warning = false;
                                self.discard_next_frame = true;
                                self.notice = "已读取进度。".into();
                            }
                        }
                    }
                }
            }
            "exportCurrent" => self.notice = "已请求下载当前进度，未写入槽位。".into(),
            "export" => {
                let validation = unhex(&value["payload"]).and_then(|bytes| {
                    self.session
                        .as_ref()
                        .ok_or("游戏尚未初始化。".to_owned())?
                        .validate_native_save(&bytes)
                        .map(|_| ())
                        .map_err(|e| e.message)
                });
                match validation {
                    Err(error) => self.notice = error,
                    Ok(()) => {
                        self.request(
                            requests,
                            "download",
                            json!({"record":value,"contentId":self.content_id()}),
                        );
                        self.notice = "存档已导出。".into();
                    }
                }
            }
            _ => {}
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(app: &mut App, action: UiAction) {
        app.world_mut()
            .resource_mut::<Actions>()
            .0
            .push_back(Action::Ui(action));
        app.update();
    }

    #[test]
    fn save_slot_confirmation_keeps_the_list_selection_until_it_closes() {
        let mut host = GameHost::default();
        let mut requests = PlatformRequests::default();
        host.ui.screen = Screen::Saves;
        host.ui.saves.list = crate::scene::SaveListState::Ready;
        host.ui.saves.slots = json!([{"valid":false},{"valid":true}]);

        host.activate_slot(&mut requests, 1, NativeSaveMode::Load);
        assert!(host.ui.saves.confirm);
        assert_eq!(host.ui.saves.selected, 0);
        assert!(requests.0.is_empty());
        host.cancel_slot();
        assert!(!host.ui.saves.confirm);
        assert_eq!(host.ui.saves.selected, 1);
        assert!(requests.0.is_empty());

        host.ui.saves.selected = 0;
        host.activate_slot(&mut requests, 1, NativeSaveMode::Load);
        host.commit_slot(&mut requests);
        assert!(!host.ui.saves.confirm);
        assert_eq!(host.ui.saves.selected, 1);
        assert!(host.native_load_front == Some(NativeLoadFront::Reading));
        assert!(host.ui.saves.busy);
        host.commit_slot(&mut requests);
        assert_eq!(requests.0.len(), 1);
        let request = requests.0.pop_front().unwrap();
        assert_eq!(request.operation, "load");
        assert_eq!(request.payload["slot"], "native-1");
        assert_eq!(host.storage_request, Some((request.id, 1)));
    }

    #[test]
    fn continuing_after_leaving_a_game_uses_the_main_menu_save_layout() {
        let mut app = App::new();
        app.init_resource::<GameHost>()
            .init_resource::<Actions>()
            .init_resource::<PlatformRequests>()
            .init_resource::<ImageBank>()
            .add_message::<AppExit>()
            .add_systems(Update, apply_actions);
        app.world_mut().resource_mut::<GameHost>().ui.screen = Screen::Game;

        action(&mut app, UiAction::Options);
        action(&mut app, UiAction::Load);
        {
            let host = app.world().resource::<GameHost>();
            assert_eq!(host.ui.screen, Screen::Saves);
            assert_eq!(host.ui.saves.parent_return, Screen::Game);
            assert_eq!(host.return_screen, Screen::Options);
        }
        action(&mut app, UiAction::Back);
        assert_eq!(
            app.world().resource::<GameHost>().ui.screen,
            Screen::Options
        );
        action(&mut app, UiAction::RequestExit { application: false });
        action(&mut app, UiAction::ConfirmExit);
        assert_eq!(app.world().resource::<GameHost>().ui.screen, Screen::Menu);
        action(&mut app, UiAction::Load);

        let rules: Value =
            serde_json::from_str(include_str!("../../../assets/catalog/rules.json")).unwrap();
        let content = SceneContent {
            manifest: &Value::Null,
            maps: &Value::Null,
            rules: &rules,
        };
        {
            let host = app.world().resource::<GameHost>();
            let frame = presentation::compose(&content, &Value::Null, &host.ui);
            assert_eq!(
                frame
                    .sprites
                    .iter()
                    .find(|sprite| sprite.id == "save-background")
                    .unwrap()
                    .resource_id,
                "install/bmp/pm0801.bmp"
            );
            for slot in 0..8 {
                let control = frame
                    .controls
                    .iter()
                    .find(|control| control.id == format!("save-slot-{slot}"))
                    .unwrap();
                assert_eq!(control.bounds, Rect::new(134, 117 + slot * 36, 273, 21));
            }
            assert_eq!(host.ui.saves.parent_return, Screen::Menu);
            assert_eq!(host.return_screen, Screen::Menu);
        }
        action(&mut app, UiAction::Back);
        assert_eq!(app.world().resource::<GameHost>().ui.screen, Screen::Menu);
    }
}
