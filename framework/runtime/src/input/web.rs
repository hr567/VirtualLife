use super::*;
use crate::runtime::{Actions, CurrentScene, DialogPointerSample, GameHost};
use bevy::{
    input::{
        ButtonState, InputSystems,
        keyboard::{KeyboardFocusLost, KeyboardInput},
        mouse::{MouseButtonInput, MouseWheel},
        touch::{TouchInput, TouchPhase},
    },
    prelude::*,
    window::{CursorOptions, PrimaryWindow, WindowEvent, WindowFocused},
};

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct GameInputSystems;
pub struct InputPlugin;
impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActiveInputs>()
            .init_resource::<CanvasViewport>()
            .add_message::<WindowEvent>()
            .add_systems(
                PreUpdate,
                (
                    lifecycle,
                    keyboard_input,
                    pointer_input,
                    wheel_input,
                    touch_input,
                    long_touch,
                    test_input,
                    flush_held,
                )
                    .chain()
                    .after(InputSystems)
                    .in_set(GameInputSystems)
                    .run_if(crate::runtime::frame_available),
            )
            .add_systems(
                Update,
                post_actions_lifecycle
                    .run_if(crate::runtime::frame_available)
                    .after(crate::runtime::apply_actions)
                    .before(crate::runtime::advance_game),
            )
            .add_systems(PostUpdate, synchronize_cursor);
    }
}
fn s<'a>(v: &'a Value, path: &str) -> &'a str {
    v.pointer(path).and_then(Value::as_str).unwrap_or("")
}
fn n(v: &Value, path: &str) -> i32 {
    v.pointer(path).and_then(Value::as_i64).unwrap_or(0) as i32
}
fn game(host: &GameHost) -> &str {
    s(&host.snapshot, "/pending/game")
}
fn spirit_lottery_active(host: &GameHost) -> bool {
    host.ui.screen == Screen::Game
        && game(host) == "spiritSlots"
        && host.error.is_none()
        && !crate::presentation::sequence_active(&host.ui)
}
fn fire_polls_input(host: &GameHost) -> bool {
    host.ui.screen == Screen::Game
        && game(host) == "fire"
        && host.snapshot["pending"]["state"]["phase"] == "playing"
        && host.error.is_none()
        && !crate::presentation::sequence_active(&host.ui)
}
fn scope(host: &GameHost) -> String {
    format!(
        "{:?}:{}:{}:{}:page={}:options={}:error={}:cue={:?}",
        host.ui.screen,
        s(&host.snapshot, "/pending/kind"),
        game(host),
        s(&host.snapshot, "/pending/state/phase"),
        s(&host.snapshot, "/pending/state/page"),
        s(&host.ui.profile, "/_optionsPage"),
        host.error.is_some(),
        host.ui
            .runtime
            .sequence
            .as_ref()
            .and_then(|q| q.cues.front())
            .map(|cue| cue.serial)
    )
}
fn editing(host: &GameHost) -> bool {
    host.ui.profile["_imeActive"].as_bool().unwrap_or(false)
}
fn startup_movie(host: &GameHost) -> bool {
    host.ui
        .runtime
        .sequence
        .as_ref()
        .and_then(|queue| queue.cues.front())
        .is_some_and(|cue| cue.kind == "opening")
}
fn final_opening_movie(host: &GameHost, scene: &SceneFrame) -> bool {
    host.ui.screen == Screen::Game
        && game(host) == "final"
        && s(&host.snapshot, "/pending/state/phase") == "opening"
        && scene.video.is_some()
}
fn end_image_active(host: &GameHost) -> bool {
    host.ui.screen == Screen::Game
        && host.error.is_none()
        && s(&host.snapshot, "/pending/kind") == "ending"
        && s(&host.snapshot, "/pending/state/phase") == "endImage"
}
fn active_quiz_phase(host: &GameHost) -> Option<&str> {
    let phase = s(&host.snapshot, "/pending/state/phase");
    (host.ui.screen == Screen::Game
        && host.error.is_none()
        && host.snapshot["pending"]["kind"] == "competition"
        && matches!(phase, "quizIntro" | "quizQuestion" | "quizResult"))
    .then_some(phase)
}
fn blocked(host: &GameHost, _inputs: &ActiveInputs) -> bool {
    // IME owns keyboard text, while canvas buttons remain clickable. A load
    // error replaces the busy overlay with controls that must accept retry.
    host.hidden
        || host.die_choice_pending()
        || host.mission_map_poll_pending()
        || host.save_completion.is_some()
        || host.error.is_none()
            && (host.loading
                || host.native_load_front.is_some()
                || crate::presentation::motion_active(&host.ui))
}

fn held_game(host: &GameHost) -> bool {
    host.ui.screen == Screen::Game
        && !crate::presentation::sequence_active(&host.ui)
        && ["fist", "firebee"].contains(&game(host))
        && s(&host.snapshot, "/pending/state/phase") == "playing"
}
fn release_domain(host: &mut GameHost, focus_lost: bool) {
    if focus_lost && game(host) == "fire" && s(&host.snapshot, "/pending/state/phase") == "playing"
    {
        let rest = n(&host.snapshot, "/pending/state/bodyRest");
        if rest == 1 || rest == 2 {
            host.send(json!({"type":"minigameAction","action":if rest==1{"releaseLeft"}else{"releaseRight"}}));
        }
    }
    if ["fist", "firebee"].contains(&game(host)) {
        let state = &host.snapshot["pending"]["state"];
        if ["left", "right", "fire"]
            .iter()
            .any(|field| state[*field].as_bool().unwrap_or(false))
        {
            host.send(Held::default().packet());
        }
    }
}
fn release_capture_edges(host: &mut GameHost, inputs: &ActiveInputs) {
    let kind = s(&host.snapshot, "/pending/kind").to_owned();
    let current_game = game(host).to_owned();
    for capture in inputs.captures.values() {
        if let Some(Action::Game(value)) = &capture.control.on_release {
            let same = kind == "ending" && value["type"] == "endingAction"
                || current_game == "fire" && value["type"] == "minigameAction";
            if same {
                host.send(value.clone());
            }
        }
    }
}
fn reconcile(host: &mut GameHost, inputs: &mut ActiveInputs) {
    let next = scope(host);
    let changed = inputs.scope != next;
    let reset_poll = changed || host.hidden || !inputs.focused;
    if host.ui.screen != Screen::Game
        || host.hidden
        || !inputs.focused
        || host.error.is_some()
        || buffered_reward(&host.snapshot).is_none()
    {
        inputs.reward_key = None;
    }
    if !inputs.focused || !host.n1_dialogue_first_poll_pending() {
        host.n1_dialogue_input = Default::default();
    }
    if reset_poll {
        host.shell_load_pointer = None;
        host.ui.runtime.new_game_guide_input = Default::default();
        inputs.exit_key = None;
        inputs.exit_mouse_release = None;
        inputs.ending_key = None;
        host.status_preview_input = Default::default();
        inputs.ending_speed_during_load = false;
        inputs.reincarnation_mouse_release = None;
        host.quiz_welcome_mouse_release = false;
        host.reincarnation_poll = None;
    }
    if changed || blocked(host, inputs) {
        release_capture_edges(host, inputs);
        // Loading can pause a fire iteration while the mouse is still held.
        let focus_lost = host.hidden || !inputs.focused;
        release_domain(host, focus_lost);
        inputs.clear();
        // Exit confirmation polls before its first complete draw. Keep the
        // sampled button art while its graphics are still being loaded.
        if reset_poll || host.ui.screen != Screen::ExitConfirm || !host.loading {
            host.ui.pressed = None;
            host.ui.hover = None;
        }
        host.ui.runtime.allocation_held = None;
    }
    inputs.scope = next;
    host.ui.runtime.hammer_strike_held = inputs.hammer_strike_held();
    if !inputs.focused || host.hidden || !crate::presentation::motion_active(&host.ui) {
        host.ui.runtime.motion_hud = Default::default();
    }
}
fn lifecycle(
    viewport: Res<CanvasViewport>,
    mut previous: Local<Option<((f32, f32), [f32; 4])>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut focus: MessageReader<WindowFocused>,
    mut lost: MessageReader<KeyboardFocusLost>,
    mut host: ResMut<GameHost>,
    mut inputs: ResMut<ActiveInputs>,
) {
    if let Some(size) = viewport.size {
        let state = (size, viewport.insets);
        if previous.replace(state).is_some_and(|old| old != state) {
            release_capture_edges(&mut host, &inputs);
            release_domain(&mut host, false);
            inputs.clear();
            host.ui.hover = None;
            host.ui.pressed = None;
        }
    }
    let was_focused = inputs.focused;
    for event in focus.read() {
        inputs.focused = event.focused;
    }
    let lost_event = lost.read().count() > 0;
    if let Ok(window) = windows.single() {
        inputs.focused = window.focused;
    }
    if lost_event || was_focused && !inputs.focused {
        host.cancel_die_choice();
        release_capture_edges(&mut host, &inputs);
        release_domain(&mut host, true);
        inputs.clear();
        host.shell_load_pointer = None;
        host.ui.runtime.new_game_guide_input = Default::default();
        host.n1_dialogue_input = Default::default();
        inputs.exit_key = None;
        inputs.exit_mouse_release = None;
        if host.ui.screen == Screen::ExitConfirm {
            host.ui.pressed = None;
            host.ui.hover = None;
        }
        inputs.ending_key = None;
        inputs.reward_key = None;
        host.status_preview_input = Default::default();
        inputs.ending_speed_during_load = false;
        inputs.reincarnation_mouse_release = None;
        host.quiz_welcome_mouse_release = false;
        host.reincarnation_poll = None;
    }
    reconcile(&mut host, &mut inputs);
}
fn post_actions_lifecycle(mut host: ResMut<GameHost>, mut inputs: ResMut<ActiveInputs>) {
    reconcile(&mut host, &mut inputs);
}
fn map_active(host: &GameHost) -> bool {
    host.ui.screen == Screen::Game
        && host.snapshot["pending"].is_null()
        && !crate::presentation::motion_active(&host.ui)
        && !crate::presentation::sequence_active(&host.ui)
        && !host.hidden
        && !host.loading
        && host.error.is_none()
}
fn n1_event_active(host: &GameHost) -> bool {
    host.ui.screen == Screen::Game
        && host.error.is_none()
        && !crate::presentation::sequence_active(&host.ui)
}
fn emit(actions: &mut Actions, action: Action) {
    actions.0.push_back(action);
}
fn key_event(
    key: &str,
    down: bool,
    repeat: bool,
    scene: &SceneFrame,
    host: &mut GameHost,
    inputs: &mut ActiveInputs,
    actions: &mut Actions,
) {
    let names = key_names(key);
    let source = Source::Key(names[0].clone());
    if !down {
        if !host.hidden
            && names.iter().any(|key| key == "Escape")
            && host
                .ui
                .runtime
                .sequence
                .as_ref()
                .and_then(|q| q.cues.front())
                .is_some_and(|cue| cue.kind == "prologue")
        {
            emit(actions, Action::Ui(UiAction::AdvancePresentation));
            return;
        }
        if let Some(capture) = inputs.captures.remove(&source) {
            if capture.held.is_none() {
                if let Some(action) = capture.control.on_release {
                    emit(actions, action);
                }
            }
        }
        if !host.hidden && !editing(host) {
            if let Some(control) = key_control(scene, &names, true) {
                emit(actions, control.action);
            }
        }
        return;
    }
    if down && !repeat && host.ui.profile["_nameDialog"].as_bool().unwrap_or(false) {
        if names[0] == "Enter" {
            emit(actions, Action::Ui(UiAction::ConfirmName));
        }
        if names[0] == "Escape" {
            emit(actions, Action::Ui(UiAction::CancelName));
        }
        return;
    }
    if host.hidden || editing(host) || !inputs.focused {
        return;
    }
    if !repeat && let Some(action) = host.battle_transition_shortcut(&names[0]) {
        emit(
            actions,
            Action::Game(json!({"type":"battleAction","action":action})),
        );
        return;
    }
    if blocked(host, inputs) {
        return;
    }
    if map_active(host) {
        if !repeat {
            if names[0] == "KeyF" {
                let value = !host.ui.profile["_showFps"].as_bool().unwrap_or(false);
                host.ui.profile["_showFps"] = json!(value);
            }
            if let Some(letter) = names[0].strip_prefix("Key").filter(|v| v.len() == 1) {
                let codes = [
                    "workstar",
                    "dollarok",
                    "longlife",
                    "hpisok",
                    "myexp",
                    "ethicok",
                    "addint",
                    "mycharm",
                    "strengthhigh",
                    "ilovework",
                ];
                let mut buffer = s(&host.ui.profile, "/_secretBuffer").to_owned();
                buffer.push_str(&letter.to_lowercase());
                if codes.contains(&buffer.as_str()) {
                    emit(actions, Action::Game(json!({"type":"cheat","code":buffer})));
                    buffer.clear();
                } else if !codes.iter().any(|code| code.starts_with(&buffer)) {
                    buffer.clear();
                }
                host.ui.profile["_secretBuffer"] = json!(buffer);
            }
        }
    }
    if repeat {
        return;
    }
    if let Some(control) = key_control(scene, &names, false) {
        let strike = if game(host) == "hammer" {
            hammer_key_point(&control.action)
        } else {
            None
        };
        if strike.is_some() && inputs.hammer_strike_held() {
            return;
        }
        if inputs.begin(source, control.clone(), game(host)) {
            if let Some(point) = strike {
                host.ui.pointer = point;
            }
            host.mark_ui_click(&control);
            if held_field(&control, game(host)).is_none() {
                emit(actions, control.on_press.unwrap_or(control.action));
            }
        }
    }
}
fn workshop_polls_key(host: &GameHost) -> bool {
    host.ui.screen == Screen::Game && host.snapshot["nativeView"]["kind"] == "equipmentWorkshop"
}

fn stat_shop_active(host: &GameHost) -> bool {
    host.ui.screen == Screen::Game && host.snapshot["nativeView"]["kind"] == "statShop"
}

fn inventory_confirmation_active(host: &GameHost) -> bool {
    host.ui.screen == Screen::Game
        && host.snapshot["pending"]["kind"] == "inventory"
        && host.snapshot["pending"]["state"]["confirmDrop"] == true
}

fn confirm_key(key: &str) -> bool {
    matches!(key, "KeyY" | "Y" | "y" | "Enter")
}

mod keyboard;
use keyboard::keyboard_input;
fn take_test_keys(host: &mut GameHost) -> Vec<KeySample> {
    let value = host.ui.profile["_testKey"].take();
    let values = if let Value::Array(values) = value {
        values
    } else {
        vec![value]
    };
    values
        .into_iter()
        .filter_map(|value| {
            Some(KeySample {
                key: value["key"].as_str()?.to_owned(),
                down: value["down"].as_bool().unwrap_or(true),
                repeat: value["repeat"].as_bool().unwrap_or(false),
            })
        })
        .collect()
}
fn test_input(
    scene: Res<CurrentScene>,
    mut host: ResMut<GameHost>,
    mut inputs: ResMut<ActiveInputs>,
    mut actions: ResMut<Actions>,
) {
    for sample in take_test_keys(&mut host) {
        key_event(
            &sample.key,
            sample.down,
            sample.repeat,
            &scene.0,
            &mut host,
            &mut inputs,
            &mut actions,
        );
    }
}
fn hover(
    host: &mut GameHost,
    inputs: &mut ActiveInputs,
    target: Option<&SceneControl>,
    actions: &mut Actions,
) {
    if inputs.hovered.as_ref().map(|control| &control.id) != target.map(|control| &control.id) {
        if let Some(previous) = inputs.hovered.take() {
            if let Some(action) = previous.on_leave {
                emit(actions, action);
            }
        }
        if let Some(target) = target {
            if let Some(action) = &target.on_hover {
                emit(actions, action.clone());
            }
            inputs.hovered = Some(target.clone());
        }
    }
    host.ui.hover = target.map(|control| control.id.clone());
}
fn press(
    source: Source,
    point: (i32, i32),
    mouse: bool,
    scene: &SceneFrame,
    host: &mut GameHost,
    inputs: &mut ActiveInputs,
    actions: &mut Actions,
) {
    let mut target = hit(
        scene,
        point,
        if mouse {
            HitMode::MousePress
        } else {
            HitMode::Touch
        },
    );
    if !mouse && target.is_none() {
        // A touch may start in the wider activation region, but cannot
        // activate it until that same contact has completed a second tap.
        target = hit(scene, point, HitMode::DoubleClick);
    }
    if !mouse
        && host
            .ui
            .runtime
            .sequence
            .as_ref()
            .and_then(|q| q.cues.front())
            .is_some_and(|cue| ["opening", "prologue"].contains(&cue.kind.as_str()))
    {
        // Touch has no Escape key; tapping the movie provides the same
        // skip action without changing the original desktop hitboxes.
        target = scene
            .controls
            .iter()
            .find(|c| c.id == "native-presentation-continue")
            .cloned();
        if let Some(control) = target.as_mut() {
            control.on_press = Some(control.action.clone());
        }
    }
    if game(host) == "hammer" && s(&host.snapshot, "/pending/state/phase") == "playing" {
        if inputs.hammer_strike_held() {
            return;
        }
        if let Some(control) = target.as_mut() {
            let action = hammer_action(control, point, mouse);
            host.ui.pointer = hammer_key_point(&action)
                .unwrap_or((point.0.clamp(102, 467), point.1.clamp(59, 339)));
            control.action = action.clone();
            control.on_press = Some(action);
        }
    }
    if let Some(control) = target {
        host.ui.pressed = Some(control.id.clone());
        if inputs.begin(source, control.clone(), game(host)) {
            if held_field(&control, game(host)).is_none() {
                if control.on_press.is_some() {
                    host.mark_ui_click(&control);
                }
                if let Some(action) = control.on_press {
                    // Mouse sliders update through the current held-button sample.
                    if !mouse
                        || !control.native_held
                            && !matches!(action, Action::Ui(UiAction::SetVolumeAt { .. }))
                    {
                        emit(actions, action);
                    }
                }
            }
        }
    }
}
fn activate_double_click(control: SceneControl, host: &mut GameHost, actions: &mut Actions) {
    if let Some(action) = control.on_double_click.clone() {
        host.mark_ui_click(&control);
        emit(actions, action);
    } else if let Action::Ui(UiAction::SelectSave(slot)) = control.action {
        if host.ui.saves.parent_return == Screen::Menu {
            let mut clicked = control.clone();
            clicked.id = "load-selected".into();
            host.mark_ui_click(&clicked);
        }
        emit(actions, Action::Ui(UiAction::ActivateSaveSlot(slot)));
    }
}
fn release(
    source: &Source,
    point: (i32, i32),
    cancelled: bool,
    scene: &SceneFrame,
    host: &mut GameHost,
    inputs: &mut ActiveInputs,
    actions: &mut Actions,
) -> bool {
    let released =
        inputs.release_pointer(source, point, cancelled, scene, game(host), host.ui.time_ms);
    let activated = released.control.is_some();
    if let Some(edge) = released.edge {
        emit(actions, edge);
    }
    if let Some(control) = released.control {
        if matches!(source, Source::Mouse)
            && matches!(
                &control.action,
                Action::Ui(UiAction::RelationshipAnswerClick { .. })
            )
        {
            // 00438E9D checks every row in order, including both ends of
            // each rectangle. A later selection does not erase an answer.
            let mut double_pending = released.double_click;
            for row in &scene.controls {
                if !row.enabled
                    || !matches!(
                        &row.action,
                        Action::Ui(UiAction::RelationshipAnswerClick { .. })
                    )
                {
                    continue;
                }
                if contains(row.bounds, point, HitMode::MouseRelease, true) {
                    emit(actions, row.action.clone());
                }
                if double_pending
                    && row
                        .double_click_bounds
                        .is_some_and(|bounds| contains(bounds, point, HitMode::DoubleClick, true))
                    && let Some(action) = &row.on_double_click
                {
                    emit(actions, action.clone());
                    double_pending = false;
                }
            }
        } else if released.double_click {
            activate_double_click(control, host, actions);
        } else if !matches!(control.action, Action::Ui(UiAction::SetField { .. }))
            || !host.apply_profile_field_release(
                scene,
                point,
                if matches!(source, Source::Mouse) {
                    HitMode::MouseRelease
                } else {
                    HitMode::Touch
                },
            )
        {
            host.mark_ui_click(&control);
            let mouse = matches!(source, Source::Mouse);
            if mouse && matches!(control.action, Action::Ui(UiAction::OpenMission)) {
                host.ui.runtime.mission_open_release = true;
            }
            let mut action = if mouse
                && control.id.starts_with("relationship-offer-")
                && matches!(&control.action, Action::Game(value) if value["action"] == "selectOffer")
            {
                let mut action = control.action;
                if let Action::Game(value) = &mut action {
                    value["action"] = json!("releaseOffer");
                    value["hoverIndex"] = json!(crate::presentation::relationship_offer_at(point));
                }
                action
            } else if mouse
                && control.id == "relationship-continue"
                && host.relationship_notice_kind() == Some(1)
            {
                let mut action = control.action;
                if let Action::Game(value) = &mut action {
                    value["index"] =
                        json!(crate::presentation::relationship_offer_release_at(point));
                }
                action
            } else if mouse
                && control.id.starts_with("native-stat-")
                && host.snapshot["nativeView"]["kind"] == "statShop"
            {
                // Product selection uses the strict hover bounds.
                if contains(control.bounds, point, HitMode::MouseHover, true) {
                    control.action
                } else {
                    Action::Noop
                }
            } else if mouse
                && matches!(
                    control.action,
                    Action::Ui(UiAction::AdjustAllocation { .. })
                )
            {
                // The final step belongs to the preceding held sample.
                let held = host.ui.runtime.allocation_held.as_deref() == Some(control.id.as_str());
                host.ui.runtime.allocation_release = Some(control.id.clone());
                if held { control.action } else { Action::Noop }
            } else if mouse && control.id == "native-equipment-description" {
                crate::presentation::purchase_description_release(
                    &host.snapshot,
                    &host.ui,
                    &host.catalogs["manifest"]["_nativeUi"]["common"],
                    point,
                )
                .unwrap_or(control.action)
            } else {
                control.action
            };
            if mouse
                && let Action::Game(value) = &mut action
                && value["type"] == "relationshipAction"
                && contains(
                    crate::scene::RELATIONSHIP_EXIT_BOUNDS,
                    point,
                    HitMode::MouseRelease,
                    true,
                )
            {
                value["exitButtonReleased"] = json!(true);
            }
            if mouse && host.ui.runtime.mission_input.return_poll && map_active(host) {
                host.ui.runtime.mission_input.released_control = Some(control.id);
            }
            emit(actions, action);
        }
    }
    host.ui.pressed = inputs
        .captures
        .values()
        .next()
        .map(|capture| capture.control.id.clone());
    activated
}
fn move_volume(
    source: &Source,
    point: (i32, i32),
    scene: &SceneFrame,
    host: &GameHost,
    inputs: &ActiveInputs,
    actions: &mut Actions,
) {
    if let Some(action @ Action::Ui(UiAction::SetVolumeAt { level, pixel })) =
        inputs.volume_action(source, point, scene)
    {
        if !matches!(source, Source::Mouse)
            || level != i32::from(host.ui.volume)
            || host.ui.runtime.volume_thumb_pixel != Some(pixel)
        {
            emit(actions, action);
        }
    }
}
fn apply_sampled_key(
    sample: Option<KeySample>,
    scene: &SceneFrame,
    host: &mut GameHost,
    inputs: &mut ActiveInputs,
    actions: &mut Actions,
) {
    if let Some(sample) = sample {
        key_event(
            &sample.key,
            sample.down,
            sample.repeat,
            scene,
            host,
            inputs,
            actions,
        );
    }
}

fn poll_n1_choice(
    host: &mut GameHost,
    inputs: &mut ActiveInputs,
    actions: &mut Actions,
    key: Option<&str>,
    pointer_y: Option<i32>,
    released: bool,
) {
    use crate::presentation::{event_choice_selection, event_choice_value, n1_choice_options};
    let Some(options) = n1_choice_options(&host.snapshot) else {
        return;
    };
    let revision = host.snapshot["revision"].as_u64().unwrap_or(0);
    let previous = std::mem::replace(&mut inputs.n1_mouse_y, pointer_y.map(|y| (revision, y)));
    let movement = previous
        .zip(pointer_y)
        .filter(|((entry, _), _)| *entry == revision)
        .map_or(0, |((_, old_y), y)| y - old_y);
    if movement == 0 && !released && !matches!(key, Some("ArrowUp" | "ArrowDown" | "Enter")) {
        return;
    }
    let count = options.len();
    let (scope, previous) = event_choice_selection(&host.snapshot, &host.ui, count);
    let selection = n1_choice_step(previous, count, key, movement);
    let option = &options[selection];
    let submit = key == Some("Enter") || released;
    if submit && option["disabled"] != true {
        emit(
            actions,
            Action::Game(json!({"type":"chooseOption","index":option["index"]})),
        );
    } else if selection != previous {
        // 0040B84E draws the old arrow before the four directional checks.
        host.ui.runtime.n1_choice_arrow_row = Some(previous);
        host.ui.profile["_eventChoice"] = event_choice_value(&scope, selection);
    }
}

fn last_native_mouse_record<'a>(
    records: impl Iterator<Item = &'a WindowEvent>,
    window: Entity,
    buttons: &[MouseButtonInput],
    button: MouseButton,
) -> Option<bool> {
    // Winit emits a cursor position before button events. Only actual
    // motion should replace the last buffered button or wheel record.
    records
        .filter_map(|event| match event {
            WindowEvent::MouseButtonInput(event) if event.window == window => {
                Some(event.button == button && event.state == ButtonState::Released)
            }
            WindowEvent::CursorMoved(event)
                if event.window == window
                    && event.delta.is_some_and(|delta| delta != Vec2::ZERO) =>
            {
                Some(false)
            }
            WindowEvent::MouseWheel(event) if event.window == window => Some(false),
            _ => None,
        })
        .last()
        .or_else(|| {
            buttons
                .iter()
                .rev()
                .find(|event| event.window == window)
                .map(|event| event.button == button && event.state == ButtonState::Released)
        })
}

fn poll_exit_dialog(
    host: &mut GameHost,
    inputs: &mut ActiveInputs,
    scene: &SceneFrame,
    mouse: Option<DialogPointerSample>,
    mouse_record: Option<bool>,
    key: Option<KeySample>,
    actions: &mut Actions,
) {
    if !inputs.focused || host.hidden || editing(host) {
        return;
    }
    // Keep the final record from each device while the parent frame is held.
    if key.is_some() {
        inputs.exit_key = key;
    }
    if mouse_record.is_some() {
        inputs.exit_mouse_release = mouse_record;
    }
    let keyboard = inputs
        .exit_key
        .as_ref()
        .filter(|key| key.down)
        .and_then(|key| key_control(scene, &key_names(&key.key), false));
    let released = mouse
        .filter(|sample| sample.released)
        .and_then(|sample| hit(scene, sample.point, HitMode::MouseRelease));
    let pressed = released.clone().or_else(|| {
        mouse
            .filter(|sample| sample.held)
            .and_then(|sample| hit(scene, sample.point, HitMode::MousePress))
    });
    if let Some(sample) = mouse {
        host.ui.pointer = sample.point;
        host.ui.runtime.mouse_left_down = sample.held;
        inputs.last_mouse_point = Some(sample.point);
        host.ui.hover = hit(scene, sample.point, HitMode::MouseHover).map(|control| control.id);
        host.ui.pressed = pressed.as_ref().map(|control| control.id.clone());
    }
    let confirms = |control: &&SceneControl| control.action == Action::Ui(UiAction::ConfirmExit);
    let selected = released
        .as_ref()
        .filter(confirms)
        .or_else(|| keyboard.as_ref().filter(confirms))
        .or(released.as_ref())
        .or(keyboard.as_ref());
    if !host.loading {
        inputs.exit_key = None;
        inputs.exit_mouse_release = None;
        if let Some(control) = selected {
            emit(actions, control.action.clone());
        }
    }
}

fn poll_reincarnation(
    host: &mut GameHost,
    inputs: &mut ActiveInputs,
    scene: &SceneFrame,
    point: (i32, i32),
    mouse: Option<bool>,
    touch_captured: bool,
    left_held: bool,
) {
    use crate::{runtime::ReincarnationPoll, scene::REINCARNATION_BUTTONS};
    if host.hidden || !inputs.focused || editing(host) {
        return;
    }
    if !touch_captured {
        host.ui.pointer = point;
        inputs.last_mouse_point = Some(point);
        if mouse.is_some() {
            inputs.reincarnation_mouse_release = mouse;
        }
    }
    let [Some(yes), Some(no)] = REINCARNATION_BUTTONS.map(|id| {
        scene
            .controls
            .iter()
            .find(|control| control.id == id && control.enabled)
    }) else {
        return;
    };
    let bounds = [yes.bounds, no.bounds];
    let inside = |mode| {
        bounds
            .iter()
            .position(|bounds| contains(*bounds, point, mode, true))
    };
    let release = (!touch_captured && inputs.reincarnation_mouse_release == Some(true))
        .then(|| inside(HitMode::MouseRelease))
        .flatten();
    let key = inputs
        .ending_key
        .as_ref()
        .filter(|sample| sample.down)
        .and_then(|sample| match sample.key.as_str() {
            "KeyY" | "Y" | "y" => Some(0),
            "KeyN" | "N" | "n" => Some(1),
            _ => None,
        });
    let button_frames = if touch_captured {
        None
    } else {
        let hover = inside(HitMode::MouseHover);
        let pressed = left_held.then(|| inside(HitMode::MousePress)).flatten();
        Some([0, 1].map(|i| {
            if pressed == Some(i) {
                2
            } else {
                u32::from(hover == Some(i))
            }
        }))
    };
    // 0041C23E..0041C263 gives No the final word for both devices.
    let choice = if release == Some(1) || key == Some(1) {
        Some(1)
    } else {
        release.or(key)
    };
    host.reincarnation_poll = Some(ReincarnationPoll {
        button_frames,
        choice,
    });
    if !host.loading {
        inputs.ending_key = None;
        inputs.reincarnation_mouse_release = None;
    }
}

mod pointer;
use pointer::pointer_input;
fn wheel_input(
    mut events: MessageReader<MouseWheel>,
    scene: Res<CurrentScene>,
    host: Res<GameHost>,
    inputs: Res<ActiveInputs>,
    mut actions: ResMut<Actions>,
) {
    for event in events.read() {
        if blocked(&host, &inputs) || editing(&host) || !inputs.focused {
            continue;
        }
        let key = if event.y > 0.0 {
            "WheelUp"
        } else if event.y < 0.0 {
            "WheelDown"
        } else {
            continue;
        };
        if let Some(control) = key_control(&scene.0, &[key.to_owned()], false) {
            emit(&mut actions, control.action);
        }
    }
}
fn touch_input(
    mut events: MessageReader<TouchInput>,
    windows: Query<&Window, With<PrimaryWindow>>,
    viewport: Res<CanvasViewport>,
    scene: Res<CurrentScene>,
    mut host: ResMut<GameHost>,
    mut inputs: ResMut<ActiveInputs>,
    mut actions: ResMut<Actions>,
) {
    let Ok(window) = windows.single() else { return };
    let (width, height) = viewport.size.unwrap_or((window.width(), window.height()));
    for event in events.read() {
        let position = (event.position.x, event.position.y);
        let point = touch_point(&scene.0, width, height, position);
        // Hit testing can map the whole overview background to (0, 0).
        // Measure a drag in view coordinates before snapping to controls.
        let [x, y] = scene.0.camera.view.position((width, height), position);
        let contact = (x.floor() as i32, y.floor() as i32);
        let source = Source::Touch(event.id);
        if blocked(&host, &inputs) {
            continue;
        }
        host.fire_buttons = None;
        host.ui.pointer = point;
        match event.phase {
            TouchPhase::Started => {
                if host.reincarnation_active()
                    && host
                        .reincarnation_poll
                        .as_ref()
                        .is_some_and(|poll| poll.choice.is_none())
                {
                    host.reincarnation_poll = None;
                }
                if key_control(&scene.0, &["MouseRight".into()], false).is_some() {
                    inputs.start_touch_hold(event.id, contact, host.ui.time_ms);
                }

                let target = hit(&scene.0, point, HitMode::Touch);
                hover(&mut host, &mut inputs, target.as_ref(), &mut actions);
                press(
                    source.clone(),
                    point,
                    false,
                    &scene.0,
                    &mut host,
                    &mut inputs,
                    &mut actions,
                );
                if let Some(action) = inputs.scroll_action(&source, point, &scene.0) {
                    emit(&mut actions, action);
                }
            }
            TouchPhase::Moved => {
                inputs.move_touch_hold(event.id, contact);
                move_volume(&source, point, &scene.0, &host, &inputs, &mut actions);
                if let Some(action) = inputs.scroll_action(&source, point, &scene.0) {
                    emit(&mut actions, action);
                }
            }
            TouchPhase::Ended => {
                if inputs.finish_touch_hold(event.id) {
                    inputs.captures.remove(&source);
                    inputs.last_touch_tap = None;
                    host.ui.pressed = None;
                } else {
                    release(
                        &source,
                        point,
                        false,
                        &scene.0,
                        &mut host,
                        &mut inputs,
                        &mut actions,
                    );
                }
            }
            TouchPhase::Canceled => {
                inputs.finish_touch_hold(event.id);
                release(
                    &source,
                    point,
                    true,
                    &scene.0,
                    &mut host,
                    &mut inputs,
                    &mut actions,
                );
            }
        }
    }
}
fn long_touch(
    scene: Res<CurrentScene>,
    mut host: ResMut<GameHost>,
    mut inputs: ResMut<ActiveInputs>,
    mut actions: ResMut<Actions>,
) {
    if let Some(control) = key_control(&scene.0, &["MouseRight".into()], false) {
        if let Some(id) = inputs.take_long_touch(host.ui.time_ms) {
            inputs.captures.remove(&Source::Touch(id));
            host.ui.pressed = None;
            emit(&mut actions, control.action);
        }
    }
}
fn flush_held(host: Res<GameHost>, mut inputs: ResMut<ActiveInputs>, mut actions: ResMut<Actions>) {
    if !held_game(&host) || blocked(&host, &inputs) || host.error.is_some() {
        return;
    }
    let game = game(&host).to_owned();
    if let Some(packet) = inputs.packet(&game) {
        emit(&mut actions, Action::Game(packet));
    }
}
fn synchronize_cursor(
    host: Res<GameHost>,
    scene: Res<CurrentScene>,
    mut windows: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    let hidden = !host.hidden
        && !host.loading
        && host.error.is_none()
        && scene
            .0
            .requests
            .iter()
            .any(|request| matches!(request, crate::scene::SceneRequest::CursorHidden(true)));
    for mut cursor in &mut windows {
        cursor.visible = !hidden;
    }
}
