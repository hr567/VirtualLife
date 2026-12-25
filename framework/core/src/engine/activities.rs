//! Original native activity entry, update and settlement.
use super::*;

impl GameSession {
    pub(super) fn resume_event(&mut self, input: VmInput) -> GameResponse {
        if self.state.phase != "event" {
            return self.response(
                Some(("wrong_phase", "当前没有可继续的事件。".into())),
                vec![],
            );
        }
        if self.state.host_activity.is_some() {
            return self.resume_host_activity(input);
        }
        let Some(vm) = &mut self.state.vm else {
            return self.response(
                Some(("missing_event", "当前事件状态不存在。".into())),
                vec![],
            );
        };
        if let Err(error) = vm.resume(input) {
            return self.response(Some(("invalid_event_input", error)), vec![]);
        }
        self.state.pending = None;
        self.state.revision += 1;
        let mut events = Vec::new();
        self.advance_vm(&mut events);
        self.response(None, events)
    }

    pub(super) fn begin_stat_shop(&mut self) -> Result<(), String> {
        let player = self.state.legacy_player.as_ref().ok_or("No player")?;
        let young = player.life().stage <= 3;
        let groups = self
            .rules
            .as_ref()
            .and_then(|rules| rules.get("statShops"))
            .and_then(|shops| shops.get(if young { "young" } else { "adult" }))
            .ok_or("缺少原版商店商品表。")?;
        let groups: Vec<Vec<StatShopItem>> =
            serde_json::from_value(groups.clone()).map_err(|error| error.to_string())?;
        self.state.shop_visits = (self.state.shop_visits + 1) % 3;
        let shop = StatShop::generate_for_visit(
            &groups,
            !young && self.state.shop_visits == 0,
            self.state
                .relationship_candidates
                .iter()
                .any(|id| *id != -1),
            &mut self.state.rng,
        )?;
        let player = self.state.legacy_player.as_mut().unwrap();
        if player.i16(0x4b64cc)? > 0 && player.i16(0x4b64ce)? == 4 {
            player.set_i32(0x4b64d0, 1)?;
        }
        self.state.host_activity = Some(HostActivity::StatShop { shop });
        self.refresh_host_activity();
        Ok(())
    }

    pub(super) fn begin_career(&mut self, entering_adulthood: bool) -> Result<(), String> {
        // 0x42e400 clamps on entry, then may increment to three on exit.
        self.state.career_visits = Some(self.career_visit_count().min(2));
        self.state.legacy_player.as_mut().unwrap().update_skills()?;
        let careers: Vec<CareerRule> = serde_json::from_value(
            self.rules
                .as_ref()
                .and_then(|rules| rules.get("careers"))
                .ok_or("缺少原版职业规则。")?
                .clone(),
        )
        .map_err(|error| error.to_string())?;
        self.state.host_activity = Some(HostActivity::Career {
            careers,
            entering_adulthood,
        });
        self.refresh_host_activity();
        Ok(())
    }

    pub(super) fn begin_item_shop(&mut self) -> Result<(), String> {
        let rules = self
            .rules
            .as_ref()
            .ok_or("Missing original item shop tables")?;
        let catalog: ItemShopCatalog =
            serde_json::from_value(rules["itemShop"].clone()).map_err(|error| error.to_string())?;
        let equipment: Vec<EquipmentDefinition> =
            serde_json::from_value(rules["equipment"].clone())
                .map_err(|error| error.to_string())?;
        let player = self.state.legacy_player.as_mut().unwrap();
        if player.i16(0x4b64cc)? > 0 && player.i16(0x4b64ce)? == 5 {
            player.set_i32(0x4b64d0, 1)?;
        }
        let shop = NativeShop::generate(
            &catalog,
            player,
            &self.state.housing,
            &self.state.known_equipment,
            &self.state.carried_equipment,
            &equipment,
            &mut self.state.rng,
        )?;
        self.state.host_activity = Some(HostActivity::NativeShop { shop });
        self.refresh_host_activity();
        Ok(())
    }

    pub(super) fn begin_housing(&mut self) -> Result<(), String> {
        let catalog: HousingCatalog = serde_json::from_value(
            self.rules
                .as_ref()
                .and_then(|rules| rules.get("housing"))
                .ok_or("Missing original housing tables")?
                .clone(),
        )
        .map_err(|error| error.to_string())?;
        let player = self.state.legacy_player.as_mut().unwrap();
        if player.i16(0x4b64cc)? != -1 && player.i16(0x4b64ce)? == 6 {
            player.set_i16(0x4b64d0, 1)?;
        }
        self.state.host_activity = Some(HostActivity::Housing {
            catalog,
            result: None,
            preview_investment: false,
        });
        self.refresh_host_activity();
        Ok(())
    }

    pub(super) fn choose_career(&mut self, career: i16) -> Result<(), String> {
        let player = self.state.legacy_player.as_mut().unwrap();
        let old = player.life().profession;
        player.set_i16(0x4b64a2, career)?;
        player.set_i16(
            0x4b64a6,
            *self
                .state
                .career_levels
                .get(career as usize)
                .ok_or("Invalid career")?,
        )?;
        player.update_skills()?;
        if old == career {
            return Ok(());
        }

        let history_count = self.state.career_history.len();
        if history_count < 98 {
            self.state.career_history.push(json!({"year":player.life().year,"career":career,"rank":player.i16(0x4b6508+career as u32*2)?}));
            if old != -1 {
                self.state
                    .life_history
                    .get_or_insert_with(Self::initial_life_history)[6]
                    .push(i32::from(player.life().year));
            }
        } else if history_count == 98 {
            // The original increments the count and skips the three field writes at 99.
            let final_slot = self.final_native_career_slot();
            self.state.career_history.push(final_slot);
        }
        Ok(())
    }

    /// FUN_00419d20: update the stage before selecting the original map table.
    pub(super) fn transition_stage(
        &mut self,
        stage: i16,
        events: &mut Vec<Value>,
    ) -> Result<(), String> {
        let before_context = self.presentation_context();
        let data = self
            .rules
            .as_ref()
            .and_then(|rules| rules["stages"].as_array())
            .and_then(|stages| {
                stages
                    .iter()
                    .find(|item| item["id"].as_i64() == Some(i64::from(stage)))
            })
            .ok_or("Missing original stage table")?;
        let path = data["mapPath"].as_str().ok_or("Missing stage map")?;
        let id = path
            .rsplit('/')
            .next()
            .ok_or("Invalid stage map path")?
            .to_owned();
        let map = self
            .maps
            .iter()
            .find(|map| map.id == id)
            .ok_or("Missing stage map resources")?;
        let tile_id = map.tile_index(&map.start).unwrap();
        let player = self.state.legacy_player.as_mut().unwrap();
        let previous = player.life().stage;
        if let Some(index) = match stage {
            4 => Some(4),
            5 if previous == 3 => Some(3),
            6 if previous != 6 => Some(5),
            _ => None,
        } {
            self.state
                .life_history
                .get_or_insert_with(Self::initial_life_history)[index]
                .push(i32::from(player.life().year));
        }
        player.set_i16(0x4b64a8, 0)?;
        player.set_i16(0x4b64a0, previous)?;
        player.set_i16(0x4b649e, stage)?;
        let mut return_camera = None;
        if let Some(origin) = self.state.study_origin.as_ref().filter(|_| stage == 4) {
            // The original graduation/return branch restores the saved school
            // position before the map becomes visible again.
            self.state.tile_id = Some(origin.tile_id);
            self.state.entry_step_pending = true;
            self.state.map_facing = origin.facing;
            if previous == 5 {
                return_camera = self.saved_study_camera(origin);
            }
        } else if stage != 4 || previous != 3 {
            self.state.tile_id = Some(tile_id);
            self.state.entry_step_pending = true;
            self.state.map_facing = map.initial_facing();
        }
        self.state.map_id = Some(id.to_owned());
        self.load_map_decorations()?;
        self.state.scene = json!({});
        self.sync_player();
        let mut changed = json!({"type":"stageChanged","previous":previous,"stage":stage,"mapId":id,"tileId":self.state.tile_id,"beforeContext":before_context,"afterContext":self.presentation_context()});
        if let Some(camera) = return_camera {
            changed["camera"] = json!(camera);
        }
        events.push(changed);
        if stage == 6 && previous != 6 {
            self.begin_career(true)?;
        }
        Ok(())
    }

    pub(super) fn enter_travel(&mut self, events: &mut Vec<Value>) -> Result<(), String> {
        let before_context = self.presentation_context();
        let ids = self
            .rules
            .as_ref()
            .and_then(|rules| rules["travelMaps"].as_array())
            .ok_or("Missing original travel map table")?;
        if ids.len() != 4 {
            return Err("Original travel table must have four maps".into());
        }
        let index = self.state.rng.next_rand() as usize % 4;
        let path = ids[index]
            .as_str()
            .or_else(|| ids[index]["mapPath"].as_str())
            .ok_or("Missing travel path")?;
        let id = path.rsplit('/').next().ok_or("Invalid travel path")?;
        let id = id.to_owned();
        let map = self
            .maps
            .iter()
            .find(|map| map.id == id)
            .ok_or("Missing travel map")?;
        self.state.travel_origin = Some(MapPosition {
            map_id: self.state.map_id.clone().unwrap(),
            tile_id: self.state.tile_id.unwrap(),
            facing: self.state.map_facing,
        });
        self.state.travel_origin_camera = None;
        self.state.map_id = Some(id.to_owned());
        self.state.tile_id = map.tile_index(&map.start);
        self.state.entry_step_pending = true;
        self.state.map_facing = map.initial_facing();
        self.load_map_decorations()?;
        let player = self.state.legacy_player.as_mut().unwrap();
        player.set_i16(0x4b64ac, 1)?;
        player.set_i16(0x4b64b0, 0)?;
        events.push(json!({"type":"travelStarted","mapId":id,"tileId":self.state.tile_id,"beforeContext":before_context,"afterContext":self.presentation_context()}));
        self.sync_player();
        Ok(())
    }

    pub(super) fn return_from_travel(&mut self, events: &mut Vec<Value>) -> Result<(), String> {
        let before_context = self.presentation_context();
        let origin = self
            .state
            .travel_origin
            .take()
            .ok_or("Missing original travel return position")?;
        let return_camera = self.saved_travel_camera(&origin);
        self.state.travel_origin_camera = None;
        self.state.map_id = Some(origin.map_id.clone());
        self.state.tile_id = Some(origin.tile_id);
        self.state.entry_step_pending = true;
        self.state.map_facing = origin.facing;
        self.load_map_decorations()?;
        let player = self.state.legacy_player.as_mut().unwrap();
        player.set_i16(0x4b64ac, 0)?;
        player.set_i16(0x4b64b0, 0)?;
        let mut event = json!({"type":"travelEnded","mapId":origin.map_id,"tileId":origin.tile_id,"beforeContext":before_context,"afterContext":self.presentation_context()});
        if let Some(camera) = return_camera {
            event["camera"] = json!(camera);
        }
        events.push(event);
        self.sync_player();
        Ok(())
    }

    pub(super) fn load_map_decorations(&mut self) -> Result<(), String> {
        let id = self
            .state
            .map_id
            .as_ref()
            .ok_or("Missing decoration map")?
            .clone();
        let map = self
            .maps
            .iter()
            .find(|map| map.id == id)
            .ok_or("Missing decoration map")?;
        let delays_ms = map.decoration_delays(&mut self.state.rng);
        let load_serial = self
            .state
            .map_decorations
            .as_ref()
            .map_or(1, |state| state.load_serial.wrapping_add(1));
        self.state.map_decorations = Some(MapDecorations {
            map_id: id,
            load_serial,
            delays_ms,
        });
        Ok(())
    }

    pub(super) fn spirit_map_context(&self) -> Result<(Vec<Coordinate>, Coordinate), String> {
        let map = self.current_map().ok_or("Missing original spirit map")?;
        let tile = map
            .chips
            .get(self.state.tile_id.ok_or("Missing player tile")?)
            .ok_or("Invalid player tile")?;
        Ok((
            map.coordinate_index.clone(),
            Coordinate {
                row: tile.row,
                column: tile.column,
            },
        ))
    }

    pub(super) fn refresh_spirit_positions(
        &mut self,
        events: &mut Vec<Value>,
    ) -> Result<(), String> {
        let (pool, position) = self.spirit_map_context()?;
        self.state
            .spirits
            .change_map(&pool, &position, &mut self.state.rng)?;
        events.push(json!({"type":"spiritsRepositioned","positions":self.state.spirits.positions}));
        Ok(())
    }

    pub(super) fn begin_spirit_lottery(&mut self) -> Result<(), String> {
        let spirit = self.state.spirits.active.ok_or("Missing active spirit")?;
        let game = SpiritLottery::new(
            spirit,
            self.state.last_roll_steps % 2 == 1,
            &mut self.state.rng,
        )?;
        self.state.host_activity = Some(HostActivity::SpiritLottery { game });
        self.refresh_host_activity();
        Ok(())
    }

    /// FUN_004159a0 checks spirits after movement and before the landed event.
    pub(super) fn prepare_spirit_event(&mut self, events: &mut Vec<Value>) -> Result<bool, String> {
        let life = self.state.legacy_player.as_ref().unwrap().life();
        if life.traveling || life.stage == 2 {
            return Ok(false);
        }
        let (pool, position) = self.spirit_map_context()?;
        if let Some(spirit) = self.state.spirits.encounter(&position) {
            let before_context = self.presentation_context();
            let previous = self.state.spirits.active;
            let player = self.state.legacy_player.as_mut().unwrap();
            self.state.spirits.attach(
                spirit,
                player.i16(0x4b64aa)?,
                &pool,
                &position,
                &mut self.state.rng,
            )?;
            player.set_i16(0x4b64d6, spirit as i16)?;
            if let Some(previous) = previous {
                events.push(json!({"type":"spiritDeparted","spirit":previous,"spiritId":previous,"context":before_context}));
            }
            events.push(json!({"type":"spiritAttached","spirit":spirit,"spiritId":spirit,
                "expiresTurn":self.state.spirits.expires_turn,"context":before_context,"afterContext":self.presentation_context()}));
            self.state.host_activity = Some(HostActivity::SpiritEncounter { spirit });
            self.refresh_host_activity();
            return Ok(true);
        }
        if self.state.spirits.active.is_some_and(|spirit| spirit >= 2) {
            self.begin_spirit_lottery()?;
            return Ok(true);
        }
        Ok(false)
    }

    pub(super) fn resume_spirit_encounter(&mut self, input: VmInput) -> GameResponse {
        if !matches!(input, VmInput::Continue | VmInput::Choose { index: 0 }) {
            return self.response(
                Some(("spirit_input", "请继续阅读神灵事件。".into())),
                vec![],
            );
        }
        let Some(HostActivity::SpiritEncounter { spirit }) = self.state.host_activity.take() else {
            unreachable!()
        };
        self.state.pending = None;
        self.state.scene = json!({});
        self.state.revision += 1;
        let mut events = vec![
            json!({"type":"spiritEncounterFinished","spirit":spirit,"spiritId":spirit,"context":self.presentation_context()}),
        ];
        if spirit >= 2 {
            if let Err(error) = self.begin_spirit_lottery() {
                self.block("spirit_lottery", error, Value::Null);
            }
        } else {
            self.state.phase = "playing".into();
            self.run_actions(&mut events);
        }
        self.response(None, events)
    }

    pub(super) fn resume_spirit_lottery(
        &mut self,
        elapsed: Option<u32>,
        action: Option<&str>,
    ) -> GameResponse {
        let Some(HostActivity::SpiritLottery { game }) = self.state.host_activity.as_mut() else {
            unreachable!()
        };
        let result = if let Some(elapsed) = elapsed {
            game.tick(elapsed, &mut self.state.rng)
        } else if action == Some("stop") {
            game.request_stop()
        } else {
            Err("请选择停止转盘。".into())
        };
        if let Err(error) = result {
            return self.response(Some(("spirit_input", error)), vec![]);
        }
        self.state.revision += 1;
        let mut events = Vec::new();
        if game.phase == SpiritLotteryPhase::Finished {
            if let Err(error) = game.apply(self.state.legacy_player.as_mut().unwrap()) {
                self.block("spirit_result", error, Value::Null);
                return self.response(None, events);
            }
            events.push(json!({"type":"spiritEffect","spirit":game.spirit,"amount":game.amount(),"positiveMoney":game.positive_money,"attribute":game.attribute.value}));
            self.state.host_activity = None;
            self.state.pending = None;
            self.state.scene = json!({});
            self.sync_player();
            self.state.phase = "playing".into();
            self.run_actions(&mut events);
        } else {
            self.refresh_host_activity();
        }
        self.response(None, events)
    }

    pub(super) fn show_notice(
        &mut self,
        pages: Vec<i32>,
        continuation: NoticeContinuation,
    ) -> Result<(), String> {
        if pages.is_empty() {
            return Err("Original notice has no pages".into());
        }
        for id in &pages {
            if self.program.as_ref().unwrap().dialogue(*id).is_none() {
                return Err(format!("Missing original dialogue {id}"));
            }
        }
        self.state.host_activity = Some(HostActivity::Notice {
            pages,
            page: 0,
            continuation,
        });
        self.refresh_host_activity();
        Ok(())
    }

    pub(super) fn collect_salary(
        &mut self,
        landed: bool,
        events: &mut Vec<Value>,
    ) -> Result<(), String> {
        let before_context = self.presentation_context();
        let rules = self
            .rules
            .as_ref()
            .ok_or("Missing original salary tables")?;
        let player = self.state.legacy_player.as_ref().ok_or("Missing player")?;
        let career = player.life().profession;
        let definition = rules["careers"]
            .as_array()
            .and_then(|items| {
                items
                    .iter()
                    .find(|item| item["id"].as_i64() == Some(i64::from(career)))
            })
            .map(|item| serde_json::from_value::<CareerRule>(item.clone()))
            .transpose()
            .map_err(|error| error.to_string())?;
        let rank = payday_rank(player, definition.as_ref(), &self.state.inventory.special)?;
        let base = if career == -1 {
            rules["unemployedBaseSalary"]
                .as_i64()
                .ok_or("Missing original unemployed salary")?
        } else {
            rules["baseSalaries"]
                .get(career as usize)
                .and_then(Value::as_i64)
                .ok_or("Missing original base salary")?
        } as i16;
        let multipliers: Vec<i32> = serde_json::from_value(rules["salaryMultipliers"].clone())
            .map_err(|error| error.to_string())?;
        let spouse = if self.state.spouse_index == -1 {
            0
        } else {
            let index =
                i32::from(self.state.spouse_index) % 8 + i32::from(player.i16(0x4b6498)?) * 8;
            rules["spouseSalary"]
                .get(usize::try_from(index).map_err(|_| "Invalid original spouse index")?)
                .and_then(Value::as_i64)
                .ok_or("Missing original spouse salary")? as i16
        };
        if rank > player.life().profession_level {
            self.state.promotion_years.push(player.life().year);
        }
        let outcome = collect_payday(
            self.state.legacy_player.as_mut().unwrap(),
            rank,
            base,
            &multipliers,
            spouse,
            landed,
        )?;
        if career >= 0 {
            *self
                .state
                .career_levels
                .get_mut(career as usize)
                .ok_or("Invalid original career history")? = rank;
        }
        let payday = events.len();
        events.push(
            json!({"type":"payday","career":career,"landed":landed,"outcome":outcome,
            "beforeContext":before_context,"afterContext":self.presentation_context()}),
        );
        self.trigger_skills(4, events)?;
        events[payday]["returnContext"] = self.presentation_context();
        self.sync_player();
        Ok(())
    }

    pub(super) fn begin_fortune(&mut self) -> Result<(), String> {
        let records: Vec<FortuneRecord> = serde_json::from_value(
            self.questionnaires
                .as_ref()
                .and_then(|data| data["fortune"].get("records"))
                .ok_or("Missing original fortune questionnaires")?
                .clone(),
        )
        .map_err(|error| error.to_string())?;
        if records.len() != 50 {
            return Err("Original fortune questionnaire count must be 50".into());
        }
        let index = self.state.rng.next_rand() as usize % records.len();
        let player = self.state.legacy_player.as_mut().unwrap();
        if player.i16(0x4b64cc)? > 0 && player.i16(0x4b64ce)? == 13 {
            player.set_i16(0x4b64d0, 1)?;
        }
        let game = FortuneGame::new(records[index].clone())?;
        self.state.host_activity = Some(HostActivity::Fortune { game });
        self.refresh_host_activity();
        Ok(())
    }

    pub(super) fn begin_equipment_workshop(&mut self) -> Result<(), String> {
        let definitions: Vec<EquipmentDefinition> = serde_json::from_value(
            self.rules
                .as_ref()
                .and_then(|rules| rules.get("equipment"))
                .ok_or("Missing original equipment workshop catalog")?
                .clone(),
        )
        .map_err(|error| error.to_string())?;
        let workshop = EquipmentWorkshop::new(
            &self.state.known_equipment,
            &self.state.carried_equipment,
            self.state.first_equipment_visit,
            &mut self.state.rng,
        )?;
        self.state.host_activity = Some(HostActivity::EquipmentWorkshop {
            workshop,
            definitions,
        });
        self.refresh_host_activity();
        Ok(())
    }

    pub(super) fn resume_equipment_workshop(&mut self, input: VmInput) -> GameResponse {
        let Some(HostActivity::EquipmentWorkshop {
            workshop,
            definitions,
        }) = self.state.host_activity.as_mut()
        else {
            unreachable!()
        };
        let mut finished = false;
        let mut events = Vec::new();
        let result = if workshop.outcome.is_some() {
            if matches!(input, VmInput::Continue | VmInput::Choose { index: 0 }) {
                finished = true;
                Ok(())
            } else {
                Err("请继续阅读装备结算。".into())
            }
        } else if let VmInput::Choose { index } = input {
            match workshop.mode.as_deref() {
                None => match index {
                    0 => workshop.set_mode("purchase"),
                    1 => workshop.set_mode("research"),
                    2 => {
                        finished = true;
                        Ok(())
                    }
                    _ => Err("请选择购买、研究或离开。".into()),
                },
                Some("purchase") => match index {
                    0 => {
                        let definition = definitions
                            .iter()
                            .find(|definition| definition.id == workshop.offered_id)
                            .cloned()
                            .ok_or("Missing original equipment offer");
                        match definition {
                            Err(error) => Err(error.into()),
                            Ok(definition) => {
                                let player = self.state.legacy_player.as_mut().unwrap();
                                let mut money = player.i32(0x4b648a).unwrap();
                                let outcome = workshop.purchase(
                                    &definition,
                                    &mut self.state.known_equipment,
                                    &self.state.carried_equipment,
                                    &mut self.state.first_equipment_visit,
                                    &mut money,
                                );
                                match outcome {
                                    Err(error) => Err(error),
                                    Ok(outcome) => {
                                        player.set_i32(0x4b648a, money).unwrap();
                                        events.push(json!({"type":"equipmentPurchase","id":definition.id,"outcome":outcome}));
                                        Ok(())
                                    }
                                }
                            }
                        }
                    }
                    1 => {
                        finished = true;
                        Ok(())
                    }
                    _ => Err("请选择购买或离开。".into()),
                },
                Some("research") => {
                    if index == 18 {
                        finished = true;
                        Ok(())
                    } else {
                        let definition = definitions
                            .iter()
                            .find(|definition| definition.id == index)
                            .cloned()
                            .ok_or("请选择携带中的装备。");
                        match definition {
                            Err(error) => Err(error.into()),
                            Ok(definition) => {
                                let player = self.state.legacy_player.as_mut().unwrap();
                                let mut money = player.i32(0x4b648a).unwrap();
                                match workshop.research(
                                    &definition,
                                    &mut self.state.known_equipment,
                                    &mut self.state.carried_equipment,
                                    &mut money,
                                ) {
                                    Err(error) => Err(error),
                                    Ok(outcome) => {
                                        player.set_i32(0x4b648a, money).unwrap();
                                        events.push(json!({"type":"equipmentResearch","id":definition.id,"outcome":outcome}));
                                        Ok(())
                                    }
                                }
                            }
                        }
                    }
                }
                _ => Err("装备商店状态无效。".into()),
            }
        } else {
            Err("请选择装备操作。".into())
        };
        if let Err(error) = result {
            return self.response(Some(("equipment_input", error)), vec![]);
        }
        self.state.revision += 1;
        self.sync_player();
        if finished {
            self.state.host_activity = None;
            self.state.pending = None;
            if let Err(error) = self
                .state
                .vm
                .as_mut()
                .ok_or("Missing equipment continuation")
                .and_then(|vm| {
                    vm.resume(VmInput::HostReturned { next_node: None })
                        .map_err(|_| "Invalid equipment continuation")
                })
            {
                self.block("equipment_continuation", error.into(), Value::Null);
            } else {
                self.advance_vm(&mut events);
            }
        } else {
            self.refresh_host_activity();
        }
        self.response(None, events)
    }

    pub(super) fn resume_fortune(&mut self, input: VmInput) -> GameResponse {
        let Some(HostActivity::Fortune { game }) = self.state.host_activity.as_mut() else {
            unreachable!()
        };
        let result = match (game.phase, input) {
            (FortunePhase::Question, VmInput::Choose { index }) => {
                let count = game.record.questions[game.question_index].options.len();
                if index == count {
                    game.cancel()
                } else {
                    game.answer(index)
                }
            }
            (FortunePhase::Explanation, VmInput::Continue)
            | (FortunePhase::Explanation, VmInput::Choose { index: 0 }) => game.advance(),
            (FortunePhase::Explanation, VmInput::Choose { index: 1 }) => game.cancel(),
            _ => Err("请选择当前测验的答案或继续阅读解说。".into()),
        };
        if let Err(error) = result {
            return self.response(Some(("fortune_input", error)), vec![]);
        }
        self.state.revision += 1;
        if matches!(game.phase, FortunePhase::Finished | FortunePhase::Cancelled) {
            let cancelled = game.phase == FortunePhase::Cancelled;
            let record_id = game.record.id;
            let percentages = game.percentages;
            if !cancelled {
                let player = self.state.legacy_player.as_mut().unwrap();
                let addresses = [0x4b6490, 0x4b6492, 0x4b648e, 0x4b6494];
                let current = addresses.map(|address| player.i16(address).unwrap());
                for (address, value) in addresses
                    .into_iter()
                    .zip(game.final_stats(current).unwrap())
                {
                    player.set_i16(address, value).unwrap();
                }
            }
            self.state.fortune_visits = (self.state.fortune_visits + 1).min(11);
            self.state.host_activity = None;
            self.state.pending = None;
            let mut events = vec![
                json!({"type":"fortuneCompleted","recordId":record_id,"cancelled":cancelled,"percentages":percentages}),
            ];
            if let Err(error) = self
                .state
                .vm
                .as_mut()
                .ok_or("Missing fortune continuation")
                .and_then(|vm| {
                    vm.resume(VmInput::HostReturned { next_node: None })
                        .map_err(|_| "Invalid fortune continuation")
                })
            {
                self.block("fortune_continuation", error.into(), Value::Null);
            } else {
                self.advance_vm(&mut events);
            }
            self.sync_player();
            return self.response(None, events);
        }
        self.refresh_host_activity();
        self.response(None, vec![])
    }

    pub(super) fn begin_mission(&mut self) -> Result<(), String> {
        if let Some(mission) = &mut self.state.active_mission {
            mission.multiplier = mission.multiplier.wrapping_add(1);
            self.state.scene = json!({"backgroundResource":"install/bmp/money.bmp"});
            return self.show_notice(vec![24999], NoticeContinuation::Native);
        }
        let player = self.state.legacy_player.as_mut().unwrap();
        let selected = select_mission(
            &|address| {
                if address == 0x4b64da {
                    player.i32(address).ok()
                } else {
                    player.i16(address).ok().map(i32::from)
                }
            },
            &mut || self.state.rng.next_rand(),
        )?;
        for write in selected.writes {
            player.set_i16(write.address, write.value as i16)?;
        }
        let mut pages = Vec::new();
        if player.i16(0x4b64de)? == 1 && selected.mission_index.is_some() {
            player.set_i16(0x4b64de, 0)?;
            pages.extend([25000, 25001, 25002]);
        } else if player.i16(0x4b64d4)? > 0
            && player.i16(0x4b64d4)? % 5 == 0
            && player.i32(0x4b64ec)? == 1
        {
            pages.push(i32::from(player.i16(0x4b64d4)?) / 5 + 25002);
            player.set_i32(0x4b64ec, 0)?;
        }
        let Some(index) = selected.mission_index else {
            pages.push(25014);
            return self.show_notice(pages, NoticeContinuation::Native);
        };
        let record = self
            .rules
            .as_ref()
            .and_then(|rules| rules["missions"].as_array())
            .and_then(|missions| missions.get(index as usize))
            .ok_or("Missing original mission table")?;
        let words: Vec<i16> =
            serde_json::from_value(record["words"].clone()).map_err(|error| error.to_string())?;
        if words.len() != 11 {
            return Err("Original mission must contain eleven words".into());
        }
        pages.extend((0..words[3].max(1)).map(|offset| i32::from(words[0]) + i32::from(offset)));
        let background = self
            .program
            .as_ref()
            .unwrap()
            .mission_background_resource(i32::from(words[9]));
        self.state.scene = json!({
            "backgroundResource": background,
            "patternResource": "install/bmp/missionbg.bmp"
        });
        self.show_notice(
            pages,
            NoticeContinuation::AcceptMission {
                mission: ActiveMission {
                    index,
                    words,
                    multiplier: 1,
                },
            },
        )
    }

    pub(super) fn resolve_mission(
        &mut self,
        success: bool,
        events: &mut Vec<Value>,
    ) -> Result<(), String> {
        let before_level = self.state.legacy_player.as_ref().unwrap().life().life_level;
        let mission = self
            .state
            .active_mission
            .as_ref()
            .ok_or("Condition has no original mission record")?;
        let player = self.state.legacy_player.as_ref().unwrap();
        let inventory = &self.state.inventory;
        let effects = self.program.as_ref().unwrap().mission_result_effects(
            i32::from(mission.words[if success { 7 } else { 8 }]),
            mission.multiplier,
            &|address| {
                inventory.read(address).or_else(|| {
                    if address == 0x4b648a {
                        player.i32(address).ok()
                    } else {
                        player.i16(address).ok().map(i32::from)
                    }
                })
            },
        )?;
        let player = self.state.legacy_player.as_mut().unwrap();
        for write in &effects.writes {
            if !self
                .state
                .inventory
                .write(write.address, write.value as i16)
            {
                if write.address == 0x4b648a {
                    player.set_i32(write.address, write.value)?;
                } else {
                    player.set_i16(write.address, write.value as i16)?;
                }
            }
        }
        if success {
            player.add_i16(0x4b64d4, 1)?;
        }
        player.set_i32(0x4b64ec, i32::from(success))?;
        player.set_i32(0x4b64d0, 0)?;
        player.set_i16(0x4b64cc, -1)?;
        player.set_i16(0x4b64ce, -1)?;
        events.push(
            json!({"type":"missionResolved","missionIndex":mission.index,"success":success,
            "multiplier":mission.multiplier,"effects":effects}),
        );
        self.state.active_mission = None;
        if let Some(threshold) = self
            .state
            .active_condition
            .take()
            .and_then(|condition| condition.stat_threshold)
        {
            self.state.last_mission_stat_threshold = Some(threshold);
        }
        self.sync_player();
        let after_level = self.state.legacy_player.as_ref().unwrap().life().life_level;
        if self.state.turn_in_progress && before_level != after_level {
            self.state.pending_level_loss = Some([before_level, after_level]);
        } else {
            self.experience_level_event(before_level, "mission", events);
        }
        Ok(())
    }
}
