use super::*;

impl BattleGame {
    pub(super) fn actor_layers(&mut self) {
        let player = format!("player{}", self.player_actor);
        let enemy = format!("enemy{}", self.enemy_actor);
        {
            let track = self.tracks.get_mut(&player).unwrap();
            if self.attack_phase == 4 {
                track.x = (track.x + 1).min(474);
                track.y = (track.y + 1).min(195);
            } else {
                track.x = 428;
                track.y = 149;
            }
        }
        if !(self.attack_phase == 2 && self.reflection == 1) {
            self.draw_track(&player);
        }
        {
            let track = self.tracks.get_mut(&enemy).unwrap();
            if self.attack_phase == 2 && self.reflection == -1 {
                track.x = (track.x - 1).max(38);
                if track.y > 1 {
                    track.y -= 1;
                }
            } else {
                track.x = 84;
                track.y = 46;
            }
        }
        self.draw_track(&enemy);
    }
    pub(super) fn update_bars(&mut self) {
        let mut hp_bars = self
            .hp_bars
            .unwrap_or([self.displayed_hp, self.displayed_enemy_hp]);
        self.drawn_hud = Some(BattleHudDraws {
            hp: hp_bars,
            tenths: [self.player_tenths, self.enemy_tenths],
            attack_button: false,
            attack_button_pressed: false,
            attack_button_frame: None,
            damage: Some([
                (self.player_damage_frames > 0).then_some(self.player_damage),
                (self.enemy_damage_frames > 0).then_some(self.enemy_damage),
            ]),
            powers: Some([None, None]),
        });
        self.shown_player_damage = self.player_damage_frames > 0;
        self.shown_enemy_damage = self.enemy_damage_frames > 0;
        if self.shown_player_damage {
            self.player_damage_frames -= 1;
        }
        if self.shown_enemy_damage {
            self.enemy_damage_frames -= 1;
        }
        if self.displayed_hp > i32::from(self.hp) {
            self.displayed_hp = (self.displayed_hp
                - i32::from((self.player_damage / 20 + 1) as i8))
            .max(i32::from(self.hp));
            hp_bars[0] = self.displayed_hp;
        }
        if self.displayed_enemy_hp > i32::from(self.enemy_hp) {
            self.displayed_enemy_hp = (self.displayed_enemy_hp
                - i32::from((self.enemy_damage / 20 + 1) as i8))
            .max(i32::from(self.enemy_hp));
            hp_bars[1] = self.displayed_enemy_hp;
        }
        self.hp_bars = Some(hp_bars);
        if i32::from(self.player_tenths) >= i32::from(self.player_cooldown) * 10 {
            if self.attack_phase == 0 && !self.player_attacking {
                self.sounds.push("cooldownReady".into());
            } else {
                self.sound_stops.push("cooldownReady".into());
            }
            self.draw_track("ready1");
        } else {
            self.sound_stops.push("cooldownReady".into());
        }
        if self.enemy_tenths >= self.enemy_cooldown.wrapping_mul(10) {
            self.draw_track("ready0");
        }
    }
    pub(super) fn deal_cards(&mut self) {
        self.dealing = false;
        for i in 0..self.card_count {
            let target = self.rules.card_positions[i][0];
            if self.card_x[i] != target {
                self.dealing = true;
                self.card_x[i] = (self.card_x[i] - 80).max(target);
                self.record_hand_card(i, false);
                break;
            }
        }
        // Native draws the moving card first, then every settled card. A card
        // that just reached its target is drawn twice; future cards stay hidden.
        if self.dealing {
            for i in 0..self.card_count {
                if self.card_x[i] == self.rules.card_positions[i][0] {
                    self.record_hand_card(i, false);
                }
            }
        }
    }
    pub(super) fn record_hand_card(&mut self, slot: usize, selected: bool) {
        self.drawn_bitmaps
            .get_or_insert_with(BattleBitmapDraws::default)
            .hand
            .push(BattleHandDraw {
                slot,
                kind: self.cards[slot].kind,
                selected,
                x: self.card_x[slot],
            });
    }
    pub(super) fn card_at(&self, pointer: BattlePointerSample, inclusive: bool) -> Option<usize> {
        self.rules
            .card_positions
            .iter()
            .take(self.card_count)
            .position(|position| {
                pointer.covers(
                    (i64::from(position[0]), i64::from(position[1])),
                    (48, 60),
                    inclusive,
                )
            })
    }
    pub(super) fn attack_pointer(&self, pointer: BattlePointerSample) -> Option<(bool, u8)> {
        let button = &self.rules.rendering["attackButton"];
        let origin = (button["x"].as_i64()?, button["y"].as_i64()?);
        let size = (button["width"].as_i64()?, button["height"].as_i64()? / 3);
        let release = pointer.left_released && pointer.covers(origin, size, true);
        let hover = pointer.covers(origin, size, false);
        let frame = if release || hover && pointer.left_held {
            2
        } else {
            u8::from(hover)
        };
        Some((release, frame))
    }
    pub(super) fn begin_result(&mut self) {
        if self.result_started {
            return;
        }
        if self.remaining == 0
            && !self.player_attacking
            && !self.enemy_attacking
            && self.enemy_hp != 0
        {
            self.experience += i32::from(self.rules.rewards[self.enemy][2]);
            self.money += i32::from(self.rules.rewards[self.enemy][3]);
            self.apply_reward_equipment();
            self.text = self.rules.timeout_text[self.enemy].clone();
            self.result_started = true;
        }
        if self.won && !self.result_started && self.displayed_enemy_hp == i32::from(self.enemy_hp) {
            self.sounds.push("enemyDamage".into());
            self.reset(&format!("enemy{}", self.enemy_actor));
            self.enemy_actor = 4;
            let row = &self.rules.rewards[self.enemy];
            self.experience += i32::from(row[1]) * i32::from(row[2]) / 100 + i32::from(row[2]);
            self.money += i32::from(row[0]) * i32::from(row[3]) / 100 + i32::from(row[3]);
            self.apply_reward_equipment();
            let record = &mut self.persistent.enemies[self.enemy];
            record.wins = record.wins.wrapping_add(1);
            record.rank = (record.rank + 1).min(9);
            record.encounters = record.rank << 1;
            self.text = if record.rank == 9 {
                self.rules.mastered_win_text.clone()
            } else {
                self.rules.win_text.clone()
            };
            self.result_started = true;
        }
        if self.lost && !self.result_started && self.displayed_hp == i32::from(self.hp) {
            self.sounds.push("playerLoss".into());
            self.player_actor = 4;
            self.reset("player4");
            self.loss_y = 0;
            self.text = self.rules.loss_text.clone();
            self.result_started = true;
        }
        if self.result_started {
            self.phase = BattlePhase::Result;
            self.phase_since = self.clock_ms;
        }
    }
    pub(super) fn begin_rewards(&mut self) {
        if self.drawn_scene.is_none()
            && matches!(self.phase, BattlePhase::Intro | BattlePhase::Result)
        {
            self.drawn_scene = Some(BattleSceneDraw {
                phase: self.phase,
                text: self.text.clone(),
            });
        }
        self.experience = self.experience.min(9999);
        self.money = self.money.min(99_999_999);
        self.reward_queue.clear();
        if self.money != self.input.money {
            self.reward_queue
                .push((0, self.input.money, self.money - self.input.money));
        }
        if self.experience != i32::from(self.input.experience) {
            self.reward_queue.push((
                1,
                i32::from(self.input.experience),
                self.experience - i32::from(self.input.experience),
            ));
        }
        if self.lost && self.remaining != 0 && self.money != 0 {
            self.reward_queue.push((2, self.money, -(self.money / 2)));
        }
        self.phase = BattlePhase::Reward;
        self.next_reward();
    }
    pub(super) fn next_reward(&mut self) {
        if self.reward_queue.is_empty() {
            self.finish();
            return;
        }
        let (kind, value, delta) = self.reward_queue.remove(0);
        self.bonus_kind = kind;
        self.bonus = Some(BonusAnimation::new(value, delta));
    }
    pub(super) fn finish(&mut self) {
        self.pending_start = false;
        self.hp = self.hp.min(self.max_hp);
        let record = &mut self.persistent.enemies[self.enemy];
        record.hp = self.enemy_hp.min(self.rules.enemy_hp[self.enemy][4]);
        record.encounters = record.encounters.wrapping_add(1);
        self.persistent.visits = self.persistent.visits.min(4) + 1;
        self.persistent.cards = self.cards[..self.card_count].to_vec();
        self.return_code = Some(if self.won {
            1
        } else if self.lost && self.remaining != 0 {
            2
        } else {
            0
        });
        if self.lost && self.remaining == 0 && !self.won {
            self.hp = 1;
        }
        // 0x433550 only animates the defeat penalty. Native never writes it
        // back to 0x4b648a; the retained money is deliberately unchanged.
        self.phase = BattlePhase::Finished;
        self.bonus = None;
    }
}
