//! Ordered Bevy systems are the only owner of gameplay, UI and platform effects.
use crate::scene::Rect;
use crate::{
    PlatformEvent, PlatformEvents, PlatformRequest, PlatformRequests, pixels::*, presentation,
    scene::*,
};
use bevy::prelude::*;
use serde_json::{Value, json};
use std::collections::{HashSet, VecDeque};
use virtual_life_core::battle::BattlePointerSample;
use virtual_life_core::fire::FireButtons;
use virtual_life_core::status::StatusPage;
use virtual_life_core::{GameCommand, GameResponse, GameSession};
mod prepare;
#[path = "saves.rs"]
mod saves;
pub use prepare::prepare_scene;
mod clock;
pub use clock::advance_game;
mod actions;
pub use actions::apply_actions;
mod platform;
pub use platform::receive_platform;
#[cfg(test)]
#[path = "dice_choice_tests.rs"]
mod dice_choice_tests;
#[cfg(test)]
#[path = "map_surface_fortune_tests.rs"]
mod map_surface_fortune_tests;
#[cfg(test)]
#[path = "map_surface_schedule_tests.rs"]
mod map_surface_schedule_tests;
#[cfg(test)]
#[path = "relationship_input_tests.rs"]
pub(crate) mod relationship_input_tests;

#[derive(Resource, Default)]
pub struct Actions(pub VecDeque<Action>);
#[derive(Resource, Default)]
pub struct CurrentScene(pub SceneFrame);

fn clean_restored_input(ui: &mut PresentationState) {
    ui.screen = Screen::Game;
    ui.hover = None;
    ui.pressed = None;
    ui.runtime.mouse_left_down = false;
    let exit = ui.runtime.animations.remove("relationship-exit-a");
    let alternate_exit = ui.runtime.animations.remove("relationship-exit-b");
    if let Some(clock) = exit.or(alternate_exit) {
        ui.runtime
            .animations
            .entry("relationship-exit".into())
            .or_insert(clock);
    }
    if let Some(profile) = ui.profile.as_object_mut() {
        for key in [
            "_testKey",
            "_testControl",
            "_imeActive",
            "_uiClickControl",
            "_uiClickSerial",
            "_uiSoundClickSerial",
            "_uiSoundHover",
            "_uiSoundPressed",
        ] {
            profile.remove(key);
        }
    }
    // Earlier captures gave every hammer target its own player. The native
    // module shares one buffer per WAV; resume its furthest saved cursor before
    // the restored scene can be composed, keeping that player's restart serial.
    let sounds = std::mem::take(&mut ui.runtime.one_shots);
    for mut sound in sounds {
        let kind = match sound.resource_id.as_str() {
            "install/hammer/sound/gbsd01.wav" => Some(1),
            "install/hammer/sound/gbsd02.wav" => Some(2),
            "install/hammer/sound/gbsd03.wav" => Some(3),
            "install/hammer/sound/gbsd06.wav" => Some(6),
            _ => None,
        };
        let legacy_target = sound
            .id
            .strip_prefix("hammer-hit-")
            .or_else(|| sound.id.strip_prefix("hammer-target-"))
            .and_then(|index| index.parse::<usize>().ok())
            .is_some_and(|index| index < 9);
        if let Some(kind) =
            kind.filter(|kind| legacy_target || sound.id == format!("hammer-sound-{kind}"))
        {
            sound.id = format!("hammer-sound-{kind}");
            if let Some(existing) = ui.runtime.one_shots.iter_mut().find(|existing| {
                existing.id == sound.id && existing.resource_id == sound.resource_id
            }) {
                let paused = existing.paused && sound.paused;
                if sound.position_ms > existing.position_ms {
                    *existing = sound;
                }
                existing.paused = paused;
                continue;
            }
        }
        ui.runtime.one_shots.push(sound);
    }
}
fn decode_save(payload: &str) -> Result<(String, Option<PresentationState>), String> {
    let mut envelope: Value =
        serde_json::from_str(payload).map_err(|error| format!("存档内容无效：{error}"))?;
    let fields = envelope.as_object_mut().ok_or("存档内容必须是对象。")?;
    let presentation = fields
        .remove("presentation")
        .map(|value| -> Result<PresentationState, String> {
            let mut ui: PresentationState = serde_json::from_value(value)
                .map_err(|error| format!("存档中的场景状态无效：{error}"))?;
            if !ui.profile.is_object()
                || !ui.allocations.is_object()
                || !presentation::valid_sequence(&ui)
                || ui.runtime.motion.as_ref().is_some_and(|motion| {
                    motion.frames.len() > 2048 || motion.cursor > motion.frames.len()
                })
            {
                return Err("存档中的场景状态不完整。".into());
            }
            clean_restored_input(&mut ui);
            Ok(ui)
        })
        .transpose()?;
    Ok((envelope.to_string(), presentation))
}
/// This release belongs to a visible frame, never a saved game or UI profile.
pub(crate) struct PendingDieChoice {
    value: u8,
    point: (i32, i32),
    generation: u32,
    revision: Value,
    rendered: bool,
}
pub(crate) const MISSION_MAP_POLL: u32 = 0x00414f92;

struct MissionMapPoll {
    point: (i32, i32),
    hover: Option<String>,
    pressed: Option<String>,
    actions: VecDeque<Action>,
    submitted: bool,
}

pub(crate) const STATUS_INVESTMENT_MOSAIC: u32 = 0x0042a540;
pub(crate) const STATUS_HOUSE_MOSAIC: u32 = 0x0043b528;
const NAME_DIALOG_LIMIT: usize = 8;

#[derive(Default)]
pub(crate) struct StatusPreviewInput {
    pub(crate) key_exit: bool,
    pub(crate) mouse_release: bool,
    pub(crate) pointer: Option<(i32, i32)>,
}

pub(crate) struct ReincarnationPoll {
    pub(crate) button_frames: Option<[u32; 2]>,
    pub(crate) choice: Option<usize>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveCompletion {
    Writing,
    Refreshing,
    AwaitingFrame,
    Holding(u32),
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum NativeLoadFront {
    Reading,
    AwaitingMap,
    AwaitingLight,
}
#[derive(Clone, Copy)]
pub(crate) struct DialogPointerSample {
    pub(crate) point: (i32, i32),
    pub(crate) released: bool,
    pub(crate) held: bool,
}
#[derive(Default)]
pub(crate) struct N1DialogueInput {
    pub(crate) key_confirm: bool,
    pub(crate) mouse_release: bool,
}

impl N1DialogueInput {
    fn confirmed(&self) -> bool {
        self.key_confirm || self.mouse_release
    }
}

#[derive(Resource)]
pub struct GameHost {
    pub session: Option<GameSession>,
    pub catalogs: Value,
    pub snapshot: Value,
    pub ui: PresentationState,
    pub hidden: bool,
    pub loading: bool,
    pub error: Option<String>,
    pub notice: String,
    pub seed: u64,
    pub generation: u32,
    pub scene_key: String,
    pub return_screen: Screen,
    pub frame_ms: u32,
    pub manual_frame: Option<u32>,
    pub test_clock: bool,
    /// Successful full restores replace buffers even when saved cue IDs and
    /// serials happen to match. Ordinary scene changes retain native tails.
    pub(crate) audio_epoch: u64,
    pub(crate) audio_device_available: Option<bool>,
    pub(crate) pending_die_choice: Option<PendingDieChoice>,
    pub(crate) shell_load_pointer: Option<DialogPointerSample>,
    pub(crate) reincarnation_poll: Option<ReincarnationPoll>,
    pub(crate) quiz_welcome_mouse_release: bool,
    pub(crate) battle_pointer: Option<BattlePointerSample>,
    pub(crate) fire_buttons: Option<FireButtons>,
    pub(crate) save_completion: Option<SaveCompletion>,
    pub(crate) native_load_front: Option<NativeLoadFront>,
    mission_map_poll: Option<MissionMapPoll>,
    pub(crate) n1_dialogue_input: N1DialogueInput,
    pub(crate) status_preview_input: StatusPreviewInput,
    house_opening_exit: bool,
    map_parent_resources: HashSet<String>,
    saves_parent_resources: HashSet<String>,
    discard_next_frame: bool,
    last_real_ms: Option<u128>,
    next_request: u32,
    storage_request: Option<(u32, usize)>,
    pending_write: Option<saves::PendingWrite>,
    migration: Option<saves::Migration>,
    migration_warning: bool,
    init_sent: bool,
    video_request: Option<(String, u64)>,
    video_resource: Option<String>,
    last_prefetch: Vec<String>,
}
impl Default for GameHost {
    fn default() -> Self {
        Self {
            session: None,
            catalogs: Value::Null,
            snapshot: Value::Null,
            ui: Default::default(),
            hidden: false,
            loading: true,
            error: None,
            notice: "正在载入原版资源…".into(),
            seed: 1,
            generation: 1,
            scene_key: String::new(),
            return_screen: Screen::Menu,
            frame_ms: 0,
            manual_frame: None,
            test_clock: false,
            audio_epoch: 0,
            audio_device_available: None,
            pending_die_choice: None,
            shell_load_pointer: None,
            reincarnation_poll: None,
            quiz_welcome_mouse_release: false,
            battle_pointer: None,
            fire_buttons: None,
            save_completion: None,
            native_load_front: None,
            mission_map_poll: None,
            n1_dialogue_input: N1DialogueInput::default(),
            status_preview_input: StatusPreviewInput::default(),
            house_opening_exit: false,
            map_parent_resources: HashSet::new(),
            saves_parent_resources: HashSet::new(),
            discard_next_frame: false,
            last_real_ms: None,
            next_request: 1,
            storage_request: None,
            pending_write: None,
            migration: None,
            migration_warning: false,
            init_sent: false,
            video_request: None,
            video_resource: None,
            last_prefetch: vec![],
        }
    }
}
impl GameHost {
    pub(crate) fn reincarnation_active(&self) -> bool {
        self.error.is_none()
            && self.ui.screen == Screen::Game
            && self.native_load_front.is_none()
            && self.snapshot["pending"]["kind"] == "ending"
            && self.snapshot["pending"]["state"]["phase"] == "reincarnation"
            && !presentation::sequence_active(&self.ui)
    }
    pub(crate) fn relationship_question_key(&self) -> Option<(u32, u64, u64)> {
        let state = &self.snapshot["pending"]["state"];
        if self.ui.screen != Screen::Game
            || self.snapshot["pending"]["kind"] != "relationship"
            || state["phase"] != "question"
        {
            return None;
        }
        Some((
            self.generation,
            state["selectedPerson"].as_u64()?,
            state["questionIndex"].as_u64()?,
        ))
    }
    pub(crate) fn relationship_notice_kind(&self) -> Option<u64> {
        let pending = &self.snapshot["pending"];
        if self.ui.screen == Screen::Game
            && pending["kind"] == "relationship"
            && pending["state"]["phase"] == "notice"
        {
            pending["state"]["noticeKind"].as_u64()
        } else {
            None
        }
    }
    pub(crate) fn relationship_selection_active(&self) -> bool {
        self.ui.screen == Screen::Game
            && self.snapshot["pending"]["kind"] == "relationship"
            && relationship_selection(&self.snapshot).is_some()
    }
    pub(crate) fn die_choice_pending(&self) -> bool {
        self.pending_die_choice.is_some()
    }
    pub(crate) fn cancel_die_choice(&mut self) {
        self.pending_die_choice = None;
    }
    fn valid_die_choice(&self) -> bool {
        self.pending_die_choice.as_ref().is_some_and(|pending| {
            !self.hidden
                && self.error.is_none()
                && self.ui.screen == Screen::Game
                && self.generation == pending.generation
                && self.snapshot["revision"] == pending.revision
                && self.snapshot["phase"] == "playing"
                && self.snapshot["pending"].is_null()
                && self.snapshot["canChooseDie"] == true
                && !presentation::motion_active(&self.ui)
                && !presentation::sequence_active(&self.ui)
        })
    }
    fn can_stage_die_choice(&self, value: u8, point: (i32, i32)) -> bool {
        let left = 120 + (i32::from(value) - 1) * 51;
        self.pending_die_choice.is_none()
            && !self.loading
            && !self.hidden
            && self.error.is_none()
            && self.ui.screen == Screen::Game
            && (1..=8).contains(&value)
            && (left..=left + 51).contains(&point.0)
            && (407..=470).contains(&point.1)
            && !presentation::sequence_active(&self.ui)
            && !presentation::motion_active(&self.ui)
            && self
                .session
                .as_ref()
                .is_some_and(|session| session.validate_roll(Some(value)).is_ok())
    }
    fn queued_choice_precedes_random(&self, actions: &VecDeque<Action>) -> bool {
        // Keyboard events arrive before pointer events, but 00414fda checks
        // chosen buttons before 00415048 checks Enter. Only arbitrate this
        // contiguous dice-input group; other actions retain their old order.
        for action in actions {
            match action {
                Action::Ui(UiAction::ChooseDie { value, release }) => {
                    if release.is_some_and(|point| self.can_stage_die_choice(*value, point)) {
                        return true;
                    }
                }
                Action::Game(value) if value["type"] == "rollDice" && value["value"].is_null() => {}
                _ => return false,
            }
        }
        false
    }
    fn stage_die_choice(&mut self, value: u8, point: (i32, i32)) {
        if self.can_stage_die_choice(value, point) {
            self.pending_die_choice = Some(PendingDieChoice {
                value,
                point,
                generation: self.generation,
                revision: self.snapshot["revision"].clone(),
                rendered: false,
            });
        }
    }
    pub(crate) fn mark_die_choice_rendered(&mut self, frame: &SceneFrame) {
        if self.loading || !self.valid_die_choice() {
            return;
        }
        let Some(pending) = &mut self.pending_die_choice else {
            return;
        };
        // The compositor has produced the release frame with all intersecting
        // native buttons pressed. A subsequent Update may now run the command.
        if frame.controls.iter().all(|control| !control.enabled)
            && frame.sprites.iter().any(|sprite| {
                sprite.id == format!("dice-{}", pending.value - 1) && sprite.frame == 2
            })
        {
            pending.rendered = true;
        }
    }
    pub fn request(&mut self, requests: &mut PlatformRequests, op: &str, payload: Value) -> u32 {
        let id = self.next_request;
        self.next_request = self.next_request.wrapping_add(1).max(1);
        requests.0.push_back(PlatformRequest {
            id,
            operation: op.into(),
            payload,
        });
        id
    }
    pub fn paused(&self) -> bool {
        self.loading || self.paused_except_loading()
    }
    pub(crate) fn paused_except_loading(&self) -> bool {
        self.hidden
            || self.error.is_some()
            || self.ui.screen != Screen::Game
                && !(self.ui.screen == Screen::Menu && presentation::sequence_active(&self.ui))
            || self.test_clock && self.frame_ms == 0
    }
    pub(crate) fn battle_transition_shortcut(&self, key: &str) -> Option<&'static str> {
        let battle = &self.snapshot["pending"];
        let state = &battle["state"];
        if self.hidden
            || self.error.is_some()
            || self.ui.screen != Screen::Game
            || battle["kind"] != "battle"
            || battle["game"] != "ordinary"
            || state["help"] == true
        {
            return None;
        }
        let returning_from_help = self
            .ui
            .runtime
            .sequence
            .as_ref()
            .and_then(|sequence| sequence.cues.front())
            .is_some_and(|cue| cue.kind == "battle-help-frame");
        match (key, state["phase"].as_str()) {
            ("Enter", Some("intro")) if self.loading && state["pendingStart"] != true => {
                Some("requestStart")
            }
            ("F1", Some("playing"))
                if state["pendingHelp"] != true
                    && (returning_from_help
                        || state["drawnScene"]["phase"] == "intro"
                        || self.loading && state["helpBackdrop"].is_object()) =>
            {
                Some("requestHelp")
            }
            _ => None,
        }
    }
    fn response(&mut self, response: GameResponse) {
        self.cancel_die_choice();
        let previous_question = self.relationship_question_key();
        let was_item_shop_result = self.snapshot["nativeView"]["kind"] == "itemShop"
            && self.ui.profile["_nativePanel"]["phase"] == "result";
        let next = serde_json::to_value(&response.snapshot).expect("Typed snapshot serializes");
        let completed = response.ok && next["phase"] == "completed";
        if self.snapshot["nativeView"]["kind"] == "statShop"
            && next["nativeView"]["kind"] == "statShop"
            && self.snapshot["nativeView"]["purchases"] != 3
            && next["nativeView"]["purchases"] == 3
        {
            // Start the goodbye wait from the settled purchase.
            self.discard_next_frame = true;
        }
        if self.snapshot["nativeView"]["kind"] == "equipmentWorkshop"
            && self.snapshot["nativeView"]["outcome"] != next["nativeView"]["outcome"]
            && next["nativeView"]["outcome"]
                .as_str()
                .is_some_and(|outcome| !outcome.is_empty())
        {
            self.discard_next_frame = true;
        }
        let previous_page = status_page(&self.snapshot);
        let next_page = status_page(&next);
        if previous_page != next_page {
            self.status_preview_input = StatusPreviewInput::default();
            self.house_opening_exit = false;
        }
        if previous_page == Some(StatusPage::Overview)
            && matches!(next_page, Some(StatusPage::House | StatusPage::Investment))
        {
            self.ui.runtime.status_preview_entry_poll = true;
        }
        if !self.catalogs.is_null() {
            let content = SceneContent {
                manifest: &self.catalogs["manifest"],
                maps: &self.catalogs["maps"],
                rules: &self.catalogs["rules"],
            };
            let events: Vec<Value> = response
                .events
                .iter()
                .map(|e| serde_json::to_value(e).unwrap())
                .collect();
            presentation::accept_response(&content, &self.snapshot, &next, &events, &mut self.ui);
            if let Some(travel) = events.iter().find(|event| event["type"] == "travelStarted")
                && let Some(camera) = presentation::travel_departure_camera(
                    &content,
                    &travel["beforeContext"],
                    &self.ui,
                )
                && let Some(session) = self.session.as_mut()
            {
                session.record_travel_origin_camera(camera);
            }
        }
        self.snapshot = next;
        if let Some(question) = self.relationship_question_key()
            && Some(question) != previous_question
        {
            self.ui.profile["_relationshipAnswer"] = json!(0);
        }
        if let Some(error) = response.error {
            let shop_rejection = error.code == "cannot_purchase"
                && error.message == "持有金不足。"
                && presentation::accept_stat_shop_rejection(&self.snapshot, &mut self.ui);
            self.ui.profile["_nativeError"] = if shop_rejection {
                Value::Null
            } else {
                json!(error.message)
            };
            self.notice = error.message;
        } else {
            self.ui.profile["_nativeError"] = Value::Null;
        }
        if !was_item_shop_result
            && presentation::accept_item_shop_result(&self.snapshot, &mut self.ui)
        {
            self.discard_next_frame = true;
        }
        if completed {
            // 0041c040's No branch returns through 004158a0 to the main
            // menu. Keep the terminal domain state, never render an idle map.
            self.ui.runtime.motion = None;
            self.set_screen(Screen::Menu);
        }
    }
    pub(crate) fn finish_native_panel_frame(&mut self, frame: &SceneFrame) {
        let growing = self.ui.runtime.furniture_growth.is_some();
        presentation::finish_native_panel_submission(frame, &self.snapshot, &mut self.ui);
        if growing && self.ui.runtime.furniture_growth.is_none() {
            self.discard_next_frame = true;
        }
    }

    fn finish_native_panel_exit(&mut self) -> bool {
        if self.loading
            || self.hidden
            || self.error.is_some()
            || self.ui.screen != Screen::Game
            || presentation::sequence_active(&self.ui)
        {
            return false;
        }
        let Some(index) = presentation::take_native_panel_exit(&self.snapshot, &mut self.ui) else {
            return false;
        };
        self.send(json!({"type":"chooseOption","index":index}));
        true
    }
    pub fn send(&mut self, mut value: Value) {
        value["seq"] = json!(0);
        match serde_json::from_value::<GameCommand>(value) {
            Ok(command) => self.send_command(command),
            Err(error) => self.error = Some(format!("游戏输入无效：{error}")),
        }
    }
    fn send_command(&mut self, command: GameCommand) {
        if let Some(session) = self.session.as_mut() {
            let response = session.send(command);
            self.response(response);
        }
    }

    pub(crate) fn status_preview_active(&self) -> bool {
        self.ui.screen == Screen::Game
            && self.error.is_none()
            && matches!(
                status_page(&self.snapshot),
                Some(StatusPage::House | StatusPage::Investment)
            )
            && !presentation::sequence_active(&self.ui)
    }

    fn poll_status_preview(&mut self) -> bool {
        let input = std::mem::take(&mut self.status_preview_input);
        if let Some(point) = input.pointer {
            self.ui.pointer = point;
        }
        let (x, y) = self.ui.pointer;
        input.key_exit || input.mouse_release && (0..640).contains(&x) && (0..480).contains(&y)
    }

    fn show_name_editor(&mut self, requests: &mut PlatformRequests) {
        self.request(
            requests,
            "ime",
            json!({
                "active": true, "text": self.ui.profile["_nameDraft"],
                "maxLength": NAME_DIALOG_LIMIT, "generation": self.generation,
            }),
        );
    }

    fn begin_name(&mut self, requests: &mut PlatformRequests) {
        self.ui.profile["_imeActive"] = json!(true);
        self.ui.profile["_nameDialog"] = json!(true);
        self.ui.profile["_nameDraft"] = json!("");
        self.ui.profile["_nameError"] = Value::Null;
        self.show_name_editor(requests);
    }

    fn set_length_preset(&mut self, length: u16, requests: &mut PlatformRequests) {
        if [130, 150, 210, 250, 290].contains(&length) {
            self.ui.profile["_lengthPreset"] = json!(length);
            self.request(
                requests,
                "settingsSet",
                json!({"key":"lengthPreset","value":length}),
            );
        }
    }

    fn set_graphics_style(&mut self, style: GraphicsStyle, requests: &mut PlatformRequests) {
        if self.ui.graphics_style != style {
            self.ui.graphics_style = style;
            self.request(
                requests,
                "settingsSet",
                json!({"key":"graphicsStyle","value":style}),
            );
        }
    }

    fn set_volume(&mut self, level: i32, pixel: Option<i32>, requests: &mut PlatformRequests) {
        self.ui.runtime.volume_thumb_pixel = pixel;
        self.ui.volume = level.clamp(0, 100) as u8;
        let volume = self.ui.volume;
        self.request(
            requests,
            "settingsSet",
            json!({"key":"volume","value":volume}),
        );
    }

    fn finish_name(&mut self, confirm: bool, requests: &mut PlatformRequests) {
        if self.ui.screen != Screen::Profile || self.ui.profile["_nameDialog"] != true {
            return;
        }
        if confirm {
            let draft = self.ui.profile["_nameDraft"].as_str().unwrap_or("");
            if !draft.is_empty()
                && let Err(error) = virtual_life_core::Profile::validate_new_name(draft)
            {
                self.ui.profile["_nameError"] = json!(error);
                self.show_name_editor(requests);
                return;
            }
            self.ui.profile["name"] = json!(draft);
        }
        self.ui.profile["_imeActive"] = json!(false);
        self.ui.profile["_nameDialog"] = json!(false);
        self.ui.profile["_nameError"] = Value::Null;
        self.request(requests, "ime", json!({"active":false}));
    }
    fn idle_map_available(&self) -> bool {
        !self.snapshot["mapId"].is_null()
            && self.snapshot["pending"].is_null()
            && self.error.is_none()
            && !presentation::motion_active(&self.ui)
            && !presentation::sequence_active(&self.ui)
    }
    pub(crate) fn apply_profile_field_release(
        &mut self,
        frame: &SceneFrame,
        point: (i32, i32),
        mode: crate::input::HitMode,
    ) -> bool {
        if self.ui.screen != Screen::Profile {
            return false;
        }
        let mut buttons = Vec::new();
        for button in &frame.controls {
            if !button.enabled
                || !matches!(button.action, Action::Ui(UiAction::SetField { .. }))
                || !crate::input::contains(button.bounds, point, mode, button.native_mouse)
            {
                continue;
            }
            let Some(id) = button.id.strip_prefix("profile-") else {
                continue;
            };
            let Some(UiAction::SetField { field, value }) = presentation::profile_button_action(
                &self.catalogs["manifest"]["_nativeProfile"],
                &self.ui.profile,
                id,
            ) else {
                continue;
            };
            // The closed rectangles can both match. The second arrow sees
            // the value already updated by the first arrow on this poll.
            self.mark_ui_click(button);
            self.ui.profile[&field] = value;
            buttons.push(button.id.clone());
        }
        if buttons.is_empty() {
            return false;
        }
        self.ui.runtime.profile_field_buttons = buttons;
        true
    }

    pub(crate) fn mark_ui_click(&mut self, control: &SceneControl) {
        if control.id == "battle-attack"
            && self.ui.screen == Screen::Game
            && self.snapshot["pending"]["kind"] == "battle"
            && self.snapshot["pending"]["game"] == "ordinary"
        {
            self.ui.runtime.battle_button_release_frame =
                Some(self.ui.runtime.frame_number.saturating_add(1));
        }
        self.mark_shell_click(&control.id);
    }

    fn mark_shell_click(&mut self, id: &str) {
        self.ui.profile["_uiClickScreen"] = json!(self.ui.screen);
        self.ui.profile["_uiClickMainLoad"] =
            json!(self.ui.screen == Screen::Saves && self.ui.saves.parent_return == Screen::Menu);
        if matches!(
            self.ui.screen,
            Screen::Menu
                | Screen::Profile
                | Screen::Options
                | Screen::Saves
                | Screen::MainOptions
                | Screen::ExitConfirm
                | Screen::Help
        ) {
            let serial = self.ui.profile["_uiClickSerial"].as_u64().unwrap_or(0);
            self.ui.profile["_uiClickSerial"] = json!(serial.wrapping_add(1));
            self.ui.profile["_uiClickControl"] = json!(id);
        }
    }

    pub(crate) fn mark_frame_submitted(&mut self, frame: &SceneFrame) {
        let indicator = match frame.submission {
            Some(N1_DIALOGUE_FIRST_FRONT) => Some("event-next"),
            Some(N1_CHOICE_FIRST_FRONT) => Some("event-selector"),
            _ => None,
        };
        if let Some(id) = indicator
            && let Some(sprite) = frame.sprites.iter().find(|sprite| sprite.id == id)
        {
            self.ui
                .runtime
                .animations
                .entry(id.into())
                .or_insert_with(|| AnimationClock {
                    resource: sprite.resource_id.clone(),
                    ..Default::default()
                });
        }
        presentation::mark_competition_frame_submitted(frame, &mut self.ui);
        presentation::finish_mission_submission(frame, &mut self.ui);
        presentation::finish_new_game_guide_submission(frame, &mut self.ui);
        presentation::finish_payroll_return(frame, &mut self.ui);
        if frame.submission == Some(MISSION_MAP_POLL)
            && let Some(poll) = &mut self.mission_map_poll
        {
            poll.submitted = true;
        }
        presentation::finish_overview_submission(&mut self.ui);
        if matches!(
            frame.submission,
            Some(STATUS_HOUSE_MOSAIC | STATUS_INVESTMENT_MOSAIC)
        ) {
            let investment = frame.submission == Some(STATUS_INVESTMENT_MOSAIC);
            let exit = if investment {
                self.poll_status_preview()
            } else {
                std::mem::take(&mut self.house_opening_exit)
            };
            if let Some(session) = self.session.as_mut()
                && session.status_opening_frame_submitted()
            {
                if exit {
                    // Keep the old snapshot through response() so the return doesn't
                    // insert an extra full preview after the opening mosaic.
                    self.send(json!({"type":"statusAction","action":"close"}));
                } else {
                    self.snapshot = serde_json::to_value(session.snapshot())
                        .expect("Typed snapshot serializes");
                }
            }
        }
        if self.snapshot["pending"]["kind"] == "status"
            && frame.sprites.iter().any(|sprite| sprite.id == "panel-back")
            && let Some(session) = self.session.as_mut()
            && session.status_back_frame_submitted()
        {
            self.snapshot =
                serde_json::to_value(session.snapshot()).expect("Typed snapshot serializes");
        }
        if frame.submission == Some(N1_DIALOGUE_FIRST_FRONT) {
            // A confirmation sampled during the entrance takes effect once
            // the first dialogue panel has reached the canvas.
            let early = std::mem::take(&mut self.n1_dialogue_input);
            if early.confirmed() {
                self.send(json!({"type":"advanceEvent"}));
            }
        }
    }
    #[cfg(feature = "web-client")]
    pub(crate) fn n1_dialogue_first_poll_pending(&self) -> bool {
        if self.ui.screen != Screen::Game
            || self.hidden
            || self.error.is_some()
            || self.native_load_front.is_some()
            || !presentation::native_event_dialogue(&self.snapshot)
            || self.ui.runtime.animations.contains_key("event-next")
        {
            return false;
        }
        match self
            .ui
            .runtime
            .sequence
            .as_ref()
            .and_then(|sequence| sequence.cues.front())
        {
            Some(cue) => matches!(cue.kind.as_str(), "portraits" | "background"),
            None => !presentation::sequence_active(&self.ui),
        }
    }
    fn set_screen(&mut self, screen: Screen) {
        if self.ui.screen != screen {
            if self.ui.screen == Screen::Help || screen == Screen::Help {
                // A help session owns its preview animations, even if the caller never ticks.
                self.ui
                    .runtime
                    .animations
                    .retain(|id, _| !id.starts_with("help-spirit-"));
            }
            self.mission_map_poll = None;
            self.n1_dialogue_input = N1DialogueInput::default();
            self.ui.runtime.mission_input = MissionInput::default();
            self.ui.runtime.new_game_guide_input = NewGameGuideInput::default();
            self.cancel_die_choice();
            self.shell_load_pointer = None;
            self.ui.runtime.main_menu_hover_audio = None;
            self.ui.runtime.profile_hover_audio.clear();
            self.ui.runtime.profile_field_buttons.clear();
            self.save_completion = None;
            self.native_load_front = None;
            self.ui.runtime.status_preview_entry_poll = false;
            self.status_preview_input = StatusPreviewInput::default();
            self.house_opening_exit = false;
            self.ui.screen = screen;
            self.ui.scene_ms = 0;
            self.ui.hover = None;
            self.ui.pressed = None;
            self.ui.runtime.volume_thumb_pixel = None;
            if screen == Screen::MapOverview {
                presentation::reset_overview_clock(&mut self.ui);
            }
            self.generation = self.generation.wrapping_add(1);
            self.video_request = None;
            self.storage_request = None;
            self.pending_write = None;
            self.ui.saves.busy = false;
            self.ui.saves.confirm = false;
        }
    }

    fn open_exit_confirmation(&mut self, application: bool) {
        self.ui.profile["_exitReturn"] = json!(self.ui.screen);
        self.ui.profile["_exitApplication"] = json!(application);
        self.set_screen(Screen::ExitConfirm);
    }

    #[cfg(feature = "web-client")]
    pub(crate) fn stage_mission_map_poll(&mut self, actions: &mut Actions) {
        let input = std::mem::take(&mut self.ui.runtime.mission_input);
        let hover = if input.released_control.is_some() {
            None
        } else {
            self.ui.hover.clone()
        };
        self.mission_map_poll = Some(MissionMapPoll {
            point: self.ui.pointer,
            hover,
            pressed: input.released_control.or_else(|| self.ui.pressed.clone()),
            actions: std::mem::take(&mut actions.0),
            submitted: false,
        });
    }

    #[cfg(feature = "web-client")]
    pub(crate) fn mission_map_poll_pending(&self) -> bool {
        self.mission_map_poll.is_some()
    }

    fn return_to_previous_screen(&mut self) {
        let saves_parent = (self.ui.screen == Screen::Saves).then_some(self.ui.saves.parent_return);
        self.set_screen(self.return_screen);
        if let Some(parent) = saves_parent {
            self.return_screen = parent;
        }
    }
}

pub struct GamePlugin;
#[cfg(feature = "test-api")]
#[derive(Resource, Default)]
pub struct TestAudioState {
    pub tracks: Value,
    pub stops: Vec<Value>,
}
impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        #[cfg(feature = "test-api")]
        app.init_resource::<TestAudioState>();
        app.init_resource::<GameHost>()
            .init_resource::<Actions>()
            .init_resource::<CurrentScene>()
            .init_resource::<ImageBank>()
            .init_resource::<PixelCanvas>()
            .add_systems(
                Update,
                (
                    receive_platform,
                    apply_actions,
                    advance_game,
                    prepare_scene,
                    compose_pixels,
                    publish_scene,
                )
                    .chain(),
            );
    }
}

fn relationship_question_action(action: &Action) -> bool {
    match action {
        Action::Game(value) => {
            value["type"] == "relationshipAction"
                && matches!(value["action"].as_str(), Some("answer" | "close"))
        }
        Action::Ui(UiAction::RelationshipAnswerClick { .. }) => true,
        Action::Ui(UiAction::SetField { field, .. }) => field == "_relationshipAnswer",
        _ => false,
    }
}

fn apply_relationship_question_group(
    host: &mut GameHost,
    actions: &mut Actions,
    first: Action,
    question: (u32, u64, u64),
    answered: &mut bool,
) {
    let active = !*answered
        && host.relationship_question_key() == Some(question)
        && !host.loading
        && !host.hidden
        && host.error.is_none()
        && !presentation::sequence_active(&host.ui);
    let previous_row = host.ui.profile["_relationshipAnswer"].as_i64().unwrap_or(0);
    let mut answer = None;
    let mut close = None;
    let mut action = first;
    loop {
        if active {
            match action {
                Action::Game(value) if value["action"] == "close" => close = Some(value),
                Action::Game(value) => {
                    if value["index"].as_u64().is_some_and(|index| index < 3) {
                        answer = Some(value);
                    }
                }
                Action::Ui(UiAction::SetField { field, value }) => {
                    host.ui.profile[&field] = value;
                }
                Action::Ui(UiAction::RelationshipAnswerClick { index, double }) if index < 3 => {
                    let selected = host.ui.profile["_relationshipAnswer"]
                        .as_i64()
                        .unwrap_or(0)
                        .clamp(0, 2) as usize;
                    if double || selected == index {
                        answer = Some(
                            json!({"type":"relationshipAction","action":"answer","index":index}),
                        );
                    } else {
                        host.ui.profile["_relationshipAnswer"] = json!(index);
                    }
                }
                _ => {}
            }
        }
        if !actions.0.front().is_some_and(relationship_question_action) {
            break;
        }
        action = actions.0.pop_front().unwrap();
    }
    // 00438dee..00438f1e samples keys, then rows, and only then increments
    // the question once. A mouse answer replaces a keyboard answer; a mouse
    // selection leaves that answer intact. Never carry this sample into Q2.
    if let Some(mut answer) = answer {
        *answered = true;
        if question.2 == 1
            && let Some(offer) = presentation::relationship_offer_at(host.ui.pointer)
        {
            answer["hoverIndex"] = json!(offer);
        }
        host.send(answer);
        if host.relationship_question_key() == Some(question) {
            return;
        }
        host.discard_next_frame = true;
    } else if active && host.ui.profile["_relationshipAnswer"].as_i64().unwrap_or(0) != previous_row
    {
        host.discard_next_frame = true;
    }
    if let Some(close) = close
        && host.snapshot["pending"]["kind"] == "relationship"
    {
        host.send(close);
        *answered = true;
        host.discard_next_frame = true;
    }
}

fn relationship_notice_action(action: &Action) -> bool {
    matches!(action, Action::Game(value) if value["type"] == "relationshipAction"
        && matches!(value["action"].as_str(), Some("advanceNotice" | "close")))
}

fn apply_relationship_notice_group(
    host: &mut GameHost,
    actions: &mut Actions,
    first: Action,
    kind: u64,
) {
    let mut action = first;
    let mut advance = None;
    let mut close = None;
    let mut release = None;
    loop {
        if let Action::Game(value) = action {
            if value["action"] == "advanceNotice" {
                release = release.or_else(|| value["index"].as_u64());
                if advance.is_none() || value["exitButtonReleased"] == true {
                    advance = Some(value);
                }
            } else {
                close = Some(value);
            }
        }
        if !actions.0.front().is_some_and(relationship_notice_action) {
            break;
        }
        action = actions.0.pop_front().unwrap();
    }
    if host.relationship_notice_kind() != Some(kind)
        || host.loading
        || host.hidden
        || host.error.is_some()
        || presentation::sequence_active(&host.ui)
    {
        return;
    }
    if let Some(advance) = advance {
        if kind == 2 {
            host.send(advance);
            host.discard_next_frame = true;
            return;
        }
        if advance["exitButtonReleased"] == true {
            close = Some(
                json!({"type":"relationshipAction","action":"close","exitButtonReleased":true}),
            );
        }
        let hover = presentation::relationship_offer_at(host.ui.pointer);
        host.send(json!({"type":"relationshipAction","action":"retryNotice","index":release,"hoverIndex":hover}));
        host.discard_next_frame = true;
    }
    if let Some(close) = close {
        host.send(close);
        host.discard_next_frame = true;
    }
}

fn relationship_selection(snapshot: &Value) -> Option<(&'static str, bool)> {
    match snapshot["pending"]["state"]["phase"].as_str() {
        Some("dates") => Some(("selectDate", false)),
        Some("dateConfirm") => Some(("selectDate", true)),
        Some("marriages") => Some(("selectMarriage", false)),
        Some("marriageConfirm") => Some(("selectMarriage", true)),
        _ => None,
    }
}

fn relationship_selection_action(action: &Action) -> bool {
    matches!(action, Action::Game(value) if value["type"] == "relationshipAction"
        && matches!(value["action"].as_str(), Some("selectDate" | "selectMarriage" | "confirm" | "reject" | "close")))
}

fn apply_relationship_selection_group(host: &mut GameHost, actions: &mut Actions, first: Action) {
    let Some((selection, confirming)) = relationship_selection(&host.snapshot) else {
        return;
    };
    let mut action = first;
    let mut close = None;
    let mut confirm = None;
    let mut reject = None;
    let mut select = None;
    loop {
        if let Action::Game(value) = action {
            match value["action"].as_str() {
                Some("confirm") if confirming => confirm = Some(value),
                Some("reject") if confirming => reject = Some(value),
                Some("close") => close = Some(value),
                Some(name) if name == selection => select = Some(value),
                _ => {}
            }
        }
        if !actions.0.front().is_some_and(relationship_selection_action) {
            break;
        }
        action = actions.0.pop_front().unwrap();
    }
    if host.loading
        || host.hidden
        || host.error.is_some()
        || presentation::sequence_active(&host.ui)
    {
        return;
    }
    let house = &host.snapshot["pending"]["state"];
    let candidates = if selection == "selectDate" {
        &house["state"]["contacts"]
    } else {
        &house["marriageCandidates"]
    };
    let select = select.filter(|value| {
        value["index"].as_u64().is_some_and(|slot| {
            let candidate = &candidates[slot as usize];
            candidate.as_u64().is_some() && candidate != &house["selectedPerson"]
        })
    });
    if confirm.is_some() {
        reject = None;
    }
    let finish = confirm.or(close);
    if finish.is_none() && reject.is_none() && select.is_none() {
        return;
    }
    if let Some(reject) = reject {
        host.send(reject);
    }
    if let Some(select) = select {
        host.send(select);
    }
    if let Some(finish) = finish {
        host.send(finish);
    }
    actions
        .0
        .retain(|action| !relationship_selection_action(action));
    host.discard_next_frame = true;
}

fn status_page(snapshot: &Value) -> Option<StatusPage> {
    let pending = &snapshot["pending"];
    if pending["kind"] != "status" {
        return None;
    }
    StatusPage::parse(pending["state"]["page"].as_str()?).ok()
}

fn status_navigation(snapshot: &Value, action: &Value) -> bool {
    use StatusPage::{CareerHistory, Overview, Skills};
    match (status_page(snapshot), action["action"].as_str()) {
        (Some(Overview), Some("page")) => action["page"]
            .as_str()
            .is_some_and(|page| matches!(StatusPage::parse(page), Ok(Skills | CareerHistory))),
        (Some(Overview | Skills | CareerHistory), Some("close")) => true,
        _ => false,
    }
}

pub use crate::render::compose_pixels;

/// The last diagnostic projection belongs to this Bevy system, not game state.
#[derive(Default)]
pub struct PublishedSceneCache(Option<SceneDiagnostics>);

#[derive(serde::Serialize)]
struct DiagnosticControl {
    id: String,
    label: String,
    bounds: Rect,
    enabled: bool,
    browser_control: bool,
}

fn browser_control(control: &SceneControl) -> bool {
    matches!(
        control.id.as_str(),
        "menu-0"
            | "menu-1"
            | "menu-2"
            | "roll"
            | "hud-0"
            | "hud-1"
            | "hud-2"
            | "hud-3"
            | "hud-help"
            | "hud-mission"
            | "event-continue"
            | "competition-continue"
            | "new-game-guide-continue"
            | "mission-continue"
            | "native-presentation-continue"
            | "profile-name"
            | "profile-confirm"
            | "profile-cancel"
            | "options-back"
            | "main-options-back"
            | "options-0"
            | "options-1"
            | "options-2"
            | "options-3"
            | "graphics-2D"
            | "graphics-2DHD"
            | "graphics-3D"
            | "save-retry"
            | "save-current"
            | "save-back"
            | "load-selected"
            | "save-selected"
            | "native-confirm-yes"
            | "native-confirm-no"
    )
}

#[derive(serde::Serialize)]
struct SceneDiagnostics {
    #[serde(skip_serializing_if = "Option::is_none")]
    volume: Option<u8>,
    screen: Screen,
    description: String,
    controls: Vec<DiagnosticControl>,
    loading: bool,
    error: Option<String>,
    notice: String,
    generation: u32,
    #[cfg(feature = "test-api")]
    snapshot: Value,
}

impl SceneDiagnostics {
    fn volume(host: &GameHost, frame: &SceneFrame) -> Option<u8> {
        (matches!(host.ui.screen, Screen::Options | Screen::MainOptions)
            && frame
                .controls
                .iter()
                .any(|c| c.enabled && matches!(c.action, Action::Ui(UiAction::SetVolumeAt { .. }))))
        .then_some(host.ui.volume)
    }
    fn loading(host: &GameHost) -> bool {
        host.loading || host.native_load_front.is_some() && host.error.is_none()
    }

    fn matches(&self, host: &GameHost, frame: &SceneFrame) -> bool {
        self.screen == host.ui.screen
            && self.volume == Self::volume(host, frame)
            && self.generation == host.generation
            && self.description == frame.description
            && self.loading == Self::loading(host)
            && self.error == host.error
            && self.notice == host.notice
            && self.controls.len() == frame.controls.len()
            && self.controls.iter().zip(&frame.controls).all(|(old, new)| {
                old.id == new.id
                    && old.label == new.label
                    && old.bounds == new.bounds
                    && old.enabled == new.enabled
            })
            && {
                #[cfg(feature = "test-api")]
                {
                    same_json_representation(&self.snapshot, &host.snapshot)
                }
                #[cfg(not(feature = "test-api"))]
                {
                    true
                }
            }
    }

    fn capture(host: &GameHost, frame: &SceneFrame) -> Self {
        Self {
            volume: Self::volume(host, frame),
            screen: host.ui.screen,
            description: frame.description.clone(),
            controls: frame
                .controls
                .iter()
                .map(|control| DiagnosticControl {
                    id: control.id.clone(),
                    label: control.label.clone(),
                    bounds: control.bounds,
                    enabled: control.enabled,
                    browser_control: browser_control(control),
                })
                .collect(),
            loading: Self::loading(host),
            error: host.error.clone(),
            notice: host.notice.clone(),
            generation: host.generation,
            #[cfg(feature = "test-api")]
            snapshot: host.snapshot.clone(),
        }
    }
}

pub fn publish_scene(
    host: ResMut<GameHost>,
    current: Res<CurrentScene>,
    mut requests: ResMut<PlatformRequests>,
    mut last: Local<PublishedSceneCache>,
) {
    // The upstream systems also mutate animation/input fields that diagnostics
    // do not expose. Check this projection before allocating any JSON, even
    // when those writes mark the entire resources changed on a stable screen.
    if last.0.is_some()
        && ((!host.is_changed() && !current.is_changed())
            || last
                .0
                .as_ref()
                .is_some_and(|previous| previous.matches(&host, &current.0)))
    {
        return;
    }
    let state = SceneDiagnostics::capture(&host, &current.0);
    let payload = serde_json::to_value(&state).expect("Scene diagnostics serialize");
    last.0 = Some(state);
    requests.0.push_back(PlatformRequest {
        id: 0,
        operation: "scene".into(),
        payload,
    });
}

#[cfg(test)]
mod diagnostic_tests {
    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<GameHost>()
            .init_resource::<CurrentScene>()
            .init_resource::<PlatformRequests>()
            .add_systems(Update, publish_scene);
        app
    }

    fn control(id: &str) -> SceneControl {
        SceneControl {
            id: id.into(),
            label: format!("控件 {id}"),
            bounds: Rect::new(-1, 20, 100, 40),
            action: Action::Ui(UiAction::Back),
            enabled: true,
            hover_when_disabled: false,
            z: 4,
            keys: vec!["Enter".into()],
            on_press: None,
            on_release: None,
            on_hover: None,
            on_leave: None,
            native_mouse: true,
            native_held: false,
            touch_only: false,
            double_click_bounds: None,
            on_double_click: None,
            native_scroll: None,
        }
    }

    // Compare the cache with direct JSON serialization on every frame.
    fn reference_payload(host: &GameHost, current: &SceneFrame) -> Value {
        let controls: Vec<Value> = current
            .controls
            .iter()
            .map(|c| {
                json!({"id":c.id,"label":c.label,"bounds":c.bounds,"enabled":c.enabled,
                "browser_control":c.id == "menu-0"})
            })
            .collect();
        let state = json!({"screen":format!("{:?}",host.ui.screen),"description":current.description,"controls":controls,"loading":host.loading,"error":host.error,"notice":host.notice,"generation":host.generation});
        #[cfg(feature = "test-api")]
        let state = {
            let mut state = state;
            state["snapshot"] = host.snapshot.clone();
            state
        };
        state
    }

    fn check_frame(app: &mut App, previous: &mut Option<String>) {
        let expected = reference_payload(
            app.world().resource::<GameHost>(),
            &app.world().resource::<CurrentScene>().0,
        )
        .to_string();
        let changed = previous.as_ref() != Some(&expected);
        app.update();
        let requests: Vec<_> = app
            .world_mut()
            .resource_mut::<PlatformRequests>()
            .0
            .drain(..)
            .collect();
        assert_eq!(requests.len(), usize::from(changed));
        if changed {
            assert_eq!(requests[0].id, 0);
            assert_eq!(requests[0].operation, "scene");
            assert_eq!(requests[0].payload.to_string(), expected);
        }
        *previous = Some(expected);
    }

    #[test]
    fn diagnostic_cache_matches_payload_changes_and_scene_generation() {
        let mut app = app();
        let mut previous = None;
        app.world_mut().resource_mut::<CurrentScene>().0.controls =
            vec![control("menu-0"), control("second")];
        check_frame(&mut app, &mut previous);
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<GameHost>().generation += 1;
        check_frame(&mut app, &mut previous);
        for screen in [
            Screen::Profile,
            Screen::Game,
            Screen::Options,
            Screen::Saves,
            Screen::MapOverview,
            Screen::Menu,
        ] {
            app.world_mut().resource_mut::<GameHost>().ui.screen = screen;
            check_frame(&mut app, &mut previous);
        }
        app.world_mut().resource_mut::<GameHost>().loading = false;
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<GameHost>().error = Some("资源错误".into());
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<GameHost>().error = None;
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<GameHost>().notice = "保存成功。".into();
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<CurrentScene>().0.description = "场景说明".into();
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<CurrentScene>().0.controls[0].id = "changed".into();
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<CurrentScene>().0.controls[0].label = "新名称".into();
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<CurrentScene>().0.controls[0].bounds =
            Rect::new(23, -40, 90, 31);
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<CurrentScene>().0.controls[0].enabled = false;
        check_frame(&mut app, &mut previous);
        app.world_mut()
            .resource_mut::<CurrentScene>()
            .0
            .controls
            .swap(0, 1);
        check_frame(&mut app, &mut previous);
        app.world_mut()
            .resource_mut::<CurrentScene>()
            .0
            .controls
            .pop();
        check_frame(&mut app, &mut previous);
        app.world_mut()
            .resource_mut::<CurrentScene>()
            .0
            .controls
            .push(control("third"));
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<GameHost>().snapshot =
            json!({"lastSeq":9,"pending":{"state":{"clockMs":1}}});
        check_frame(&mut app, &mut previous);
    }

    #[test]
    fn stable_diagnostics_ignore_animation_and_input_resource_writes() {
        let mut app = app();
        let mut previous = None;
        app.world_mut().resource_mut::<CurrentScene>().0.controls = vec![control("first")];
        check_frame(&mut app, &mut previous);
        let requests_changed_at = app
            .world()
            .get_resource_ref::<PlatformRequests>()
            .unwrap()
            .last_changed();
        for frame in 0..120 {
            {
                let mut host = app.world_mut().resource_mut::<GameHost>();
                host.ui.time_ms = frame * 16;
                host.ui.pointer = (frame as i32, 5);
                host.ui.hover = Some("first".into());
                host.ui.profile["_nativePanel"] = json!({"elapsed":frame * 16});
            }
            {
                let mut current = app.world_mut().resource_mut::<CurrentScene>();
                current.0.controls[0].action = Action::Ui(UiAction::SetVolume(frame as i32));
                current.0.controls[0].keys = vec!["Space".into()];
                current.0.controls[0].z = frame as i32;
                current.0.sprites = vec![SceneSprite {
                    frame: frame as u32,
                    ..Default::default()
                }];
            }
            app.update();
            assert!(app.world().resource::<PlatformRequests>().0.is_empty());
            assert_eq!(
                app.world()
                    .get_resource_ref::<PlatformRequests>()
                    .unwrap()
                    .last_changed(),
                requests_changed_at
            );
        }
        check_frame(&mut app, &mut previous);
    }

    #[cfg(feature = "test-api")]
    #[test]
    fn test_diagnostics_publish_every_snapshot_change_without_relying_on_sequence_numbers() {
        let mut app = app();
        let mut previous = None;
        app.world_mut().resource_mut::<GameHost>().snapshot = json!({
            "lastSeq":7,
            "pending":{"state":{"clockMs":99,"values":[0.0,null,{"active":false}]}},
            "nativeView":{"kind":"fortune","text":"完整快照"}
        });
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<GameHost>().snapshot["pending"]["state"]["clockMs"] =
            json!(100);
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<GameHost>().snapshot["pending"]["state"]["values"][0] =
            json!(-0.0);
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<GameHost>().snapshot["pending"]["state"]["values"][0] =
            json!(0.0);
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<GameHost>().snapshot["pending"]["state"]["values"][0] =
            json!(0);
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<GameHost>().snapshot["pending"]["state"]["values"][2]["active"] =
            json!(true);
        check_frame(&mut app, &mut previous);
        app.world_mut().resource_mut::<GameHost>().snapshot["nativeView"] = Value::Null;
        check_frame(&mut app, &mut previous);
        check_frame(&mut app, &mut previous);
    }
}
