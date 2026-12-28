use super::*;

pub fn advance_game(
    time: Res<Time<bevy::time::Real>>,
    mut host: ResMut<GameHost>,
    mut inputs: Option<ResMut<crate::input::ActiveInputs>>,
    #[cfg(feature = "device-input")] mouse: Option<Res<ButtonInput<MouseButton>>>,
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
    // Keep sampling real time, but never charge a stalled GPU frame to the game.
    if host.waiting_for_frame {
        host.frame_ms = 0;
        return;
    }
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
    let frozen = discard
        || host.hidden
        || host.loading
        || host.error.is_some()
        || host.ui.screen == Screen::Exited
        || host.die_choice_pending()
        || host.native_load_front.is_some();
    host.frame_ms = if frozen || resume_save_scene {
        0
    } else {
        elapsed
    };
    let advancing = !frozen && (!host.test_clock || host.frame_ms != 0 || resume_save_scene);
    let rank_submitted = !frozen
        && std::mem::take(&mut host.ui.runtime.competition_rank_submitted)
        && host.ui.screen == Screen::Game
        && host.snapshot["pending"]["kind"] == "competition"
        && host.snapshot["pending"]["state"]["phase"] == "rankPrize";
    if rank_submitted {
        // The preceding update published the old balance with the last rank
        // surface. Credit the prize before the cleared front or money draw.
        host.send_command(GameCommand::CompetitionTick {
            seq: 0,
            elapsed_ms: 0,
        });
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
    if !rank_submitted
        && host.ui.screen == Screen::Game
        && !preview_entered
        && host.ui.runtime.motion.is_none()
        && !presentation::sequence_active(&host.ui)
        && let Some(mut tick) = presentation::activity_tick(&host.snapshot, &host.ui, host.frame_ms)
    {
        #[cfg(feature = "device-input")]
        let right_held = mouse
            .as_ref()
            .is_some_and(|buttons| buttons.pressed(MouseButton::Right));
        #[cfg(not(feature = "device-input"))]
        let right_held = false;
        // 00453B6E reads the device only during the changing part of a
        // nonzero bonus. Input from the warmup or the previous battle
        // panel can still be waiting for this poll.
        if let Some((bonus, action_type)) = crate::input::buffered_reward(&host.snapshot)
            && bonus["valuePhase"] == 2
            && bonus["remainingDelta"]
                .as_i64()
                .is_some_and(|delta| delta != 0)
            && let Some(inputs) = inputs.as_mut()
            && inputs.take_reward_skip(host.audio_epoch, right_held)
        {
            host.send(json!({"type":action_type,"action":"finishRewardAnimation"}));
        }
        match &mut tick {
            GameCommand::BattleTick { pointer, .. } => *pointer = host.battle_pointer.take(),
            GameCommand::MinigameTick { fire_buttons, .. } => {
                *fire_buttons = host.fire_buttons.take()
            }
            _ => {}
        }
        host.send_command(tick);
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
