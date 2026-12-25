use super::*;

pub fn apply_actions(
    mut host: ResMut<GameHost>,
    mut actions: ResMut<Actions>,
    mut requests: ResMut<PlatformRequests>,
    mut bank: ResMut<AssetStore>,
    mut exit: MessageWriter<AppExit>,
) {
    if host.ui.runtime.stat_shop_growth.is_some() {
        actions.0.clear();
        if !host.hidden
            && !host.loading
            && host.error.is_none()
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
        if host.error.is_some()
            || host.ui.screen != Screen::Game
            || !host.snapshot["pending"].is_null()
            || presentation::sequence_active(&host.ui)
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
    } else if !host.hidden
        && !host.loading
        && let Some(choice) = host
            .reincarnation_poll
            .as_ref()
            .and_then(|poll| poll.choice)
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
        } else if !host.loading
            && host
                .pending_die_choice
                .as_ref()
                .is_some_and(|pending| pending.rendered)
        {
            let pending = host.pending_die_choice.take().unwrap();
            host.begin_roll(
                &mut requests,
                json!({"type":"rollDice","value":pending.value}),
            );
            actions.0.clear();
            return;
        }
    }
    if host.hidden
        && matches!(
            host.ui.screen,
            Screen::Menu
                | Screen::Profile
                | Screen::MainOptions
                | Screen::ExitConfirm
                | Screen::Help
        )
    {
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
        if host.native_load_front.is_some()
            && host.error.is_none()
            && !matches!(&action, Action::Ui(UiAction::Back | UiAction::MainMenu))
        {
            continue;
        }
        if host.die_choice_pending() {
            continue;
        }
        if let Some(question) =
            relationship_question.filter(|_| relationship_question_action(&action))
        {
            apply_relationship_question_group(
                &mut host,
                &mut actions,
                action,
                question,
                &mut relationship_answered,
            );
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
                    if value["type"] == "minigameAction"
                        && value["action"] == "startShuffle"
                        && host.snapshot["pending"]["state"]["phase"] != "memorize"
                    {
                        // The keyboard and a held pointer can start the same shuffle in one update.
                        continue;
                    }
                    if value["type"] == "advanceEvent"
                        && presentation::native_event_dialogue(&host.snapshot)
                    {
                        host.send(value);
                        host.discard_next_frame = true;
                        actions.0.clear();
                        return;
                    }
                    if value["type"] == "advanceEvent"
                        || value["type"] == "competitionAction" && value["action"] == "continue"
                    {
                        if page_confirmed {
                            continue;
                        }
                        page_confirmed = true;
                    }
                    if value["type"] == "relationshipAction"
                        && value["action"] == "close"
                        && host.snapshot["pending"]["kind"] == "relationship"
                    {
                        host.send(value);
                        host.discard_next_frame = true;
                        actions.0.clear();
                        return;
                    }
                    if value["type"] == "inventoryAction"
                        && host.snapshot["pending"]["kind"] == "inventory"
                    {
                        let state = &host.snapshot["pending"]["state"];
                        let confirming = state["confirmDrop"] == true;
                        let leaving = !confirming
                            && (value["action"] == "close"
                                || value["action"] == "tab"
                                    && matches!(
                                        value["tab"].as_str(),
                                        Some("ordinary" | "special" | "equipment")
                                    )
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
                    if value["type"] == "statusAction" && status_navigation(&host.snapshot, &value)
                    {
                        host.send(value);
                        actions.0.clear();
                        return;
                    }
                    if value["type"] == "statusAction"
                        && value["action"] == "scroll"
                        && let Some(page @ (StatusPage::Skills | StatusPage::CareerHistory)) =
                            status_page(&host.snapshot)
                        && let Some(index) = value["index"].as_u64()
                    {
                        // The final held position takes precedence over arrow actions in the same poll.
                        status_track = Some((page, index));
                        continue;
                    }
                    if host.reincarnation_active()
                        && value["type"] == "endingAction"
                        && value["action"] == "choose"
                        && matches!(value["index"].as_u64(), Some(0..=1))
                    {
                        host.reincarnation_poll = None;
                        host.send(value);
                        host.discard_next_frame = true;
                        actions.0.clear();
                        return;
                    } else if value["type"] == "rollDice" {
                        if value["value"].is_null()
                            && host.queued_choice_precedes_random(&actions.0)
                        {
                            continue;
                        }
                        host.begin_roll(&mut requests, value);
                    } else {
                        let tracking_choice = value["type"] == "minigameAction"
                            && value["action"] == "choose"
                            && host.snapshot["pending"]["game"] == "tracking";
                        let stat_shop_choice = value["type"] == "chooseOption"
                            && host.snapshot["nativeView"]["kind"] == "statShop";
                        if stat_shop_choice
                            && let Some(index) =
                                value["index"].as_i64().and_then(|i| i32::try_from(i).ok())
                        {
                            let host = &mut *host;
                            let content = SceneContent {
                                manifest: &host.catalogs["manifest"],
                                maps: &host.catalogs["maps"],
                                rules: &host.catalogs["rules"],
                            };
                            if presentation::begin_stat_shop_growth(
                                &content,
                                &host.snapshot,
                                &mut host.ui,
                                index,
                            ) {
                                // The shop's second device poll precedes the
                                // blocking growth routine.
                                actions.0.clear();
                                return;
                            }
                        }
                        let portrait_release = value["type"] == "relationshipAction"
                            && matches!(
                                value["action"].as_str(),
                                Some("selectOffer" | "releaseOffer")
                            )
                            && host.snapshot["pending"]["state"]["phase"] == "meet";
                        let leaves_controls = value["type"] == "chooseOption"
                            && matches!(
                                host.snapshot["nativeView"]["kind"].as_str(),
                                Some("career" | "statShop" | "itemShop")
                            );
                        host.send(value);
                        if leaves_controls {
                            // These actions can leave the controls that issued them.
                            actions.0.clear();
                            return;
                        }
                        if portrait_release
                            && host.snapshot["pending"]["state"]["selectedPerson"].is_u64()
                        {
                            host.discard_next_frame = true;
                            actions.0.clear();
                            return;
                        }
                        if tracking_choice
                            && host.snapshot["pending"]["state"]["choiceDrawPending"] == true
                        {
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
                        if let Some(point) = release {
                            host.stage_die_choice(value, point);
                        }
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
                        let fps = presentation::MAP_FPS_PROFILE_KEYS
                            .into_iter()
                            .filter_map(|key| {
                                host.ui.profile.get(key).cloned().map(|value| (key, value))
                            })
                            .collect::<Vec<_>>();
                        // 0x420db0 owns the menu WAVs across creator calls.
                        // Keep the initiating click and any unfinished UI cue
                        // while resetting the new character's presentation.
                        let ui_click: Vec<_> = [
                            "_uiClickSerial",
                            "_uiClickControl",
                            "_uiClickScreen",
                            "_uiClickMainLoad",
                            "_uiSoundClickSerial",
                        ]
                        .into_iter()
                        .filter_map(|key| {
                            host.ui.profile.get(key).cloned().map(|value| (key, value))
                        })
                        .collect();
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
                            let length = host.ui.profile["_lengthPreset"].clone();
                            host.ui.profile = defaults;
                            host.ui.profile["_lengthPreset"] = length;
                        } else {
                            host.ui.profile["name"] = json!("丁马克");
                        }
                        for (key, value) in fps {
                            host.ui.profile[key] = value;
                        }
                        for (key, value) in ui_click {
                            host.ui.profile[key] = value;
                        }
                        host.ui.runtime.frame_number = ui_frame;
                        host.ui.runtime.one_shots = ui_sounds;
                        host.ui.runtime.device_audio = device_audio;
                        host.ui.runtime.audio_disabled = audio_disabled;
                    }
                    UiAction::StartGame => {
                        let profile = json!({"name":host.ui.profile["name"],"sex":host.ui.profile["sex"],"birthMonth":host.ui.profile["birthMonth"],"birthDay":host.ui.profile["birthDay"],"bloodType":host.ui.profile["bloodType"]});
                        let seed = host.seed;
                        let length = host.ui.profile["_lengthPreset"].as_u64().unwrap_or(150);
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
                    UiAction::OpenSaves => {
                        host.ui.saves.mode = NativeSaveMode::Load;
                        host.open_saves(&mut requests);
                    }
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
                    UiAction::ExportCurrent => host.export_current(&mut requests),
                    UiAction::RetrySaves => host.retry_saves(&mut requests),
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
                            if host.snapshot["nativeView"]["kind"] == "itemShop"
                                && value["selection"] == -1
                            {
                                host.ui.profile["_nativeHover"] = Value::Null;
                            }
                        }
                        host.ui.profile[&field] = value;
                    }
                    // Row clicks are meaningful only in the question group
                    // captured at this Update's entrance.
                    UiAction::RelationshipAnswerClick { .. } => {}
                    UiAction::SetVolume(level) => host.set_volume(level, None, &mut requests),
                    UiAction::SetVolumeAt { level, pixel } => {
                        host.set_volume(level, Some(pixel), &mut requests)
                    }
                    UiAction::AdjustAllocation { field, delta } => {
                        let host = &mut *host;
                        presentation::adjust_allocation(
                            &host.snapshot,
                            &mut host.ui,
                            &field,
                            delta,
                        );
                    }
                    UiAction::ConfirmAllocation => {
                        let host = &mut *host;
                        if host.loading
                            || host.hidden
                            || host.error.is_some()
                            || presentation::sequence_active(&host.ui)
                        {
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
                        host.return_screen = host.ui.screen;
                        host.set_screen(Screen::MainOptions);
                    }
                    UiAction::SetLengthPreset(length) => {
                        host.set_length_preset(length, &mut requests)
                    }
                    UiAction::SetGraphicsStyle(style) => {
                        host.set_graphics_style(style, &mut requests)
                    }
                    UiAction::OpenManual => {
                        host.request(&mut requests, "manual", json!({}));
                    }
                    UiAction::OpenHelp => {
                        host.return_screen = host.ui.screen;
                        host.ui.profile["_help"] =
                            json!({"category":0,"picturePage":0,"selection":0,"textPage":0});
                        host.set_screen(Screen::Help);
                    }
                    UiAction::OpenMission => {
                        let snapshot = host.snapshot.clone();
                        if host.native_save_ready() {
                            presentation::start_mission_letter(&mut host.ui, &snapshot, true);
                        } else {
                            host.ui.runtime.mission_open_release = false;
                        }
                    }
                    UiAction::RequestExit { application } => {
                        host.open_exit_confirmation(application);
                    }
                    UiAction::ConfirmExit => {
                        let application = host.ui.profile["_exitApplication"] == true;
                        host.ui.runtime.motion = None;
                        host.ui.runtime.sequence = None;
                        host.storage_request = None;
                        host.ui.runtime.spirit_audio = None;
                        host.migration = None;
                        if application {
                            host.request(&mut requests, "exit", json!({}));
                        }
                        // Browsers can decline window.close(). Keep the live menu in that tab.
                        if application && !cfg!(target_arch = "wasm32") {
                            host.set_screen(Screen::Exited);
                            exit.write(AppExit::Success);
                        } else {
                            host.set_screen(Screen::Menu);
                        }
                    }
                    UiAction::CancelExit => {
                        let screen = serde_json::from_value(host.ui.profile["_exitReturn"].clone())
                            .unwrap_or(Screen::Menu);
                        host.set_screen(screen);
                    }
                    UiAction::RestoreLegacy => host.restore_legacy_slot(&mut requests, false),
                    UiAction::RestoreLegacyAutosave => {
                        host.restore_legacy_slot(&mut requests, true)
                    }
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
                    && (matches!(
                        from,
                        Screen::Menu
                            | Screen::Profile
                            | Screen::MainOptions
                            | Screen::ExitConfirm
                            | Screen::Options
                            | Screen::MapOverview
                            | Screen::Saves
                    ) || from == Screen::Game
                        && matches!(host.ui.screen, Screen::Options | Screen::MapOverview))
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
