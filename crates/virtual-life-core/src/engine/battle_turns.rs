use super::*;

impl GameSession {
    pub(super) fn battle_rules(&self) -> Result<BattleRules, String> {
        serde_json::from_value(
            self.rules
                .as_ref()
                .and_then(|rules| rules.get("battle"))
                .ok_or("Missing original combat tables")?
                .clone(),
        )
        .map_err(|error| error.to_string())
    }
    pub(super) fn final_battle_rules(&self) -> Result<FinalBattleRules, String> {
        serde_json::from_value(
            self.rules
                .as_ref()
                .and_then(|rules| rules.get("finalBattle"))
                .ok_or("Missing original final-combat tables")?
                .clone(),
        )
        .map_err(|error| error.to_string())
    }

    pub(super) fn begin_battle(&mut self, events: &mut Vec<Value>) -> Result<(), String> {
        let rules = self.battle_rules()?;
        let persistent = self
            .state
            .battle_persistent
            .clone()
            .unwrap_or_else(|| BattlePersistent::new(&rules));
        let player = self
            .state
            .legacy_player
            .as_ref()
            .ok_or("Missing combat player")?;
        let life = player.life();
        let input = BattleInput {
            hp: player.i16(0x4b6486)?,
            max_hp: player.i16(0x4b6484)?,
            experience: player.i16(0x4b6488)?,
            money: player.i32(0x4b648a)?,
            sex: player.i16(0x4b6498)? as usize,
            stage: life.stage,
            career: life.profession,
            career_level: life.profession_level,
            life_level: life.life_level,
            stamina: player.i16(0x4b648e)?,
            intelligence: player.i16(0x4b6492)?,
            morality: player.i16(0x4b6490)?,
            charm: player.i16(0x4b6494)?,
            mission_kind: player.i16(0x4b64ce)?,
            mission_target: player.i16(0x4b64cc)?,
            god: player.i16(0x4b64d6)?,
            traveling: life.traveling,
            invulnerable: self.cheat_mode == Some(2),
            equipped: persistent.equipped_ids.clone(),
            carried: self.state.carried_equipment.clone(),
        };
        let game = BattleGame::new(input, persistent, &rules, &mut self.state.rng)?;
        if game.input.hp > 0 && game.mission_started {
            self.state
                .legacy_player
                .as_mut()
                .unwrap()
                .set_i16(0x4b64d0, 1)?;
        }
        if game.phase == BattlePhase::Finished {
            self.finish_battle(game, events)?;
        } else {
            self.state.host_activity = Some(HostActivity::Battle { game });
            self.refresh_host_activity();
        }
        Ok(())
    }
    pub(super) fn finish_battle(
        &mut self,
        game: BattleGame,
        events: &mut Vec<Value>,
    ) -> Result<(), String> {
        let result = game.return_code.ok_or("Original combat has not returned")?;
        // No bonus loop follows some defeats and mastered encounters. The
        // last combat submit still precedes cleanup and the resumed N1 code.
        let drawn_state = game
            .drawn_scene
            .as_ref()
            .map(|_| serde_json::to_value(&game).unwrap());
        if self.cheat_mode == Some(2) {
            self.cheat_mode = None;
        }
        let player = self
            .state
            .legacy_player
            .as_mut()
            .ok_or("Missing combat player")?;
        player.set_i16(0x4b6486, game.hp)?;
        player.set_i16(0x4b6488, game.experience as i16)?;
        player.set_i32(0x4b648a, game.money)?;
        player.add_i16(0x4b64bc, 1)?;
        if result == 1 {
            player.add_i16(0x4b64be, 1)?;
            player.add_i16(0x4b64f0, 1)?;
        }
        self.state.battle_persistent = Some(game.persistent);
        self.state.host_activity = None;
        self.state.pending = None;
        let mut completed = json!({"type":"battleCompleted","enemy":game.enemy,"result":result,"hp":game.hp,"money":game.money,"experience":game.experience});
        if let Some(state) = drawn_state {
            completed["drawnState"] = state;
        }
        events.push(completed);
        if game.hp > 0 {
            self.trigger_skills(0, events)?;
        }
        self.state
            .vm
            .as_mut()
            .ok_or("Missing combat event continuation")?
            .resume(VmInput::HostReturned { next_node: None })?;
        self.sync_player();
        self.advance_vm(events);
        Ok(())
    }
    /// The fourteen native liquidation rows (441860). All products and sums
    /// wrap at their original signed 32-bit width before division.
    pub(super) fn final_battle_input(&self) -> Result<FinalBattleInput, String> {
        let player = self
            .state
            .legacy_player
            .as_ref()
            .ok_or("Missing final combat player")?;
        let life = player.life();
        let rules = self.rules.as_ref().ok_or("Missing original rules")?;
        let final_rules = &rules["finalBattle"];
        let housing: HousingCatalog =
            serde_json::from_value(rules["housing"].clone()).map_err(|error| error.to_string())?;
        let salary = if life.profession < 0 {
            0
        } else {
            rules["baseSalaries"]
                .get(life.profession as usize)
                .and_then(Value::as_i64)
                .ok_or("Missing final career salary")? as i32
        };
        let mut home = 0i32;
        if self.state.housing.style >= 0 {
            let style = self.state.housing.style as usize;
            home = housing
                .styles
                .get(style)
                .ok_or("Invalid final house style")?
                .price;
            for index in 0..self.state.housing.furniture.max(0) as usize {
                home = home.wrapping_add(
                    final_rules["furnitureValues"][style][index]
                        .as_i64()
                        .ok_or("Missing final furniture value")? as i32,
                );
            }
        }
        let progress = self.state.housing.investment_stage.saturating_sub(1) as usize;
        let mut investments = 0i32;
        for row in housing.investment_rows.iter().take(progress / 3) {
            for value in &row[..3] {
                investments = investments.wrapping_add(*value);
            }
        }
        if !progress.is_multiple_of(3) {
            let row = housing
                .investment_rows
                .get(progress / 3)
                .ok_or("Invalid final investment stage")?;
            for value in row.iter().take(progress % 3) {
                investments = investments.wrapping_add(*value);
            }
        }
        let spouse = if self.state.spouse_index < 0 {
            0
        } else {
            final_rules["spouseValues"][self.state.spouse_index as usize]
                .as_i64()
                .ok_or("Missing final spouse value")? as i32
        };
        let wins = self.state.battle_persistent.as_ref().map_or(0, |state| {
            state
                .enemies
                .iter()
                .fold(0i32, |sum, enemy| sum.wrapping_add(i32::from(enemy.wins)))
        });
        let valuation = [
            player.i32(0x4b648a)?,
            salary.wrapping_mul(3),
            home.wrapping_mul(2) / 10,
            investments.wrapping_mul(2) / 10,
            spouse / 10,
            i32::from(life.profession_level) * 1000,
            i32::from(life.life_level) * 80,
            i32::from(player.i16(0x4b6492)?) * 10,
            i32::from(player.i16(0x4b6490)?) * 10,
            i32::from(player.i16(0x4b6494)?) * 10,
            i32::from(player.i16(0x4b648e)?) * 10,
            wins.wrapping_mul(500),
            i32::from(player.i16(0x4b64f2)?),
            i32::from(player.i16(0x4b64e2)?) / 2 + i32::from(player.i16(0x4b64d4)?) / 2,
        ];
        Ok(FinalBattleInput {
            sex: player.i16(0x4b6498)? as usize,
            career: life.profession,
            life_level: life.life_level,
            equipped_count: self.state.battle_persistent.as_ref().map_or(0, |state| {
                state.equipped_ids.iter().filter(|&&id| id != -1).count() as i16
            }),
            valuation,
        })
    }
    pub(super) fn begin_final_battle(&mut self) -> Result<(), String> {
        let rules = self.final_battle_rules()?;
        self.state
            .legacy_player
            .as_mut()
            .ok_or("Missing final combat player")?
            .update_skills()?;
        let game = FinalBattleGame::new(self.final_battle_input()?, &rules)?;
        self.state
            .legacy_player
            .as_mut()
            .unwrap()
            .set_i32(0x4b648a, game.money)?;
        self.state.host_activity = Some(HostActivity::FinalBattle { game });
        self.sync_player();
        self.refresh_host_activity();
        Ok(())
    }
    pub(super) fn resume_battle(
        &mut self,
        elapsed_ms: Option<u32>,
        action: Option<&str>,
        index: Option<usize>,
        pointer: Option<crate::battle::BattlePointerSample>,
    ) -> GameResponse {
        let Some(mut activity) = self.state.host_activity.clone() else {
            return self.response(
                Some(("wrong_phase", "当前没有正在进行的战斗。".into())),
                vec![],
            );
        };
        let mut advanced = elapsed_ms.is_some();
        let result = match &mut activity {
            HostActivity::Battle { game } => {
                if let Some(elapsed) = elapsed_ms {
                    game.tick_with_pointer(elapsed, &mut self.state.rng, pointer);
                    Ok(())
                } else {
                    match action {
                        Some("continue" | "start")
                            if game.help && game.help_caller_clock.is_some() =>
                        {
                            // Legacy synchronous aliases can finish a helper entered
                            // through queued UI input. Resume its suspended caller
                            // through the same iteration, including the last submit.
                            let result = game.request_help_next();
                            if result.is_ok() {
                                game.tick(0, &mut self.state.rng);
                                advanced = true;
                            }
                            result
                        }
                        Some("continue" | "start") => game.start(),
                        Some("requestStart") => game.request_start(),
                        Some("requestHelp") => game.request_help(),
                        Some("requestHelpNext") => game.request_help_next(),
                        Some("selectCard") => index
                            .ok_or("请选择卡片。".into())
                            .and_then(|index| game.select_card(index)),
                        Some("hoverCard") => game.hover_card(index),
                        Some("attack") => game.attack(),
                        Some("help") => game.show_help(),
                        Some("finishRewardAnimation") => {
                            game.skip_reward();
                            Ok(())
                        }
                        _ => Err("未知的战斗操作。".into()),
                    }
                }
            }
            HostActivity::FinalBattle { game } => match self.final_battle_rules() {
                Ok(rules) => {
                    if let Some(elapsed) = elapsed_ms {
                        game.tick(elapsed, &rules, &mut self.state.rng)
                    } else {
                        game.action(action.unwrap_or(""), index, &rules)
                    }
                }
                Err(error) => Err(error),
            },
            _ => Err("当前没有正在进行的战斗。".into()),
        };
        if let Err(error) = result {
            return self.response(Some(("battle_input", error)), vec![]);
        }
        let mut events = vec![];
        if advanced
            && let HostActivity::Battle { game } = &activity
            && game.help_backdrop.is_some()
        {
            events.push(json!({"type":"battleHelpReturned","drawnState":game}));
        }
        self.state.revision += 1;
        match activity {
            HostActivity::Battle { game } if game.phase == BattlePhase::Finished => {
                if let Err(error) = self.finish_battle(game, &mut events) {
                    self.block("battle_continuation", error, Value::Null);
                }
            }
            HostActivity::FinalBattle { game } => {
                self.state
                    .legacy_player
                    .as_mut()
                    .unwrap()
                    .set_i32(0x4b648a, game.money)
                    .unwrap();
                if game.finished {
                    // 0044533C still submits the terminal combat surface. The
                    // domain continuation is immediate; only presentation owns
                    // the retained draw and native palette/destruction barrier.
                    events.push(json!({"type":"finalBattleCompleted","drawnState":game,"elapsedMs":elapsed_ms.unwrap_or(0)}));
                    if let Err(error) = self.complete_final_battle(game.hp > 0, &mut events) {
                        self.block("final_battle_continuation", error, Value::Null);
                    }
                } else {
                    self.state.host_activity = Some(HostActivity::FinalBattle { game });
                    self.refresh_host_activity();
                }
            }
            activity => {
                self.state.host_activity = Some(activity);
                self.refresh_host_activity();
            }
        }
        self.sync_player();
        self.response(None, events)
    }

    /// Continuation after FUN_00443b40. Defeat reincarnates after the ending;
    /// victory adds the original FUN_0041c040 yes/no choice.
    pub fn complete_final_battle(
        &mut self,
        victory: bool,
        events: &mut Vec<Value>,
    ) -> Result<(), String> {
        self.state
            .legacy_player
            .as_mut()
            .ok_or("Missing final-battle player")?
            .update_skills()?;
        let rules: EndingSummaryRules = serde_json::from_value(
            self.rules
                .as_ref()
                .and_then(|rules| rules.get("endingSummary"))
                .ok_or("Missing original ending-summary tables")?
                .clone(),
        )
        .map_err(|error| error.to_string())?;
        let player = self.state.legacy_player.as_ref().unwrap();
        let stage = player.life().stage;
        let career = player.i16(0x4b64a2)?;
        // The native constructor returns false outside stages 5/6, or when an
        // unemployed player's edm00/eum00 resources cannot be loaded. Its caller
        // proceeds directly to the movie, rather than blocking the ending.
        let summary = if stage == 5 || (stage == 6 && (0..26).contains(&career)) {
            Some(EndingSummary::new(
                victory,
                player.i16(0x4b6498)? as usize,
                stage,
                career,
                &self.ending_history(),
                &rules,
            )?)
        } else {
            None
        };
        let epilogue: EpilogueRules = serde_json::from_value(
            self.rules
                .as_ref()
                .and_then(|rules| rules.get("epilogue"))
                .ok_or("Missing original epilogue tables")?
                .clone(),
        )
        .map_err(|error| error.to_string())?;
        self.state.vm = None;
        self.state.pending_allocation = None;
        self.state.action_queue.clear();
        self.state.turn_in_progress = false;
        self.state.deferred_map_effects.clear();
        self.state.pending_mission_letter = None;
        self.state.pending_level_loss = None;
        self.state.host_activity = Some(HostActivity::Ending {
            flow: EndingFlow::new(victory, summary, &epilogue),
        });
        self.sync_player();
        events.push(json!({"type":"lifeCompleted","victory":victory,"stats":self.state.stats,"life":self.state.legacy_player.as_ref().unwrap().life()}));
        self.refresh_host_activity();
        Ok(())
    }
}
