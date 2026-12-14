use super::*;

impl GameSession {
    pub(super) fn exam_questions(&self) -> Result<Vec<ExamQuestion>, String> {
        let records = self
            .questionnaires
            .as_ref()
            .and_then(|data| data["highTest"].get("records"))
            .ok_or("缺少原版高考题库。")?;
        serde_json::from_value(records.clone()).map_err(|error| error.to_string())
    }

    pub(super) fn begin_school_exam(&mut self) -> Result<(), String> {
        let questions = self.exam_questions()?;
        let exam = SchoolExam::new(&questions, &mut self.state.rng)?;
        self.state.host_activity = Some(HostActivity::SchoolExam { exam });
        self.refresh_host_activity();
        Ok(())
    }

    pub(super) fn begin_competition(&mut self, turn_outcome: TurnOutcome) -> Result<(), String> {
        let data = self
            .rules
            .as_ref()
            .and_then(|rules| rules.get("competition"))
            .ok_or("缺少原版学生大赛规则。")?;
        let rules: CompetitionRules =
            serde_json::from_value(data.clone()).map_err(|error| error.to_string())?;
        let player = self.state.legacy_player.as_ref().unwrap();
        let game = StudentCompetition::new(
            player.life().stage,
            player.i16(0x4b6498)? as usize,
            self.state.player.as_ref().unwrap().name.clone(),
            player.i16(0x4b6494)?,
            player.i16(0x4b648e)?,
            rules,
        );
        self.state.host_activity = Some(HostActivity::Competition { game, turn_outcome });
        self.refresh_host_activity();
        Ok(())
    }

    pub(super) fn resume_competition(
        &mut self,
        elapsed: Option<u32>,
        action: Option<&str>,
        index: Option<usize>,
    ) -> GameResponse {
        if elapsed.is_some_and(|ms| ms > 60000) {
            return self.response(
                Some(("competition_time", "比赛时间步长无效。".into())),
                vec![],
            );
        }
        let questions = if matches!(action, Some("choose" | "answer")) {
            match self.exam_questions() {
                Ok(questions) => questions,
                Err(error) => return self.response(Some(("competition_questions", error)), vec![]),
            }
        } else {
            Vec::new()
        };
        let Some(HostActivity::Competition { game, turn_outcome }) =
            self.state.host_activity.as_mut()
        else {
            return self.response(
                Some(("wrong_competition", "当前没有学生大赛。".into())),
                vec![],
            );
        };
        let previous_phase = game.phase;
        let mut award_frame = None;
        let result = if let Some(ms) = elapsed {
            game.tick_with_award_frame(ms, &mut self.state.rng)
                .map(|frame| {
                    award_frame = frame;
                })
        } else {
            match action {
                Some("continue") => game.continue_action(&mut self.state.rng),
                Some("choose") => index
                    .ok_or("请选择比赛项目。".into())
                    .and_then(|index| game.select(index, &questions, &mut self.state.rng)),
                Some("answer") => index
                    .ok_or("请选择答案。".into())
                    .and_then(|index| game.answer(index, &questions, &mut self.state.rng)),
                Some("left") => game.running_input(true, false),
                Some("right") => game.running_input(false, true),
                _ => Err("比赛操作无效。".into()),
            }
        };
        if let Err(error) = result {
            return self.response(Some(("competition_input", error)), vec![]);
        }
        let mut events = Vec::new();
        let finished = game.phase == CompetitionPhase::Finished;
        let outcome = turn_outcome.clone();
        if game.phase != previous_phase {
            // The contest loop submits the last podium drawing before the caller
            // loads the award or leaves the activity. Keep that drawing even when
            // a prize-free finish clears the pending activity in this command.
            let podium = match previous_phase {
                CompetitionPhase::Beauty => game.beauty.as_ref().map(|contest| json!(contest)),
                CompetitionPhase::Running => game.running.as_ref().map(|contest| json!(contest)),
                _ => None,
            };
            if let Some(state) = podium {
                events.push(
                    json!({"type":"competitionPodiumFrame","phase":previous_phase,
                    "state":state,"clockMs":game.clock_ms}),
                );
            }
        }
        if let Some(frame) = award_frame {
            events.push(json!({"type":"competitionAwardFrame","phase":frame.phase,
                "animation":frame.animation,"clockMs":frame.clock_ms,"completed":finished}));
        }
        if let Some(prize) = game.take_prize() {
            let player = self.state.legacy_player.as_mut().unwrap();
            player
                .set_i32(0x4b648a, player.i32(0x4b648a).unwrap().wrapping_add(prize))
                .unwrap();
            events.push(json!({"type":"competitionPrize","amount":prize,"place":game.place}));
        }
        if finished {
            events.push(json!({"type":"competitionCompleted","selected":game.selected,"place":game.place,"prize":game.prize}));
            self.state.host_activity = None;
            self.state.pending = None;
            self.state.scene = json!({});
            self.finish_turn_transitions(outcome, &mut events);
        } else {
            self.refresh_host_activity();
        }
        self.state.revision += 1;
        self.sync_player();
        self.response(None, events)
    }

    pub(super) fn complete_school_exam(
        &mut self,
        result: u8,
        events: &mut Vec<Value>,
    ) -> Result<(), String> {
        if result > 2 {
            return Err("Invalid original exam result".into());
        }
        // 0x43f100 sets this after every visit, including declining the exam.
        self.state.school_exam_visited = Some(true);
        let stage = self.state.legacy_player.as_ref().unwrap().life().stage;
        if stage == 3 && result > 0 {
            self.state.study_origin = Some(MapPosition {
                map_id: self.state.map_id.clone().unwrap(),
                tile_id: self.state.tile_id.unwrap(),
                facing: self.state.map_facing,
            });
        }
        if result == 2 {
            self.state
                .legacy_player
                .as_mut()
                .unwrap()
                .set_i16(0x4b64b8, 1)?;
        }
        let next = match result {
            0 => 6,
            1 => 5,
            2 => 4,
            _ => return Err("Invalid original exam result".into()),
        };
        self.transition_stage(next, events)?;
        if self.state.host_activity.is_none() {
            self.refresh_spirit_positions(events)?;
            self.state.legacy_player.as_mut().unwrap().update_skills()?;
            self.sync_player();
            self.state.phase = "playing".into();
        }
        Ok(())
    }
}
