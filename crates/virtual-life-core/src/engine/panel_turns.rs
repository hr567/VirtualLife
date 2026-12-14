use super::*;

impl GameSession {
    pub(super) fn status_overview(&self) -> Result<Value, String> {
        crate::status::overview(
            self.state
                .legacy_player
                .as_ref()
                .ok_or("Missing status player")?,
            &self.state.housing,
            self.state.spouse_index,
            self.state
                .active_mission
                .as_ref()
                .map(|mission| mission.index),
            self.rules.as_ref().ok_or("Missing status tables")?,
        )
    }
    pub(super) fn open_status(&mut self) -> GameResponse {
        if self.state.phase != "playing"
            || self.state.host_activity.is_some()
            || self.state.pending.is_some()
        {
            return self.response(Some(("wrong_phase", "请先完成当前事件。".into())), vec![]);
        }
        if let Err(error) = self.status_overview() {
            return self.response(Some(("status_data", error)), vec![]);
        }
        self.state.host_activity = Some(HostActivity::Status {
            panel: StatusPanel::default(),
            continuation: None,
        });
        self.state.revision += 1;
        self.refresh_host_activity();
        self.response(None, vec![])
    }
    /// The first visible status Back draw decodes frame zero for both tracks.
    pub fn status_back_frame_submitted(&mut self) -> bool {
        let Some(HostActivity::Status { panel, .. }) = self.state.host_activity.as_mut() else {
            return false;
        };
        if !panel.start_back_clock() {
            return false;
        }
        self.refresh_host_activity();
        true
    }

    /// The preview mosaic copies every tile in its opening submission without a native wait.
    pub fn status_opening_frame_submitted(&mut self) -> bool {
        let Some(HostActivity::Status { panel, .. }) = self.state.host_activity.as_mut() else {
            return false;
        };
        if panel.opening_mosaic.take().is_none() {
            return false;
        }
        self.refresh_host_activity();
        true
    }

    pub(super) fn begin_property_preview(
        &mut self,
        page: StatusPage,
        continuation: StatusContinuation,
    ) -> Result<(), String> {
        let overview = self.status_overview()?;
        let mut panel = StatusPanel::default();
        panel.page(page, &overview, &mut self.state.rng)?;
        self.state.host_activity = Some(HostActivity::Status {
            panel,
            continuation: Some(continuation),
        });
        self.refresh_host_activity();
        Ok(())
    }
    pub(super) fn resume_status(
        &mut self,
        elapsed_ms: Option<u32>,
        action: Option<&str>,
        page: Option<&str>,
        delta: i32,
        index: Option<usize>,
    ) -> GameResponse {
        let Some(HostActivity::Status {
            mut panel,
            continuation,
        }) = self.state.host_activity.clone()
        else {
            return self.response(
                Some(("wrong_phase", "当前没有打开参数页面。".into())),
                vec![],
            );
        };
        let mut closed = false;
        let result: Result<(), String> = (|| {
            if let Some(elapsed) = elapsed_ms {
                panel.tick(elapsed, &mut self.state.rng);
                closed = continuation.is_some() && panel.page == StatusPage::Overview;
                return Ok(());
            }
            if panel.transition.is_some() {
                return Err("请等待住宅转场结束。".into());
            }
            match action {
                Some("close") => {
                    closed = panel.close() || continuation.is_some();
                }
                Some("page") => {
                    if continuation.is_some() {
                        return Err("请先关闭当前房产预览。".into());
                    }
                    let overview = self.status_overview()?;
                    panel.page(
                        StatusPage::parse(page.ok_or("请选择参数页面。")?)?,
                        &overview,
                        &mut self.state.rng,
                    )?;
                }
                Some("scroll") => {
                    panel.scroll(delta, index, self.state.career_history.len())?;
                }
                _ => return Err("未知的参数页面操作。".into()),
            }
            Ok(())
        })();
        if let Err(error) = result {
            return self.response(Some(("status_input", error)), vec![]);
        }
        let mut events = Vec::new();
        self.state.revision += 1;
        if closed {
            self.state.host_activity = None;
            self.state.pending = None;
            self.state.scene = json!({});
            match continuation {
                Some(StatusContinuation::NativeShop { shop, bonus }) => {
                    if let Some((address, value)) = bonus {
                        self.state
                            .legacy_player
                            .as_mut()
                            .unwrap()
                            .set_i16(address, value)
                            .unwrap();
                        self.sync_player();
                    }
                    self.state.host_activity = Some(HostActivity::NativeShop { shop });
                    self.refresh_host_activity();
                }
                Some(StatusContinuation::NativeReturn) => {
                    if let Some(vm) = self.state.vm.as_mut() {
                        if let Err(error) = vm.resume(VmInput::HostReturned { next_node: None }) {
                            self.block("native_resume", error, Value::Null);
                        } else {
                            self.advance_vm(&mut events);
                        }
                    } else {
                        self.state.phase = "playing".into();
                    }
                }
                None => self.state.phase = "playing".into(),
            }
        } else {
            self.state.host_activity = Some(HostActivity::Status {
                panel,
                continuation,
            });
            self.refresh_host_activity();
        }
        self.response(None, events)
    }
    pub(super) fn inventory_rules(&self) -> Result<InventoryRules, String> {
        serde_json::from_value(
            self.rules
                .as_ref()
                .and_then(|rules| rules.get("inventory"))
                .ok_or("Missing original inventory tables")?
                .clone(),
        )
        .map_err(|error| error.to_string())
    }
    pub(super) fn open_inventory(&mut self, tab: Option<&str>) -> GameResponse {
        if self.state.phase != "playing"
            || self.state.host_activity.is_some()
            || self.state.pending.is_some()
        {
            return self.response(Some(("wrong_phase", "请先完成当前事件。".into())), vec![]);
        }
        let tab = match InventoryTab::parse(tab.unwrap_or("ordinary")) {
            Ok(tab) => tab,
            Err(error) => return self.response(Some(("inventory_tab", error)), vec![]),
        };
        if let Err(error) = self.inventory_rules() {
            return self.response(Some(("inventory_rules", error)), vec![]);
        }
        if self.state.battle_persistent.is_none() {
            let rules = match self.battle_rules() {
                Ok(rules) => rules,
                Err(error) => return self.response(Some(("inventory_rules", error)), vec![]),
            };
            self.state.battle_persistent = Some(BattlePersistent::new(&rules));
        }
        let panel = InventoryPanel::new(
            tab,
            &self.state.inventory.ordinary,
            &self.state.inventory.special,
            &self.state.carried_equipment,
            &self.state.battle_persistent.as_ref().unwrap().equipped_ids,
        );
        self.state.host_activity = Some(HostActivity::Inventory { panel });
        self.state.revision += 1;
        self.refresh_host_activity();
        self.response(None, vec![])
    }
    /// A ready panel polls its selected FLC before blitting it. This also
    /// happens on input-only iterations with the same millisecond timestamp.
    pub fn poll_inventory_animations(&mut self) -> bool {
        if !matches!(&self.state.host_activity, Some(HostActivity::Inventory { panel }) if panel.animation_due())
        {
            return false;
        }
        let Ok(rules) = self.inventory_rules() else {
            return false;
        };
        let Some(HostActivity::Inventory { panel }) = self.state.host_activity.as_mut() else {
            return false;
        };
        panel.poll_animations(&rules);
        self.refresh_host_activity();
        true
    }

    pub(super) fn resume_inventory(
        &mut self,
        elapsed_ms: Option<u32>,
        action: Option<&str>,
        index: Option<usize>,
        tab: Option<&str>,
    ) -> GameResponse {
        let Some(HostActivity::Inventory { mut panel }) = self.state.host_activity.clone() else {
            return self.response(Some(("wrong_phase", "当前没有打开物品栏。".into())), vec![]);
        };
        let rules = match self.inventory_rules() {
            Ok(rules) => rules,
            Err(error) => return self.response(Some(("inventory_rules", error)), vec![]),
        };
        if panel.confirm_drop
            && elapsed_ms.is_none()
            && !matches!(action, Some("confirmDrop" | "cancelDrop"))
        {
            return self.response(
                Some(("inventory_confirm", "请先回答是否丢弃这件物品。".into())),
                vec![],
            );
        }
        let mut events = vec![];
        let mut rebuild = false;
        let result: Result<(), String> = (|| {
            if let Some(elapsed) = elapsed_ms {
                panel.tick(elapsed, &rules);
                return Ok(());
            }
            match action {
                Some("close") => {}
                Some("tab") => {
                    let tab = InventoryTab::parse(tab.ok_or("请选择物品分类。")?)?;
                    let clock = panel.clock_ms;
                    panel = InventoryPanel::new(
                        tab,
                        &self.state.inventory.ordinary,
                        &self.state.inventory.special,
                        &self.state.carried_equipment,
                        &self
                            .state
                            .battle_persistent
                            .as_ref()
                            .ok_or("Missing equipment state")?
                            .equipped_ids,
                    );
                    panel.clock_ms = clock;
                }
                Some("select") => {
                    let selected = index
                        .filter(|index| *index < panel.entries.len())
                        .ok_or("这件物品不存在。")?;
                    panel.selected_index = Some(selected);
                }
                Some("drop") => {
                    panel.selected_id()?;
                    panel.confirm_drop = true;
                }
                Some("cancelDrop") => {
                    if !panel.confirm_drop {
                        return Err("当前没有待确认的丢弃操作。".into());
                    }
                    panel.confirm_drop = false;
                }
                Some("confirmDrop") => {
                    if !panel.confirm_drop {
                        return Err("请先选择要丢弃的物品。".into());
                    }
                    let id = panel.selected_id()?;
                    match panel.tab {
                        InventoryTab::Ordinary => {
                            inventory::drop_ordinary(id, &mut self.state.inventory.ordinary)?
                        }
                        InventoryTab::Special => {
                            inventory::drop_special(id, &mut self.state.inventory.special)?
                        }
                        InventoryTab::Equipment => inventory::drop_equipment(
                            id,
                            &mut self.state.known_equipment,
                            &mut self.state.carried_equipment,
                            &mut self
                                .state
                                .battle_persistent
                                .as_mut()
                                .ok_or("Missing equipment state")?
                                .equipped_ids,
                        )?,
                    }
                    panel.confirm_drop = false;
                    panel.preview_origin = crate::inventory_view::PreviewOrigin {
                        x: if panel.tab == InventoryTab::Equipment {
                            312
                        } else {
                            302
                        },
                        y: 47,
                    };
                    rebuild = true;
                    events.push(
                        json!({"type":"inventoryChanged","action":"drop","tab":panel.tab,"id":id}),
                    );
                }
                Some("use") => {
                    if panel.tab != InventoryTab::Ordinary {
                        return Err("这种物品不能直接使用。".into());
                    }
                    let id = panel.selected_id()?;
                    let player = self
                        .state
                        .legacy_player
                        .as_mut()
                        .ok_or("Missing inventory player")?;
                    let mut hp = player.i16(0x4b6486)?;
                    let max_hp = player.i16(0x4b6484)?;
                    inventory::use_ordinary(
                        id,
                        &mut self.state.inventory.ordinary,
                        &mut hp,
                        max_hp,
                        &rules,
                    )?;
                    player.set_i16(0x4b6486, hp)?;
                    panel.preview_origin = crate::inventory_view::PreviewOrigin { x: 294, y: 40 };
                    rebuild = true;
                    events.push(json!({"type":"inventoryChanged","action":"use","id":id,"hp":hp}));
                }
                Some("wear" | "unequip") => {
                    if panel.tab != InventoryTab::Equipment {
                        return Err("请先选择装备。".into());
                    }
                    let id = panel.selected_id()?;
                    let equipped = &mut self
                        .state
                        .battle_persistent
                        .as_mut()
                        .ok_or("Missing equipment state")?
                        .equipped_ids;
                    if action == Some("wear") {
                        inventory::wear_equipment(id, &self.state.carried_equipment, equipped)?;
                    } else {
                        inventory::unequip_equipment(id, &self.state.carried_equipment, equipped)?;
                    }
                    for entry in &mut panel.entries {
                        entry.equipped = equipped.get(entry.id / 3) == Some(&(entry.id as i16));
                    }
                    events.push(json!({"type":"inventoryChanged","action":action,"id":id}));
                }
                _ => return Err("未知的物品栏操作。".into()),
            }
            Ok(())
        })();
        if let Err(error) = result {
            return self.response(Some(("inventory_input", error)), vec![]);
        }
        if rebuild {
            panel.rebuild(
                &self.state.inventory.ordinary,
                &self.state.inventory.special,
                &self.state.carried_equipment,
                &self.state.battle_persistent.as_ref().unwrap().equipped_ids,
            );
        }
        self.state.revision += 1;
        self.sync_player();
        if action == Some("close") {
            self.state.host_activity = None;
            self.state.pending = None;
            self.state.scene = json!({});
            self.state.phase = "playing".into();
        } else {
            self.state.host_activity = Some(HostActivity::Inventory { panel });
            self.refresh_host_activity();
        }
        self.response(None, events)
    }
}
