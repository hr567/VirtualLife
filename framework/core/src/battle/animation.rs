use super::*;

impl BattleGame {
    pub(super) fn load_tracks(&mut self) -> Result<(), String> {
        let r = &self.rules.rendering;
        let class = self.player_class as usize;
        let sex = self.input.sex;
        let enemy = self.enemy;
        let mut rows = vec![];
        for i in 0..5 {
            rows.extend([
                (format!("player{i}"), r["actors"][sex][class][i].clone()),
                (format!("enemy{i}"), r["enemyActors"][enemy][i].clone()),
                (format!("element{i}"), r["elementEffects"][i].clone()),
                (format!("combo{}", i + 1), r["cardCombo"][i].clone()),
                (format!("hover{i}"), r["playerCardFlips"][i].clone()),
                (format!("selected{i}"), r["enemyCardFlips"][i].clone()),
            ]);
        }
        rows.push((
            "strong".into(),
            r["playerStrongEffects"][sex][class].clone(),
        ));
        for i in 0..2 {
            rows.extend([
                (
                    format!("enemyEffect{i}"),
                    r["enemyStrongEffects"][enemy][i].clone(),
                ),
                (format!("shield{i}"), r["shields"][i].clone()),
                (format!("ready{i}"), r["healthFlares"][i].clone()),
            ]);
        }
        for i in 0..3 {
            rows.push((format!("god{i}"), r["godEffects"][i].clone()));
        }
        for i in 0..10 {
            rows.push((format!("help{i}"), r["effectOverlays"][i].clone()));
        }
        for (name, value) in rows {
            self.tracks.insert(
                name,
                serde_json::from_value(value)
                    .map_err(|error| format!("Original battle animation metadata: {error}"))?,
            );
        }
        Ok(())
    }
    pub(super) fn tick_track(&mut self, name: &str) {
        self.tracks.get_mut(name).unwrap().tick(self.clock_ms);
    }
    pub(super) fn layer(&mut self, name: &str) {
        self.layers.push(self.tracks[name].clone());
    }
    pub(super) fn draw_track(&mut self, name: &str) {
        self.tick_track(name);
        self.layer(name);
    }
    pub(super) fn last(&self, name: &str) -> bool {
        self.tracks[name].last()
    }
    pub(super) fn reset(&mut self, name: &str) {
        self.tracks.get_mut(name).unwrap().reset();
    }
    pub(super) fn effect_palette(&mut self, name: &str) {
        self.palette_resource = self.tracks[name].resource.clone();
    }
    /// Sample a visible UI request in the next Intro iteration, after actors.
    /// `start` remains the synchronous continuation used by older recordings.
    pub fn request_start(&mut self) -> Result<(), String> {
        if self.phase != BattlePhase::Intro || self.help {
            return Err("Original battle intro is not accepting start input".into());
        }
        self.pending_start = true;
        Ok(())
    }
    pub fn start(&mut self) -> Result<(), String> {
        if self.help {
            self.pending_help_next = false;
            self.help_page += 1;
            self.help_since = self.clock_ms;
            self.reset(&format!("help{}", self.help_page));
            if self.help_page >= 9 {
                // Older continuations can contain clicks queued before help opened.
                self.clear_pending_combat_input();
                self.help = false;
                if self.phase == BattlePhase::Intro {
                    self.phase_since = self.clock_ms;
                }
            }
            return Ok(());
        }
        if self.phase != BattlePhase::Intro {
            return Err("Original battle intro has already ended".into());
        }
        self.pending_start = false;
        self.drawn_scene = Some(BattleSceneDraw {
            phase: self.phase,
            text: self.text.clone(),
        });
        self.effect_palette("strong");
        if self.won {
            self.begin_rewards();
        } else {
            self.phase = BattlePhase::Playing;
            self.text.clear();
        }
        Ok(())
    }
    pub fn show_help(&mut self) -> Result<(), String> {
        if !matches!(self.phase, BattlePhase::Playing | BattlePhase::Result) {
            return Err("Original battle help is unavailable now".into());
        }
        self.clear_pending_combat_input();
        self.pending_help = false;
        self.pending_help_next = false;
        self.drawn_scene = None;
        self.drawn_help = None;
        self.help_backdrop = None;
        self.help = true;
        self.help_page = 0;
        self.help_since = self.clock_ms;
        Ok(())
    }
    pub(super) fn clear_pending_combat_input(&mut self) {
        self.pending_select = None;
        self.pending_attack = false;
    }
    pub fn request_help(&mut self) -> Result<(), String> {
        if self.help || !matches!(self.phase, BattlePhase::Playing | BattlePhase::Result) {
            return Err("Original battle help is unavailable now".into());
        }
        self.pending_help = true;
        Ok(())
    }
    pub fn request_help_next(&mut self) -> Result<(), String> {
        if !self.help {
            return Err("Original battle help is not accepting page input".into());
        }
        self.pending_help_next = true;
        Ok(())
    }
    pub fn skip_reward(&mut self) {
        self.pending_skip = true;
    }
    pub(super) fn draw_help_page(&mut self) {
        let name = format!("help{}", self.help_page);
        if !self.last(&name) {
            self.tick_track(&name);
        }
        self.layer(&name);
        self.drawn_help = Some(BattleHelpDraw {
            page: self.help_page,
            animation: self.tracks[&name].clone(),
        });
    }
    pub(super) fn draw_help_entry(&mut self) {
        // 00432E66 runs before the first HELP flip. The executable's clock
        // starts at system uptime, while clock_ms is local to this battle.
        let track = self.tracks.get_mut("help0").unwrap();
        if track.initial_frame && !track.last() {
            track.initial_frame = false;
            track.last_tick = self.clock_ms;
        }
        self.draw_help_page();
    }
    pub(super) fn draw_intro_handoff(&mut self) {
        self.actor_layers();
        self.drawn_scene = Some(BattleSceneDraw {
            phase: self.phase,
            text: self.text.clone(),
        });
    }
}
