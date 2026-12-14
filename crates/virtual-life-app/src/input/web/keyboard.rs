use super::*;

pub(super) fn keyboard_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut events: MessageReader<KeyboardInput>,
    scene: Res<CurrentScene>,
    mut host: ResMut<GameHost>,
    mut inputs: ResMut<ActiveInputs>,
    mut actions: ResMut<Actions>,
) {
    let mut samples: Vec<_> = events
        .read()
        .map(|event| KeySample {
            key: format!("{:?}", event.key_code),
            down: event.state == ButtonState::Pressed,
            repeat: event.repeat,
        })
        .collect();
    if fire_polls_input(&host) {
        samples.extend(take_test_keys(&mut host));
        inputs.sampled_key = last_native_key_sample(
            &mut inputs,
            samples.into_iter().filter(|sample| !sample.repeat),
        );
        return;
    }
    if spirit_lottery_active(&host) {
        samples.extend(take_test_keys(&mut host));
        inputs.sampled_key =
            last_native_key_sample(&mut inputs, samples.into_iter().filter(|key| !key.repeat));
        return;
    }
    if host.ui.screen == Screen::Game
        && host.error.is_none()
        && buffered_reward(&host.snapshot).is_some()
    {
        samples.extend(take_test_keys(&mut host));
        if inputs.focused
            && !host.hidden
            && !editing(&host)
            && let Some(key) =
                last_native_key_sample(&mut inputs, samples.into_iter().filter(|key| !key.repeat))
        {
            inputs.reward_key = Some((host.audio_epoch, !key.down && key.key == "Escape"));
        }
        return;
    }
    if host.n1_dialogue_first_poll_pending() {
        samples.extend(take_test_keys(&mut host));
        if inputs.focused && !editing(&host) {
            if let Some(key) =
                last_native_key_sample(&mut inputs, samples.into_iter().filter(|key| !key.repeat))
            {
                host.n1_dialogue_input.key_confirm = key.down && key.key == "Enter";
            }
        } else {
            host.n1_dialogue_input.key_confirm = false;
        }
        return;
    }
    if host.error.is_none() && crate::presentation::new_game_guide_active(&host.ui) {
        samples.extend(take_test_keys(&mut host));
        if inputs.focused && !host.hidden && !editing(&host) {
            if let Some(key) =
                last_native_key_sample(&mut inputs, samples.into_iter().filter(|key| !key.repeat))
            {
                host.ui.runtime.new_game_guide_input.key_confirm =
                    key.down && matches!(key.key.as_str(), "Enter" | "Space" | "Escape");
            }
        } else {
            host.ui.runtime.new_game_guide_input.key_confirm = false;
        }
        return;
    }
    if host.error.is_none() && crate::presentation::mission_input_phase(&host.ui).is_some() {
        samples.extend(take_test_keys(&mut host));
        if inputs.focused && !host.hidden && !editing(&host) {
            if let Some(key) =
                last_native_key_sample(&mut inputs, samples.into_iter().filter(|key| !key.repeat))
            {
                host.ui.runtime.mission_input.key_confirm =
                    key.down && matches!(key.key.as_str(), "Enter" | "Escape");
            }
        } else {
            host.ui.runtime.mission_input.key_confirm = false;
        }
        return;
    }
    if host.status_preview_active() {
        samples.extend(take_test_keys(&mut host));
        if inputs.focused
            && !host.hidden
            && !editing(&host)
            && let Some(key) =
                last_native_key_sample(&mut inputs, samples.into_iter().filter(|key| !key.repeat))
        {
            host.status_preview_input.key_exit = matches!(
                (key.key.as_str(), key.down),
                ("Enter", true) | ("Escape", false)
            );
        }
        return;
    }
    if end_image_active(&host) || host.reincarnation_active() {
        samples.extend(take_test_keys(&mut host));
        if inputs.focused && !host.hidden && !editing(&host) {
            // 00452D4B is the first poll after the asset and palette are
            // ready. Releases and unrelated keys still overwrite a press.
            if let Some(sample) = last_native_key_sample(
                &mut inputs,
                samples.into_iter().filter(|sample| !sample.repeat),
            ) {
                inputs.ending_key = Some(sample);
            }
            if end_image_active(&host)
                && !blocked(&host, &inputs)
                && scene
                    .0
                    .controls
                    .iter()
                    .any(|control| control.id == "ending-end-continue" && control.enabled)
            {
                inputs.sampled_key = inputs.ending_key.take();
            }
        }
        return;
    }
    if !keys.pressed(KeyCode::KeyS) || !inputs.focused || host.hidden || editing(&host) {
        inputs.ending_speed_during_load = false;
    } else if host.loading
        && keys.just_pressed(KeyCode::KeyS)
        && scene
            .0
            .controls
            .iter()
            .any(|control| control.id == "ending-summary-speed")
    {
        inputs.ending_speed_during_load = true;
    } else if inputs.ending_speed_during_load && !blocked(&host, &inputs) {
        // Resume the existing hold as soon as its scene can accept input.
        inputs.ending_speed_during_load = false;
        samples.insert(
            0,
            KeySample {
                key: "KeyS".into(),
                down: true,
                repeat: false,
            },
        );
    }
    let workshop = workshop_polls_key(&host);
    let stat_shop = stat_shop_active(&host);
    let overview = host.ui.screen == Screen::MapOverview;
    let inventory_confirm = inventory_confirmation_active(&host);
    let exit_confirm = host.ui.screen == Screen::ExitConfirm && host.error.is_none();
    let dialog_shortcut = inventory_confirm || exit_confirm;
    let housing_selection = crate::presentation::housing_selection_active(&host.snapshot, &host.ui);
    let relationship_question = host.relationship_question_key().is_some();
    let quiz = active_quiz_phase(&host).is_some();
    let poll_with_mouse = map_active(&host)
        || workshop
        || stat_shop
        || overview
        || dialog_shortcut
        || housing_selection
        || relationship_question
        || quiz
        || host.relationship_notice_kind().is_some()
        || host.relationship_selection_active()
        || n1_event_active(&host)
            && (crate::presentation::n1_choice_options(&host.snapshot).is_some()
                || crate::presentation::native_event_dialogue(&host.snapshot));
    let saves = host.ui.screen == Screen::Saves && host.error.is_none();
    let opening = startup_movie(&host);
    let final_movie = final_opening_movie(&host, &scene.0);
    let minigame = game(&host);
    let minigame_polls_last_key = host.ui.screen == Screen::Game
        && host.error.is_none()
        && !crate::presentation::sequence_active(&host.ui)
        && matches!(
            (minigame, s(&host.snapshot, "/pending/state/phase")),
            ("fist" | "firebee" | "gas", "playing")
        );
    let scene_polls_last_key = host.battle_transition_shortcut("Enter").is_some()
        || host.battle_transition_shortcut("F1").is_some()
        || scene.0.controls.iter().any(|control| {
            control.enabled
                && matches!(
                    control.id.as_str(),
                    "help-exit"
                        | "battle-start"
                        | "battle-help"
                        | "battle-help-next"
                        | "competition-run-left"
                        | "competition-run-right"
                )
        });
    let mut opening_escape_held = keys.pressed(KeyCode::Escape);
    if opening {
        for sample in take_test_keys(&mut host) {
            if sample.key == "Escape" {
                opening_escape_held = sample.down;
            } else {
                samples.push(sample);
            }
        }
    } else if minigame_polls_last_key {
        let directions_are_held = held_game(&host);
        let help_is_held = minigame == "fist";
        samples.extend(take_test_keys(&mut host));
        samples.retain(|sample| !sample.repeat);
        if let Some(last) = samples.pop() {
            // 004599A0 reads the held direction and boxing help keys.
            // The buffered queries at 00459B60/00459BA0 see only the last edge.
            samples.retain(|sample| {
                let held = directions_are_held
                    && matches!(sample.key.as_str(), "ArrowLeft" | "ArrowRight")
                    || help_is_held && sample.key == "F1";
                if !held && !sample.down {
                    inputs
                        .captures
                        .remove(&Source::Key(key_names(&sample.key)[0].clone()));
                }
                held
            });
            samples.push(last);
        }
    } else if poll_with_mouse
        || saves
        || final_movie
        || scene_polls_last_key
        || host.snapshot["pending"]["kind"] == "relationship"
        || scene.0.key.starts_with("school:question:")
    {
        // Keep injected keyboard edges in the same sample, before the
        // pointer poll. The later test_input system sees an empty value.
        samples.extend(take_test_keys(&mut host));
        if scene_polls_last_key || workshop || stat_shop || overview || quiz || exit_confirm {
            // Native buffered key queries observe hardware edges without typematic repeats.
            samples.retain(|sample| !sample.repeat);
        }
        let mut accepted = Vec::new();
        if saves && host.ui.saves.confirm {
            // Enter and Escape are supported independently as Web dialog
            // shortcuts. Native Y/N still use the last DirectInput record.
            accepted.extend(
                samples
                    .iter()
                    .take(samples.len().saturating_sub(1))
                    .filter(|sample| matches!(sample.key.as_str(), "Enter" | "Escape"))
                    .cloned(),
            );
        }
        let shortcut = dialog_shortcut
            .then(|| {
                samples
                    .iter()
                    .rev()
                    .find(|sample| {
                        sample.down
                            && !sample.repeat
                            && matches!(sample.key.as_str(), "Enter" | "Escape")
                    })
                    .cloned()
            })
            .flatten();
        let native = last_native_key_sample(&mut inputs, samples);
        if dialog_shortcut
            && !native.as_ref().is_some_and(|key| {
                key.down && matches!(key.key.as_str(), "KeyY" | "KeyN" | "Y" | "N" | "y" | "n")
            })
        {
            // Preserve the Web shortcuts alongside the native Y/N poll.
            accepted.extend(shortcut.or(native));
        } else {
            accepted.extend(native);
        }
        samples = accepted;
    }
    let save_key = saves
        && samples.last().is_some_and(|sample| {
            sample.down
                && matches!(
                    (host.ui.saves.confirm, sample.key.as_str()),
                    (false, "Enter") | (true, "KeyY" | "KeyN" | "Y" | "N" | "y" | "n")
                )
        });
    if poll_with_mouse || save_key || final_movie {
        inputs.sampled_key = samples.pop();
    }
    for sample in samples {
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
    // The original reads the held state after the input batch, including a
    // hold that began before the opening queue or video was ready.
    if opening && opening_escape_held && inputs.focused && !host.hidden && !editing(&host) {
        emit(&mut actions, Action::Ui(UiAction::AdvancePresentation));
    }
    if keys.pressed(KeyCode::F1)
        && !keys.just_pressed(KeyCode::F1)
        && inputs.focused
        && !blocked(&host, &inputs)
        && !editing(&host)
    {
        if let Some(control) =
            key_control(&scene.0, &["F1".into()], false).filter(|control| control.id == "fist-help")
        {
            emit(&mut actions, control.action);
        }
    }
}
