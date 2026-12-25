//! Native 15 card combat: original packed arithmetic, persistent opponents,
//! real-time cooldowns, animation-driven attacks, and reward settlement.
use crate::{
    bonus::BonusAnimation, competition::CompetitionAnimation, original_rules::EquipmentSlot,
    rng::ReplayRng,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BattleRules {
    pub player_cooldown: Vec<i16>,
    pub career_power: Vec<i16>,
    pub base_cards: Vec<Vec<i16>>,
    pub card_positions: Vec<Vec<i16>>,
    pub enemy_cooldown: Vec<Vec<i16>>,
    pub enemy_hp: Vec<Vec<i16>>,
    pub modifiers: Vec<Vec<i16>>,
    pub combos: Vec<Vec<Vec<f64>>>,
    pub rewards: Vec<Vec<i16>>,
    pub enemy_power: Vec<Vec<i16>>,
    pub equipment: Vec<Vec<i16>>,
    pub enemy_names: Vec<String>,
    pub enemy_descriptions: Vec<String>,
    pub intro_text: Vec<Vec<String>>,
    pub timeout_text: Vec<String>,
    pub win_text: String,
    pub mastered_win_text: String,
    pub mastered_intro_text: String,
    pub loss_text: String,
    #[serde(default)]
    pub rendering: serde_json::Value,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BattleInput {
    pub hp: i16,
    pub max_hp: i16,
    pub experience: i16,
    pub money: i32,
    pub sex: usize,
    pub stage: i16,
    pub career: i16,
    pub career_level: i16,
    pub life_level: i16,
    pub stamina: i16,
    pub intelligence: i16,
    pub morality: i16,
    pub charm: i16,
    pub mission_kind: i16,
    pub mission_target: i16,
    pub god: i16,
    pub traveling: bool,
    pub invulnerable: bool,
    pub equipped: Vec<i16>,
    pub carried: Vec<EquipmentSlot>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[derive(Default)]
pub struct BattleCard {
    pub kind: i8,
    pub attack: i32,
    pub defense: i32,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BattlePointerSample {
    pub point: (i32, i32),
    pub left_released: bool,
    pub left_held: bool,
}
impl BattlePointerSample {
    fn covers(self, origin: (i64, i64), size: (i64, i64), inclusive: bool) -> bool {
        let x = i64::from(self.point.0) - origin.0;
        let y = i64::from(self.point.1) - origin.1;
        if inclusive {
            (0..=size.0).contains(&x) && (0..=size.1).contains(&y)
        } else {
            (1..size.0).contains(&x) && (1..size.1).contains(&y)
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BattleEnemy {
    pub hp: i16,
    pub respawn_level: i16,
    pub encounters: i16,
    pub wins: i16,
    pub rank: i16,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BattlePersistent {
    pub enemies: Vec<BattleEnemy>,
    pub cards: Vec<BattleCard>,
    pub visits: u8,
    #[serde(default = "empty_equipment")]
    pub equipped_ids: Vec<i16>,
}
fn empty_equipment() -> Vec<i16> {
    vec![-1; 6]
}
impl BattlePersistent {
    pub fn new(rules: &BattleRules) -> Self {
        Self {
            enemies: rules
                .enemy_hp
                .iter()
                .map(|hp| BattleEnemy {
                    hp: hp[0],
                    respawn_level: 0,
                    encounters: 0,
                    wins: 0,
                    rank: 0,
                })
                .collect(),
            cards: vec![],
            visits: 0,
            equipped_ids: empty_equipment(),
        }
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum BattlePhase {
    Opening,
    Intro,
    Playing,
    Result,
    Reward,
    Finished,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BattleSceneDraw {
    pub phase: BattlePhase,
    pub text: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BattleHelpDraw {
    pub page: usize,
    pub animation: CompetitionAnimation,
}
fn is_false(value: &bool) -> bool {
    !*value
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BattleHandDraw {
    pub slot: usize,
    pub kind: i8,
    pub selected: bool,
    pub x: i16,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BattleUsedCardDraw {
    pub slot: usize,
    pub kind: i8,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct BattleHoverDraw {
    pub slot: usize,
    pub card: BattleCard,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BattleBitmapDraws {
    pub hand: Vec<BattleHandDraw>,
    pub used: Vec<BattleUsedCardDraw>,
    pub combo_count: usize,
    pub god_effect: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hovered: Option<BattleHoverDraw>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BattleHudDraws {
    // Player, enemy. HP is read before smoothing, tenths before attack resets.
    pub hp: [i32; 2],
    pub tenths: [i16; 2],
    pub attack_button: bool,
    pub attack_button_pressed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack_button_frame: Option<u8>,
    // A missing outer value is old-save history. An inner None means the
    // original HUD did not draw damage for that side on this iteration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damage: Option<[Option<i16>; 2]>,
    // 00433E3D/00433E61 submit the preview before an accepted attack can
    // recalculate its equipped values. Inner None records no submitted label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub powers: Option<[Option<i16>; 2]>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BattleGame {
    pub phase: BattlePhase,
    pub clock_ms: u32,
    pub phase_since: u32,
    pub input: BattleInput,
    pub persistent: BattlePersistent,
    pub rules: BattleRules,
    pub opening_left_x: i16,
    pub opening_right_x: i16,
    pub show_opening: bool,
    pub enemy: usize,
    pub background: usize,
    pub player_class: i16,
    pub mission_started: bool,
    pub hp: i16,
    pub max_hp: i16,
    pub enemy_hp: i16,
    pub enemy_max_hp: i16,
    pub money: i32,
    pub experience: i32,
    pub card_capacity: usize,
    pub cards: Vec<BattleCard>,
    pub card_count: usize,
    pub selected: Vec<bool>,
    pub card_x: Vec<i16>,
    pub dealing: bool,
    pub player_cooldown: i16,
    pub enemy_cooldown: i16,
    pub player_tenths: i16,
    pub enemy_tenths: i16,
    pub player_seconds: i16,
    pub enemy_seconds: i16,
    pub last_tenth: u32,
    pub last_second: u32,
    pub remaining: i16,
    pub attack_power: i16,
    pub defense_power: i16,
    pub enemy_attack: i16,
    pub enemy_defense: i16,
    pub bank_player_attack: i16,
    pub bank_player_defense: i16,
    pub bank_enemy_attack: i16,
    pub bank_enemy_defense: i16,
    pub attack_phase: u8,
    pub player_attacking: bool,
    pub enemy_attacking: bool,
    pub player_actor: usize,
    pub enemy_actor: usize,
    pub enemy_effect: usize,
    pub combo_count: usize,
    pub attack_kind: usize,
    pub repeat_count: i8,
    pub attack_repeats: i8,
    pub reflection: i8,
    pub strong_attack: bool,
    pub strong_enemy: bool,
    pub god_effect: usize,
    pub used_cards: Vec<BattleCard>,
    pub used_selected: Vec<bool>,
    pub player_portrait_timers: Vec<i16>,
    pub enemy_portrait_timers: Vec<i16>,
    pub loss_y: i16,
    pub won: bool,
    pub lost: bool,
    pub result_started: bool,
    pub return_code: Option<u8>,
    pub text: String,
    pub displayed_hp: i32,
    pub displayed_enemy_hp: i32,
    pub player_damage: i16,
    pub enemy_damage: i16,
    pub player_damage_frames: i16,
    pub enemy_damage_frames: i16,
    pub shown_player_damage: bool,
    pub shown_enemy_damage: bool,
    pub hovered_card: Option<usize>,
    pub palette_resource: String,
    pub tracks: BTreeMap<String, CompetitionAnimation>,
    pub layers: Vec<CompetitionAnimation>,
    pub sounds: Vec<String>,
    pub sound_stops: Vec<String>,
    // Call identity is independent of milliseconds: the original can accept
    // another card/attack on a second visible iteration at the same clock.
    // Older snapshots acquire this only when they submit a new native call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound_serial: Option<u32>,
    // Actual 0042F340/0042F3A0 bitmap draws, before the caller changes phase.
    // None preserves old serialized games until their next real tick.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn_titles: Option<[u8; 2]>,
    // 00432878/00431ED5/0042F1F0 draw before hand compaction and phase changes.
    // Missing history in old web saves is retained until a real tick.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn_bitmaps: Option<BattleBitmapDraws>,
    // Native HP quotient/remainder caches are independent of displayed_hp:
    // 00433F76 resets that scalar without updating 004BA6EC/004BA6EE.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hp_bars: Option<[i32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn_hud: Option<BattleHudDraws>,
    // The original submits its last Intro/Result view before returning to the
    // caller. Only transition frames need a view distinct from settled state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn_scene: Option<BattleSceneDraw>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub pending_start: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub pending_help: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub pending_help_next: bool,
    // HELP is a nested loop. Its last submit precedes the suspended caller's
    // draw, whose local clock remains the value sampled before entering HELP.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help_caller_clock: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn_help: Option<BattleHelpDraw>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help_backdrop: Option<BattleHelpDraw>,
    pub bonus: Option<BonusAnimation>,
    pub bonus_kind: u8,
    pub reward_queue: Vec<(u8, i32, i32)>,
    #[serde(default)]
    pub help: bool,
    #[serde(default)]
    pub help_page: usize,
    #[serde(default)]
    pub help_since: u32,
    #[serde(default)]
    pub pending_select: Option<usize>,
    #[serde(default)]
    pub pending_attack: bool,
    #[serde(default)]
    pub pending_skip: bool,
}
impl BattleGame {
    pub fn new(
        input: BattleInput,
        mut persistent: BattlePersistent,
        rules: &BattleRules,
        rng: &mut ReplayRng,
    ) -> Result<Self, String> {
        let original_persistent = persistent.clone();
        let original_rng = rng.clone();
        if input.sex > 1
            || !(0..=7).contains(&input.stage)
            || !(-1..25).contains(&input.career)
            || !(1..=50).contains(&input.life_level)
            || input.equipped.len() != 6
            || input.carried.len() != 8
            || input.equipped.iter().any(|&id| !(-1..18).contains(&id))
            || input
                .carried
                .iter()
                .any(|item| !(-1..18).contains(&item.id) || !(0..=4).contains(&item.level))
            || persistent.enemies.len() != 15
            || persistent.cards.len() > 5
            || persistent.enemies.iter().any(|enemy| {
                !(0..=9).contains(&enemy.rank) || !(0..=9).contains(&enemy.respawn_level)
            })
        {
            return Err("Invalid original battle state".into());
        }
        let player_class = if input.career == -1 {
            if input.stage < 6 {
                input.stage + 25
            } else {
                30
            }
        } else {
            input.career
        };
        let selected_enemy = if input.stage == 2 {
            0
        } else if (3..=5).contains(&input.stage) {
            rng.next_rand() as usize % 5 + 1
        } else {
            rng.next_rand() as usize % 9 + 6
        };
        let background = rng.next_rand() as usize % 9;
        let mut player_cooldown = rules.player_cooldown[((input.life_level - 1) / 10) as usize];
        // Native computes the enemy's cooldown before applying a quest override.
        let mut enemy_cooldown = rules.enemy_cooldown[selected_enemy]
            [(persistent.enemies[selected_enemy].rank as usize).min(4)];
        let enemy = if input.mission_kind == 2 && input.mission_target > 1 {
            (input.mission_target - 2) as usize
        } else {
            selected_enemy
        };
        if enemy >= 15 {
            return Err("Original battle mission target is outside the fifteen enemies".into());
        }
        let record = &mut persistent.enemies[enemy];
        let enemy_max_hp = rules.enemy_hp[enemy][(record.rank as usize).min(4)];
        if record.hp < 1 {
            if record.respawn_level < 9 {
                record.respawn_level += 1;
                record.hp = rules.enemy_hp[enemy][(record.respawn_level as usize).min(4)];
            } else {
                record.hp = 0;
            }
        }
        let enemy_hp = record.hp.min(enemy_max_hp);
        let card_capacity = match input.stage {
            0 => 2,
            1 | 2 => 3,
            3 => 4,
            _ => 5,
        };
        persistent.cards.truncate(card_capacity);
        let card_count = persistent.cards.len();
        let mut cards = persistent.cards.clone();
        cards.resize(5, BattleCard::default());
        let mut attack_repeats = 1;
        for &id in &input.equipped {
            if id < 0 {
                continue;
            }
            let level = input
                .carried
                .iter()
                .find(|slot| slot.id == id)
                .map_or(0, |slot| slot.level) as usize;
            let table = &rules.equipment[id as usize];
            match id {
                0..=2 => enemy_cooldown = enemy_cooldown.wrapping_add(table[level]),
                5 => attack_repeats = table[level] as i8,
                9..=11 => player_cooldown = player_cooldown.wrapping_add(table[level]).max(0),
                _ => {}
            }
        }
        let rank = record.rank as usize;
        let text = if rank == 9 {
            rules.mastered_intro_text.clone()
        } else {
            rules.intro_text[enemy]
                [rank.min(4) * 2 + usize::from(record.encounters != record.rank * 2)]
            .clone()
        };
        let won = rank == 9;
        let money = input.money + if won { 5000 } else { 0 };
        let mut result = Self {
            phase: if input.hp == 0 {
                BattlePhase::Finished
            } else {
                BattlePhase::Opening
            },
            clock_ms: 0,
            phase_since: 0,
            opening_left_x: -412,
            opening_right_x: 640,
            show_opening: input.hp != 0,
            hp: input.hp,
            max_hp: input.max_hp,
            money,
            experience: i32::from(input.experience),
            enemy,
            background,
            player_class,
            mission_started: input.mission_kind == 2,
            enemy_hp,
            enemy_max_hp,
            input,
            persistent,
            rules: rules.clone(),
            card_capacity,
            cards,
            card_count,
            selected: vec![false; 5],
            card_x: vec![580; 5],
            dealing: false,
            player_cooldown,
            enemy_cooldown,
            player_tenths: player_cooldown * 10,
            enemy_tenths: 0,
            player_seconds: player_cooldown,
            enemy_seconds: 0,
            last_tenth: 0,
            last_second: 0,
            remaining: 80,
            attack_power: 0,
            defense_power: 0,
            enemy_attack: 0,
            enemy_defense: 0,
            bank_player_attack: 0,
            bank_player_defense: 0,
            bank_enemy_attack: 0,
            bank_enemy_defense: 0,
            attack_phase: 0,
            player_attacking: false,
            enemy_attacking: false,
            player_actor: 0,
            enemy_actor: 0,
            enemy_effect: 0,
            combo_count: 0,
            attack_kind: 0,
            repeat_count: 0,
            attack_repeats,
            reflection: -1,
            strong_attack: false,
            strong_enemy: false,
            god_effect: 0,
            used_cards: vec![BattleCard::default(); 5],
            used_selected: vec![false; 5],
            player_portrait_timers: vec![0, 1, 2, 3],
            enemy_portrait_timers: vec![0, 1, 2, 3],
            loss_y: 0,
            won,
            lost: false,
            result_started: false,
            return_code: None,
            text,
            displayed_hp: 0,
            displayed_enemy_hp: i32::from(enemy_hp),
            player_damage: 0,
            enemy_damage: 0,
            player_damage_frames: 0,
            enemy_damage_frames: 0,
            shown_player_damage: false,
            shown_enemy_damage: false,
            hovered_card: None,
            palette_resource: String::new(),
            tracks: BTreeMap::new(),
            layers: vec![],
            sounds: vec![],
            sound_stops: vec![],
            sound_serial: None,
            drawn_titles: Some([0, 0]),
            drawn_bitmaps: Some(BattleBitmapDraws::default()),
            hp_bars: None,
            drawn_hud: None,
            drawn_scene: None,
            pending_start: false,
            pending_help: false,
            pending_help_next: false,
            help_caller_clock: None,
            drawn_help: None,
            help_backdrop: None,
            bonus: None,
            bonus_kind: 0,
            reward_queue: vec![],
            help: false,
            help_page: 0,
            help_since: 0,
            pending_select: None,
            pending_attack: false,
            pending_skip: false,
        };
        result.displayed_hp = i32::from(result.hp);
        if result.input.hp == 0 {
            result.return_code = Some(2);
            result.money = result.input.money;
            result.won = false;
            result.mission_started = false;
            result.persistent = original_persistent;
            *rng = original_rng;
        }
        result.load_tracks()?;
        Ok(result)
    }
    fn level(&self, id: i16) -> usize {
        self.input
            .carried
            .iter()
            .find(|item| item.id == id)
            .map_or(0, |item| item.level) as usize
    }
    pub fn refill(&mut self, rng: &mut ReplayRng) {
        for index in self.card_count..self.card_capacity {
            let mut kind = (rng.next_rand() % 5) as i8;
            if kind > 3 {
                kind = (rng.next_rand() % 11) as i8 + 4;
            }
            let mut card = BattleCard {
                kind,
                attack: 0,
                defense: 0,
            };
            if kind < 4 {
                let row = &self.rules.base_cards[kind as usize];
                let base_attack =
                    rng.next_rand() as i32 % (i32::from(row[1] - row[0]) + 1) + i32::from(row[0]);
                let base_defense =
                    rng.next_rand() as i32 % (i32::from(row[3] - row[2]) + 1) + i32::from(row[2]);
                let scale = |base: i32| {
                    if self.input.career == -1 {
                        (i32::from(self.input.life_level) * 3 + 100) * base / 100
                    } else {
                        ((i32::from(self.rules.career_power[self.input.career as usize])
                            * i32::from(self.input.career_level + 9)
                            * base
                            / 10)
                            * i32::from(self.input.life_level + 100)
                            / 100)
                            / 100
                    }
                };
                card.attack = scale(base_attack)
                    + (i32::from(self.input.intelligence) * base_attack) / 10000
                    + (i32::from(self.input.stamina) * base_attack) / 10000;
                card.defense = scale(base_defense)
                    + (i32::from(self.input.charm) * base_defense) / 10000
                    + (i32::from(self.input.morality) * base_defense) / 10000;
            }
            self.cards[index] = card;
        }
        self.card_count = self.card_capacity;
    }
    fn select_now(&mut self, index: usize) {
        if self.player_attacking || self.dealing || index >= self.card_count {
            return;
        }
        self.sounds.push("card".into());
        if self.selected[index] {
            self.selected[index] = false;
            return;
        }
        let kind = self.cards[index].kind;
        if kind < 4 {
            for i in 0..self.card_count {
                if self.cards[i].kind < 4 && self.cards[i].kind != kind {
                    self.selected[i] = false;
                }
            }
        }
        self.selected[index] = true;
    }
    pub fn select_card(&mut self, index: usize) -> Result<(), String> {
        if self.phase != BattlePhase::Playing
            || self.help
            || self.player_attacking
            || self.dealing
            || index >= self.card_count
        {
            return Err("Battle card cannot be selected now".into());
        }
        self.pending_select = Some(index);
        Ok(())
    }
    pub fn hover_card(&mut self, index: Option<usize>) -> Result<(), String> {
        if index.is_some_and(|index| index >= self.card_count) {
            return Err("Unknown battle card".into());
        }
        self.hovered_card = index;
        Ok(())
    }
    pub fn attack(&mut self) -> Result<(), String> {
        if !self.can_attack() {
            return Err("Original battle attack is not ready".into());
        }
        self.pending_attack = true;
        Ok(())
    }
    fn attack_button_visible(&self) -> bool {
        self.phase == BattlePhase::Playing
            && !self.help
            && !self.result_started
            && !self.won
            && !self.lost
            && !self.player_attacking
            && !self.dealing
            && self.player_cooldown < self.player_tenths / 10
            && self.player_cooldown <= self.player_seconds
    }
    pub fn can_attack(&self) -> bool {
        self.attack_button_visible() && !self.enemy_attacking && self.selected.iter().any(|&v| v)
    }
    pub fn calculate_player(&mut self, commit: bool) {
        let mut bases = 0;
        let mut last_base = 0;
        let mut modifier = 0;
        let mut add_attack = 0i16;
        let mut add_defense = 0i16;
        let mut attack = 0i16;
        let mut defense = 0i16;
        for index in 0..self.card_capacity {
            if self.selected[index] {
                let card = &self.cards[index];
                if card.kind < 4 {
                    bases += 1;
                    last_base = card.kind as usize;
                } else {
                    modifier = card.kind;
                    add_attack =
                        add_attack.wrapping_add(self.rules.modifiers[card.kind as usize][0]);
                    add_defense =
                        add_defense.wrapping_add(self.rules.modifiers[card.kind as usize][1]);
                }
                attack = attack.wrapping_add(card.attack as i16);
                defense = defense.wrapping_add(card.defense as i16);
            }
        }
        if bases > 1 {
            let combo = &self.rules.combos[last_base][bases - 2];
            if combo[0] != 0.0 {
                attack = (f64::from(attack) * combo[0]).trunc() as i32 as i16;
            }
            if combo[1] != 0.0 {
                defense = (f64::from(defense) * combo[1]).trunc() as i32 as i16;
            }
        }
        if modifier != 0 {
            attack = attack.wrapping_add((i32::from(attack) * i32::from(add_attack) / 100) as i16);
            defense =
                defense.wrapping_add((i32::from(defense) * i32::from(add_defense) / 100) as i16);
        }
        if commit {
            for &id in &self.input.equipped {
                if id < 0 {
                    continue;
                }
                let level = self.level(id);
                let row = &self.rules.equipment[id as usize];
                match id {
                    5 => {
                        attack = attack.wrapping_add(
                            (i32::from(row[6 + level]) * i32::from(attack) / 100) as i16,
                        )
                    }
                    12..=14 => {
                        attack = attack
                            .wrapping_add((i32::from(row[level]) * i32::from(attack) / 100) as i16)
                    }
                    15..=17 => {
                        defense = defense
                            .wrapping_add((i32::from(row[level]) * i32::from(defense) / 100) as i16)
                    }
                    _ => {}
                }
            }
            self.bank_player_attack = self.bank_player_attack.wrapping_add(attack);
            self.bank_player_defense = self.bank_player_defense.wrapping_add(defense);
        }
        self.attack_power = attack;
        self.defense_power = defense;
        self.reflection = if last_base == 3 {
            i8::from(self.selected.iter().filter(|&&v| v).count() < self.card_capacity / 2 + 1)
        } else {
            -1
        };
    }
    pub fn calculate_enemy(&mut self, rng: &mut ReplayRng) {
        let rank = i32::from(self.persistent.enemies[self.enemy].rank);
        let row = &self.rules.enemy_power[self.enemy];
        let attack = (rng.next_rand() % 30) as i16 + row[0];
        self.enemy_attack = attack.wrapping_add((rank * i32::from(attack) * 2 / 3) as i16);
        let defense = (rng.next_rand() % 30) as i16 + row[1];
        self.enemy_defense = defense.wrapping_add((rank * i32::from(defense) * 2 / 3) as i16);
        self.bank_enemy_attack = self.bank_enemy_attack.wrapping_add(self.enemy_attack);
        self.bank_enemy_defense = self.bank_enemy_defense.wrapping_add(self.enemy_defense);
        self.strong_enemy = i32::from(row[0]) + 30 <= i32::from(self.enemy_attack);
    }
    pub fn damage_player(&mut self) {
        let before = self.hp;
        if self.bank_player_defense < self.bank_enemy_attack {
            if !self.input.invulnerable {
                self.hp = self.hp.wrapping_add(
                    self.bank_player_defense
                        .wrapping_sub(self.bank_enemy_attack),
                );
            }
            self.player_damage_frames = 60;
        }
        self.hp = self.hp.max(0);
        self.bank_player_defense = 0;
        self.bank_enemy_attack = 0;
        self.player_damage = before.wrapping_sub(self.hp);
        if self.hp == 0 {
            self.lost = true;
        }
    }
    pub fn damage_enemy(&mut self) {
        let before = self.enemy_hp;
        if self.bank_enemy_defense < self.bank_player_attack {
            self.enemy_hp = self.enemy_hp.wrapping_add(
                self.bank_enemy_defense
                    .wrapping_sub(self.bank_player_attack),
            );
            self.enemy_damage_frames = 60;
        }
        self.enemy_hp = self.enemy_hp.max(0);
        self.bank_enemy_defense = 0;
        self.bank_player_attack = 0;
        self.enemy_damage = before.wrapping_sub(self.enemy_hp);
        if self.enemy_hp == 0 {
            self.won = true;
        }
    }
    fn apply_reward_equipment(&mut self) {
        let base = &self.rules.rewards[self.enemy];
        let exp = i32::from(base[2]);
        let money = i32::from(base[3]);
        for &id in &self.input.equipped {
            if id < 0 {
                continue;
            }
            let row = &self.rules.equipment[id as usize];
            let level = self.level(id);
            match id {
                0..=2 | 9..=11 => self.experience += i32::from(row[level + 6]) * exp / 100,
                3 | 4 => {
                    self.money += money * i32::from(row[level]) / 100;
                    self.experience += exp * i32::from(row[level + 6]) / 100;
                }
                6..=8 => {
                    self.experience += exp * i32::from(row[level]) / 100;
                    self.money += money * i32::from(row[level + 6]) / 100;
                }
                _ => {}
            }
        }
    }
}

mod animation;

mod attacks;

mod resolution;

mod tick;
