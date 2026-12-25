use super::*;

impl BattleGame {
    pub fn tick(&mut self, elapsed_ms: u32, rng: &mut ReplayRng) {
        self.tick_with_pointer(elapsed_ms, rng, None);
    }
    pub fn tick_with_pointer(
        &mut self,
        elapsed_ms: u32,
        rng: &mut ReplayRng,
        pointer: Option<BattlePointerSample>,
    ) {
        self.drawn_scene = None;
        self.drawn_help = None;
        self.help_backdrop = None;
        if self.phase == BattlePhase::Finished {
            return;
        }
        self.clock_ms = self.clock_ms.wrapping_add(elapsed_ms);
        self.layers.clear();
        self.sounds.clear();
        self.sound_stops.clear();
        self.drawn_titles = Some([0, 0]);
        self.drawn_bitmaps = Some(BattleBitmapDraws::default());
        self.drawn_hud = None;
        self.show_opening = false;
        if self.phase == BattlePhase::Opening {
            self.show_opening = true;
            self.opening_left_x = (self.opening_left_x + 16).min(0);
            self.opening_right_x = (self.opening_right_x - 16).max(228);
            if self.opening_left_x == 0 && self.opening_right_x == 228 {
                self.phase = BattlePhase::Intro;
                self.phase_since = self.clock_ms;
                self.help = self.persistent.visits == 0;
                self.help_since = self.clock_ms;
                if self.help {
                    self.draw_help_entry();
                } else {
                    self.draw_intro_handoff();
                }
            }
            return;
        }
        if self.help {
            self.draw_help_page();
            let next = std::mem::take(&mut self.pending_help_next);
            if next || self.clock_ms >= self.help_since.wrapping_add(10000) {
                let _ = self.start();
            }
            if !self.help {
                if let Some(sampled_clock) = self.help_caller_clock.take() {
                    self.help_backdrop = self.drawn_help.clone();
                    self.layers.clear();
                    // Restore the live hover without reusing the help page's click.
                    let hover = pointer.map(|sample| BattlePointerSample {
                        left_released: false,
                        ..sample
                    });
                    self.tick_caller(sampled_clock, rng, hover);
                } else if self.phase == BattlePhase::Intro {
                    // 00432F19 returns from HELP into the first dialogue poll.
                    self.layers.clear();
                    self.draw_intro_handoff();
                }
            }
            return;
        }
        if self.phase == BattlePhase::Intro {
            self.actor_layers();
            if std::mem::take(&mut self.pending_start)
                || self.clock_ms.wrapping_sub(self.phase_since) > 10000
            {
                let _ = self.start();
            }
            return;
        }
        if self.phase == BattlePhase::Reward {
            let skip = std::mem::take(&mut self.pending_skip);
            if let Some(bonus) = &mut self.bonus
                && !bonus.tick(self.clock_ms, rng, skip)
            {
                self.next_reward();
            }
            return;
        }
        if !self.result_started {
            if self.clock_ms >= self.last_tenth.wrapping_add(100) {
                self.player_tenths = self.player_tenths.wrapping_add(1);
                self.enemy_tenths = self.enemy_tenths.wrapping_add(1);
                self.last_tenth = self.clock_ms;
            }
            if self.clock_ms >= self.last_second.wrapping_add(1000) {
                self.player_seconds = self.player_seconds.wrapping_add(1);
                self.enemy_seconds = self.enemy_seconds.wrapping_add(1);
                if self.remaining > 0 {
                    self.remaining -= 1;
                }
                self.last_second = self.clock_ms;
            }
        }
        let combat_intent = self.phase == BattlePhase::Playing
            && !self.result_started
            && !self.player_attacking
            && (self.pending_select.is_some()
                || self.pending_attack
                || pointer.is_some_and(|sample| {
                    sample.left_released
                        && (self.card_at(sample, true).is_some()
                            || self.can_attack()
                                && self
                                    .attack_pointer(sample)
                                    .is_some_and(|(released, _)| released))
                }));
        if !combat_intent && std::mem::take(&mut self.pending_help) {
            let _ = self.show_help();
            self.help_caller_clock = Some(self.clock_ms);
            self.draw_help_entry();
            return;
        }
        self.tick_caller(self.clock_ms, rng, pointer);
        if !matches!(self.phase, BattlePhase::Playing | BattlePhase::Result) {
            self.pending_help = false;
        }
    }
    pub(super) fn tick_caller(
        &mut self,
        sampled_clock: u32,
        rng: &mut ReplayRng,
        pointer: Option<BattlePointerSample>,
    ) {
        self.update_bars();
        self.actor_layers();
        if !self.result_started {
            self.refill(rng);
            self.deal_cards();
            // 00432580 advances the deal before testing release and hover.
            let selected = self.pending_select.take().or_else(|| {
                pointer
                    .filter(|sample| sample.left_released && self.phase == BattlePhase::Playing)
                    .and_then(|sample| self.card_at(sample, true))
            });
            if let Some(index) = selected {
                self.select_now(index);
            }
            if let Some(sample) = pointer {
                self.hovered_card = if self.dealing {
                    None
                } else {
                    self.card_at(sample, false)
                };
            }
            for slot in 0..self.card_count {
                if !self.dealing {
                    self.record_hand_card(slot, self.selected[slot]);
                }
                if self.selected[slot] {
                    self.draw_track(&format!("selected{slot}"));
                }
            }
            if !self.dealing
                && let Some(slot) = self.hovered_card.filter(|&slot| slot < self.card_count)
            {
                self.draw_track(&format!("hover{slot}"));
                if pointer.is_some() {
                    self.drawn_bitmaps
                        .get_or_insert_with(BattleBitmapDraws::default)
                        .hovered = Some(BattleHoverDraw {
                        slot,
                        card: self.cards[slot].clone(),
                    });
                }
            }
            self.animate_attacks(rng);
            if !self.player_attacking {
                self.calculate_player(false);
            }
            if let Some(draw) = &mut self.drawn_hud {
                draw.powers = Some([Some(self.attack_power), Some(self.defense_power)]);
            }
        }
        // 00433F0E draws the button before the accepted release and result guards.
        let button_visible = self.attack_button_visible();
        let pointer_button = pointer.and_then(|sample| self.attack_pointer(sample));
        let attack = std::mem::take(&mut self.pending_attack)
            || pointer_button.is_some_and(|(released, _)| released);
        if let Some(draw) = &mut self.drawn_hud {
            draw.attack_button = button_visible;
            draw.attack_button_pressed =
                button_visible && (attack || pointer_button.is_some_and(|(_, frame)| frame == 2));
            if button_visible {
                draw.attack_button_frame =
                    pointer_button.map(|(_, frame)| if attack { 2 } else { frame });
            }
        }
        if attack && self.can_attack() {
            self.begin_player_attack();
        }
        if self.enemy_cooldown <= self.enemy_tenths / 10
            && self.enemy_cooldown <= self.enemy_seconds
            && !self.enemy_attacking
            && !self.player_attacking
            && !self.won
            && !self.lost
            && self.remaining > 0
        {
            self.enemy_portrait_timers = vec![0, 1, 2, 3];
            self.calculate_enemy(rng);
            if self.strong_enemy {
                self.sounds.push("enemyStrong".into());
            }
            self.enemy_actor = usize::from(self.strong_enemy) + 1;
            self.reset(&format!("enemy{}", self.enemy_actor));
            self.enemy_attacking = true;
            self.attack_phase = 3;
        }
        if self.result_started {
            if self.won {
                if self.last(&format!("enemy{}", self.enemy_actor)) {
                    self.begin_rewards();
                }
            } else if self.lost && self.remaining != 0 {
                self.loss_y = (self.loss_y + 10).min(200);
                if self.last(&format!("player{}", self.player_actor)) {
                    self.begin_rewards();
                }
            } else if sampled_clock >= self.phase_since.wrapping_add(4000) {
                self.begin_rewards();
            }
        } else {
            self.begin_result();
        }
        let calls = (self.sounds.len() + self.sound_stops.len()) as u32;
        if calls != 0 {
            self.sound_serial = Some(self.sound_serial.unwrap_or(0).wrapping_add(calls));
        }
    }
}
