//! Application-lifetime native controls and read-only presentation context.
use super::*;

impl GameSession {
    /// The original srand(time(NULL)) runs once at application startup.
    /// Keeping the guard outside State prevents a load/new life from reseeding.
    pub fn initialize_rng(&mut self, seed: u64) {
        if !self.rng_initialized {
            self.state.rng = ReplayRng::new(seed);
            self.rng_initialized = true;
        }
    }

    pub fn can_choose_die(&self) -> bool {
        self.cheat_mode == Some(0)
            || (self.state.spirits.active == Some(0)
                && self
                    .state
                    .legacy_player
                    .as_ref()
                    .is_some_and(|player| !player.life().traveling))
    }

    pub(super) fn apply_cheat(&mut self, code: &str) -> Result<Vec<Value>, String> {
        if self.state.phase != "playing"
            || self.state.turn_in_progress
            || self.state.host_activity.is_some()
            || self.state.vm.is_some()
        {
            return Err("秘技只能在地图等待操作时输入。".into());
        }
        let id = [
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
        ]
        .iter()
        .position(|candidate| *candidate == code)
        .ok_or("未知的原版秘技。")?;
        let player = self.state.legacy_player.as_mut().ok_or("尚未开始人生。")?;
        match id {
            1 => player.add_i32(0x4b648a, 10_000)?,
            3 => player.set_i16(0x4b6486, player.i16(0x4b6484)?)?,
            4 => player.add_i16(0x4b6488, 100)?,
            5 => player.add_i16(0x4b6490, 100)?,
            6 => player.add_i16(0x4b6492, 100)?,
            7 => player.add_i16(0x4b6494, 100)?,
            8 => player.add_i16(0x4b648e, 100)?,
            _ => {}
        }
        player.clamp_stats()?;
        // All ten codes replace the single original global cheat selector.
        self.cheat_mode = matches!(id, 0 | 2 | 9).then_some(id as u8);
        self.sync_player();
        self.state.revision += 1;
        Ok(vec![
            json!({"type":"cheatActivated","code":code,"context":self.presentation_context()}),
        ])
    }

    pub(super) fn career_eligible(&self, career: &CareerRule) -> bool {
        let Some(player) = self.state.legacy_player.as_ref() else {
            return false;
        };
        if self.cheat_mode == Some(9) {
            player.life().profession != career.id as i16
                && self
                    .state
                    .career_levels
                    .get(career.id)
                    .is_some_and(|rank| *rank != 5)
        } else {
            career
                .eligible(player, &self.state.career_levels)
                .unwrap_or(false)
        }
    }

    pub(super) fn career_visit_count(&self) -> u8 {
        self.state
            .career_visits
            .or_else(|| {
                self.state
                    .native_save_backing
                    .as_ref()?
                    .get(0x1dd8)
                    .copied()
            })
            .unwrap_or(0)
    }

    pub(super) fn has_visited_school_exam(&self) -> bool {
        self.state.school_exam_visited.unwrap_or_else(|| {
            self.state
                .native_save_backing
                .as_ref()
                .and_then(|bytes| bytes.get(0x1dd9))
                .is_some_and(|value| *value != 0)
        })
    }

    /// Read-only fallback retains exact serialization of older browser captures.
    pub(super) fn native_minigame_first_visits(&self) -> [i32; 2] {
        self.state.minigame_first_visits.unwrap_or_else(|| {
            [0x1dcc, 0x1dd0].map(|offset| {
                self.state
                    .native_save_backing
                    .as_ref()
                    .and_then(|bytes| bytes.get(offset..offset + 4))
                    .and_then(|bytes| bytes.try_into().ok())
                    .map(i32::from_le_bytes)
                    .unwrap_or(1)
            })
        })
    }

    /// 0x42e400 consumes ilovework even when leaving without choosing a job.
    pub(super) fn finish_career_visit(&mut self) {
        // Old browser captures can resume inside this window without running
        // begin_career, so apply the original entry clamp before its exit rule.
        let visits = self.career_visit_count().min(2);
        let employed = self
            .state
            .legacy_player
            .as_ref()
            .is_some_and(|player| player.life().profession != -1);
        self.state.career_visits = Some(if employed {
            visits.wrapping_add(1)
        } else {
            visits.max(1)
        });
        if self.cheat_mode == Some(9) {
            self.cheat_mode = None;
        }
    }

    pub(super) fn stage_turn_limit(&self, stage: i16) -> Option<i64> {
        if stage == 6 {
            return self
                .state
                .legacy_player
                .as_ref()?
                .i16(0x4b64e6)
                .ok()
                .filter(|turns| *turns > 0)
                .map(|turns| i64::from(turns) * 20);
        }
        self.rules
            .as_ref()?
            .get("stages")?
            .as_array()?
            .iter()
            .find(|item| item["id"].as_i64() == Some(i64::from(stage)))?["stageTurns"]
            .as_i64()
    }

    pub fn presentation_context(&self) -> Value {
        json!({"mapId":self.state.map_id,"tileId":self.state.tile_id,"player":self.state.player,
            "stats":self.state.legacy_player.as_ref().map(LegacyPlayer::stats).unwrap_or_else(||self.state.stats.clone()),
            "life":self.state.legacy_player.as_ref().map(LegacyPlayer::life),
            "mapFacing":self.state.map_facing,"spirits":self.state.spirits,"cheatMode":self.cheat_mode,
            "mapDecorations":self.state.map_decorations})
    }

    /// 0x41a4a0 subtracts the current landing turn only for the initial letter.
    /// Reading this view does not create an activity, consume RNG or advance time.
    pub fn mission_letter_view(&self, accepting: bool) -> Option<MissionLetterView> {
        let mission = self.state.active_mission.as_ref()?;
        let condition = self.state.active_condition.as_ref()?;
        let player = self.state.legacy_player.as_ref()?;
        let text =
            super::mission_letters::MISSION_LETTERS.get(usize::try_from(mission.index).ok()?)?;
        Some(MissionLetterView {
            index: mission.index,
            text: (*text).into(),
            remaining_turns: condition.deadline
                - i32::from(player.i16(0x4b64aa).ok()?)
                - i32::from(accepting),
        })
    }

    pub(super) fn career_change_event(
        &mut self,
        career: i16,
        before_career: i16,
        before_context: Value,
        events: &mut Vec<Value>,
    ) {
        let mut event = json!({"type":"careerChanged","career":career,"beforeCareer":before_career,"afterCareer":career,"beforeContext":before_context,"afterContext":self.presentation_context()});
        if self.state.turn_in_progress {
            if let Some(previous) = self.state.deferred_map_effects.first() {
                event["beforeCareer"] = previous["beforeCareer"].clone();
                event["beforeContext"] = previous["beforeContext"].clone();
            }
            self.state.deferred_map_effects = vec![event];
        } else {
            events.push(event);
        }
    }

    pub(super) fn experience_level_event(&self, before: i16, cause: &str, events: &mut Vec<Value>) {
        let Some(player) = self.state.legacy_player.as_ref() else {
            return;
        };
        let after = player.life().life_level;
        if before != after {
            events.push(json!({"type":"experienceLevelChanged","beforeLevel":before,
                "afterLevel":after,"cause":cause,"context":self.presentation_context()}));
        }
    }
}

#[cfg(all(test, framework_regression))]
crate::regression!("engine/runtime_rules");
