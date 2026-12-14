use super::*;

impl GameSession {
    pub(super) fn begin_relationship(&mut self, events: &mut Vec<Value>) -> Result<(), String> {
        let rules: RelationshipRules = serde_json::from_value(
            self.rules
                .as_ref()
                .and_then(|rules| rules.get("relationships"))
                .ok_or("Missing original relationship tables")?
                .clone(),
        )
        .map_err(|error| error.to_string())?;
        let player = self.state.legacy_player.as_mut().unwrap();
        let target = player.i16(0x4b64cc)?;
        let mission = player.i16(0x4b64ce)? == 12;
        if target != -1 && mission {
            player.set_i32(0x4b64d0, 1)?;
        }
        let state = RelationshipState {
            sex: player.i16(0x4b6498)? as u8,
            stage: player.life().stage,
            money: player.i32(0x4b648a)?,
            charm: player.i16(0x4b6494)?,
            romance: player.i16(0x4b6496)?,
            contacts: self
                .state
                .relationship_candidates
                .as_slice()
                .try_into()
                .map_err(|_| "Invalid original contact storage")?,
            new_targets: self.state.relationship_new_targets,
            dating_target: self.state.dating_target,
            spouse: self.state.spouse_index,
            gift_level: self.state.gift_level,
        };
        let house =
            RelationshipHouse::new(&rules, state, target > 0 && mission, &mut self.state.rng)?;
        let finished = house.phase == RelationshipPhase::Finished;
        self.state.host_activity = Some(HostActivity::Relationship { house });
        if finished {
            self.finish_relationship(events)?;
        } else {
            self.refresh_host_activity();
        }
        Ok(())
    }

    pub(super) fn sync_relationship(&mut self) -> Result<(), String> {
        let Some(HostActivity::Relationship { house }) = self.state.host_activity.as_ref() else {
            return Err("Missing relationship activity".into());
        };
        let player = self.state.legacy_player.as_mut().unwrap();
        player.set_i32(0x4b648a, house.state.money)?;
        player.set_i16(0x4b6494, house.state.charm)?;
        player.set_i16(0x4b6496, house.state.romance)?;
        self.state.relationship_candidates = house.state.contacts.to_vec();
        self.state.relationship_new_targets = house.state.new_targets;
        self.state.dating_target = house.state.dating_target;
        self.state.spouse_index = house.state.spouse;
        self.state.gift_level = house.state.gift_level;
        self.sync_player();
        Ok(())
    }

    pub(super) fn finish_relationship(&mut self, events: &mut Vec<Value>) -> Result<(), String> {
        self.sync_relationship()?;
        let Some(HostActivity::Relationship { house }) = self.state.host_activity.as_ref() else {
            unreachable!()
        };
        let nodes = house.event_nodes()?;
        let kind = house.return_kind;
        if (1..=3).contains(&kind) {
            let year = &mut self.state.relationship_years[usize::from(kind - 1)];
            if year.is_none() {
                *year = Some(self.state.legacy_player.as_ref().unwrap().life().year);
            }
        }
        events.push(json!({"type":"relationshipCompleted","returnKind":kind,"eventNodes":nodes}));
        self.state.host_activity = None;
        self.state.pending = None;
        self.state.scene = json!({});
        self.state
            .vm
            .as_mut()
            .ok_or("Missing relationship continuation")?
            .resume_relationship(nodes, kind)?;
        self.advance_vm(events);
        Ok(())
    }

    pub(super) fn resume_relationship(
        &mut self,
        elapsed: Option<u32>,
        action: Option<&str>,
        index: Option<usize>,
        hover_index: Option<usize>,
    ) -> GameResponse {
        if self.state.phase != "event" {
            return self.response(
                Some(("wrong_phase", "当前没有正在进行的感情事件。".into())),
                vec![],
            );
        }
        let Some(HostActivity::Relationship { house }) = self.state.host_activity.as_mut() else {
            return self.response(
                Some(("wrong_relationship", "当前没有正在进行的感情事件。".into())),
                vec![],
            );
        };
        let missing = || "请选择一个人物或答案。".to_string();
        let result = if let Some(elapsed) = elapsed {
            house.tick(elapsed, hover_index, &mut self.state.rng)
        } else {
            match action {
                Some("meet") => house.meet(),
                Some("dates") => house.dates(),
                Some("marriages") => house.marriages(),
                Some("selectOffer" | "releaseOffer") => {
                    index.ok_or_else(missing).and_then(|index| {
                        if let Some(offer) = if action == Some("selectOffer") {
                            Some(index)
                        } else {
                            hover_index
                        } {
                            house.hover(offer, &mut self.state.rng)?;
                        }
                        house.select_offer(index)
                    })
                }
                Some("answer") => index.ok_or_else(missing).and_then(|index| {
                    house.answer(index, &mut self.state.rng)?;
                    // 0043913B samples hover after settling the answer and rebuilding offers.
                    if house.phase == RelationshipPhase::Meet
                        && let Some(offer @ 0..=3) = hover_index
                    {
                        house.hover(offer, &mut self.state.rng)?;
                    }
                    Ok(())
                }),
                Some("advanceNotice") => house.advance_notice(),
                Some("retryNotice") => house.advance_notice().and_then(|()| {
                    if house.phase == RelationshipPhase::Meet {
                        // 00438AA7 clears the notice before the portrait checks.
                        if let Some(offer @ 0..=3) = hover_index {
                            house.hover(offer, &mut self.state.rng)?;
                        }
                        if let Some(offer @ 0..=3) = index {
                            house.select_offer(offer)?;
                        }
                    }
                    Ok(())
                }),
                Some("selectDate") => index
                    .ok_or_else(missing)
                    .and_then(|index| house.select_date(index)),
                Some("selectMarriage") => index
                    .ok_or_else(missing)
                    .and_then(|index| house.select_marriage(index)),
                Some("reject") => house.reject_selection(),
                Some("confirm") => house.confirm_selection(),
                Some("close") => {
                    house.close();
                    Ok(())
                }
                _ => Err("感情事件操作无效。".into()),
            }
        };
        if let Err(error) = result {
            return self.response(Some(("relationship_input", error)), vec![]);
        }
        let finished = house.phase == RelationshipPhase::Finished;
        let mut events = Vec::new();
        self.state.revision += 1;
        if let Err(error) = self.sync_relationship() {
            self.block("relationship_state", error, Value::Null);
        } else if finished {
            if let Err(error) = self.finish_relationship(&mut events) {
                self.block("relationship_continuation", error, Value::Null);
            }
        } else {
            self.refresh_host_activity();
        }
        self.response(None, events)
    }
}
