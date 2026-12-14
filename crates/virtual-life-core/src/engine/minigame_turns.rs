use super::*;

impl GameSession {
    pub(super) fn begin_minigame(&mut self) -> Result<(), String> {
        let variant = self.state.rng.next_rand() % 6;
        let player = self.state.legacy_player.as_mut().unwrap();
        if player.i16(0x4b64ce)? == 11 {
            let target = player.i16(0x4b64cc)?;
            if !(1..=6).contains(&target) || target == [3, 4, 5, 2, 6, 1][variant as usize] {
                player.set_i16(0x4b64d0, 1)?;
            }
        }
        self.state.host_activity = Some(match variant {
            0 => {
                let mut game = GasGame::new(player.i16(0x4b648e)?);
                game.target_state = self.state.gas_target_state.unwrap_or(0);
                HostActivity::Gas { game }
            }
            1 => HostActivity::Tracking {
                game: TrackingGame::with_intelligence(&mut self.state.rng, player.i16(0x4b6492)?),
            },
            2 => HostActivity::Hammer {
                game: HammerGame::with_morality(player.i16(0x4b6490)?),
            },
            3 => HostActivity::Fire {
                game: FireGame::new(player.i16(0x4b6494)?),
            },
            4 => HostActivity::Firebee {
                game: FirebeeGame::new(player.i32(0x4b648a)?),
            },
            5 => HostActivity::Fist {
                game: FistGame::new(player.i16(0x4b6490)?),
            },
            _ => return Err(format!("原版小游戏 {variant} 的规则与输入模块仍在还原。")),
        });
        self.refresh_host_activity();
        Ok(())
    }

    pub(super) fn resume_minigame(
        &mut self,
        elapsed: Option<u32>,
        action: Option<&str>,
        index: Option<usize>,
        point: Option<(i32, i32)>,
        keys: Option<(bool, bool, bool)>,
    ) -> GameResponse {
        if self.state.phase != "event" {
            return self.response(
                Some(("wrong_phase", "当前没有正在进行的小游戏。".into())),
                vec![],
            );
        }
        if matches!(
            self.state.host_activity,
            Some(HostActivity::SpiritLottery { .. })
        ) {
            self.resume_spirit_lottery(elapsed, action)
        } else if matches!(self.state.host_activity, Some(HostActivity::Hammer { .. })) {
            self.resume_hammer(elapsed, action, index, point)
        } else if matches!(self.state.host_activity, Some(HostActivity::Fist { .. })) {
            self.resume_fist(elapsed, action, keys)
        } else if matches!(self.state.host_activity, Some(HostActivity::Gas { .. })) {
            self.resume_gas(elapsed, action)
        } else if matches!(self.state.host_activity, Some(HostActivity::Fire { .. })) {
            self.resume_fire(elapsed, action)
        } else if matches!(self.state.host_activity, Some(HostActivity::Firebee { .. })) {
            self.resume_firebee(elapsed, action, keys)
        } else {
            self.resume_tracking(elapsed, action, index)
        }
    }

    pub(super) fn resume_firebee(
        &mut self,
        elapsed: Option<u32>,
        action: Option<&str>,
        keys: Option<(bool, bool, bool)>,
    ) -> GameResponse {
        let Some(HostActivity::Firebee { game }) = self.state.host_activity.as_mut() else {
            return self.response(
                Some(("wrong_minigame", "当前没有射击游戏。".into())),
                vec![],
            );
        };
        let mut submitted = None;
        let valid = if let Some(elapsed) = elapsed {
            submitted = game.tick_with_frame(elapsed, &mut self.state.rng);
            true
        } else {
            match action {
                Some("start") => game.start(),
                Some("help") => game.show_help(),
                Some("input") => {
                    if game.phase != FirebeePhase::Playing {
                        false
                    } else {
                        let (left, right, fire) = keys.unwrap_or((false, false, false));
                        game.input(left, right, fire);
                        true
                    }
                }
                Some("finishRewardAnimation") => {
                    let valid = game.phase == FirebeePhase::Reward;
                    game.finish_reward_animation();
                    valid
                }
                _ => false,
            }
        };
        if !valid {
            return self.response(
                Some(("minigame_input", "当前射击游戏无法执行这项操作。".into())),
                vec![],
            );
        }
        self.state.revision += 1;
        let mut events = submitted.into_iter().map(|frame| {
            json!({"type":"firebeeGameplayFrame","drawnState":frame,"completed":game.phase == FirebeePhase::Finished})
        }).collect::<Vec<_>>();
        if game.phase == FirebeePhase::Finished {
            let reward_frame = game
                .reward
                .as_ref()
                .filter(|reward| reward.finished)
                .map(|_| json!(game));
            let money = game.final_money().unwrap();
            let score = game.score;
            let failed = game.failed;
            let delta = money.wrapping_sub(game.starting_money);
            self.state
                .legacy_player
                .as_mut()
                .unwrap()
                .set_i32(0x4b648a, money)
                .unwrap();
            self.state.host_activity = None;
            self.state.pending = None;
            events.push(json!({"type":"minigameCompleted","game":"firebee","failed":failed,"score":score,"moneyDelta":delta,"rewardFrame":reward_frame}));
            if let Err(error) = self.trigger_skills(2, &mut events).and_then(|_| {
                self.state
                    .vm
                    .as_mut()
                    .ok_or("Missing minigame continuation")?
                    .resume(VmInput::HostReturned { next_node: None })
            }) {
                self.block("minigame_continuation", error, Value::Null);
            } else {
                self.advance_vm(&mut events);
            }
            self.sync_player();
            return self.response(None, events);
        }
        self.refresh_host_activity();
        self.response(None, events)
    }

    pub(super) fn resume_fire(
        &mut self,
        elapsed: Option<u32>,
        action: Option<&str>,
    ) -> GameResponse {
        let Some(HostActivity::Fire { game }) = self.state.host_activity.as_mut() else {
            return self.response(
                Some(("wrong_minigame", "当前没有生火游戏。".into())),
                vec![],
            );
        };
        let result = if let Some(elapsed) = elapsed {
            game.tick(elapsed, &mut self.state.rng)
        } else {
            match action {
                Some("start") => game.start(),
                Some("left") => game.input(FireInput::Left),
                Some("right") => game.input(FireInput::Right),
                Some("releaseLeft") => game.input(FireInput::ReleaseLeft),
                Some("releaseRight") => game.input(FireInput::ReleaseRight),
                Some("finishRewardAnimation") => game.finish_reward_animation(),
                _ => Err("小游戏操作无效。".into()),
            }
        };
        if let Err(error) = result {
            return self.response(Some(("minigame_input", error)), vec![]);
        }
        self.state.revision += 1;
        if game.reward_started {
            self.state
                .legacy_player
                .as_mut()
                .unwrap()
                .set_i16(0x4b6494, game.charm)
                .unwrap();
        }
        if game.phase == FirePhase::Finished {
            let reward_frame = game
                .reward
                .as_ref()
                .filter(|reward| reward.finished)
                .map(|_| json!(game));
            // 004506AD sets the exit flag, but 0044FBFA still draws and
            // 004513C7 submits loss frame 33 before the loop observes it.
            let loss_frame =
                (game.failed && game.loss_banner && game.loss_frame == 33).then(|| json!(game));
            let charm = game.final_charm().unwrap();
            let delta = charm.wrapping_sub(game.starting_charm);
            let failed = game.failed;
            self.state
                .legacy_player
                .as_mut()
                .unwrap()
                .set_i16(0x4b6494, charm)
                .unwrap();
            self.state.host_activity = None;
            self.state.pending = None;
            let mut events = vec![
                json!({"type":"minigameCompleted","game":"fire","failed":failed,"charmDelta":delta,"rewardFrame":reward_frame,"lossFrame":loss_frame}),
            ];
            if let Err(error) = self.trigger_skills(2, &mut events).and_then(|_| {
                self.state
                    .vm
                    .as_mut()
                    .ok_or("Missing minigame continuation")?
                    .resume(VmInput::HostReturned { next_node: None })
            }) {
                self.block("minigame_continuation", error, Value::Null);
            } else {
                self.advance_vm(&mut events);
            }
            self.sync_player();
            return self.response(None, events);
        }
        self.sync_player();
        self.refresh_host_activity();
        self.response(None, vec![])
    }

    pub(super) fn resume_gas(
        &mut self,
        elapsed: Option<u32>,
        action: Option<&str>,
    ) -> GameResponse {
        let mut first_visits = self.native_minigame_first_visits();
        let Some(HostActivity::Gas { game }) = self.state.host_activity.as_mut() else {
            return self.response(
                Some(("wrong_minigame", "当前没有狗熊捕鱼游戏。".into())),
                vec![],
            );
        };
        let result = if let Some(elapsed) = elapsed {
            game.tick(elapsed, &mut self.state.rng)
        } else {
            match action {
                Some("start") => game.start(),
                Some("help") => game.show_help(),
                Some("throw") => game.throw(),
                Some("finishRewardAnimation") => game.finish_reward_animation(),
                _ => Err("小游戏操作无效。".into()),
            }
        };
        if let Err(error) = result {
            return self.response(Some(("minigame_input", error)), vec![]);
        }
        // 0x426672 clears this after the initial instructions return, including
        // their timeout. Successful later inputs also repair old active captures.
        if game.phase != GasPhase::Ready {
            first_visits[0] = 0;
            self.state.minigame_first_visits = Some(first_visits);
        }
        self.state.revision += 1;
        if game.phase == GasPhase::Finished {
            let reward_frame = game
                .reward
                .as_ref()
                .filter(|reward| reward.finished)
                .map(|_| json!(game));
            let successes = game.successes;
            self.state.gas_target_state = Some(game.target_state);
            let player = self.state.legacy_player.as_mut().unwrap();
            let old = player.i16(0x4b648e).unwrap();
            let stamina = game.final_stamina(old).unwrap();
            player.set_i16(0x4b648e, stamina).unwrap();
            self.state.host_activity = None;
            self.state.pending = None;
            let mut events = vec![
                json!({"type":"minigameCompleted","game":"gas","successes":successes,"staminaDelta":stamina-old,"rewardFrame":reward_frame}),
            ];
            if let Err(error) = self.trigger_skills(2, &mut events).and_then(|_| {
                self.state
                    .vm
                    .as_mut()
                    .ok_or("Missing minigame continuation")?
                    .resume(VmInput::HostReturned { next_node: None })
            }) {
                self.block("minigame_continuation", error, Value::Null);
            } else {
                self.advance_vm(&mut events);
            }
            self.sync_player();
            return self.response(None, events);
        }
        self.refresh_host_activity();
        self.response(None, vec![])
    }

    pub(super) fn resume_fist(
        &mut self,
        elapsed: Option<u32>,
        action: Option<&str>,
        keys: Option<(bool, bool, bool)>,
    ) -> GameResponse {
        let Some(HostActivity::Fist { game }) = self.state.host_activity.as_mut() else {
            return self.response(
                Some(("wrong_minigame", "当前没有拳击游戏。".into())),
                vec![],
            );
        };
        let result = if let Some(elapsed) = elapsed {
            game.tick(elapsed, &mut self.state.rng)
        } else {
            match action {
                Some("start") => game.start(),
                Some("help") => game.show_help(),
                Some("input") => {
                    if game.phase != FistPhase::Playing {
                        Err("请先开始拳击游戏。".into())
                    } else {
                        let (left, right, fire) = keys.unwrap_or((false, false, false));
                        game.input(left, right, fire);
                        Ok(())
                    }
                }
                Some("finishRewardAnimation") => game.finish_reward_animation(),
                _ => Err("小游戏操作无效。".into()),
            }
        };
        if let Err(error) = result {
            return self.response(Some(("minigame_input", error)), vec![]);
        }
        self.state.revision += 1;
        if game.phase == FistPhase::Finished {
            let reward_frame = game
                .reward
                .as_ref()
                .filter(|reward| reward.finished)
                .map(|_| json!(game));
            let score = game.display_score();
            let player = self.state.legacy_player.as_mut().unwrap();
            let old = player.i16(0x4b6490).unwrap();
            let morality = game.final_morality(old).unwrap();
            player.set_i16(0x4b6490, morality).unwrap();
            self.state.host_activity = None;
            self.state.pending = None;
            let mut events = vec![
                json!({"type":"minigameCompleted","game":"fist","score":score,"moralityDelta":morality-old,"rewardFrame":reward_frame}),
            ];
            if let Err(error) = self.trigger_skills(2, &mut events).and_then(|_| {
                self.state
                    .vm
                    .as_mut()
                    .ok_or("Missing minigame continuation")?
                    .resume(VmInput::HostReturned { next_node: None })
            }) {
                self.block("minigame_continuation", error, Value::Null);
            } else {
                self.advance_vm(&mut events);
            }
            self.sync_player();
            return self.response(None, events);
        }
        self.refresh_host_activity();
        self.response(None, vec![])
    }

    pub(super) fn resume_hammer(
        &mut self,
        elapsed: Option<u32>,
        action: Option<&str>,
        index: Option<usize>,
        point: Option<(i32, i32)>,
    ) -> GameResponse {
        if self.state.phase != "event" {
            return self.response(
                Some(("wrong_phase", "当前没有正在进行的小游戏。".into())),
                vec![],
            );
        }
        let Some(HostActivity::Hammer { game }) = self.state.host_activity.as_mut() else {
            return self.response(
                Some(("wrong_minigame", "当前没有槌击游戏。".into())),
                vec![],
            );
        };
        let result = if let Some(elapsed) = elapsed {
            game.tick(elapsed, &mut self.state.rng)
        } else {
            match action {
                Some("start") => game.start(),
                Some("strikeIndex") => index
                    .ok_or_else(|| "请选择一个目标。".to_string())
                    .and_then(|index| game.strike_index(index).map(|_| ())),
                Some("strike") => point
                    .ok_or_else(|| "缺少槌击位置。".to_string())
                    .and_then(|(x, y)| game.strike(x, y).map(|_| ())),
                Some("finishRewardAnimation") => game.finish_reward_animation(),
                _ => Err("小游戏操作无效。".into()),
            }
        };
        if let Err(error) = result {
            return self.response(Some(("minigame_input", error)), vec![]);
        }
        self.state.revision += 1;
        if game.phase == HammerPhase::Finished {
            let reward_frame = game
                .reward
                .as_ref()
                .filter(|reward| reward.finished)
                .map(|_| json!(game));
            // 0045623E marks the loop finished, but 00455E78 still draws and
            // submits loss frame 33 before testing that flag. Settlement stays
            // here; the response carries only the already-completed draw.
            let loss_frame =
                (game.loss_frame == 33 && game.score < HammerGame::PASS_SCORE).then(|| json!(game));
            let score = game.score;
            let morality_delta = self.credit_hammer_reward();
            self.state.host_activity = None;
            self.state.pending = None;
            let mut events = vec![
                json!({"type":"minigameCompleted","game":"hammer","score":score,"moralityDelta":morality_delta,"rewardFrame":reward_frame,"lossFrame":loss_frame}),
            ];
            if let Err(error) = self.trigger_skills(2, &mut events).and_then(|_| {
                self.state
                    .vm
                    .as_mut()
                    .ok_or("Missing minigame continuation")?
                    .resume(VmInput::HostReturned { next_node: None })
            }) {
                self.block("minigame_continuation", error, Value::Null);
            } else {
                self.advance_vm(&mut events);
            }
            self.sync_player();
            return self.response(None, events);
        }
        self.credit_hammer_reward();
        self.refresh_host_activity();
        self.response(None, vec![])
    }

    pub(super) fn credit_hammer_reward(&mut self) -> i32 {
        let Some(HostActivity::Hammer { game }) = &self.state.host_activity else {
            return 0;
        };
        if game.reward.is_none()
            || !matches!(game.phase, HammerPhase::Reward | HammerPhase::Finished)
        {
            return 0;
        }
        let before = game.starting_morality;
        let after = game.final_morality(before).unwrap();
        if let Some(player) = &mut self.state.legacy_player
            && player.i16(0x4b6490).unwrap() != after
        {
            // Credit the fixed outcome from the game's starting value, so restoring
            // the count animation or skipping it cannot award the bonus again.
            player.set_i16(0x4b6490, after).unwrap();
            self.sync_player();
        }
        i32::from(after) - i32::from(before)
    }

    pub(super) fn resume_tracking(
        &mut self,
        elapsed: Option<u32>,
        action: Option<&str>,
        index: Option<usize>,
    ) -> GameResponse {
        if self.state.phase != "event" {
            return self.response(
                Some(("wrong_phase", "当前没有正在进行的小游戏。".into())),
                vec![],
            );
        }
        let mut first_visits = self.native_minigame_first_visits();
        let Some(HostActivity::Tracking { game }) = self.state.host_activity.as_mut() else {
            return self.response(
                Some(("wrong_minigame", "当前没有五物追踪游戏。".into())),
                vec![],
            );
        };
        let result = if let Some(elapsed) = elapsed {
            game.tick(elapsed, &mut self.state.rng)
        } else {
            match action {
                Some("start") => game.start(&mut self.state.rng),
                Some("help") => game.show_help(),
                Some("finishSummary") => game.finish_summary(),
                Some("startShuffle") => game.start_shuffle(&mut self.state.rng),
                Some("choose") => index
                    .ok_or_else(|| "请选择一个目标。".to_string())
                    .and_then(|index| game.choose(index).map(|_| ())),
                Some("cancelChoiceIdle") => game.cancel_choice_idle(),
                Some("nextRound") => game.next_round(&mut self.state.rng),
                Some("finishIdleAnimation") => {
                    game.finish_idle_animation();
                    Ok(())
                }
                Some("finishRewardAnimation") => game.finish_reward_animation(),
                _ => Err("小游戏操作无效。".into()),
            }
        };
        if let Err(error) = result {
            return self.response(Some(("minigame_input", error)), vec![]);
        }
        // 0x42940d follows the initial instruction-dialog return. Merely waiting
        // in Ready, unlike dismissing it, does not reach the original store.
        if game.phase != TrackingPhase::Ready {
            first_visits[1] = 0;
            self.state.minigame_first_visits = Some(first_visits);
        }
        self.state.revision += 1;
        if game.phase == TrackingPhase::Finished {
            let reward_frame = game
                .reward
                .as_ref()
                .filter(|reward| reward.finished)
                .map(|_| json!(game));
            let correct = game.correct;
            let player = self.state.legacy_player.as_mut().unwrap();
            let old = player.i16(0x4b6492).unwrap();
            let intelligence = game.final_intelligence(old).unwrap();
            player.set_i16(0x4b6492, intelligence).unwrap();
            self.state.host_activity = None;
            self.state.pending = None;
            let mut events = vec![
                json!({"type":"minigameCompleted","game":"tracking","correct":correct,"intelligenceDelta":intelligence-old,"rewardFrame":reward_frame}),
            ];
            if let Err(error) = self.trigger_skills(2, &mut events).and_then(|_| {
                self.state
                    .vm
                    .as_mut()
                    .ok_or("Missing minigame continuation")?
                    .resume(VmInput::HostReturned { next_node: None })
            }) {
                self.block("minigame_continuation", error, Value::Null);
            } else {
                self.advance_vm(&mut events);
            }
            self.sync_player();
            return self.response(None, events);
        }
        self.refresh_host_activity();
        self.response(None, vec![])
    }
}
