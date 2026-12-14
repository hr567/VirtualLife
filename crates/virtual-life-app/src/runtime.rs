//! Ordered Bevy systems are the only owner of gameplay, UI and platform effects.
use crate::scene::Rect;
use crate::{
    PlatformEvent, PlatformEvents, PlatformRequest, PlatformRequests, pixels::*, presentation,
    scene::*,
};
use bevy::prelude::*;
use serde_json::{Value, json};
use std::collections::{HashSet, VecDeque};
use virtual_life_core::{GameCommand, GameResponse, GameSession};
use virtual_life_core::battle::BattlePointerSample;
use virtual_life_core::fire::FireButtons;
use virtual_life_core::status::StatusPage;
#[path = "saves.rs"]
mod saves;
#[cfg(test)]
#[path = "dice_choice_tests.rs"]
mod dice_choice_tests;
#[cfg(test)]
#[path = "map_surface_schedule_tests.rs"]
mod map_surface_schedule_tests;
#[cfg(test)]
#[path = "map_surface_fortune_tests.rs"]
mod map_surface_fortune_tests;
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
        ui.runtime.animations.entry("relationship-exit".into()).or_insert(clock);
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
        let legacy_target = sound.id.strip_prefix("hammer-hit-")
            .or_else(|| sound.id.strip_prefix("hammer-target-"))
            .and_then(|index| index.parse::<usize>().ok())
            .is_some_and(|index| index < 9);
        if let Some(kind) = kind.filter(|kind| legacy_target || sound.id == format!("hammer-sound-{kind}")) {
            sound.id = format!("hammer-sound-{kind}");
            if let Some(existing) = ui.runtime.one_shots.iter_mut()
                .find(|existing| existing.id == sound.id && existing.resource_id == sound.resource_id)
            {
                let paused = existing.paused && sound.paused;
                if sound.position_ms > existing.position_ms { *existing = sound; }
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
        self.error.is_none() && self.ui.screen == Screen::Game && self.native_load_front.is_none()
            && self.snapshot["pending"]["kind"] == "ending"
            && self.snapshot["pending"]["state"]["phase"] == "reincarnation"
            && !presentation::sequence_active(&self.ui)
    }
    pub(crate) fn relationship_question_key(&self) -> Option<(u32, u64, u64)> {
        let state = &self.snapshot["pending"]["state"];
        if self.ui.screen != Screen::Game || self.snapshot["pending"]["kind"] != "relationship"
            || state["phase"] != "question"
        {
            return None;
        }
        Some((self.generation, state["selectedPerson"].as_u64()?, state["questionIndex"].as_u64()?))
    }
    pub(crate) fn relationship_notice_kind(&self) -> Option<u64> {
        let pending = &self.snapshot["pending"];
        if self.ui.screen == Screen::Game && pending["kind"] == "relationship" && pending["state"]["phase"] == "notice" {
            pending["state"]["noticeKind"].as_u64()
        } else {
            None
        }
    }
    pub(crate) fn relationship_selection_active(&self) -> bool {
        self.ui.screen == Screen::Game && self.snapshot["pending"]["kind"] == "relationship"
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
            !self.hidden && self.error.is_none() && self.ui.screen == Screen::Game
                && self.generation == pending.generation
                && self.snapshot["revision"] == pending.revision
                && self.snapshot["phase"] == "playing" && self.snapshot["pending"].is_null()
                && self.snapshot["canChooseDie"] == true
                && !presentation::motion_active(&self.ui) && !presentation::sequence_active(&self.ui)
        })
    }
    fn can_stage_die_choice(&self, value: u8, point: (i32, i32)) -> bool {
        let left = 120 + (i32::from(value) - 1) * 51;
        self.pending_die_choice.is_none() && !self.loading && !self.hidden && self.error.is_none()
            && self.ui.screen == Screen::Game && (1..=8).contains(&value)
            && (left..=left + 51).contains(&point.0) && (407..=470).contains(&point.1)
            && !presentation::sequence_active(&self.ui) && !presentation::motion_active(&self.ui)
            && self.session.as_ref().is_some_and(|session| session.validate_roll(Some(value)).is_ok())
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
                value, point, generation: self.generation,
                revision: self.snapshot["revision"].clone(), rendered: false,
            });
        }
    }
    pub(crate) fn mark_die_choice_rendered(&mut self, frame: &SceneFrame) {
        if self.loading || !self.valid_die_choice() { return; }
        let Some(pending) = &mut self.pending_die_choice else { return; };
        // The compositor has produced the release frame with all intersecting
        // native buttons pressed. A subsequent Update may now run the command.
        if frame.controls.iter().all(|control| !control.enabled)
            && frame.sprites.iter().any(|sprite| sprite.id == format!("dice-{}", pending.value - 1) && sprite.frame == 2)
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
        if self.hidden || self.error.is_some() || self.ui.screen != Screen::Game
            || battle["kind"] != "battle" || battle["game"] != "ordinary" || state["help"] == true
        {
            return None;
        }
        let returning_from_help = self.ui.runtime.sequence.as_ref()
            .and_then(|sequence| sequence.cues.front())
            .is_some_and(|cue| cue.kind == "battle-help-frame");
        match (key, state["phase"].as_str()) {
            ("Enter", Some("intro")) if self.loading && state["pendingStart"] != true => Some("requestStart"),
            ("F1", Some("playing")) if state["pendingHelp"] != true
                && (returning_from_help || state["drawnScene"]["phase"] == "intro"
                    || self.loading && state["helpBackdrop"].is_object()) => Some("requestHelp"),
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
            && next["nativeView"]["outcome"].as_str().is_some_and(|outcome| !outcome.is_empty())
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
                    &content, &travel["beforeContext"], &self.ui,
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
            let shop_rejection = error.code == "cannot_purchase" && error.message == "持有金不足。"
                && presentation::accept_stat_shop_rejection(&self.snapshot, &mut self.ui);
            self.ui.profile["_nativeError"] = if shop_rejection { Value::Null } else { json!(error.message) };
            self.notice = error.message;
        } else {
            self.ui.profile["_nativeError"] = Value::Null;
        }
        if !was_item_shop_result && presentation::accept_item_shop_result(&self.snapshot, &mut self.ui) {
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
        if self.loading || self.hidden || self.error.is_some() || self.ui.screen != Screen::Game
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
            Ok(command) => {
                if let Some(session) = self.session.as_mut() {
                    let response = session.send(command);
                    self.response(response);
                }
            }
            Err(error) => self.error = Some(format!("游戏输入无效：{error}")),
        }
    }

    pub(crate) fn status_preview_active(&self) -> bool {
        self.ui.screen == Screen::Game && self.error.is_none()
            && matches!(status_page(&self.snapshot), Some(StatusPage::House | StatusPage::Investment))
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
        self.request(requests, "ime", json!({
            "active": true, "text": self.ui.profile["_nameDraft"],
            "maxLength": NAME_DIALOG_LIMIT, "generation": self.generation,
        }));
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
            self.request(requests, "settingsSet", json!({"key":"lengthPreset","value":length}));
        }
    }

    fn set_graphics_style(&mut self, style: GraphicsStyle, requests: &mut PlatformRequests) {
        if self.ui.graphics_style != style {
            self.ui.graphics_style = style;
            self.request(requests, "settingsSet", json!({"key":"graphicsStyle","value":style}));
        }
    }

    fn set_volume(&mut self, level: i32, pixel: Option<i32>, requests: &mut PlatformRequests) {
        self.ui.runtime.volume_thumb_pixel = pixel;
        self.ui.volume = level.clamp(0, 100) as u8;
        let volume = self.ui.volume;
        self.request(requests, "settingsSet", json!({"key":"volume","value":volume}));
    }

    fn finish_name(&mut self, confirm: bool, requests: &mut PlatformRequests) {
        if self.ui.screen != Screen::Profile || self.ui.profile["_nameDialog"] != true {
            return;
        }
        if confirm {
            let draft = self.ui.profile["_nameDraft"].as_str().unwrap_or("");
            if !draft.is_empty() && let Err(error) = virtual_life_core::Profile::validate_new_name(draft) {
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
        &mut self, frame: &SceneFrame, point: (i32, i32), mode: crate::input::HitMode,
    ) -> bool {
        if self.ui.screen != Screen::Profile {
            return false;
        }
        let mut buttons = Vec::new();
        for button in &frame.controls {
            if !button.enabled || !matches!(button.action, Action::Ui(UiAction::SetField { .. }))
                || !crate::input::contains(button.bounds, point, mode, button.native_mouse)
            {
                continue;
            }
            let Some(id) = button.id.strip_prefix("profile-") else { continue };
            let Some(UiAction::SetField { field, value }) = presentation::profile_button_action(
                &self.catalogs["manifest"]["_nativeProfile"], &self.ui.profile, id,
            ) else { continue };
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
            self.ui.runtime.animations.entry(id.into()).or_insert_with(|| AnimationClock {
                resource: sprite.resource_id.clone(),
                ..Default::default()
            });
        }
        presentation::mark_competition_frame_submitted(frame, &mut self.ui);
        presentation::finish_mission_submission(frame, &mut self.ui);
        presentation::finish_new_game_guide_submission(frame, &mut self.ui);
        presentation::finish_payroll_return(frame, &mut self.ui);
        if frame.submission == Some(MISSION_MAP_POLL) && let Some(poll) = &mut self.mission_map_poll {
            poll.submitted = true;
        }
        presentation::finish_overview_submission(&mut self.ui);
        if matches!(frame.submission, Some(STATUS_HOUSE_MOSAIC | STATUS_INVESTMENT_MOSAIC)) {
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
                    self.snapshot = serde_json::to_value(session.snapshot()).expect("Typed snapshot serializes");
                }
            }
        }
        if self.snapshot["pending"]["kind"] == "status"
            && frame.sprites.iter().any(|sprite| sprite.id == "panel-back")
            && let Some(session) = self.session.as_mut()
            && session.status_back_frame_submitted()
        {
            self.snapshot = serde_json::to_value(session.snapshot()).expect("Typed snapshot serializes");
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
        if self.ui.screen != Screen::Game || self.hidden || self.error.is_some()
            || self.native_load_front.is_some() || !presentation::native_event_dialogue(&self.snapshot)
            || self.ui.runtime.animations.contains_key("event-next")
        {
            return false;
        }
        match self.ui.runtime.sequence.as_ref().and_then(|sequence| sequence.cues.front()) {
            Some(cue) => matches!(cue.kind.as_str(), "portraits" | "background"),
            None => !presentation::sequence_active(&self.ui),
        }
    }
    fn set_screen(&mut self, screen: Screen) {
        if self.ui.screen != screen {
            if self.ui.screen == Screen::Help || screen == Screen::Help {
                // A help session owns its preview animations, even if the caller never ticks.
                self.ui.runtime.animations.retain(|id, _| !id.starts_with("help-spirit-"));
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
        let hover = if input.released_control.is_some() { None } else { self.ui.hover.clone() };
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
        let saves_parent = (self.ui.screen == Screen::Saves)
            .then_some(self.ui.saves.parent_return);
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
        value,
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
                if operation == "asset" {
                    if let Some(resource) = value["resourceId"].as_str() {
                        // The obsolete download must stop owning this id, or
                        // revisiting its scene would wait forever on a request
                        // whose error was deliberately discarded.
                        bank.requested.remove(resource);
                    }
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
            if operation == "asset" {
                if let Some(resource) = value["resourceId"].as_str() {
                    bank.requested.remove(resource);
                    bank.failures.insert(resource.into(), error.clone());
                }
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
                content["events"] = value["events"].clone();
                content["questionnaires"] = value["questionnaires"].clone();
                match GameSession::from_content(content) {
                    Ok(mut session) => {
                        session.initialize_rng(value["seed"].as_u64().unwrap_or(1));
                        host.snapshot = serde_json::to_value(session.snapshot()).unwrap();
                        host.session = Some(session);
                        host.seed = value["seed"].as_u64().unwrap_or(1);
                        host.ui.graphics_style = serde_json::from_value(value["settings"]["graphicsStyle"].clone()).unwrap_or_default();
                        host.ui.volume =
                            value["settings"]["volume"].as_u64().unwrap_or(50).min(100) as u8;
                        host.ui.profile["_lengthPreset"] = value["settings"]["lengthPreset"].as_u64().filter(|v| [130,150,210,250,290].contains(v)).map_or(json!(150),|v|json!(v));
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
                    match serde_json::from_value::<GlyphAtlas>(host.catalogs["glyphs"].clone()) {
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
                        if let Some(glyphs) = bank.glyphs.as_mut() {
                            if let Err(error) = glyphs.set_pixels(bytes) {
                                host.error = Some(error);
                                continue;
                            }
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
            "webControl" => {
                if !host.hidden && !SceneDiagnostics::loading(&host) && host.error.is_none()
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
                if host.ui.profile["_nameDialog"] != true { continue; }
                if !value["composing"].as_bool().unwrap_or(false) {
                    if let Some(text) = value["text"].as_str() {
                        host.ui.profile["_nameDraft"] = json!(text.chars().take(NAME_DIALOG_LIMIT).collect::<String>());
                    }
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
                let payload=json!({"id":value["id"],"domain":host.session.as_ref().map(GameSession::save),"presentationJson":serde_json::to_string(&host.ui).unwrap(),"audio":audio.tracks,"audioStops":audio.stops});
                host.request(&mut requests,"testInspection",payload);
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

fn relationship_question_action(action: &Action) -> bool {
    match action {
        Action::Game(value) => value["type"] == "relationshipAction"
            && matches!(value["action"].as_str(), Some("answer" | "close")),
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
    let active = !*answered && host.relationship_question_key() == Some(question)
        && !host.loading && !host.hidden && host.error.is_none()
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
                    let selected = host.ui.profile["_relationshipAnswer"].as_i64().unwrap_or(0).clamp(0, 2) as usize;
                    if double || selected == index {
                        answer = Some(json!({"type":"relationshipAction","action":"answer","index":index}));
                    } else {
                        host.ui.profile["_relationshipAnswer"] = json!(index);
                    }
                }
                _ => {}
            }
        }
        if !actions.0.front().is_some_and(relationship_question_action) { break; }
        action = actions.0.pop_front().unwrap();
    }
    // 00438dee..00438f1e samples keys, then rows, and only then increments
    // the question once. A mouse answer replaces a keyboard answer; a mouse
    // selection leaves that answer intact. Never carry this sample into Q2.
    if let Some(mut answer) = answer {
        *answered = true;
        if question.2 == 1 && let Some(offer) = presentation::relationship_offer_at(host.ui.pointer) {
            answer["hoverIndex"] = json!(offer);
        }
        host.send(answer);
        if host.relationship_question_key() == Some(question) {
            return;
        }
        host.discard_next_frame = true;
    } else if active && host.ui.profile["_relationshipAnswer"].as_i64().unwrap_or(0) != previous_row {
        host.discard_next_frame = true;
    }
    if let Some(close) = close && host.snapshot["pending"]["kind"] == "relationship" {
        host.send(close);
        *answered = true;
        host.discard_next_frame = true;
    }
}

fn relationship_notice_action(action: &Action) -> bool {
    matches!(action, Action::Game(value) if value["type"] == "relationshipAction"
        && matches!(value["action"].as_str(), Some("advanceNotice" | "close")))
}

fn apply_relationship_notice_group(host: &mut GameHost, actions: &mut Actions, first: Action, kind: u64) {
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
        if !actions.0.front().is_some_and(relationship_notice_action) { break; }
        action = actions.0.pop_front().unwrap();
    }
    if host.relationship_notice_kind() != Some(kind) || host.loading || host.hidden || host.error.is_some()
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
            close = Some(json!({"type":"relationshipAction","action":"close","exitButtonReleased":true}));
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
    let Some((selection, confirming)) = relationship_selection(&host.snapshot) else { return; };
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
        if !actions.0.front().is_some_and(relationship_selection_action) { break; }
        action = actions.0.pop_front().unwrap();
    }
    if host.loading || host.hidden || host.error.is_some()
        || presentation::sequence_active(&host.ui)
    {
        return;
    }
    let house = &host.snapshot["pending"]["state"];
    let candidates = if selection == "selectDate" { &house["state"]["contacts"] } else { &house["marriageCandidates"] };
    let select = select.filter(|value| value["index"].as_u64().is_some_and(|slot| {
        let candidate = &candidates[slot as usize];
        candidate.as_u64().is_some() && candidate != &house["selectedPerson"]
    }));
    if confirm.is_some() {
        reject = None;
    }
    let finish = confirm.or(close);
    if finish.is_none() && reject.is_none() && select.is_none() { return; }
    if let Some(reject) = reject {
        host.send(reject);
    }
    if let Some(select) = select {
        host.send(select);
    }
    if let Some(finish) = finish {
        host.send(finish);
    }
    actions.0.retain(|action| !relationship_selection_action(action));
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
        (Some(Overview), Some("page")) => action["page"].as_str()
            .is_some_and(|page| matches!(StatusPage::parse(page), Ok(Skills | CareerHistory))),
        (Some(Overview | Skills | CareerHistory), Some("close")) => true,
        _ => false,
    }
}

pub fn apply_actions(
    mut host: ResMut<GameHost>,
    mut actions: ResMut<Actions>,
    mut requests: ResMut<PlatformRequests>,
    mut bank: ResMut<ImageBank>,
    mut exit: MessageWriter<AppExit>,
) {
    if host.ui.runtime.stat_shop_growth.is_some() {
        actions.0.clear();
        if !host.hidden && !host.loading && host.error.is_none()
            && host.ui.screen == Screen::Game
            && let Some(index) = presentation::completed_stat_shop_growth(&host.ui)
        {
            // Commit once the completed growth display reaches the canvas.
            host.send(json!({"type":"chooseOption","index":index}));
            host.ui.runtime.stat_shop_growth = None;
        }
        return;
    }
    if let Some(poll) = &host.mission_map_poll {
        actions.0.clear();
        if host.error.is_some() || host.ui.screen != Screen::Game
            || !host.snapshot["pending"].is_null() || presentation::sequence_active(&host.ui)
        {
            host.mission_map_poll = None;
            host.ui.runtime.mission_open_release = false;
            return;
        }
        if !poll.submitted || host.hidden || host.loading {
            return;
        }
        let poll = host.mission_map_poll.take().unwrap();
        host.ui.hover = poll.hover;
        actions.0 = poll.actions;
    }
    if host.finish_native_panel_exit() {
        actions.0.clear();
        return;
    }
    if !host.reincarnation_active() {
        host.reincarnation_poll = None;
        host.ui.runtime.animations.remove(REINCARNATION_CURSOR);
    } else if !host.hidden && !host.loading
        && let Some(choice) = host.reincarnation_poll.as_ref().and_then(|poll| poll.choice)
    {
        host.reincarnation_poll = None;
        actions.0.clear();
        host.send(json!({"type":"endingAction","action":"choose","index":choice}));
        host.discard_next_frame = true;
        return;
    }
    if host.die_choice_pending() {
        if !host.valid_die_choice() {
            host.cancel_die_choice();
        } else if !host.loading && host.pending_die_choice.as_ref().is_some_and(|pending| pending.rendered) {
            let pending = host.pending_die_choice.take().unwrap();
            host.begin_roll(&mut requests, json!({"type":"rollDice","value":pending.value}));
            actions.0.clear();
            return;
        }
    }
    if host.hidden && matches!(host.ui.screen, Screen::Menu | Screen::Profile | Screen::MainOptions | Screen::ExitConfirm | Screen::Help) {
        return;
    }
    let relationship_question = host.relationship_question_key();
    let relationship_notice = host.relationship_notice_kind();
    let relationship_selecting = host.relationship_selection_active();
    let mut relationship_answered = false;
    let mut page_confirmed = false;
    let mut status_track = None;
    if host.snapshot["pending"]["game"] == "tracking"
        && actions.0.iter().any(|action| matches!(action, Action::Game(value)
            if value["type"] == "minigameAction" && matches!(value["action"].as_str(), Some("choose" | "startShuffle"))))
    {
        // Accept the deliberate game action before a simultaneous help press.
        actions.0.retain(|action| !matches!(action, Action::Game(value)
            if value["type"] == "minigameAction" && value["action"] == "help"));
    }
    while let Some(action) = actions.0.pop_front() {
        if host.save_completion.is_some() {
            actions.0.clear();
            break;
        }
        if host.native_load_front.is_some() && host.error.is_none()
            && !matches!(&action, Action::Ui(UiAction::Back | UiAction::MainMenu))
        {
            continue;
        }
        if host.die_choice_pending() { continue; }
        if let Some(question) = relationship_question.filter(|_| relationship_question_action(&action)) {
            apply_relationship_question_group(&mut host, &mut actions, action, question, &mut relationship_answered);
            continue;
        }
        if let Some(kind) = relationship_notice.filter(|_| relationship_notice_action(&action)) {
            apply_relationship_notice_group(&mut host, &mut actions, action, kind);
            continue;
        }
        if relationship_selecting && relationship_selection_action(&action) {
            apply_relationship_selection_group(&mut host, &mut actions, action);
            continue;
        }
        match action {
            Action::Noop => {}
            Action::Game(value) => {
                // These two keyboard shortcuts have known destinations during a battle transition.
                // Only the core's pending flag is written until normal play resumes.
                if value["type"] == "battleAction"
                    && match value["action"].as_str() {
                        Some("requestStart") => host.battle_transition_shortcut("Enter").is_some(),
                        Some("requestHelp") => host.battle_transition_shortcut("F1").is_some(),
                        _ => false,
                    }
                {
                    host.send(value);
                    continue;
                }
                if !host.loading
                    && !host.hidden
                    && host.error.is_none()
                    && !presentation::sequence_active(&host.ui)
                    && host.ui.screen == Screen::Game
                {
                    if value["type"] == "minigameAction" && value["action"] == "startShuffle"
                        && host.snapshot["pending"]["state"]["phase"] != "memorize"
                    {
                        // The keyboard and a held pointer can start the same shuffle in one update.
                        continue;
                    }
                    if value["type"] == "advanceEvent" && presentation::native_event_dialogue(&host.snapshot) {
                        host.send(value);
                        host.discard_next_frame = true;
                        actions.0.clear();
                        return;
                    }
                    if value["type"] == "advanceEvent"
                        || value["type"] == "competitionAction" && value["action"] == "continue"
                    {
                        if page_confirmed { continue; }
                        page_confirmed = true;
                    }
                    if value["type"] == "relationshipAction" && value["action"] == "close"
                        && host.snapshot["pending"]["kind"] == "relationship"
                    {
                        host.send(value);
                        host.discard_next_frame = true;
                        actions.0.clear();
                        return;
                    }
                    if value["type"] == "inventoryAction" && host.snapshot["pending"]["kind"] == "inventory" {
                        let state = &host.snapshot["pending"]["state"];
                        let confirming = state["confirmDrop"] == true;
                        let leaving = !confirming
                            && (value["action"] == "close" || value["action"] == "tab"
                                && matches!(value["tab"].as_str(), Some("ordinary" | "special" | "equipment"))
                                && value["tab"] != state["tab"]);
                        let changes_confirmation = if confirming {
                            matches!(value["action"].as_str(), Some("confirmDrop" | "cancelDrop"))
                        } else {
                            value["action"] == "drop"
                        };
                        if leaving || changes_confirmation {
                            host.send(value);
                            host.discard_next_frame |= leaving;
                            // The remaining inputs belong to the previous controls.
                            actions.0.clear();
                            return;
                        }
                    }
                    if value["type"] == "statusAction" && status_navigation(&host.snapshot, &value) {
                        host.send(value);
                        actions.0.clear();
                        return;
                    }
                    if value["type"] == "statusAction" && value["action"] == "scroll"
                        && let Some(page @ (StatusPage::Skills | StatusPage::CareerHistory)) = status_page(&host.snapshot)
                        && let Some(index) = value["index"].as_u64()
                    {
                        // The final held position takes precedence over arrow actions in the same poll.
                        status_track = Some((page, index));
                        continue;
                    }
                    if host.reincarnation_active() && value["type"] == "endingAction" && value["action"] == "choose"
                        && matches!(value["index"].as_u64(), Some(0..=1))
                    {
                        host.reincarnation_poll = None;
                        host.send(value);
                        host.discard_next_frame = true;
                        actions.0.clear();
                        return;
                    } else if value["type"] == "rollDice" {
                        if value["value"].is_null() && host.queued_choice_precedes_random(&actions.0) {
                            continue;
                        }
                        host.begin_roll(&mut requests, value);
                    } else {
                        let tracking_choice = value["type"] == "minigameAction"
                            && value["action"] == "choose" && host.snapshot["pending"]["game"] == "tracking";
                        let stat_shop_choice = value["type"] == "chooseOption"
                            && host.snapshot["nativeView"]["kind"] == "statShop";
                        if stat_shop_choice
                            && let Some(index) = value["index"].as_i64().and_then(|i| i32::try_from(i).ok())
                        {
                            let host = &mut *host;
                            let content = SceneContent {
                                manifest: &host.catalogs["manifest"],
                                maps: &host.catalogs["maps"],
                                rules: &host.catalogs["rules"],
                            };
                            if presentation::begin_stat_shop_growth(&content, &host.snapshot, &mut host.ui, index) {
                                // The shop's second device poll precedes the
                                // blocking growth routine.
                                actions.0.clear();
                                return;
                            }
                        }
                        let portrait_release = value["type"] == "relationshipAction"
                            && matches!(value["action"].as_str(), Some("selectOffer" | "releaseOffer"))
                            && host.snapshot["pending"]["state"]["phase"] == "meet";
                        let leaves_controls = value["type"] == "chooseOption"
                            && matches!(host.snapshot["nativeView"]["kind"].as_str(), Some("career" | "statShop" | "itemShop"));
                        host.send(value);
                        if leaves_controls {
                            // These actions can leave the controls that issued them.
                            actions.0.clear();
                            return;
                        }
                        if portrait_release && host.snapshot["pending"]["state"]["selectedPerson"].is_u64() {
                            host.discard_next_frame = true;
                            actions.0.clear();
                            return;
                        }
                        if tracking_choice && host.snapshot["pending"]["state"]["choiceDrawPending"] == true {
                            // Submit the choice iteration before the feedback loop.
                            host.discard_next_frame = true;
                        }
                    }
                }
            }
            Action::Ui(action) => {
                let from = host.ui.screen;
                let save_confirmation = host.ui.saves.confirm;
                match action {
                    UiAction::ChooseDie { value, release } => {
                        if let Some(point) = release { host.stage_die_choice(value, point); }
                    }
                    UiAction::MainMenu => {
                        host.storage_request = None;
                        host.ui.runtime.motion = None;
                        host.ui.runtime.sequence = None;
                        host.set_screen(Screen::Menu);
                        host.ui.profile["_imeActive"] = json!(false);
                        host.request(&mut requests, "ime", json!({"active":false}));
                    }
                    UiAction::NewProfile => {
                        host.migration = None;
                        host.storage_request = None;
                        host.notice.clear();
                        let volume = host.ui.volume;
                        let graphics_style = host.ui.graphics_style;
                        let length = host.ui.profile["_lengthPreset"].clone();
                        let fps = presentation::MAP_FPS_PROFILE_KEYS.into_iter()
                            .filter_map(|key| host.ui.profile.get(key).cloned().map(|value| (key, value)))
                            .collect::<Vec<_>>();
                        // 0x420db0 owns the menu WAVs across creator calls.
                        // Keep the initiating click and any unfinished UI cue
                        // while resetting the new character's presentation.
                        let ui_click: Vec<_> = ["_uiClickSerial", "_uiClickControl", "_uiClickScreen", "_uiClickMainLoad", "_uiSoundClickSerial"]
                            .into_iter().filter_map(|key| host.ui.profile.get(key).cloned().map(|value| (key, value))).collect();
                        let ui_frame = host.ui.runtime.frame_number;
                        let device_audio = host.ui.runtime.device_audio;
                        let audio_disabled = host.ui.runtime.audio_disabled;
                        let mut ui_sounds = std::mem::take(&mut host.ui.runtime.one_shots);
                        ui_sounds.retain(|sound| sound.id.starts_with("ui-"));
                        host.ui = PresentationState::default();
                        host.ui.volume = volume;
                        host.ui.graphics_style = graphics_style;
                        host.ui.profile["_lengthPreset"] = length;
                        host.return_screen = Screen::Menu;
                        host.set_screen(Screen::Profile);
                        let defaults =
                            host.catalogs["manifest"]["_nativeProfile"]["defaults"].clone();
                        if defaults.is_object() {
                            let length=host.ui.profile["_lengthPreset"].clone();
                            host.ui.profile = defaults;
                            host.ui.profile["_lengthPreset"]=length;
                        } else {
                            host.ui.profile["name"] = json!("丁马克");
                        }
                        for (key, value) in fps { host.ui.profile[key] = value; }
                        for (key, value) in ui_click { host.ui.profile[key] = value; }
                        host.ui.runtime.frame_number = ui_frame;
                        host.ui.runtime.one_shots = ui_sounds;
                        host.ui.runtime.device_audio = device_audio;
                        host.ui.runtime.audio_disabled = audio_disabled;
                    }
                    UiAction::StartGame => {
                        let profile = json!({"name":host.ui.profile["name"],"sex":host.ui.profile["sex"],"birthMonth":host.ui.profile["birthMonth"],"birthDay":host.ui.profile["birthDay"],"bloodType":host.ui.profile["bloodType"]});
                        let seed = host.seed;
                        let length=host.ui.profile["_lengthPreset"].as_u64().unwrap_or(150);
                        host.send(json!({"type":"newGame","profile":profile,"seed":seed,"lengthPreset":length}));
                        if host.error.is_none()
                            && host.ui.profile["_nativeError"].is_null()
                            && !host.snapshot["player"].is_null()
                        {
                            host.set_screen(Screen::Game);
                            if host.catalogs["manifest"]["resources"]
                                .get("derived/proepi/aopen01.webm")
                                .is_some()
                            {
                                let snapshot = host.snapshot.clone();
                                presentation::start_movie(&mut host.ui, "prologue", snapshot);
                            }
                        }
                        host.ui.profile["_imeActive"] = json!(false);
                        host.request(&mut requests, "ime", json!({"active":false}));
                    }
                    UiAction::OpenSaves => { host.ui.saves.mode=NativeSaveMode::Load; host.open_saves(&mut requests); },
                    UiAction::Save => host.save_selected(&mut requests),
                    UiAction::Load => host.load_selected(&mut requests),
                    UiAction::SelectSave(slot) => {
                        if slot < 8 && !host.ui.saves.busy && !host.ui.saves.confirm {
                            host.ui.saves.selected = slot;
                        }
                    }
                    UiAction::ActivateSaveSlot(slot) => {
                        let mode = host.ui.saves.mode;
                        host.activate_slot(&mut requests, slot, mode);
                    }
                    UiAction::Import(slot) => host.transfer_slot(&mut requests, slot, "import"),
                    UiAction::Export(slot) => host.transfer_slot(&mut requests, slot, "export"),
                    UiAction::ConfirmSave => host.commit_slot(&mut requests),
                    UiAction::CancelSave => host.cancel_slot(),
                    UiAction::Options => {
                        host.return_screen = host.ui.screen;
                        host.ui.profile["_optionsPage"] = json!("menu");
                        host.set_screen(Screen::Options);
                    }
                    UiAction::MapOverview => {
                        host.return_screen = host.ui.screen;
                        host.set_screen(Screen::MapOverview);
                    }
                    UiAction::Back => {
                        if host.ui.screen == Screen::Help && host.error.is_none() {
                            host.return_to_previous_screen();
                            actions.0.clear();
                            return;
                        }
                        if host.ui.saves.confirm {
                            host.cancel_slot();
                            actions.0.clear();
                            return;
                        }
                        if host.error.take().is_some() {
                            host.generation = host.generation.wrapping_add(1);
                            bank.failures.clear();
                            bank.requested.clear();
                            host.video_request = None;
                            if host.catalogs.is_null() {
                                host.init_sent = false;
                            }
                        } else {
                            host.return_to_previous_screen();
                        }
                    }
                    UiAction::SetField { field, value } => {
                        if field == "_help" && host.ui.screen == Screen::Help {
                            host.ui.profile["_help"] = value;
                            actions.0.clear();
                            return;
                        }
                        if field == "_optionsPage" && host.ui.profile[&field] != value {
                            host.ui.runtime.volume_thumb_pixel = None;
                        }
                        if field == "_nativePanel" {
                            host.ui.profile["_nativeError"] = Value::Null;
                            if host.snapshot["nativeView"]["kind"] == "equipmentWorkshop"
                                && value["phase"] == "cancelled"
                                && host.ui.profile["_nativePanel"]["phase"] != "cancelled"
                            {
                                host.discard_next_frame = true;
                            }
                            if host.snapshot["nativeView"]["kind"] == "itemShop" && value["selection"] == -1 {
                                host.ui.profile["_nativeHover"] = Value::Null;
                            }
                        }
                        host.ui.profile[&field] = value;
                    }
                    // Row clicks are meaningful only in the question group
                    // captured at this Update's entrance.
                    UiAction::RelationshipAnswerClick { .. } => {}
                    UiAction::SetVolume(level) => host.set_volume(level, None, &mut requests),
                    UiAction::SetVolumeAt { level, pixel } => host.set_volume(level, Some(pixel), &mut requests),
                    UiAction::AdjustAllocation { field, delta } => {
                        let host = &mut *host;
                        presentation::adjust_allocation(&host.snapshot, &mut host.ui, &field, delta);
                    }
                    UiAction::ConfirmAllocation => {
                        let host = &mut *host;
                        if host.loading || host.hidden || host.error.is_some() || presentation::sequence_active(&host.ui) {
                            continue;
                        }
                        if presentation::confirm_allocation(&host.snapshot, &mut host.ui) {
                            let allocations = host.ui.allocations.clone();
                            host.send(json!({"type":"allocateStats","allocations":allocations}));
                        }
                        host.discard_next_frame = true;
                        actions.0.clear();
                        return;
                    }
                    UiAction::AutoAllocate => {
                        host.ui.allocations = host.snapshot["pending"]["defaults"].clone();
                    }
                    UiAction::EditName => host.begin_name(&mut requests),
                    UiAction::ConfirmName => host.finish_name(true, &mut requests),
                    UiAction::CancelName => host.finish_name(false, &mut requests),
                    UiAction::MainOptions => {
                        host.return_screen=host.ui.screen;
                        host.set_screen(Screen::MainOptions);
                    }
                    UiAction::SetLengthPreset(length) => host.set_length_preset(length, &mut requests),
                    UiAction::SetGraphicsStyle(style) => host.set_graphics_style(style, &mut requests),
                    UiAction::OpenManual => { host.request(&mut requests,"manual",json!({})); }
                    UiAction::OpenHelp => {
                        host.return_screen=host.ui.screen;
                        host.ui.profile["_help"]=json!({"category":0,"picturePage":0,"selection":0,"textPage":0});
                        host.set_screen(Screen::Help);
                    }
                    UiAction::OpenMission => {
                        let snapshot=host.snapshot.clone();
                        if host.native_save_ready() { presentation::start_mission_letter(&mut host.ui,&snapshot,true); }
                        else { host.ui.runtime.mission_open_release = false; }
                    }
                    UiAction::RequestExit { application } => {
                        host.open_exit_confirmation(application);
                    }
                    UiAction::ConfirmExit => {
                        let application=host.ui.profile["_exitApplication"]==true;
                        host.ui.runtime.motion=None;host.ui.runtime.sequence=None;host.storage_request=None;
                        host.ui.runtime.spirit_audio=None;
                        host.migration=None;
                        if application {
                            host.set_screen(Screen::Exited);
                            host.request(&mut requests,"exit",json!({}));
                            exit.write(AppExit::Success);
                        } else { host.set_screen(Screen::Menu); }
                    }
                    UiAction::CancelExit => {
                        let screen=serde_json::from_value(host.ui.profile["_exitReturn"].clone()).unwrap_or(Screen::Menu);
                        host.set_screen(screen);
                    }
                    UiAction::RestoreLegacy => host.restore_legacy_slot(&mut requests,false),
                    UiAction::RestoreLegacyAutosave => host.restore_legacy_slot(&mut requests,true),
                    UiAction::AdvancePresentation => {
                        if presentation::reward_confirmation_active(&host.ui) {
                            presentation::advance_sequence(&mut host.ui);
                            actions.0.clear();
                            return;
                        }
                        if presentation::new_game_guide_active(&host.ui) {
                            host.ui.runtime.new_game_guide_input.requested = true;
                            continue;
                        }
                        if presentation::mission_input_phase(&host.ui) == Some("mission-paper") {
                            host.ui.runtime.mission_input.requested = true;
                            continue;
                        }
                        let movie = host
                            .ui
                            .runtime
                            .sequence
                            .as_ref()
                            .and_then(|q| q.cues.front())
                            .is_some_and(|cue| {
                                ["opening", "prologue"].contains(&cue.kind.as_str())
                            });
                        presentation::advance_sequence(&mut host.ui);
                        if movie {
                            // Escape also leaves an uncached/offline movie. Its
                            // obsolete network completions cannot block the map.
                            host.generation = host.generation.wrapping_add(1);
                            host.error = None;
                            bank.failures.clear();
                            bank.requested.clear();
                            host.video_request = None;
                        }
                    }
                }
                if host.ui.screen != from
                    && (matches!(from, Screen::Menu | Screen::Profile | Screen::MainOptions | Screen::ExitConfirm
                        | Screen::Options | Screen::MapOverview | Screen::Saves)
                        || from == Screen::Game && matches!(host.ui.screen, Screen::Options | Screen::MapOverview))
                    || from == Screen::Saves && save_confirmation != host.ui.saves.confirm
                {
                    // The remaining inputs were resolved against the departing controls.
                    actions.0.clear();
                    return;
                }
            }
        }
    }
    if host.snapshot["nativeView"]["kind"] == "equipmentWorkshop" {
        // A confirmation in this poll can settle the transaction before the
        // requested exit. Resolve both before drawing the next screen.
        host.finish_native_panel_exit();
    }
    if let Some((page, index)) = status_track
        && status_page(&host.snapshot) == Some(page)
        && host.snapshot["pending"]["state"]["scroll"].as_u64() != Some(index)
    {
        host.send(json!({"type":"statusAction","action":"scroll","index":index}));
    }
}

pub fn advance_game(
    time: Res<Time<bevy::time::Real>>,
    mut host: ResMut<GameHost>,
    mut inputs: Option<ResMut<crate::input::ActiveInputs>>,
    #[cfg(feature = "web-client")]
    mouse: Option<Res<ButtonInput<MouseButton>>>,
) {
    // GetTickCount quantizes a global time endpoint. Quantizing every delta
    // separately loses a fraction on every frame (60 * 16.666ms != 960ms).
    // Record endpoints even while paused so resuming cannot catch up.
    let now_ms = time.elapsed().as_millis();
    let previous_ms = host
        .last_real_ms
        .replace(now_ms)
        .unwrap_or_else(|| time.elapsed().saturating_sub(time.delta()).as_millis());
    let elapsed = if host.test_clock {
        host.manual_frame.take().unwrap_or(0)
    } else {
        now_ms.saturating_sub(previous_ms).min(u32::MAX as u128) as u32
    };
    let discard = std::mem::take(&mut host.discard_next_frame);
    if host.error.is_some() {
        host.save_completion = None;
    }
    let mut resume_save_scene = false;
    if let Some(completion) = host.save_completion {
        host.frame_ms = 0;
        host.ui.time_ms += u64::from(elapsed);
        if let SaveCompletion::Holding(remaining) = completion {
            if elapsed < remaining {
                host.save_completion = Some(SaveCompletion::Holding(remaining - elapsed));
                return;
            } else {
                host.notice.clear();
                host.return_to_previous_screen();
                resume_save_scene = true;
            }
        } else {
            // 00403AC0 updates the Back animations once using the elapsed uptime.
            host.ui.runtime.options_elapsed += u64::from(elapsed);
            if completion != SaveCompletion::AwaitingFrame || host.loading || host.hidden {
                return;
            }
            resume_save_scene = true;
        }
    }
    let frozen = discard || host.hidden || host.loading || host.error.is_some() || host.ui.screen == Screen::Exited
        || host.die_choice_pending() || host.native_load_front.is_some();
    host.frame_ms = if frozen || resume_save_scene { 0 } else { elapsed };
    let advancing = !frozen && (!host.test_clock || host.frame_ms != 0 || resume_save_scene);
    let rank_submitted = !frozen && std::mem::take(&mut host.ui.runtime.competition_rank_submitted)
        && host.ui.screen == Screen::Game && host.snapshot["pending"]["kind"] == "competition"
        && host.snapshot["pending"]["state"]["phase"] == "rankPrize";
    if rank_submitted {
        // The preceding update published the old balance with the last rank
        // surface. Credit the prize before the cleared front or money draw.
        host.send(json!({"type":"competitionTick","elapsedMs":0}));
    }
    let preview_entered = !frozen && std::mem::take(&mut host.ui.runtime.status_preview_entry_poll);
    if !frozen && host.status_preview_active() && !preview_entered {
        let status = &host.snapshot["pending"]["state"];
        let raining = !status["transition"].is_null();
        let ready = !raining && status["openingMosaic"].is_null();
        let starting_rain = raining && status["clockMs"] == 0 && host.frame_ms > 0;
        if ready && host.poll_status_preview() {
            host.send(json!({"type":"statusAction","action":"close"}));
        } else if starting_rain {
            // 0043B2DB polls once before Sleep, then the loop keeps that decision
            // while new device records wait for the next iteration.
            host.house_opening_exit = host.poll_status_preview();
        }
    }
    // A real visible frame still performs the original frame-based work when
    // the millisecond endpoint has not changed. Test clock 0 explicitly freezes.
    if !advancing {
        if !frozen {
            // Screen changes still select their animation clock at the same timestamp.
            presentation::update_options_back(&mut host.ui, 0);
        }
        return;
    }
    host.ui.time_ms += u64::from(host.frame_ms);
    host.ui.scene_ms += u64::from(host.frame_ms);
    if !rank_submitted && host.ui.screen == Screen::Game
        && !preview_entered
        && host.ui.runtime.motion.is_none()
        && !presentation::sequence_active(&host.ui)
    {
        let content = SceneContent {
            manifest: &host.catalogs["manifest"],
            maps: &host.catalogs["maps"],
            rules: &host.catalogs["rules"],
        };
        if let Some(mut tick) = presentation::compose(&content, &host.snapshot, &host.ui).tick {
            #[cfg(feature = "web-client")]
            let right_held = mouse.as_ref().is_some_and(|buttons| buttons.pressed(MouseButton::Right));
            #[cfg(not(feature = "web-client"))]
            let right_held = false;
            // 00453B6E reads the device only during the changing part of a
            // nonzero bonus. Input from the warmup or the previous battle
            // panel can still be waiting for this poll.
            if let Some((bonus, action_type)) = crate::input::buffered_reward(&host.snapshot)
                && bonus["valuePhase"] == 2
                && bonus["remainingDelta"].as_i64().is_some_and(|delta| delta != 0)
                && let Some(inputs) = inputs.as_mut()
                && inputs.take_reward_skip(host.audio_epoch, right_held)
            {
                host.send(json!({"type":action_type,"action":"finishRewardAnimation"}));
            }
            tick["elapsedMs"] = json!(host.frame_ms);
            if tick["type"] == "battleTick" && let Some(pointer) = host.battle_pointer.take() {
                tick["pointer"] = json!(pointer);
            }
            if tick["type"] == "minigameTick" && let Some(buttons) = host.fire_buttons.take() {
                tick["fireButtons"] = json!(buttons);
            }
            host.send(tick);
        }
    }
    if !host.catalogs.is_null() {
        let host = &mut *host;
        let elapsed = host.frame_ms;
        let content = SceneContent {
            manifest: &host.catalogs["manifest"],
            maps: &host.catalogs["maps"],
            rules: &host.catalogs["rules"],
        };
        presentation::update_presentation(&content, &host.snapshot, &mut host.ui, elapsed);
    }
}

pub fn prepare_scene(
    mut host: ResMut<GameHost>,
    mut current: ResMut<CurrentScene>,
    mut bank: ResMut<ImageBank>,
    mut requests: ResMut<PlatformRequests>,
    mut actions: ResMut<Actions>,
) {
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
        && host.ui.runtime.sequence.as_ref().and_then(|sequence| sequence.cues.front())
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
            let hover = crate::input::hit(&frame, host.ui.pointer, crate::input::HitMode::MouseHover)
                .map(|control| control.id);
            if host.ui.hover != hover {
                host.ui.hover = hover;
                frame = presentation::compose(&content, &host.snapshot, &host.ui);
            }
        }
        frame.hold_while_loading = true;
    }
    if host.reincarnation_active() && let Some(poll) = &host.reincarnation_poll {
        if let Some(button_frames) = poll.button_frames {
            for sprite in &mut frame.sprites {
                if let Some(index) = REINCARNATION_BUTTONS.iter().position(|id| *id == sprite.id) {
                    sprite.frame = button_frames[index];
                }
            }
        }
    }
    if host.save_completion.is_some() || host.native_load_front.is_some() {
        frame.controls.iter_mut().for_each(|control| control.enabled = false);
    }
    if host.native_load_front == Some(NativeLoadFront::AwaitingMap) {
        presentation::defer_map_entry_light(&mut frame);
    }
    host.ui.runtime.n1_choice_arrow_row = None;
    if let Some(pending) = &host.pending_die_choice {
        for sprite in &mut frame.sprites {
            if let Some(index) = sprite.id.strip_prefix("dice-").and_then(|index| index.parse::<i32>().ok()) {
                let left = 120 + index * 51;
                if (0..8).contains(&index) && (left..=left + 51).contains(&pending.point.0)
                    && (407..=470).contains(&pending.point.1)
                {
                    sprite.frame = 2;
                }
            }
        }
        frame.controls.iter_mut().for_each(|control| control.enabled = false);
        frame.tick = None;
    }

    let mut resources = HashSet::new();
    resources.extend(frame.required_resources.iter().map(|id| content.resolve(id)));
    for sp in &frame.sprites {
        let meta = content.media(&sp.resource_id);
        let width = sp.width.unwrap_or(meta["width"].as_u64().unwrap_or(640) as u32);
        let height = sp.height.unwrap_or(meta["height"].as_u64().unwrap_or(480) as u32);
        if sp.x < 640 && sp.y < 480 && sp.x + width as i32 > 0 && sp.y + height as i32 > 0 {
            resources.insert(content.resolve(&sp.resource_id));
        }
        if let Some(p) = &sp.palette {
            resources.insert(content.resolve(p));
        }
        resources.extend(sp.palette_sections.iter().map(|(id, _, _)| content.resolve(id)));
        if let Some(palette) = &sp.bitmap_palette {
            resources.insert(content.resolve(&palette.base));
            resources.extend(palette.sections.iter().map(|(id, _, _)| content.resolve(id)));
            resources.extend(palette.overrides.iter().map(|over| content.resolve(&over.resource_id)));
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
    resources.extend(frame.sounds.iter().map(|sound| content.resolve(&sound.resource_id)));
    if !frame.texts.is_empty() || host.error.is_some() {
        resources.insert("install/font/ascfont.16".into());
        resources.insert("install/font/stdfont.16".into());
        if bank.glyphs.is_some() {
            resources.insert(crate::font::UI_FONT_RESOURCE.into());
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
            host.request(&mut requests, "videoClose", Value::Null);
        }
        host.video_resource = next_video;
        host.video_request = None;
        bank.video = None;
        bank.revision = bank.revision.wrapping_add(1);
    }
    let mut missing = false;
    for id in &resources {
        if !bank.has(id) {
            missing = true;
            if !bank.requested.contains(id) && !bank.failures.contains_key(id) {
                bank.requested.insert(id.clone());
                let generation = host.generation;
                host.request(
                    &mut requests,
                    "asset",
                    json!({"resourceId":id,"generation":generation}),
                );
            }
        }
    }
    if let Some((_, error)) = bank.failures.iter().next() {
        host.error = Some(error.clone());
    }
    if let Some(video) = &frame.video {
        let desired = video.time_ms * u64::from(video.fps.max(1)) / 1000;
        let decoded = bank.video.as_ref().filter(|(id, _, _)| *id == video.resource_id);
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
                if *ids != host.last_prefetch {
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
                if let Some(count) = bank.frame_count(resource_id) {
                    if !host.hidden
                        && !missing
                        && host.error.is_none()
                        && *elapsed_ms > u64::from(count) * u64::from(bank.delay(resource_id))
                    {
                        actions.0.push_back(action.clone());
                    }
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
    if !missing && !host.hidden && host.error.is_none()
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
        let pressed = pointer.held.then(|| hit(&frame, pointer.point, HitMode::MousePress)).flatten();
        host.ui.pressed = pressed.as_ref().map(|control| control.id.clone());
        if let Some(SceneControl { action: Action::Ui(UiAction::SetVolumeAt { level, pixel }), .. }) = pressed {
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
                Action::Ui(UiAction::NewProfile | UiAction::Load | UiAction::MainOptions
                    | UiAction::RequestExit { .. } | UiAction::StartGame | UiAction::MainMenu | UiAction::Back) => {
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
    if !missing && !host.hidden && host.error.is_none()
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
        if host.quiz_welcome_mouse_release && host.snapshot["pending"]["state"]["phase"] == "quizIntro"
            && let Some(Action::Game(command)) = frame.controls.iter()
                .find(|control| control.id == "competition-continue" && control.enabled)
                .map(|control| control.action.clone())
        {
            // 0044B624 polls before the first welcome draw. Use the ready frame
            // as the final welcome submission when that poll starts the quiz.
            host.quiz_welcome_mouse_release = false;
            host.send(command);
            if host.snapshot["pending"]["state"]["phase"] == "quizQuestion" {
                presentation::finish_terminal_frame(&mut frame, Some(presentation::QUIZ_SUBMISSION));
            }
        }
    }
    if !missing && !host.hidden && host.error.is_none() && host.snapshot["nativeView"]["kind"] == "housing" {
        let content = SceneContent {
            manifest: &host.catalogs["manifest"],
            maps: &host.catalogs["maps"],
            rules: &host.catalogs["rules"],
        };
        presentation::poll_housing_preview(&mut frame, &content, &host.snapshot, &mut host.ui);
    }
    if !missing && !host.hidden && host.error.is_none() && host.snapshot["pending"]["kind"] == "inventory" {
        if frame.sprites.iter().any(|sprite| sprite.id == "inventory-background")
            && let Some(session) = host.session.as_mut()
            && session.poll_inventory_animations()
        {
            host.snapshot = serde_json::to_value(session.snapshot()).expect("Typed snapshot serializes");
            let inventory_content = SceneContent {
                manifest: &host.catalogs["manifest"],
                maps: &host.catalogs["maps"],
                rules: &host.catalogs["rules"],
            };
            presentation::refresh_inventory_animations(&mut frame, &inventory_content, &host.snapshot);
        }
    }
    if missing {
        frame.description = "正在读取原版资源…".into();
    }
    if !host.notice.is_empty() && host.save_completion.is_none()
        && (host.migration_warning || matches!(
                host.ui.screen,
                Screen::Profile | Screen::Saves
            ))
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
    current.0 = frame;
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
    matches!(control.id.as_str(), "menu-0" | "menu-1" | "menu-2" | "roll"
        | "hud-0" | "hud-1" | "hud-2" | "hud-3" | "hud-help" | "hud-mission"
        | "event-continue" | "competition-continue" | "new-game-guide-continue"
        | "mission-continue" | "native-presentation-continue" | "profile-name"
        | "profile-confirm" | "profile-cancel" | "options-back")
}

#[derive(serde::Serialize)]
struct SceneDiagnostics {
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
    fn loading(host: &GameHost) -> bool {
        host.loading || host.native_load_front.is_some() && host.error.is_none()
    }

    fn matches(&self, host: &GameHost, frame: &SceneFrame) -> bool {
        self.screen == host.ui.screen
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
            .map(|c| json!({"id":c.id,"label":c.label,"bounds":c.bounds,"enabled":c.enabled,
                "browser_control":c.id == "menu-0"}))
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
