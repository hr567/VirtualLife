use super::*;

pub(super) fn pointer_input(
    windows: Query<(Entity, &Window), With<PrimaryWindow>>,
    viewport: Res<CanvasViewport>,
    time: Res<Time<bevy::time::Real>>,
    buttons: Res<ButtonInput<MouseButton>>,
    mut events: MessageReader<MouseButtonInput>,
    mut window_events: MessageReader<WindowEvent>,
    scene: Res<CurrentScene>,
    mut host: ResMut<GameHost>,
    mut inputs: ResMut<ActiveInputs>,
    mut actions: ResMut<Actions>,
) {
    // Consume the browser edges for capture cleanup even when the scene
    // grants activation only to the last device record.
    let edges = events.read().copied().collect::<Vec<_>>();
    let pointer_records = window_events.read();
    let mut sample = inputs.sampled_key.take();
    host.fire_buttons = None;
    host.ui.runtime.mouse_left_down = false;
    host.ui.runtime.allocation_release = None;
    let Ok((window_entity, window)) = windows.single() else {
        return;
    };
    let (width, height) = viewport.size.unwrap_or((window.width(), window.height()));
    let window_point = viewport
        .cursor
        .or_else(|| window.cursor_position().map(|p| (p.x, p.y)));
    let point = window_point
        .map(|p| scene_point(&scene.0, width, height, p))
        .unwrap_or((-1, -1));
    let touch_captured = inputs
        .captures
        .keys()
        .any(|source| matches!(source, Source::Touch(_)));
    if spirit_lottery_active(&host) {
        if !touch_captured {
            host.ui.pointer = point;
            inputs.last_mouse_point = Some(point);
        }
        let key_stop = !editing(&host)
            && sample.is_some_and(|key| {
                key.down && matches!(key.key.as_str(), "Enter" | "Space" | "Escape")
            });
        // These are the only two device queries after the spinning flip.
        // A later wheel or mouse motion can cover the left button release.
        let mouse_stop = !key_stop
            && !touch_captured
            && viewport.margin_pointer.is_none()
            && (0..=640).contains(&point.0)
            && (0..=480).contains(&point.1)
            && last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left)
                == Some(true);
        if inputs.focused
            && !blocked(&host, &inputs)
            && (key_stop || mouse_stop)
            && let Some(control) = scene
                .0
                .controls
                .iter()
                .find(|control| control.id == "spirit-stop" && control.enabled)
        {
            emit(&mut actions, control.action.clone());
        }
        return;
    }
    if host.n1_dialogue_first_poll_pending() {
        if inputs.focused && !touch_captured {
            if let Some(released) =
                last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left)
            {
                host.n1_dialogue_input.mouse_release = released
                    && viewport.margin_pointer.is_none()
                    && (0..=640).contains(&point.0)
                    && (0..=480).contains(&point.1);
            }
        } else {
            host.n1_dialogue_input.mouse_release = false;
        }
        return;
    }
    if host.loading
        && host.error.is_none()
        && let Some(background) = match host.ui.screen {
            Screen::Menu => Some("menu-background"),
            Screen::Profile => Some("profile-background"),
            Screen::MainOptions => Some("main-options-background"),
            _ => None,
        }
        && scene.0.sprites.iter().any(|sprite| sprite.id == background)
    {
        if inputs.focused && !host.hidden && !touch_captured {
            let record =
                last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left);
            let released = record.unwrap_or_else(|| {
                host.shell_load_pointer
                    .is_some_and(|sample| sample.released)
            });
            host.ui.pointer = point;
            host.shell_load_pointer = Some(DialogPointerSample {
                point,
                released: released && viewport.margin_pointer.is_none(),
                held: buttons.pressed(MouseButton::Left),
            });
        }
        return;
    }
    if host.ui.screen == Screen::ExitConfirm && host.error.is_none() {
        let record = (!touch_captured)
            .then(|| {
                last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left)
            })
            .flatten();
        let mouse = (!touch_captured).then_some(DialogPointerSample {
            point,
            released: record.or(inputs.exit_mouse_release) == Some(true),
            held: buttons.pressed(MouseButton::Left),
        });
        poll_exit_dialog(
            &mut host,
            &mut inputs,
            &scene.0,
            mouse,
            record,
            sample,
            &mut actions,
        );
        return;
    }
    if host.error.is_none() && crate::presentation::new_game_guide_active(&host.ui) {
        if inputs.focused && !host.hidden && !touch_captured {
            host.ui.pointer = point;
            inputs.last_mouse_point = Some(point);
            if let Some(released) =
                last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left)
            {
                host.ui.runtime.new_game_guide_input.mouse_release = released
                    && viewport.margin_pointer.is_none()
                    && (0..=640).contains(&point.0)
                    && (0..=480).contains(&point.1);
            }
        } else {
            host.ui.runtime.new_game_guide_input.mouse_release = false;
        }
        return;
    }
    if host.error.is_none() && crate::presentation::mission_input_phase(&host.ui).is_some() {
        if inputs.focused && !host.hidden && !touch_captured {
            let input = &mut host.ui.runtime.mission_input;
            input.point = Some(point);
            if let Some(released) =
                last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left)
            {
                input.mouse_release = released
                    && viewport.margin_pointer.is_none()
                    && (0..640).contains(&point.0)
                    && (0..480).contains(&point.1);
            }
        } else {
            host.ui.runtime.mission_input.mouse_release = false;
        }
        return;
    }
    if host.error.is_none() && crate::presentation::polls_return_mouse(&host.ui, &scene.0) {
        if !host.hidden && inputs.focused && !touch_captured {
            host.ui.pointer = point;
            inputs.last_mouse_point = Some(point);
            host.ui.runtime.mouse_left_down = buttons.pressed(MouseButton::Left);
            // 0041003E reads the mouse after the award's final poll at 0044C754.
            if let Some(released) =
                last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left)
            {
                host.ui.runtime.competition_return_release =
                    released && viewport.margin_pointer.is_none();
            }
        } else {
            host.ui.runtime.competition_return_release = false;
        }
        return;
    }
    let battle_mouse = !touch_captured
        && inputs.focused
        && host.ui.screen == Screen::Game
        && host.snapshot["pending"]["kind"] == "battle"
        && host.snapshot["pending"]["game"] == "ordinary"
        && host.snapshot["pending"]["state"]["phase"] == "playing"
        && !blocked(&host, &inputs);
    if !battle_mouse {
        host.battle_pointer = None;
    }
    if host.status_preview_active() {
        if inputs.focused && !host.hidden && !touch_captured {
            host.status_preview_input.pointer = Some(point);
            if let Some(released) =
                last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left)
            {
                host.status_preview_input.mouse_release = released;
            }
        }
        return;
    }
    if host.reincarnation_active() {
        // 00459844 clamps the accumulated motion before the cursor is drawn.
        let point = viewport
            .margin_pointer
            .or(window_point)
            .map_or(host.ui.pointer, |position| {
                let (x, y) = scene_point(&scene.0, width, height, position);
                (x.clamp(0, 639), y.clamp(0, 479))
            });
        let mouse =
            last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left);
        poll_reincarnation(
            &mut host,
            &mut inputs,
            &scene.0,
            point,
            mouse,
            touch_captured,
            buttons.pressed(MouseButton::Left),
        );
        return;
    }
    if active_quiz_phase(&host) == Some("quizIntro") {
        if host.hidden || !inputs.focused || editing(&host) {
            return;
        }
        if !touch_captured {
            host.ui.pointer = point;
            inputs.last_mouse_point = Some(point);
            host.ui.runtime.mouse_left_down = buttons.pressed(MouseButton::Left);
            // 0044B624 first drains the device buffer after resources load.
            // A later motion, button, or wheel record replaces the release.
            if let Some(released) =
                last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left)
            {
                host.quiz_welcome_mouse_release = released
                    && viewport.margin_pointer.is_none()
                    && (0..640).contains(&point.0)
                    && (0..480).contains(&point.1);
            }
        }
        if !blocked(&host, &inputs)
            && let Some(control) = scene
                .0
                .controls
                .iter()
                .find(|c| c.enabled && c.id == "competition-continue")
        {
            let released = std::mem::take(&mut host.quiz_welcome_mouse_release) && !touch_captured;
            let confirm = sample.is_some_and(|key| key.down && key.key == "Enter");
            if released || confirm {
                emit(&mut actions, control.action.clone());
            }
        }
        return;
    }
    if blocked(&host, &inputs) {
        if host.ui.screen == Screen::Game
            && !host.hidden
            && inputs.focused
            && !touch_captured
            && host.error.is_none()
            && crate::presentation::motion_active(&host.ui)
        {
            let point = if viewport.margin_pointer.is_some() {
                (-1, -1)
            } else {
                point
            };
            crate::presentation::sample_motion_hud(
                &mut host.ui,
                point,
                buttons.pressed(MouseButton::Left),
                buttons.just_released(MouseButton::Left),
            );
        }
        return;
    }
    if fire_polls_input(&host) {
        if !inputs.focused || editing(&host) {
            return;
        }
        // 0044FBE1 checks the last keyboard record before the held mouse
        // buttons. Even a matched key with no action suppresses the mouse.
        let key = sample.as_ref().map(|key| (key.key.as_str(), key.down));
        let action = match key {
            Some(("ArrowLeft", true)) => Some("left"),
            Some(("ArrowRight", true)) => Some("right"),
            Some(("ArrowLeft", false)) => Some("releaseLeft"),
            Some(("ArrowRight", false)) => Some("releaseRight"),
            _ => None,
        };
        if let Some(action) = action {
            emit(
                &mut actions,
                Action::Game(json!({"type":"minigameAction","action":action})),
            );
            sample = None;
        } else if !matches!(key, Some(("Escape", false) | ("Space" | "F1", true)))
            && !touch_captured
        {
            host.fire_buttons = Some(virtual_life_core::fire::FireButtons {
                left: buttons.pressed(MouseButton::Left),
                right: buttons.pressed(MouseButton::Right),
            });
        }
        if host.snapshot["pending"]["state"]["rewardStarted"] != true {
            return;
        }
    }
    if matches!(
        active_quiz_phase(&host),
        Some("quizQuestion" | "quizResult")
    ) {
        let result = active_quiz_phase(&host) == Some("quizResult");
        if !inputs.focused || editing(&host) {
            return;
        }
        let in_canvas = !touch_captured
            && viewport.margin_pointer.is_none()
            && (0..640).contains(&point.0)
            && (0..480).contains(&point.1);
        let released = in_canvas
            && last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Left)
                == Some(true);
        if !touch_captured {
            host.ui.pointer = point;
            inputs.last_mouse_point = Some(point);
            host.ui.runtime.mouse_left_down = buttons.pressed(MouseButton::Left);
        }
        if result {
            // 0044B910 and 0044B921 check the final mouse and keyboard records.
            let confirm = sample.is_some_and(|key| key.down && key.key == "Enter");
            if (released || confirm)
                && let Some(control) = scene
                    .0
                    .controls
                    .iter()
                    .find(|c| c.enabled && c.id == "competition-continue")
            {
                emit(&mut actions, control.action.clone());
            }
            return;
        }
        let now = if host.test_clock {
            host.ui.time_ms
        } else {
            time.elapsed().as_millis() as u64
        };
        let double_click = inputs.poll_mouse_double_click(released, now) && in_canvas;
        for action in poll_quiz_answer(
            &scene.0,
            crate::presentation::selected_answer(&host.ui),
            point,
            released,
            double_click,
            sample.as_ref(),
        )
        .into_iter()
        .flatten()
        {
            emit(&mut actions, action);
        }
        return;
    }
    if host.ui.screen == Screen::MapOverview {
        if !touch_captured {
            host.ui.pointer = point;
            inputs.last_mouse_point = Some(point);
        }
        let right_released = !touch_captured
            && last_native_mouse_record(pointer_records, window_entity, &edges, MouseButton::Right)
                == Some(true);
        let back_button = !touch_captured
            && buttons.just_released(MouseButton::Left)
            && hit(&scene.0, point, HitMode::MouseRelease)
                .is_some_and(|control| control.id == "overview-back");
        if inputs.focused
            && !editing(&host)
            && (back_button || overview_exit(sample.as_ref(), point, right_released))
        {
            // 00402DC7 checks Escape after the flip, then 00402DE4
            // falls back to the last in-bounds right-button release.
            emit(&mut actions, Action::Ui(UiAction::Back));
        }
        return;
    }
    if workshop_polls_key(&host)
        && inputs.focused
        && !editing(&host)
        && let Some(key) = sample.as_ref()
    {
        let selector = s(&host.snapshot, "/nativeView/mode").is_empty();
        let enter = !selector && key.key == "Enter" && key.down && !key.repeat;
        let escape = key.key == "Escape" && key.down == selector;
        if enter || escape {
            // Exit is latched for this iteration, including mouse samples it still consumes.
            sample = None;
            let action = crate::presentation::equipment_keyboard_exit(&host.snapshot);
            emit(&mut actions, action);
        }
    }
    if final_opening_movie(&host, &scene.0) {
        // 004540A2 inspects the last key record. 004540B1 reads the
        // current right button directly, independently of cursor bounds.
        let escape_released = sample.is_some_and(|key| key.key == "Escape" && !key.down);
        if inputs.focused
            && host.snapshot["pending"]["state"]["pendingContinue"] != true
            && (escape_released || buttons.pressed(MouseButton::Right))
            && let Some(control) = key_control(&scene.0, &["Escape".into()], true)
        {
            emit(&mut actions, control.action);
        }
        return;
    }
    let native_map = map_active(&host);
    let returning_from_mission = native_map && host.ui.runtime.mission_input.return_poll;
    let sampled_release = native_map || scene.0.sampled_mouse_release;
    let final_attack = scene
        .0
        .controls
        .iter()
        .find(|control| control.id == "final-attack");
    let native_choice =
        n1_event_active(&host) && crate::presentation::n1_choice_options(&host.snapshot).is_some();
    let native_dialogue =
        n1_event_active(&host) && crate::presentation::native_event_dialogue(&host.snapshot);
    if end_image_active(&host) {
        if !touch_captured {
            host.ui.pointer = point;
            inputs.last_mouse_point = Some(point);
        }
        let confirm = sample.is_some_and(|key| {
            key.down && matches!(key.key.as_str(), "Escape" | "Space" | "Enter")
        });
        let held = !touch_captured
            && (0..640).contains(&point.0)
            && (0..480).contains(&point.1)
            && (buttons.pressed(MouseButton::Left) || buttons.pressed(MouseButton::Right));
        if inputs.focused
            && !editing(&host)
            && (confirm || held)
            && let Some(control) = scene
                .0
                .controls
                .iter()
                .find(|control| control.id == "ending-end-continue" && control.enabled)
        {
            emit(&mut actions, control.action.clone());
        }
        return;
    }
    let last_button = edges
        .iter()
        .rposition(|event| event.window == window_entity);
    let relationship_question = host.relationship_question_key().is_some();
    let mut answer_releases = 0;
    let native_mouse = if !touch_captured && (sampled_release || native_choice || native_dialogue) {
        let records = pointer_records.inspect(|record| {
            if !relationship_question {
                return;
            }
            match record {
                WindowEvent::MouseButtonInput(event) if event.window == window_entity => {
                    if event.button == MouseButton::Left {
                        answer_releases += usize::from(event.state == ButtonState::Released);
                    } else {
                        answer_releases = 0;
                    }
                }
                WindowEvent::CursorMoved(event)
                    if event.window == window_entity
                        && event.delta.is_some_and(|delta| delta != Vec2::ZERO) =>
                {
                    answer_releases = 0
                }
                WindowEvent::MouseWheel(event) if event.window == window_entity => {
                    answer_releases = 0
                }
                _ => {}
            }
        });
        last_native_mouse_record(records, window_entity, &edges, MouseButton::Left)
    } else {
        // The menu consumes the button edges below. MessageReader::read is
        // lazy, so also discard their WindowEvent copies before the next
        // screen can mistake the same release for a new click (quiz intro).
        window_events.clear();
        None
    };
    let buffered_mission_release = returning_from_mission
        && native_mouse.is_none()
        && host.ui.runtime.mission_input.mouse_release
        && inputs.focused
        && !touch_captured;
    let native_release = native_mouse == Some(true) || buffered_mission_release;
    if stat_shop_active(&host) {
        let key = sample.take();
        if host.ui.runtime.stat_shop_growth.is_none()
            && inputs.focused
            && !editing(&host)
            && key.is_some_and(|key| key.key == "Escape" && !key.down)
        {
            // 0042C6BC and 0042C92B consume the first poll's keys before 0042CD95.
            let repolled = native_release
                && last_button.is_some_and(|i| {
                    edges[i].button == MouseButton::Left && edges[i].state == ButtonState::Released
                })
                && hit(&scene.0, point, HitMode::MouseRelease).is_some_and(|control| {
                    matches!(control.id.as_str(), "native-yes" | "native-no")
                });
            if !repolled {
                emit(
                    &mut actions,
                    crate::presentation::request_stat_shop_exit(&host.snapshot),
                );
            }
        }
    }
    if battle_mouse {
        // The combat loop tests this poll after updating cooldown and
        // dealing. The controls still describe the previous submission.
        let released = native_mouse.unwrap_or_else(|| {
            host.battle_pointer
                .is_some_and(|previous| previous.point == point && previous.left_released)
        });
        host.battle_pointer = Some(virtual_life_core::battle::BattlePointerSample {
            point,
            left_released: released,
            left_held: buttons.pressed(MouseButton::Left),
        });
    }
    let over_final_attack = final_attack
        .is_some_and(|control| contains(control.bounds, point, HitMode::MouseRelease, true));
    if native_release && over_final_attack {
        // 0044481E draws the button before checking whether an attack
        // can begin. Disabled controls still show the sampled release.
        host.ui.runtime.battle_button_release_frame =
            Some(host.ui.runtime.frame_number.saturating_add(1));
    }
    if native_choice || native_dialogue {
        let key = sample
            .as_ref()
            .filter(|s| s.down && !s.repeat && inputs.focused && !editing(&host))
            .map(|s| s.key.as_str());
        let in_canvas = !touch_captured
            && viewport.margin_pointer.is_none()
            && (0..640).contains(&point.0)
            && (0..480).contains(&point.1);
        let released = native_release && in_canvas;
        if native_choice {
            let pointer_y = if touch_captured {
                None
            } else if let Some((_, y)) = viewport.margin_pointer {
                Some(
                    scene_point(&scene.0, width, height, (0.0, y))
                        .1
                        .clamp(0, 479),
                )
            } else {
                in_canvas.then_some(point.1)
            };
            poll_n1_choice(
                &mut host,
                &mut inputs,
                &mut actions,
                key,
                pointer_y,
                released,
            );
        } else if key == Some("Enter") || released {
            if let Some(control) = scene
                .0
                .controls
                .iter()
                .find(|c| c.id == "event-continue" && c.enabled)
            {
                emit(&mut actions, control.action.clone());
            }
        }
        return;
    }
    if touch_captured {
        if returning_from_mission {
            host.ui.runtime.mission_input = Default::default();
        }
        apply_sampled_key(sample, &scene.0, &mut host, &mut inputs, &mut actions);
        return;
    }
    let relationship_poll = relationship_question
        || host.relationship_notice_kind().is_some()
        || host.relationship_selection_active();
    if relationship_poll
        && sample
            .as_ref()
            .is_some_and(|key| key.key != "Escape" || key.down)
    {
        // 00438DF9..00438E74 checks answer keys before the mouse rows.
        apply_sampled_key(
            sample.take(),
            &scene.0,
            &mut host,
            &mut inputs,
            &mut actions,
        );
    }
    // 004599E0 observes the sampled button even over disabled cards or
    // empty space. It does not use the actionable-control capture below.
    host.ui.runtime.mouse_left_down = buttons.pressed(MouseButton::Left);
    // A held strike owns both the impact and the displayed hammer position.
    let moved = inputs.last_mouse_point != Some(point);
    inputs.last_mouse_point = Some(point);
    if !inputs.hammer_strike_held()
        && (returning_from_mission
            || moved
            || buttons.just_pressed(MouseButton::Left)
            || buttons.just_released(MouseButton::Left))
    {
        host.ui.pointer = point;
    }
    let target = hit(&scene.0, point, HitMode::MouseHover);
    let hover_target = target.as_ref().filter(|control| {
        // 0045A1A9 draws the held HUD button without setting its tooltip flag.
        !native_map
            || !buttons.pressed(MouseButton::Left)
            || !matches!(control.id.as_str(), "hud-0" | "hud-1" | "hud-2" | "hud-3")
            || host.ui.hover.as_deref() == Some(control.id.as_str())
    });
    hover(&mut host, &mut inputs, hover_target, &mut actions);
    if buttons.pressed(MouseButton::Left) {
        if let Some(action) = held_action(&scene.0, point) {
            emit(&mut actions, action);
        }
        // Native scrollbars follow a held mouse even when the press began
        // outside their track; touch contacts still require their own capture.
        if let Some(action) = inputs.scroll_action(&Source::Mouse, point, &scene.0) {
            emit(&mut actions, action);
        }
        host.ui.pressed = hit(&scene.0, point, HitMode::MousePress)
            .as_ref()
            .filter(|control| native_mouse_button(control))
            .map(|control| control.id.clone())
            .or_else(|| {
                inputs
                    .captures
                    .get(&Source::Mouse)
                    .filter(|capture| !native_mouse_button(&capture.control))
                    .map(|capture| capture.control.id.clone())
            });
    }
    if point != (-1, -1) {
        if buttons.pressed(MouseButton::Left) {
            move_volume(
                &Source::Mouse,
                point,
                &scene.0,
                &host,
                &inputs,
                &mut actions,
            );
        }
    }
    let double_click = if scene.0.sampled_mouse_double_click {
        let release_in_canvas =
            native_release && (0..640).contains(&point.0) && (0..480).contains(&point.1);
        let now = if host.test_clock {
            host.ui.time_ms
        } else {
            time.elapsed().as_millis() as u64
        };
        // 00459B00 tests the current cursor after that poll and takes
        // priority over a slot's single-click region.
        if inputs.poll_mouse_double_click(release_in_canvas, now) && !touch_captured {
            hit(&scene.0, point, HitMode::DoubleClick)
        } else {
            None
        }
    } else {
        None
    };
    let saves = host.ui.screen == Screen::Saves && host.error.is_none();
    let save_confirmation = saves && host.ui.saves.confirm;
    let inventory_confirm = inventory_confirmation_active(&host);
    let release_hit = if (saves || inventory_confirm) && native_release {
        hit(&scene.0, point, HitMode::MouseRelease)
    } else {
        None
    };
    let mut activated = false;
    if crate::presentation::housing_selection_active(&host.snapshot, &host.ui) {
        let direction =
            sample
                .as_ref()
                .filter(|key| !key.down)
                .and_then(|key| match key.key.as_str() {
                    "ArrowLeft" => Some(-1),
                    "ArrowRight" => Some(1),
                    _ => None,
                });
        if direction.is_some() {
            sample = None;
        }
        let buying = native_release
            && hit(&scene.0, point, HitMode::MouseRelease)
                .is_some_and(|control| control.id == "native-housing-yes");
        if !buying {
            let host = &mut *host;
            let content = crate::scene::SceneContent {
                manifest: &host.catalogs["manifest"],
                maps: &host.catalogs["maps"],
                rules: &host.catalogs["rules"],
            };
            activated = crate::presentation::poll_housing_selection(
                &content,
                &host.snapshot,
                &mut host.ui,
                point,
                native_release,
                direction,
            );
        }
    }
    if inventory_confirm {
        if let Some(key) = sample.take() {
            // 004251E0 tests Yes click, Y, No click, then N.
            let pointer_first = release_hit.as_ref().is_some_and(|control| {
                control.id == "inventory-confirm-yes"
                    || control.id == "inventory-confirm-no" && !(key.down && confirm_key(&key.key))
            });
            if !pointer_first {
                let before = actions.0.len();
                apply_sampled_key(Some(key), &scene.0, &mut host, &mut inputs, &mut actions);
                activated = actions.0.len() != before;
            }
        }
    }
    if saves && let Some(key) = sample.take() {
        let pointer_first = if save_confirmation {
            // 00425216 checks the Yes button, Y, the No button, then N.
            release_hit
                .as_ref()
                .is_some_and(|control| match control.action {
                    Action::Ui(UiAction::ConfirmSave) => true,
                    Action::Ui(UiAction::CancelSave) => {
                        !matches!(key.key.as_str(), "KeyY" | "Y" | "y")
                    }
                    _ => false,
                })
        } else {
            let selected = host.ui.saves.selected;
            // The EXE scans rows in order. In a row it checks double-click,
            // then Enter for the selected row, then a single mouse release.
            double_click.as_ref().is_some_and(|control|
                matches!(control.action, Action::Ui(UiAction::SelectSave(slot)) if slot <= selected))
                || release_hit.as_ref().is_some_and(|control|
                    matches!(control.action, Action::Ui(UiAction::SelectSave(slot)) if slot < selected))
        };
        if !pointer_first {
            let before = actions.0.len();
            apply_sampled_key(Some(key), &scene.0, &mut host, &mut inputs, &mut actions);
            activated = actions.0.len() != before;
        }
    }
    if !activated && let Some(control) = double_click {
        activate_double_click(control, &mut host, &mut actions);
        activated = true;
    }
    let release_consumed = activated;
    if answer_releases > usize::from(native_release)
        && !release_consumed
        && hit(&scene.0, point, HitMode::DoubleClick).is_some_and(|control| {
            matches!(
                control.action,
                Action::Ui(UiAction::RelationshipAnswerClick { .. })
            )
        })
    {
        // A later press can hide a release from this poll's action. Keep
        // its time so the second click can still submit the answer.
        inputs.last_mouse_release = Some(host.ui.time_ms);
    }
    if buffered_mission_release && !release_consumed {
        activated |= release(
            &Source::Mouse,
            point,
            false,
            &scene.0,
            &mut host,
            &mut inputs,
            &mut actions,
        );
    }
    for (i, event) in edges.into_iter().enumerate() {
        if event.window != window_entity {
            continue;
        }
        match (event.button, event.state) {
            (MouseButton::Left, ButtonState::Pressed) => press(
                Source::Mouse,
                point,
                true,
                &scene.0,
                &mut host,
                &mut inputs,
                &mut actions,
            ),
            (MouseButton::Left, ButtonState::Released) => {
                let cancelled = release_consumed
                    || sampled_release && !(native_release && last_button == Some(i));
                activated |= release(
                    &Source::Mouse,
                    point,
                    cancelled,
                    &scene.0,
                    &mut host,
                    &mut inputs,
                    &mut actions,
                );
            }
            (MouseButton::Right, ButtonState::Pressed) => {
                if let Some(control) = key_control(&scene.0, &["MouseRight".into()], false)
                    .filter(|control| !control.native_held)
                {
                    emit(&mut actions, control.action);
                }
            }
            _ => {}
        }
    }
    if native_release
        && host.snapshot["pending"]["kind"] == "allocation"
        && host.ui.runtime.allocation_release != host.ui.runtime.allocation_held
    {
        host.ui.runtime.allocation_held = None;
    }
    if buttons.pressed(MouseButton::Right) && buffered_reward(&host.snapshot).is_none() {
        if let Some(action) = held_button_action(&scene.0, point, true) {
            emit(&mut actions, action);
        }
    }
    // 00414EE0 returns for a valid mouse action before checking Enter,
    // toggling the frame rate, or feeding the cheat-code prefix.
    if !activated || relationship_poll {
        // 004392B9 checks Escape release after any answer has been resolved.
        apply_sampled_key(sample, &scene.0, &mut host, &mut inputs, &mut actions);
    }
    if returning_from_mission {
        // Keep the sampled button art and pointer together until 00414F92's
        // first interactive map has reached the canvas.
        host.stage_mission_map_poll(&mut actions);
    }
}
