use super::*;

impl GameSession {
    /// FUN_00414830 / FUN_0041b0c0 initialize the two school-history entries.
    pub(super) fn initial_life_history() -> [Vec<i32>; 16] {
        let mut history = std::array::from_fn(|_| Vec::new());
        history[1].push(2016);
        history[2].push(2019);
        history
    }
    /// FUN_004159a0 records these values before entering the final battle.
    pub fn prepare_final_history(&mut self) -> Result<(), String> {
        let player = self
            .state
            .legacy_player
            .as_ref()
            .ok_or("Missing final-battle player")?;
        let history = self
            .state
            .life_history
            .get_or_insert_with(Self::initial_life_history);
        history[14].push(i32::from(player.i16(0x4b64f0)?).min(99));
        history[15].push(i32::from(player.life().year));
        Ok(())
    }
    pub(super) fn ending_history(&self) -> [Vec<i32>; 16] {
        let mut history = self
            .state
            .life_history
            .clone()
            .unwrap_or_else(Self::initial_life_history);
        history[7] = self
            .state
            .promotion_years
            .iter()
            .copied()
            .map(i32::from)
            .collect();
        history[8] = self
            .state
            .housing
            .purchase_years
            .iter()
            .copied()
            .map(i32::from)
            .collect();
        for (index, year) in [11, 12, 10].into_iter().zip(self.state.relationship_years) {
            history[index] = year.into_iter().map(i32::from).collect();
        }
        history
    }

    /// State outside the packed character that FUN_0041b0c0 resets. Rank-five
    /// careers and fully mastered skills survive; belongings and history do not.
    pub(super) fn reincarnate(&mut self, events: &mut Vec<Value>) -> Result<(), String> {
        self.state
            .legacy_player
            .as_mut()
            .ok_or("Missing reincarnation player")?
            .reincarnate()?;
        // Original 00414690 resets native-only visits and all ten carried slots.
        self.state.native_save_backing = None;
        for rank in &mut self.state.career_levels {
            if *rank < 5 {
                *rank = 1;
            }
        }
        self.state.inventory = Inventory::default();
        self.state.career_history.clear();
        self.state.promotion_years.clear();
        self.state.shop_visits = 0;
        self.state.career_visits = None;
        self.state.school_exam_visited = None;
        // Original reincarnation writes 1 at 0x41b25c / 0x41b262.
        self.state.minigame_first_visits = Some([1, 1]);
        self.state.spouse_index = -1;
        self.state.relationship_candidates.fill(-1);
        self.state.gift_level = 1;
        self.state.fortune_visits = 0;
        self.state.relationship_new_targets.fill(-1);
        self.state.dating_target = -1;
        self.state.relationship_years = [None; 3];
        self.state.known_equipment.fill(EquipmentKnowledge {
            learned: false,
            level: 0,
        });
        self.state
            .carried_equipment
            .fill(EquipmentSlot { id: -1, level: 0 });
        self.state.first_equipment_visit = true;
        self.state.housing = HousingState::default();
        self.state.active_mission = None;
        self.state.active_condition = None;
        self.state.last_mission_stat_threshold = None;
        self.state.battle_persistent = None;
        self.state.life_history = Some(Self::initial_life_history());
        self.state.pending_allocation = None;
        self.state.host_activity = None;
        self.state.pending = None;
        self.state.vm = None;
        self.state.travel_origin = None;
        self.state.travel_origin_camera = None;
        self.state.study_origin = None;
        self.state.action_queue.clear();
        self.state.queued_die = None;
        self.state.turn_in_progress = false;
        self.state.deferred_map_effects.clear();
        self.state.pending_mission_letter = None;
        self.state.pending_level_loss = None;
        self.state.spirits.active = None;
        self.state.spirits.expires_turn = 0;
        self.state.last_roll_steps = 0;
        self.transition_stage(2, events)?;
        self.refresh_spirit_positions(events)?;
        self.state
            .legacy_player
            .as_mut()
            .unwrap()
            .set_i16(0x4b64d6, -1)?;
        self.state.legacy_player.as_mut().unwrap().update_skills()?;
        self.sync_player();
        self.state.phase = "playing".into();
        self.state.message = "新的人生开始了。".into();
        events.push(json!({"type":"reincarnated","incarnation":self.state.legacy_player.as_ref().unwrap().life().incarnation}));
        Ok(())
    }

    pub(super) fn resume_ending(
        &mut self,
        elapsed_ms: Option<u32>,
        action: Option<&str>,
        index: Option<usize>,
    ) -> GameResponse {
        let Some(HostActivity::Ending { mut flow }) = self.state.host_activity.clone() else {
            return self.response(
                Some(("wrong_phase", "当前没有正在播放的人生结局。".into())),
                vec![],
            );
        };
        let mut events = Vec::new();
        if flow.phase == EndingPhase::Reincarnation && action == Some("choose") {
            match index {
                Some(0) => {
                    if let Err(error) = self.reincarnate(&mut events) {
                        self.block("reincarnation", error, Value::Null);
                    }
                }
                Some(1) => {
                    self.state.host_activity = None;
                    self.state.pending = None;
                    self.state.phase = "completed".into();
                    self.state.message = "这段人生已经圆满结束。".into();
                    events.push(json!({"type":"gameCompleted"}));
                }
                _ => {
                    return self.response(
                        Some(("ending_input", "请选择继续新的人生或结束游戏。".into())),
                        vec![],
                    );
                }
            }
        } else {
            if let Some(elapsed_ms) = elapsed_ms {
                let rules = self
                    .rules
                    .as_ref()
                    .and_then(|rules| rules.get("epilogue"))
                    .ok_or("Missing original epilogue tables")
                    .and_then(|value| {
                        serde_json::from_value::<EpilogueRules>(value.clone())
                            .map_err(|_| "Invalid original epilogue tables")
                    });
                let rules = match rules {
                    Ok(rules) => rules,
                    Err(error) => {
                        return self.response(Some(("ending_rules", error.into())), vec![]);
                    }
                };
                flow.tick(elapsed_ms, &rules);
            } else if let Some(action) = action
                && let Err(error) = flow.action(action)
            {
                return self.response(Some(("ending_input", error)), vec![]);
            }
            if flow.phase == EndingPhase::Finished {
                if let Err(error) = self.reincarnate(&mut events) {
                    self.block("reincarnation", error, Value::Null);
                }
            } else {
                self.state.host_activity = Some(HostActivity::Ending { flow });
                self.refresh_host_activity();
            }
        }
        self.state.revision += 1;
        self.response(None, events)
    }
}
