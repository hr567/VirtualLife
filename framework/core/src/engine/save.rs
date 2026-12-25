//! Internal snapshots and strict migration of the previous Bevy envelope.
use super::*;
pub(super) const SAVE_VERSION: u32 = 1;
pub(super) const SAVE_FORMAT: &str = "virtual-life-bevy-save";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Save {
    pub(super) format: String,
    pub(super) version: u32,
    pub(super) content_hash: String,
    pub(super) checksum: String,
    pub(super) state: State,
}

impl GameSession {
    /// Catalogs that were actually shipped with the preceding Bevy client.
    pub fn legacy_content_identities() -> &'static [&'static str] {
        &["714096cc73b463bffcfcae9a45f3166c5197068b3df432bc1bd8e8ecc3875e22"]
    }
    pub fn validate_legacy_save(&self, data: &str) -> Result<(), GameError> {
        self.parse_legacy_save(data)
            .map(|_| ())
            .map_err(|(code, message)| GameError {
                code: code.into(),
                message,
            })
    }
    pub fn restore_legacy_save(&mut self, data: &str) -> GameResponse {
        match self.parse_legacy_save(data) {
            Ok(save) => {
                self.state = save.state;
                self.recover_n1_choice_text();
                self.credit_hammer_reward();
                if self.state.phase == "event"
                    && matches!(
                        self.state.host_activity,
                        Some(
                            HostActivity::Fortune { .. }
                                | HostActivity::Ending { .. }
                                | HostActivity::StatShop { .. }
                        )
                    )
                {
                    self.refresh_host_activity();
                }
                self.response(None, vec![json!({"type":"stateRestored"})])
            }
            Err(e) => self.response(Some(e), vec![]),
        }
    }
    fn parse_legacy_save(&self, data: &str) -> Result<Save, (&'static str, String)> {
        let invalid = |e: String| ("invalid_save", e);
        let raw: Value = serde_json::from_str(data).map_err(|e| invalid(e.to_string()))?;
        let mut save: Save = serde_json::from_str(data).map_err(|e| invalid(e.to_string()))?;
        if save.format != SAVE_FORMAT
            || save.version != SAVE_VERSION
            || save.state.schema_version != SAVE_VERSION
        {
            return Err(("save_version", "不支持此旧网页存档版本。".into()));
        }
        if save.content_hash != self.content_hash
            && !Self::legacy_content_identities().contains(&save.content_hash.as_str())
        {
            return Err((
                "content_mismatch",
                "旧网页存档不属于已知原版资源版本。".into(),
            ));
        }
        // The old checksum used Rust struct order. The browser's presentation
        // envelope reordered object keys, so hashing the incoming JSON is wrong.
        // Recreate that order and omit only fields absent before an extension.
        let mut ordered: OrderedJson =
            serde_json::from_str(&serde_json::to_string(&save.state).unwrap()).unwrap();
        ordered.retain_present(&raw["state"]);
        if serde_json::to_value(&ordered).unwrap() != raw["state"] {
            return Err((
                "invalid_save",
                "旧网页存档包含未知或无法无损恢复的状态。".into(),
            ));
        }
        if digest(&serde_json::to_vec(&ordered).unwrap()) != save.checksum {
            return Err(("save_checksum", "旧网页存档校验失败。".into()));
        }
        save.content_hash = self.content_hash.clone();
        save.checksum = digest(&serde_json::to_vec(&save.state).unwrap());
        let mut save = self.parse_save(&serde_json::to_string(&save).unwrap())?;
        // Only after authentication and structural validation, bring active
        // simulations onto the explicitly repaired original rules.
        if let Some(HostActivity::Fortune { game }) = &mut save.state.host_activity
            && game.record.format == 2
        {
            let record = self
                .questionnaires
                .as_ref()
                .and_then(|q| q["fortune"]["records"].as_array())
                .and_then(|records| {
                    records
                        .iter()
                        .find(|r| r["id"].as_u64() == Some(game.record.id as u64))
                })
                .ok_or_else(|| invalid("旧测验编号不在原版资料中。".into()))?;
            let record: FortuneRecord =
                serde_json::from_value(record.clone()).map_err(|e| invalid(e.to_string()))?;
            let mut replay = FortuneGame::new(record).map_err(invalid)?;
            for &answer in &game.answers {
                replay.answer(answer).map_err(invalid)?;
            }
            match game.phase {
                FortunePhase::Finished => replay.advance().map_err(invalid)?,
                FortunePhase::Cancelled => replay.cancel().map_err(invalid)?,
                _ => {}
            }
            if replay.phase != game.phase || replay.question_index != game.question_index {
                return Err(invalid("旧测验答题进度不完整。".into()));
            }
            *game = replay;
        }
        if let Some(HostActivity::Ending { flow }) = &mut save.state.host_activity
            && let Some(summary) = &mut flow.summary
        {
            let last = summary
                .paragraphs
                .last()
                .ok_or_else(|| invalid("结局段落缺失。".into()))?;
            summary.end_bottom = last
                .y
                .checked_add(last.height)
                .ok_or_else(|| invalid("结局段落位置溢出。".into()))?;
            summary.allocated_paragraphs = summary.paragraphs.len();
        }
        save.state.blockers.retain(|blocker| {
            ![
                "fortune_records_32_33_37_uninitialized_original_memory",
                "final_bonus_cards_37_and_above_overwrite_original_heap_pointers",
                "original_event_nonadvancing_opcode_zero",
            ]
            .contains(&blocker.as_str())
        });
        Ok(save)
    }

    pub fn save(&self) -> String {
        let state = serde_json::to_vec(&self.state).unwrap();
        serde_json::to_string(&Save {
            format: SAVE_FORMAT.into(),
            version: SAVE_VERSION,
            content_hash: self.content_hash.clone(),
            checksum: digest(&state),
            state: self.state.clone(),
        })
        .unwrap()
    }

    /// Check a domain save without changing gameplay or its random stream.
    pub fn validate_save(&self, save_json: &str) -> Result<(), GameError> {
        self.parse_save(save_json)
            .map(|_| ())
            .map_err(|(code, message)| GameError {
                code: code.into(),
                message,
            })
    }

    pub fn restore(&mut self, save_json: &str) -> GameResponse {
        match self.parse_save(save_json) {
            Ok(save) => {
                self.state = save.state;
                self.recover_n1_choice_text();
                self.credit_hammer_reward();
                if self.state.phase == "event"
                    && matches!(
                        self.state.host_activity,
                        Some(HostActivity::StatShop { .. })
                    )
                {
                    // Recompute available slots for saves created by the old
                    // one-purchase-per-slot rule.
                    self.refresh_host_activity();
                }
                self.response(None, vec![json!({"type":"stateRestored"})])
            }
            Err(error) => self.response(Some(error), vec![]),
        }
    }

    fn recover_n1_choice_text(&mut self) {
        // An older Web save can still identify the visible rows of an open choice.
        if self.state.n1_choice_text_slots.is_none()
            && let Some(VmPending::Choice { options, .. }) =
                self.state.vm.as_ref().and_then(|vm| vm.pending.as_ref())
        {
            let mut slots = [None; 4];
            for (slot, option) in slots.iter_mut().zip(options) {
                *slot = Some(option.dialogue_id);
            }
            self.state.n1_choice_text_slots = Some(slots);
        }
    }

    fn parse_save(&self, save_json: &str) -> Result<Save, (&'static str, String)> {
        let mut save: Save = match serde_json::from_str(save_json) {
            Ok(save) => save,
            Err(e) => return Err(("invalid_save", e.to_string())),
        };
        if save.format != SAVE_FORMAT
            || save.version != SAVE_VERSION
            || save.state.schema_version != SAVE_VERSION
        {
            return Err(("save_version", "不支持此存档版本。".into()));
        }
        if save.content_hash != self.content_hash {
            return Err(("content_mismatch", "存档与当前原版资源清单不匹配。".into()));
        }
        if save.checksum != digest(&serde_json::to_vec(&save.state).unwrap()) {
            return Err(("save_checksum", "存档校验失败。".into()));
        }
        if ![
            "ready",
            "exploring",
            "playing",
            "event",
            "blocked",
            "completed",
        ]
        .contains(&save.state.phase.as_str())
        {
            return Err(("invalid_save", "此存档状态无法识别。".into()));
        }
        if save
            .state
            .battle_persistent
            .as_ref()
            .is_some_and(|persistent| !valid_battle_persistent(persistent))
            || !self.valid_saved_activity(&save.state)
        {
            return Err(("invalid_save", "存档的战斗或物品栏记录不完整。".into()));
        }
        if save.state.deferred_map_effects.len() > 1
            || (!save.state.deferred_map_effects.is_empty() && !save.state.turn_in_progress)
            || save
                .state
                .deferred_map_effects
                .iter()
                .any(|effect| effect["type"] != "careerChanged")
        {
            return Err(("invalid_save", "存档中的延迟职业演出无效。".into()));
        }
        if save
            .state
            .pending_mission_letter
            .as_ref()
            .is_some_and(|letter| {
                !save.state.turn_in_progress
                    || usize::try_from(letter.index)
                        .ok()
                        .and_then(|index| super::mission_letters::MISSION_LETTERS.get(index))
                        .is_none_or(|text| *text != letter.text)
            })
        {
            return Err(("invalid_save", "存档中的待展示任务信件无效。".into()));
        }
        if save
            .state
            .pending_level_loss
            .is_some_and(|[before, after]| {
                !save.state.turn_in_progress || !(2..=50).contains(&before) || after != before - 1
            })
        {
            return Err(("invalid_save", "存档中的延迟降级演出无效。".into()));
        }
        if save.state.inventory.ordinary.len() != 13
            || save.state.inventory.special.len() != 27
            || save.state.career_levels.len() != 25
            || save.state.career_visits.is_some_and(|visits| visits > 3)
            || save.state.gas_target_state.is_some_and(|state| state > 3)
            || save.state.map_facing.is_some_and(|facing| facing > 3)
            || save.state.relationship_candidates.len() != 8
            || save.state.known_equipment.len() != 18
            || save.state.carried_equipment.len() != 8
            || save
                .state
                .carried_equipment
                .iter()
                .any(|slot| !(-1..18).contains(&slot.id) || !(0..=4).contains(&slot.level))
            || save.state.known_equipment.iter().any(|item| item.level > 4)
            || save
                .state
                .active_mission
                .as_ref()
                .is_some_and(|mission| mission.words.len() != 11)
        {
            return Err(("invalid_save", "存档的道具、职业或任务记录不完整。".into()));
        }
        if !(-1..=3).contains(&save.state.housing.style)
            || !(0..=15).contains(&save.state.housing.furniture)
            || save.state.housing.investment_stage > 13
            || save.state.housing.style == 3 && save.state.housing.furniture > 14
            || save.state.housing.style == -1
                && (save.state.housing.furniture != 0 || save.state.housing.investment_stage != 0)
            || save.state.housing.style >= 0 && save.state.housing.investment_stage == 0
        {
            return Err(("invalid_save", "存档的住宅状态无效。".into()));
        }
        match (&save.state.map_id, save.state.tile_id) {
            (Some(id), Some(tile))
                if self
                    .maps
                    .iter()
                    .any(|map| &map.id == id && tile < map.chips.len()) => {}
            (None, None) if save.state.phase == "ready" => {}
            _ => {
                return Err(("invalid_save", "存档地图或坐标无效。".into()));
            }
        }
        if let Some(player) = &save.state.legacy_player {
            if !player.valid()
                || save
                    .state
                    .player
                    .as_ref()
                    .is_none_or(|profile| profile.validate().is_err())
                || !["playing", "event", "blocked", "completed"]
                    .contains(&save.state.phase.as_str())
            {
                return Err(("invalid_save", "存档角色资料无效。".into()));
            }
            if save.state.stats != player.stats()
                || save.state.turn != player.i16(0x4b64aa).unwrap().max(0) as u32
            {
                return Err(("invalid_save", "存档参数与角色状态不一致。".into()));
            }
            if save.state.phase == "event"
                && ((save.state.vm.is_none()
                    && save.state.pending_allocation.is_none()
                    && save.state.host_activity.is_none())
                    || save.state.pending.is_none())
            {
                return Err(("invalid_save", "存档事件状态不完整。".into()));
            }
        } else if save.state.turn != 0
            || save.state.player.is_some()
            || save.state.stats != Stats::default()
            || !["ready", "exploring"].contains(&save.state.phase.as_str())
        {
            return Err(("invalid_save", "存档缺少原版角色状态。".into()));
        }
        // Earlier web saves used the dialogue directory for mission notices.
        let mission = match &save.state.host_activity {
            Some(HostActivity::Notice {
                continuation: NoticeContinuation::AcceptMission { mission },
                ..
            }) => Some(mission),
            Some(HostActivity::Notice {
                continuation: NoticeContinuation::ResolveMission { .. },
                ..
            }) => save.state.active_mission.as_ref(),
            _ => None,
        };
        if let Some(background) = mission
            .and_then(|mission| mission.words.get(9))
            .copied()
            .map(i32::from)
            && let Some(program) = &self.program
            && let Some(previous) = program.background_resource(background)
            && save.state.scene["backgroundResource"] == previous
        {
            save.state.scene["backgroundResource"] =
                json!(program.mission_background_resource(background));
            save.checksum = digest(&serde_json::to_vec(&save.state).unwrap());
        }
        Ok(save)
    }
    pub(super) fn valid_saved_activity(&self, state: &State) -> bool {
        match &state.host_activity {
            Some(HostActivity::Status {
                panel,
                continuation,
            }) => {
                let valid_transition = panel.transition.as_ref().is_none_or(|transition| {
                    panel.page == StatusPage::House
                        && transition.kind == crate::transition::TransitionKind::Rain
                        && transition.duration_seconds == 1
                        && transition.unit_size == 2
                        && !transition.finished
                        && transition.valid_saved_state()
                });
                let valid_opening = panel.opening_mosaic.as_ref().is_none_or(|mosaic| {
                    matches!(panel.page, StatusPage::House | StatusPage::Investment)
                        && panel.transition.is_none()
                        && mosaic.kind == crate::transition::TransitionKind::Mosaic
                        && mosaic.duration_seconds == 2
                        && mosaic.unit_size == 16
                        && !mosaic.finished
                        && mosaic.valid_saved_state()
                });
                let valid_continuation = match continuation {
                    Some(StatusContinuation::NativeShop { bonus, .. }) => {
                        panel.page == StatusPage::House
                            && bonus.is_none_or(|(address, _)| {
                                [0x4b6490, 0x4b6492, 0x4b648e, 0x4b6494].contains(&address)
                            })
                    }
                    Some(StatusContinuation::NativeReturn) => panel.page == StatusPage::Investment,
                    None => true,
                };
                let valid_overview = panel.overview_animation.as_ref().is_none_or(|saved| {
                    panel.page != StatusPage::Overview
                        && saved.back_tracks[0].frame < 6
                        && saved.back_tracks[1].frame < 5
                });
                valid_transition
                    && valid_opening
                    && valid_continuation
                    && valid_overview
                    && panel.back_tracks[0].frame < 6
                    && panel.back_tracks[1].frame < 5
                    && match panel.page {
                        StatusPage::CareerHistory => {
                            panel.scroll <= state.career_history.len().saturating_sub(10)
                        }
                        StatusPage::Skills => panel.scroll <= 22,
                        _ => panel.scroll == 0,
                    }
            }
            Some(HostActivity::Inventory { panel }) => {
                let Some(persistent) = &state.battle_persistent else {
                    return false;
                };
                let Ok(rules) = self.inventory_rules() else {
                    return false;
                };
                let expected = InventoryPanel::new(
                    panel.tab,
                    &state.inventory.ordinary,
                    &state.inventory.special,
                    &state.carried_equipment,
                    &persistent.equipped_ids,
                );
                let definitions = match panel.tab {
                    InventoryTab::Ordinary => &rules.ordinary,
                    InventoryTab::Special => &rules.special,
                    InventoryTab::Equipment => &rules.equipment,
                };
                panel.entries.len() == expected.entries.len()
                    && panel
                        .entries
                        .iter()
                        .zip(&expected.entries)
                        .all(|(actual, expected)| {
                            actual.id == expected.id
                                && actual.slot == expected.slot
                                && actual.equipped == expected.equipped
                                && definitions
                                    .get(actual.id)
                                    .is_some_and(|definition| actual.frame < definition.frame_count)
                        })
                    && panel
                        .selected_index
                        .is_none_or(|index| index < panel.entries.len())
                    && (!panel.confirm_drop || panel.selected_index.is_some())
                    && panel.back_tracks[0].frame < 6
                    && panel.back_tracks[1].frame < 5
            }
            Some(HostActivity::FinalBattle { game }) => self
                .final_battle_rules()
                .is_ok_and(|rules| game.valid_saved_state(&rules)),
            Some(HostActivity::Battle { game }) => {
                let Ok(rules) = self.battle_rules() else {
                    return false;
                };
                let input = &game.input;
                if game.rules != rules
                    || !valid_battle_persistent(&game.persistent)
                    || input.sex > 1
                    || !(-1..25).contains(&input.career)
                    || !(0..=7).contains(&input.stage)
                    || input.carried.len() != 8
                    || input.equipped.len() != 6
                    || input.equipped.iter().any(|&id| !(-1..18).contains(&id))
                    || input
                        .carried
                        .iter()
                        .any(|item| !(-1..18).contains(&item.id) || !(0..=4).contains(&item.level))
                    || game.enemy >= 15
                    || game.background >= 9
                    || game.player_class < 0
                    || game.player_class > 30
                    || game.cards.len() != 5
                    || game.selected.len() != 5
                    || game.card_x.len() != 5
                    || game.used_cards.len() != 5
                    || game.used_selected.len() != 5
                    || game.card_count > game.card_capacity
                    || !(2..=5).contains(&game.card_capacity)
                    || game
                        .cards
                        .iter()
                        .chain(&game.used_cards)
                        .any(|card| !(0..15).contains(&card.kind))
                    || game.player_portrait_timers.len() != 4
                    || game.enemy_portrait_timers.len() != 4
                    || game.player_actor > 4
                    || game.enemy_actor > 4
                    || game.enemy_effect > 1
                    || game.god_effect > 2
                    || game.combo_count > 5
                    || game.attack_kind > 4
                    || game.help_page > 9
                    || game.pending_help
                        && (game.help
                            || !matches!(game.phase, BattlePhase::Playing | BattlePhase::Result))
                    || game.pending_help_next && !game.help
                    || game.help_caller_clock.is_some()
                        && (!game.help
                            || !matches!(game.phase, BattlePhase::Playing | BattlePhase::Result))
                    || game
                        .drawn_help
                        .iter()
                        .chain(game.help_backdrop.iter())
                        .any(|draw| {
                            draw.page >= 9
                                || game.tracks.get(&format!("help{}", draw.page)).is_none_or(
                                    |track| {
                                        draw.animation.resource != track.resource
                                            || draw.animation.frame_count != track.frame_count
                                            || !(0..track.frame_count)
                                                .contains(&draw.animation.frame)
                                            || draw.animation.interval != track.interval
                                            || draw.animation.x != track.x
                                            || draw.animation.y != track.y
                                    },
                                )
                        })
                    || game.help_backdrop.as_ref().is_some_and(|draw| {
                        game.help || draw.page != 8 || game.drawn_help.as_ref() != Some(draw)
                    })
                    || game
                        .pending_select
                        .is_some_and(|index| index >= game.card_count)
                    || game.hovered_card.is_some_and(|index| index >= 5)
                    || game
                        .drawn_bitmaps
                        .as_ref()
                        .and_then(|draw| draw.hovered.as_ref())
                        .is_some_and(|hover| {
                            hover.slot >= game.card_capacity || !(0..15).contains(&hover.card.kind)
                        })
                    || game
                        .drawn_hud
                        .as_ref()
                        .and_then(|draw| draw.attack_button_frame)
                        .is_some_and(|frame| frame > 2)
                    || game.pending_start && (game.phase != BattlePhase::Intro || game.help)
                    || game
                        .drawn_scene
                        .as_ref()
                        .is_some_and(|draw| match draw.phase {
                            BattlePhase::Intro => !matches!(
                                game.phase,
                                BattlePhase::Intro
                                    | BattlePhase::Playing
                                    | BattlePhase::Reward
                                    | BattlePhase::Finished
                            ),
                            BattlePhase::Result => {
                                !matches!(game.phase, BattlePhase::Reward | BattlePhase::Finished)
                            }
                            _ => true,
                        })
                {
                    return false;
                }
                let mut names = vec!["strong".to_owned()];
                for index in 0..5 {
                    for prefix in ["player", "enemy", "element", "hover", "selected"] {
                        names.push(format!("{prefix}{index}"));
                    }
                    names.push(format!("combo{}", index + 1));
                }
                for index in 0..2 {
                    for prefix in ["enemyEffect", "shield", "ready"] {
                        names.push(format!("{prefix}{index}"));
                    }
                }
                for index in 0..3 {
                    names.push(format!("god{index}"));
                }
                for index in 0..10 {
                    names.push(format!("help{index}"));
                }
                names.iter().all(|name| {
                    game.tracks.get(name).is_some_and(|track| {
                        track.frame_count > 0 && track.frame >= 0 && track.frame < track.frame_count
                    })
                })
            }
            _ => true,
        }
    }
}

fn valid_battle_persistent(persistent: &BattlePersistent) -> bool {
    persistent.enemies.len() == 15
        && persistent
            .enemies
            .iter()
            .all(|enemy| (0..=9).contains(&enemy.rank) && (0..=9).contains(&enemy.respawn_level))
        && persistent.cards.len() <= 5
        && persistent
            .cards
            .iter()
            .all(|card| (0..15).contains(&card.kind))
        && persistent.equipped_ids.len() == 6
        && persistent
            .equipped_ids
            .iter()
            .all(|&id| (-1..18).contains(&id))
}

pub(super) fn canonicalize_catalog_numbers(value: &mut Value) {
    match value {
        Value::Array(items) => {
            for item in items {
                canonicalize_catalog_numbers(item);
            }
        }
        Value::Object(fields) => {
            for item in fields.values_mut() {
                canonicalize_catalog_numbers(item);
            }
        }
        Value::Number(number) if number.is_f64() => {
            let float = number.as_f64().unwrap();
            // Beyond Number.MAX_SAFE_INTEGER JavaScript cannot preserve every
            // integer. Keep those representations distinct instead of rounding.
            if float.fract() == 0.0 && float.abs() <= 9_007_199_254_740_991.0 {
                *number = (float as i64).into();
            }
        }
        _ => {}
    }
}

pub(super) fn digest(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

// Preserve serializer field order independently from serde_json's sorted maps.
enum OrderedJson {
    Scalar(Value),
    Array(Vec<Self>),
    Object(Vec<(String, Self)>),
}
impl OrderedJson {
    fn retain_present(&mut self, raw: &Value) {
        match self {
            Self::Object(fields) => {
                fields.retain(|(key, _)| raw.get(key).is_some());
                for (key, v) in fields {
                    v.retain_present(&raw[key.as_str()]);
                }
            }
            Self::Array(items) => {
                for (i, v) in items.iter_mut().enumerate() {
                    v.retain_present(&raw[i]);
                }
            }
            Self::Scalar(_) => {}
        }
    }
}
impl Serialize for OrderedJson {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::{SerializeMap, SerializeSeq};
        match self {
            Self::Scalar(v) => v.serialize(s),
            Self::Array(items) => {
                let mut out = s.serialize_seq(Some(items.len()))?;
                for v in items {
                    out.serialize_element(v)?;
                }
                out.end()
            }
            Self::Object(fields) => {
                let mut out = s.serialize_map(Some(fields.len()))?;
                for (k, v) in fields {
                    out.serialize_entry(k, v)?;
                }
                out.end()
            }
        }
    }
}
impl<'de> Deserialize<'de> for OrderedJson {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = OrderedJson;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a JSON value")
            }
            fn visit_bool<E: serde::de::Error>(self, v: bool) -> Result<Self::Value, E> {
                Ok(OrderedJson::Scalar(v.into()))
            }
            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(OrderedJson::Scalar(v.into()))
            }
            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(OrderedJson::Scalar(v.into()))
            }
            fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<Self::Value, E> {
                Ok(OrderedJson::Scalar(json!(v)))
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(OrderedJson::Scalar(v.into()))
            }
            fn visit_string<E: serde::de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(OrderedJson::Scalar(v.into()))
            }
            fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                Ok(OrderedJson::Scalar(Value::Null))
            }
            fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                Ok(OrderedJson::Scalar(Value::Null))
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut a: A,
            ) -> Result<Self::Value, A::Error> {
                let mut items = vec![];
                while let Some(v) = a.next_element()? {
                    items.push(v);
                }
                Ok(OrderedJson::Array(items))
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut a: A,
            ) -> Result<Self::Value, A::Error> {
                let mut fields = vec![];
                while let Some(v) = a.next_entry()? {
                    fields.push(v);
                }
                Ok(OrderedJson::Object(fields))
            }
        }
        d.deserialize_any(Visitor)
    }
}
