use super::*;

impl BattleGame {
    pub(super) fn begin_player_attack(&mut self) {
        self.displayed_hp = i32::from(self.hp);
        self.repeat_count = self.attack_repeats;
        self.combo_count = self.selected.iter().filter(|&&v| v).count();
        self.attack_kind = 4;
        for i in 0..self.card_count {
            if self.selected[i] && self.cards[i].kind < 4 {
                self.attack_kind = self.cards[i].kind as usize;
            }
        }
        self.reset(&format!("combo{}", self.combo_count));
        self.attack_phase = 0;
        self.player_attacking = true;
        self.calculate_player(true);
        self.used_cards = self.cards.clone();
        self.used_selected = self.selected.clone();
        let mut remaining = vec![];
        let mut positions = vec![];
        for i in 0..self.card_count {
            if !self.selected[i] {
                remaining.push(self.cards[i].clone());
                positions.push(self.rules.card_positions[i][0]);
            }
        }
        self.card_count = remaining.len();
        for (i, card) in remaining.into_iter().enumerate() {
            self.cards[i] = card;
        }
        self.card_x.fill(580);
        for (i, x) in positions.into_iter().enumerate() {
            self.card_x[i] = x;
        }
        self.selected.fill(false);
        self.player_portrait_timers = vec![0, 1, 2, 3];
        self.sounds.push("showCards".into());
    }
    pub(super) fn after_player_damage(&mut self, rng: &mut ReplayRng) {
        self.player_seconds = 0;
        self.player_tenths = 0;
        self.repeat_count = self.repeat_count.wrapping_sub(1);
        if self.repeat_count > 0 {
            self.bank_player_attack = self.bank_player_attack.wrapping_add(self.attack_power);
            self.bank_player_defense = self.bank_player_defense.wrapping_add(self.defense_power);
            self.attack_phase = 1;
            self.player_actor = 1;
            self.reset("player1");
            return;
        }
        self.damage_enemy();
        if self.input.god == 1 && !self.input.traveling && rng.next_rand() % 2 == 1 {
            self.attack_phase = 9;
            self.god_effect = (rng.next_rand() % 3) as usize;
            let name = format!("god{}", self.god_effect);
            self.reset(&name);
            self.effect_palette(&name);
        } else {
            self.attack_phase = 0;
            self.player_attacking = false;
        }
    }
    pub(super) fn animate_attacks(&mut self, rng: &mut ReplayRng) {
        if self.player_attacking {
            if self.attack_phase == 0 {
                let draws = self
                    .drawn_bitmaps
                    .get_or_insert_with(BattleBitmapDraws::default);
                draws.combo_count = self.combo_count;
                for slot in 0..self.card_count {
                    if self.used_selected[slot] {
                        draws.used.push(BattleUsedCardDraw {
                            slot,
                            kind: self.used_cards[slot].kind,
                        });
                    }
                }
                let name = format!("combo{}", self.combo_count);
                self.sounds.push(format!("combo{}", self.combo_count));
                self.draw_track(&name);
                if self.last(&name) {
                    self.sound_stops.push(name);
                    self.strong_attack =
                        (self.card_capacity / 2 + 1) * 20 <= self.attack_power.max(0) as usize;
                    self.player_actor = if self.strong_attack { 2 } else { 1 };
                    self.attack_phase = 1;
                    if self.reflection < 0 {
                        self.sounds.push(
                            if self.strong_attack {
                                "playerStrong"
                            } else {
                                "playerWeak"
                            }
                            .into(),
                        );
                    }
                    self.reset(&format!("player{}", self.player_actor));
                }
            }
            if self.attack_phase == 1 {
                if self.strong_attack {
                    for (slot, timer) in self.player_portrait_timers.iter_mut().enumerate() {
                        *timer = (*timer - 1).max(0);
                        if *timer == 0 && slot < 4 {
                            self.drawn_titles.get_or_insert([0, 0])[0] |= 1 << slot;
                        }
                    }
                }
                if self.last(&format!("player{}", self.player_actor)) {
                    self.player_actor = 0;
                    self.attack_phase = 2;
                    if self.reflection < 0 {
                        self.sounds.push("enemyDefence".into());
                        if !self.strong_attack {
                            let name = format!("element{}", self.attack_kind);
                            self.reset(&name);
                            self.effect_palette(&name);
                        } else if !(self.input.sex == 0 && self.player_class == 18) {
                            self.reset("strong");
                            self.effect_palette("strong");
                        }
                    } else {
                        self.sounds.push("shield".into());
                        let name = format!("shield{}", self.reflection);
                        self.reset(&name);
                        self.effect_palette(&name);
                    }
                }
            } else if self.attack_phase == 2 {
                if self.reflection < 0 {
                    if !self.strong_attack {
                        let name = format!("element{}", self.attack_kind);
                        self.draw_track(&name);
                        if self.last(&name) {
                            self.after_player_damage(rng);
                        }
                    } else if self.last("strong")
                        || (self.input.sex == 0 && self.player_class == 18)
                    {
                        self.after_player_damage(rng);
                    } else {
                        self.draw_track("strong");
                    }
                } else {
                    let name = format!("shield{}", self.reflection);
                    self.draw_track(&name);
                    if self.reflection == 1 {
                        self.draw_track(&format!("player{}", self.player_actor));
                    }
                    self.sounds.push(format!("shieldBounce{}", self.reflection));
                    if self.last(&name) {
                        self.player_seconds = 0;
                        self.player_tenths = 0;
                        self.repeat_count = 0;
                        self.damage_enemy();
                        self.attack_phase = 0;
                        self.player_attacking = false;
                    }
                }
            } else if self.attack_phase == 9 {
                self.drawn_bitmaps
                    .get_or_insert_with(BattleBitmapDraws::default)
                    .god_effect = Some(self.god_effect);
                let name = format!("god{}", self.god_effect);
                self.draw_track(&name);
                if self.last(&name) {
                    self.attack_phase = 0;
                    self.player_attacking = false;
                    let before = self.enemy_hp;
                    self.enemy_hp = self
                        .enemy_hp
                        .wrapping_sub(match self.god_effect {
                            0 => self.enemy_max_hp / 4,
                            1 => self.enemy_max_hp / 2,
                            _ => self.enemy_max_hp,
                        })
                        .max(0);
                    self.enemy_damage = before.wrapping_sub(self.enemy_hp);
                    self.enemy_damage_frames = 60;
                    if self.enemy_hp == 0 {
                        self.won = true;
                    }
                }
            }
        }
        if self.enemy_attacking {
            if self.attack_phase == 3 {
                if self.last(&format!("enemy{}", self.enemy_actor)) {
                    self.sounds.push("playerHit".into());
                    self.enemy_effect = usize::from(self.strong_enemy);
                    self.attack_phase = 4;
                    self.enemy_actor = 0;
                    let name = format!("enemyEffect{}", self.enemy_effect);
                    self.reset(&name);
                    self.effect_palette(&name);
                }
            } else if self.attack_phase == 4 {
                let name = format!("enemyEffect{}", self.enemy_effect);
                self.draw_track(&name);
                if self.enemy_effect == 1 {
                    for (slot, timer) in self.enemy_portrait_timers.iter_mut().enumerate() {
                        *timer = (*timer - 1).max(0);
                        if *timer == 0 && slot < 4 {
                            self.drawn_titles.get_or_insert([0, 0])[1] |= 1 << slot;
                        }
                    }
                }
                if self.last(&name) {
                    self.attack_phase = 0;
                    self.enemy_attacking = false;
                    self.enemy_seconds = 0;
                    self.enemy_tenths = 0;
                    self.damage_player();
                }
            }
        }
    }
}
