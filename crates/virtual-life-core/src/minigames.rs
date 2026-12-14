//! Native minigame state recovered from N2Game.exe. Frame updates are explicit
//! so the browser owns presentation timing while Rust owns choices and rewards.
use crate::bonus::BonusAnimation;
use crate::rng::ReplayRng;
use serde::{Deserialize, Serialize};
fn is_false(value: &bool) -> bool {
    !*value
}
fn is_zero(value: &u32) -> bool {
    *value == 0
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TrackingPhase {
    Ready,
    Help,
    Reveal,
    Memorize,
    ShuffleWait,
    Shuffle,
    Settle,
    Choose,
    RoundResult,
    Summary,
    SummaryShake,
    Reward,
    Finished,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrackingAnimation {
    pub frame: u32,
    pub frames: u32,
    pub interval: u32,
    pub last_tick: u32,
    pub initial: bool,
}
impl TrackingAnimation {
    fn new(frames: u32, interval: u32) -> Self {
        Self {
            frame: 0,
            frames,
            interval,
            last_tick: 0,
            initial: true,
        }
    }
    /// Whether the native updater actually decoded a surface this iteration.
    fn tick(&mut self, now: u32) -> bool {
        if now.wrapping_sub(self.last_tick) > self.interval {
            self.last_tick = now;
            if self.initial {
                self.initial = false;
            } else {
                self.frame = (self.frame + 1) % self.frames;
            }
            true
        } else {
            false
        }
    }
    fn last(&self) -> bool {
        self.frame + 1 == self.frames
    }
}
fn tracking_animations() -> Vec<TrackingAnimation> {
    // Original GBS05, GBN01, GBN07, GBN04, Change_n, GBN05/06 and WINA headers.
    [
        (3, 114),
        (3, 14),
        (3, 14),
        (14, 171),
        (22, 57),
        (4, 57),
        (4, 57),
        (5, 71),
    ]
    .into_iter()
    .map(|(frames, interval)| TrackingAnimation::new(frames, interval))
    .collect()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrackingObject {
    pub x: i32,
    pub y: i32,
    /// Original index into the ten gbu animations at 0x0047aa04.
    pub sprite: u8,
    pub vertical_direction: i32,
    pub settled: bool,
    pub destination: usize,
    /// Native local_40 picks an inward facing once, after the first settling draw.
    #[serde(default, skip_serializing_if = "is_false")]
    pub settle_started: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrackingGame {
    pub phase: TrackingPhase,
    pub round: u8,
    pub correct: u8,
    pub outcomes: Vec<bool>,
    pub objects: [TrackingObject; 5],
    pub revealed_target: usize,
    pub target: usize,
    pub selected: Option<usize>,
    pub phase_elapsed_ms: u32,
    pub idle_elapsed_ms: u32,
    pub idle_animation: Option<(usize, u8)>,
    pub exit_direction: u8,
    pub exit_vertical_direction: i32,
    pub clock_ms: u32,
    pub starting_intelligence: i16,
    pub reward: Option<BonusAnimation>,
    pub reward_skip: bool,
    #[serde(default)]
    pub help_resume: Option<TrackingPhase>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub help_elapsed_ms: u32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub help_timed_out: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub choice_draw_pending: bool,
    #[serde(default)]
    pub feedback_loops: u8,
    #[serde(default)]
    pub feedback_exit: bool,
    #[serde(default)]
    pub feedback_finished: bool,
    #[serde(default)]
    pub feedback_visible: bool,
    #[serde(default)]
    pub feedback_frame: u32,
    #[serde(default)]
    pub exit_position: [i32; 2],
    #[serde(default)]
    pub exit_draw_position: [i32; 2],
    #[serde(default)]
    pub summary_y: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn_summary_y: Option<i32>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub shake_entry: bool,
    #[serde(default)]
    pub summary_exit_requested: bool,
    #[serde(default)]
    pub summary_finished: bool,
    #[serde(default)]
    pub shake_frame: usize,
    #[serde(default)]
    pub shuffle_wait_objects: Option<[TrackingObject; 5]>,
    #[serde(default = "tracking_animations")]
    pub animations: Vec<TrackingAnimation>,
}

impl TrackingGame {
    /// FUN_00429350's six stage pairs at 0x0047aa74 are all [3, 1].
    pub const ROUNDS: u8 = 3;
    pub const SPRITES: [&'static str; 10] = [
        "gbs/gbu01.flc",
        "gbs/gbu02.flc",
        "gbs/gbu09.flc",
        "gbs/gbu03.flc",
        "gbs/gbu10.flc",
        "gbs/gbu07.flc",
        "gbs/gbu08.flc",
        "gbs/gbu04.flc",
        "gbs/gbu05.flc",
        "gbs/gbu06.flc",
    ];

    /// Actor positions before the reveal consumes its first frame.
    pub fn reveal_start_objects() -> [TrackingObject; 5] {
        std::array::from_fn(|index| TrackingObject {
            x: 460 + index as i32 * 70,
            y: 220,
            sprite: 1,
            vertical_direction: 0,
            settled: false,
            destination: index,
            settle_started: false,
        })
    }

    pub fn new(_rng: &mut ReplayRng) -> Self {
        let target = 0;
        Self {
            phase: TrackingPhase::Ready,
            round: 1,
            correct: 0,
            outcomes: Vec::new(),
            objects: Self::reveal_start_objects(),
            revealed_target: target,
            target,
            selected: None,
            phase_elapsed_ms: 0,
            idle_elapsed_ms: 0,
            idle_animation: None,
            exit_direction: 2,
            exit_vertical_direction: 0,
            clock_ms: 0,
            starting_intelligence: 0,
            reward: None,
            reward_skip: false,
            help_resume: None,
            help_elapsed_ms: 0,
            help_timed_out: false,
            choice_draw_pending: false,
            feedback_loops: 0,
            feedback_exit: false,
            feedback_finished: false,
            feedback_visible: false,
            feedback_frame: 0,
            exit_position: [0; 2],
            exit_draw_position: [0; 2],
            summary_y: 0,
            drawn_summary_y: None,
            shake_entry: false,
            summary_exit_requested: false,
            summary_finished: false,
            shake_frame: 0,
            shuffle_wait_objects: None,
            animations: tracking_animations(),
        }
    }

    pub fn start(&mut self, rng: &mut ReplayRng) -> Result<(), String> {
        match self.phase {
            TrackingPhase::Ready => {
                self.revealed_target = rng.next_rand() as usize % 5;
                self.target = self.revealed_target;
                self.phase = TrackingPhase::Reveal;
                self.phase_elapsed_ms = 0;
            }
            TrackingPhase::Help => {
                self.phase = self
                    .help_resume
                    .take()
                    .ok_or("Tracking help has no return phase")?;
                self.help_elapsed_ms = 0;
            }
            _ => return Err("Tracking instructions are not open".into()),
        }
        Ok(())
    }

    pub fn show_help(&mut self) -> Result<(), String> {
        if !matches!(
            self.phase,
            TrackingPhase::Reveal
                | TrackingPhase::Memorize
                | TrackingPhase::Shuffle
                | TrackingPhase::Settle
                | TrackingPhase::Choose
                | TrackingPhase::RoundResult
        ) {
            return Err("Tracking instructions cannot open during this transition".into());
        }
        self.help_resume = Some(self.phase);
        self.help_elapsed_ms = 0;
        self.phase = TrackingPhase::Help;
        Ok(())
    }

    pub fn with_intelligence(rng: &mut ReplayRng, current: i16) -> Self {
        let mut game = Self::new(rng);
        game.starting_intelligence = current;
        game
    }

    /// One original rendering-loop iteration. `elapsed_ms` advances the clock,
    /// while movement remains per-frame, as in FUN_004282a0.
    pub fn tick(&mut self, elapsed_ms: u32, rng: &mut ReplayRng) -> Result<(), String> {
        self.clock_ms = self.clock_ms.wrapping_add(elapsed_ms);
        if self.phase == TrackingPhase::Ready {
            return Ok(());
        }
        if self.phase == TrackingPhase::Help {
            // Help redraws no actors, but the original GetTickCount deadlines
            // continue; returning to shuffle/idle observes the elapsed time.
            self.help_elapsed_ms = self.help_elapsed_ms.saturating_add(elapsed_ms);
            self.help_timed_out |= self.help_elapsed_ms >= 12_000;
            self.phase_elapsed_ms = self.phase_elapsed_ms.saturating_add(elapsed_ms);
            self.idle_elapsed_ms = self.idle_elapsed_ms.saturating_add(elapsed_ms);
            return Ok(());
        }
        self.phase_elapsed_ms = self
            .phase_elapsed_ms
            .checked_add(elapsed_ms)
            .ok_or("Minigame clock overflow")?;
        if self.phase == TrackingPhase::RoundResult && self.feedback_finished {
            self.next_round(rng)?;
            // The next native loop immediately submits its first drawing.
        }
        match self.phase {
            TrackingPhase::Reveal => {
                for object in &mut self.objects {
                    object.x -= 1;
                }
                if self.objects[0].x < 141 {
                    for (index, object) in self.objects.iter_mut().enumerate() {
                        object.x = 140 + index as i32 * 70;
                        object.sprite = 0;
                    }
                    self.phase = TrackingPhase::Memorize;
                    self.phase_elapsed_ms = 0;
                }
            }
            TrackingPhase::ShuffleWait => {
                if self.phase_elapsed_ms >= 1000 {
                    self.phase = TrackingPhase::Shuffle;
                    self.phase_elapsed_ms = 0;
                    self.shuffle_wait_objects = None;
                    // Sleep returns directly into the first draw/move iteration.
                    self.advance_shuffle_objects();
                }
            }
            TrackingPhase::Shuffle => {
                self.advance_shuffle_objects();
                if self.phase_elapsed_ms >= 4000 {
                    self.phase = TrackingPhase::Settle;
                    self.phase_elapsed_ms = 0;
                    for object in &mut self.objects {
                        object.settled = false;
                    }
                }
            }
            TrackingPhase::Settle => {
                for object in &mut self.objects {
                    if object.settled {
                        continue;
                    }
                    let x = 140 + object.destination as i32 * 70;
                    if !object.settle_started {
                        object.sprite = if object.x < x { 4 } else { 3 };
                        object.settle_started = true;
                    }
                    object.x = approach(object.x, x, 6);
                    object.y = approach(object.y, 220, 6);
                    if object.x == x && object.y == 220 {
                        object.settled = true;
                        object.sprite = 0;
                    }
                }
                if self.objects.iter().all(|object| object.settled) {
                    // The original renders destination slots, not identity order,
                    // after the movement animation has completed.
                    self.objects.sort_by_key(|object| object.destination);
                    if self.help_timed_out {
                        self.begin_summary();
                        return Ok(());
                    }
                    self.phase = TrackingPhase::Choose;
                    self.phase_elapsed_ms = 0;
                    self.idle_elapsed_ms = 0;
                    // FUN_00428a80 consumes these before accepting an answer.
                    self.exit_direction = (rng.next_rand() % 2 + 2) as u8;
                    self.exit_vertical_direction = (rng.next_rand() % 3) as i32 - 1;
                }
            }
            TrackingPhase::Memorize | TrackingPhase::Choose => {
                let threshold = if self.phase == TrackingPhase::Memorize {
                    7000
                } else {
                    6000
                };
                self.advance_idle(elapsed_ms, threshold, rng)?;
            }
            TrackingPhase::RoundResult => {
                self.choice_draw_pending = false;
                // 00428DCx keeps the remaining actors' idle draw and RNG loop
                // running while the selected target's feedback is displayed.
                self.advance_idle(elapsed_ms, 6000, rng)?;
                if self.exit_position == [0, 0] {
                    // Mid-round web saves predating the native feedback fields.
                    if let Some(index) = self.selected {
                        self.exit_position = [self.objects[index].x, self.objects[index].y];
                    }
                }
                if !self.feedback_exit {
                    self.feedback_visible = true;
                    if self.animations[0].tick(self.clock_ms) {
                        self.feedback_frame = self.animations[0].frame;
                    }
                    if self.animations[0].last() {
                        self.animations[0].frame = 0;
                        self.feedback_loops += 1;
                        self.feedback_exit = self.feedback_loops == 3;
                    }
                } else {
                    self.feedback_visible = false;
                }
                if self.feedback_exit {
                    if self.selected == Some(self.target) {
                        self.animations[if self.exit_direction == 2 { 5 } else { 6 }]
                            .tick(self.clock_ms);
                        self.exit_draw_position = self.exit_position;
                        self.exit_position[0] += if self.exit_direction == 2 { -10 } else { 10 };
                        self.exit_position[1] += self.exit_vertical_direction * 10;
                        if self.exit_position[0] < 1
                            || self.exit_position[0] > 639
                            || self.exit_position[1] < 0
                            || self.exit_position[1] > 479
                        {
                            self.feedback_finished = true;
                        }
                    } else {
                        if !self.animations[4].last() {
                            self.animations[4].tick(self.clock_ms);
                        }
                        self.animations[3].tick(self.clock_ms);
                        if self.animations[3].last() {
                            self.feedback_finished = true;
                        }
                    }
                } else {
                    self.animations[if self.selected == Some(self.target) {
                        1
                    } else {
                        2
                    }]
                    .tick(self.clock_ms);
                }
            }
            TrackingPhase::Summary => {
                if self.summary_finished {
                    return self.complete_summary(rng);
                }
                if self.correct > 0 {
                    self.animations[7].tick(self.clock_ms);
                    // 00429513 sets the exit flag before drawing WINA and
                    // flipping once more; the bonus starts on the next frame.
                    if self.phase_elapsed_ms >= 2000 {
                        self.summary_finished = true;
                    }
                } else {
                    self.drawn_summary_y = Some(self.summary_y);
                    if self.summary_y >= 200 {
                        // 00429590 submits the unshifted front before 0044C8C0 copies it.
                        self.phase = TrackingPhase::SummaryShake;
                        self.phase_elapsed_ms = 0;
                        self.shake_frame = 0;
                        self.shake_entry = true;
                    } else {
                        self.summary_y += 10;
                    }
                }
                // 004295B5 samples Enter after the summary drawing, before
                // the same final flip. Input dispatch precedes our tick, so a
                // request must first survive one drawing frame before exit.
                if self.phase == TrackingPhase::Summary && self.summary_exit_requested {
                    self.summary_finished = true;
                }
            }
            TrackingPhase::SummaryShake => {
                if self.shake_entry {
                    self.shake_entry = false;
                    self.phase_elapsed_ms = 0;
                } else if self.shake_frame >= 16 {
                    self.phase = TrackingPhase::Finished;
                } else if self.phase_elapsed_ms >= 100 {
                    self.phase_elapsed_ms = 0;
                    // The caller flips again after the sixteenth wait (004295C5).
                    self.shake_frame += 1;
                }
            }
            TrackingPhase::Reward => {
                let active = self
                    .reward
                    .as_mut()
                    .ok_or("Tracking reward animation is missing")?
                    .tick(self.clock_ms, rng, self.reward_skip);
                self.reward_skip = false;
                if !active {
                    self.phase = TrackingPhase::Finished;
                }
            }
            TrackingPhase::Ready | TrackingPhase::Help | TrackingPhase::Finished => {}
        }
        Ok(())
    }

    fn advance_shuffle_objects(&mut self) {
        for object in &mut self.objects {
            if object.sprite == 3 {
                object.x -= 6;
                if object.x < 1 {
                    object.sprite = 4;
                    object.x += 6;
                }
            } else {
                object.x += 6;
                if object.x > 639 {
                    object.sprite = 3;
                    object.x -= 6;
                }
            }
            if object.vertical_direction == -1 && object.y < 1 {
                object.vertical_direction = 1;
            } else if object.vertical_direction == 1 && object.y > 479 {
                object.vertical_direction = -1;
            }
            object.y += object.vertical_direction * 6;
        }
    }

    fn advance_idle(
        &mut self,
        elapsed_ms: u32,
        threshold: u32,
        rng: &mut ReplayRng,
    ) -> Result<(), String> {
        self.idle_elapsed_ms = self
            .idle_elapsed_ms
            .checked_add(elapsed_ms)
            .ok_or("Minigame clock overflow")?;
        if self.idle_elapsed_ms >= threshold {
            self.finish_idle_animation();
            let mut index = rng.next_rand() as usize % 4;
            let mut sprite = (rng.next_rand() % 5 + 5) as u8;
            if sprite >= 8 {
                index = rng.next_rand() as usize % 4;
                sprite = 8;
            }
            self.objects[index].sprite = sprite;
            if sprite == 8 {
                self.objects[index + 1].sprite = 9;
            }
            self.idle_animation = Some((index, sprite));
            self.idle_elapsed_ms = 0;
        }
        Ok(())
    }

    /// The renderer calls this when the original idle FLC reaches its last frame.
    pub fn finish_idle_animation(&mut self) {
        if let Some((index, sprite)) = self.idle_animation.take() {
            self.objects[index].sprite = 0;
            if sprite == 8 {
                self.objects[index + 1].sprite = 0;
            }
        }
    }

    /// Click after the initial reveal, as in FUN_00428810. Shuffling consumes
    /// one destination draw followed by direction pairs for all five objects.
    pub fn start_shuffle(&mut self, rng: &mut ReplayRng) -> Result<(), String> {
        if self.phase != TrackingPhase::Memorize {
            return Err("The target reveal has not finished".into());
        }
        // The shuffle routine clears the flag left by the reveal or memorize caller.
        self.help_timed_out = false;
        self.shuffle_wait_objects = Some(self.objects.clone());
        self.finish_idle_animation();
        self.target = rng.next_rand() as usize % 5;
        for (index, object) in self.objects.iter_mut().enumerate() {
            object.destination = if index == self.revealed_target {
                self.target
            } else if index == self.target {
                self.revealed_target
            } else {
                index
            };
            object.sprite = (rng.next_rand() % 2 + 3) as u8;
            object.vertical_direction = (rng.next_rand() % 3) as i32 - 1;
            object.settled = false;
            object.settle_started = false;
        }
        self.phase = TrackingPhase::ShuffleWait;
        self.phase_elapsed_ms = 0;
        self.idle_elapsed_ms = 0;
        Ok(())
    }

    /// An idle-animation click only cancels that animation in the original;
    /// a second click selects the object. False means no answer was submitted.
    pub fn choose(&mut self, index: usize) -> Result<bool, String> {
        if self.phase != TrackingPhase::Choose {
            return Err("The minigame is not accepting an answer".into());
        }
        if index >= 5 {
            return Err("Tracking object index is out of range".into());
        }
        if self.idle_animation.is_some() {
            self.finish_idle_animation();
            return Ok(false);
        }
        self.selected = Some(index);
        let correct = index == self.target;
        self.choice_draw_pending = true;
        self.phase = TrackingPhase::RoundResult;
        self.feedback_loops = 0;
        self.feedback_exit = false;
        self.feedback_finished = false;
        self.feedback_visible = false;
        self.feedback_frame = 0;
        self.exit_position = [self.objects[index].x, self.objects[index].y];
        self.exit_draw_position = self.exit_position;
        if !correct {
            self.animations[4].frame = 0;
        }
        self.phase_elapsed_ms = 0;
        Ok(true)
    }

    pub fn cancel_choice_idle(&mut self) -> Result<(), String> {
        if self.phase != TrackingPhase::Choose {
            return Err("The minigame is not accepting an answer".into());
        }
        self.finish_idle_animation();
        Ok(())
    }

    pub fn next_round(&mut self, rng: &mut ReplayRng) -> Result<(), String> {
        if self.phase != TrackingPhase::RoundResult {
            return Err("The current round is not complete".into());
        }
        self.choice_draw_pending = false;
        let committed = self.outcomes.len() == usize::from(self.round);
        if self.help_timed_out {
            // Older web saves may already contain the current outcome.
            if committed && self.outcomes.pop() == Some(true) {
                self.correct = self.correct.saturating_sub(1);
            }
        } else if !committed {
            let selected = self.selected.ok_or("Tracking round has no answer")?;
            let correct = selected == self.target;
            self.outcomes.push(correct);
            self.correct += u8::from(correct);
        }
        if self.help_timed_out || self.round == Self::ROUNDS {
            self.begin_summary();
            return Ok(());
        }
        let mut next = Self::new(rng);
        next.start(rng)?;
        self.round += 1;
        self.phase = next.phase;
        self.objects = next.objects;
        self.revealed_target = next.revealed_target;
        self.target = next.target;
        self.selected = None;
        self.phase_elapsed_ms = 0;
        self.idle_elapsed_ms = 0;
        self.idle_animation = None;
        Ok(())
    }

    fn begin_summary(&mut self) {
        self.phase = TrackingPhase::Summary;
        self.phase_elapsed_ms = 0;
        self.summary_y = 0;
        self.drawn_summary_y = None;
        self.summary_exit_requested = false;
        self.summary_finished = false;
        self.help_timed_out = false;
    }

    pub fn finish_summary(&mut self) -> Result<(), String> {
        if self.phase != TrackingPhase::Summary {
            return Err("Tracking summary is not open".into());
        }
        self.summary_exit_requested = true;
        Ok(())
    }

    fn complete_summary(&mut self, rng: &mut ReplayRng) -> Result<(), String> {
        if self.correct == 0 {
            self.phase = TrackingPhase::Finished;
        } else {
            self.phase = TrackingPhase::Reward;
            let delta = self
                .final_intelligence(self.starting_intelligence)?
                .wrapping_sub(self.starting_intelligence);
            self.reward = Some(BonusAnimation::new(
                i32::from(self.starting_intelligence),
                i32::from(delta),
            ));
            self.reward
                .as_mut()
                .unwrap()
                .tick(self.clock_ms, rng, false);
        }
        Ok(())
    }

    pub fn finish_reward_animation(&mut self) -> Result<(), String> {
        if self.phase != TrackingPhase::Reward {
            return Err("Tracking reward animation has not started".into());
        }
        self.reward_skip = true;
        Ok(())
    }

    /// FUN_004295e3..0042961c: the new stat is stored as int16 BEFORE clamping.
    pub fn final_intelligence(&self, current: i16) -> Result<i16, String> {
        if !matches!(self.phase, TrackingPhase::Reward | TrackingPhase::Finished) {
            return Err("Minigame reward is not ready".into());
        }
        let percent = match self.correct {
            0 => return Ok(current),
            1 => 3,
            2 => 5,
            3 => 10,
            _ => return Err("Invalid tracking score".into()),
        };
        Ok(current
            .wrapping_add((i32::from(current) * percent / 100) as i16)
            .min(9999))
    }
}

fn approach(value: i32, destination: i32, step: i32) -> i32 {
    if value < destination {
        (value + step).min(destination)
    } else {
        (value - step).max(destination)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reach_memorize(game: &mut TrackingGame, rng: &mut ReplayRng) {
        if game.phase == TrackingPhase::Ready {
            game.start(rng).unwrap();
        }
        for _ in 0..320 {
            game.tick(16, rng).unwrap();
        }
        assert_eq!(game.phase, TrackingPhase::Memorize);
    }

    fn reach_choose(game: &mut TrackingGame, rng: &mut ReplayRng) {
        game.start_shuffle(rng).unwrap();
        for _ in 0..400 {
            if game.phase == TrackingPhase::Choose {
                break;
            }
            game.tick(16, rng).unwrap();
        }
        assert_eq!(game.phase, TrackingPhase::Choose);
    }

    #[test]
    fn tracking_three_rounds_and_saved_mid_shuffle_resume() {
        let mut rng = ReplayRng::new(1999);
        let mut game = TrackingGame::new(&mut rng);
        reach_memorize(&mut game, &mut rng);
        game.start_shuffle(&mut rng).unwrap();
        for _ in 0..20 {
            game.tick(16, &mut rng).unwrap();
        }
        let mut restored: TrackingGame =
            serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        let mut restored_rng = rng.clone();
        for _ in 0..430 {
            game.tick(16, &mut rng).unwrap();
            restored.tick(16, &mut restored_rng).unwrap();
        }
        assert_eq!(game, restored);
        assert_eq!(rng, restored_rng);
        for round in 1..=3 {
            if round > 1 {
                reach_memorize(&mut game, &mut rng);
                reach_choose(&mut game, &mut rng);
            }
            assert_eq!(game.phase, TrackingPhase::Choose);
            assert!(game.choose(game.target).unwrap());
            game.next_round(&mut rng).unwrap();
        }
        assert_eq!(game.phase, TrackingPhase::Summary);
        game.tick(2000, &mut rng).unwrap();
        assert_eq!(game.phase, TrackingPhase::Summary);
        assert!(game.summary_finished);
        game.tick(1, &mut rng).unwrap();
        assert_eq!(game.final_intelligence(9990).unwrap(), 9999);
        assert_eq!(game.final_intelligence(1000).unwrap(), 1100);
        assert_eq!(game.outcomes, [true, true, true]);
        assert_eq!(rng.draws, 42);
    }

    #[test]
    fn tracking_idle_click_cancels_animation_without_scoring() {
        let mut rng = ReplayRng::new(1);
        let mut game = TrackingGame::new(&mut rng);
        reach_memorize(&mut game, &mut rng);
        reach_choose(&mut game, &mut rng);
        game.tick(6000, &mut rng).unwrap();
        assert!(game.idle_animation.is_some());
        assert!(!game.choose(game.target).unwrap());
        assert!(game.outcomes.is_empty());
        assert!(game.choose(game.target).unwrap());
        assert_eq!(game.correct, 0);
        game.next_round(&mut rng).unwrap();
        assert_eq!(game.correct, 1);
    }

    #[test]
    fn tracking_help_timeout_is_sampled_at_caller_boundaries() {
        let mut rng = ReplayRng::new(42);
        let mut game = TrackingGame::new(&mut rng);
        reach_memorize(&mut game, &mut rng);
        game.show_help().unwrap();
        game.tick(12_000, &mut rng).unwrap();
        assert!(game.help_timed_out);
        game.start(&mut rng).unwrap();
        reach_choose(&mut game, &mut rng);
        assert!(
            !game.help_timed_out,
            "00428819 and 004282A0 clear the prior flag"
        );
        game.show_help().unwrap();
        game.tick(11_999, &mut rng).unwrap();
        assert!(!game.help_timed_out);
        game.tick(1, &mut rng).unwrap();
        assert!(game.help_timed_out);
        assert_eq!(game.phase, TrackingPhase::Help);
        game.start(&mut rng).unwrap();
        assert!(game.choose(game.target).unwrap());
        for _ in 0..500 {
            if game.phase != TrackingPhase::RoundResult {
                break;
            }
            game.tick(17, &mut rng).unwrap();
        }
        assert_eq!(game.phase, TrackingPhase::Summary);
        assert!(
            game.outcomes.is_empty(),
            "0042944F precedes the outcome store"
        );
        assert_eq!(game.correct, 0);
    }

    #[test]
    fn tracking_matches_original_x86_shuffle_and_reward_vectors() {
        let vectors: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/original-minigames.json"
        ))
        .unwrap();
        for case in vectors["shuffles"].as_array().unwrap() {
            let mut rng = ReplayRng::new(case["seed"].as_u64().unwrap());
            let mut game = TrackingGame::new(&mut ReplayRng::new(0));
            game.phase = TrackingPhase::Memorize;
            game.revealed_target = case["revealed"].as_u64().unwrap() as usize;
            game.start_shuffle(&mut rng).unwrap();
            assert_eq!(game.target, case["target"].as_u64().unwrap() as usize);
            assert_eq!(rng.state, case["rngState"].as_u64().unwrap() as u32);
            assert_eq!(rng.draws, 11);
            for (index, object) in game.objects.iter().enumerate() {
                assert_eq!(
                    object.destination,
                    case["destinations"][index].as_u64().unwrap() as usize
                );
                assert_eq!(
                    object.sprite,
                    case["sprites"][index].as_u64().unwrap() as u8
                );
                assert_eq!(
                    object.vertical_direction,
                    case["verticalDirections"][index].as_i64().unwrap() as i32
                );
            }
        }
        for case in vectors["rewards"].as_array().unwrap() {
            let mut game = TrackingGame::new(&mut ReplayRng::new(0));
            game.phase = TrackingPhase::Finished;
            game.correct = case["correct"].as_u64().unwrap() as u8;
            assert_eq!(
                game.final_intelligence(case["before"].as_i64().unwrap() as i16)
                    .unwrap(),
                case["after"].as_i64().unwrap() as i16
            );
        }
    }

    #[test]
    fn tracking_original_help_wait_feedback_and_summary_complete_without_extra_clicks() {
        for correct in [false, true] {
            let mut rng = ReplayRng::new(42);
            let mut game = TrackingGame::with_intelligence(&mut rng, 1000);
            let unchanged = game.objects.clone();
            game.tick(13000, &mut rng).unwrap();
            assert_eq!(game.phase, TrackingPhase::Ready);
            assert_eq!(game.objects, unchanged);
            assert_eq!(
                rng.draws, 0,
                "the original first target is drawn after dismissing instructions"
            );
            for round in 1..=3 {
                reach_memorize(&mut game, &mut rng);
                game.start_shuffle(&mut rng).unwrap();
                let stationary = game.objects.clone();
                game.tick(999, &mut rng).unwrap();
                assert_eq!(game.phase, TrackingPhase::ShuffleWait);
                assert_eq!(game.objects, stationary);
                game.tick(1, &mut rng).unwrap();
                assert_eq!(game.phase, TrackingPhase::Shuffle);
                let after_sleep = game.objects.clone();
                game.show_help().unwrap();
                game.tick(4500, &mut rng).unwrap();
                assert_eq!(game.objects, after_sleep);
                game.start(&mut rng).unwrap();
                game.tick(16, &mut rng).unwrap();
                assert_eq!(
                    game.phase,
                    TrackingPhase::Settle,
                    "native wall-clock shuffle expires while help is open"
                );
                for _ in 0..200 {
                    if game.phase == TrackingPhase::Choose {
                        break;
                    }
                    game.tick(16, &mut rng).unwrap();
                }
                assert_eq!(game.phase, TrackingPhase::Choose);
                game.choose(if correct {
                    game.target
                } else {
                    (game.target + 1) % 5
                })
                .unwrap();
                let saved = serde_json::to_string(&game).unwrap();
                let mut restored: TrackingGame = serde_json::from_str(&saved).unwrap();
                let mut copy_rng = rng.clone();
                for _ in 0..500 {
                    if game.phase != TrackingPhase::RoundResult {
                        break;
                    }
                    game.tick(17, &mut rng).unwrap();
                    restored.tick(17, &mut copy_rng).unwrap();
                    assert_eq!(game, restored);
                    assert_eq!(rng, copy_rng);
                }
                assert_eq!(
                    game.phase,
                    if round == 3 {
                        TrackingPhase::Summary
                    } else {
                        TrackingPhase::Reveal
                    }
                );
            }
            if correct {
                game.tick(1999, &mut rng).unwrap();
                assert_eq!(game.phase, TrackingPhase::Summary);
                game.tick(1, &mut rng).unwrap();
                assert_eq!(game.phase, TrackingPhase::Summary);
                assert!(game.summary_finished);
                game.tick(1, &mut rng).unwrap();
                assert_eq!(game.phase, TrackingPhase::Reward);
                assert_eq!(game.final_intelligence(1000).unwrap(), 1100);
            } else {
                for _ in 0..20 {
                    game.tick(16, &mut rng).unwrap();
                }
                assert_eq!(game.summary_y, 200);
                game.tick(16, &mut rng).unwrap();
                assert_eq!(game.phase, TrackingPhase::SummaryShake);
                for _ in 0..16 {
                    game.tick(100, &mut rng).unwrap();
                }
                assert_eq!(game.shake_frame, 16);
                game.tick(16, &mut rng).unwrap();
                assert_eq!(game.phase, TrackingPhase::Finished);
                assert_eq!(game.final_intelligence(1000).unwrap(), 1000);
            }
        }
    }

    #[test]
    fn tracking_enter_preserves_the_final_summary_frame_and_cannot_cancel_the_blocking_shake() {
        for correct in [0, 1, 3] {
            let mut rng = ReplayRng::new(42);
            let mut game = TrackingGame::with_intelligence(&mut rng, 1000);
            game.phase = TrackingPhase::Summary;
            game.correct = correct;
            game.summary_y = 190;
            let before_rng = rng.clone();
            game.finish_summary().unwrap();
            assert!(game.summary_exit_requested);
            assert!(!game.summary_finished);
            assert_eq!(game.phase, TrackingPhase::Summary);
            game.tick(71, &mut rng).unwrap();
            assert_eq!(game.phase, TrackingPhase::Summary);
            assert!(
                game.summary_finished,
                "Enter exits only after the original final summary flip"
            );
            assert_eq!(rng, before_rng);
            if correct == 0 {
                assert_eq!(game.summary_y, 200);
            }
            let mut restored: TrackingGame =
                serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
            let mut restored_rng = rng.clone();
            game.tick(1, &mut rng).unwrap();
            restored.tick(1, &mut restored_rng).unwrap();
            assert_eq!(game, restored);
            assert_eq!(rng, restored_rng);
            assert_eq!(
                game.phase,
                if correct == 0 {
                    TrackingPhase::Finished
                } else {
                    TrackingPhase::Reward
                }
            );
        }
        let mut rng = ReplayRng::new(42);
        let mut game = TrackingGame::new(&mut rng);
        game.phase = TrackingPhase::Summary;
        game.summary_y = 200;
        game.finish_summary().unwrap();
        game.tick(1, &mut rng).unwrap();
        assert_eq!(
            game.phase,
            TrackingPhase::SummaryShake,
            "00429590 enters the blocking shake before polling Enter"
        );
        assert!(game.shake_entry);
        game.tick(1, &mut rng).unwrap();
        assert!(!game.shake_entry);
        assert!(game.finish_summary().is_err());
        for frame in 1..16 {
            game.tick(100, &mut rng).unwrap();
            assert_eq!(game.phase, TrackingPhase::SummaryShake);
            assert_eq!(game.shake_frame, frame);
        }
        game.tick(99, &mut rng).unwrap();
        assert_eq!(
            game.phase,
            TrackingPhase::SummaryShake,
            "the final shake frame also sleeps for 100ms"
        );
        game.tick(1, &mut rng).unwrap();
        assert_eq!(
            game.shake_frame, 16,
            "004295C5 submits once after the last shake wait"
        );
        game.tick(0, &mut rng).unwrap();
        assert_eq!(game.phase, TrackingPhase::Finished);
    }

    #[test]
    fn legacy_tracking_feedback_saves_supply_default_clocks_and_resume_at_the_selected_object() {
        let mut rng = ReplayRng::new(42);
        let mut game = TrackingGame::new(&mut rng);
        reach_memorize(&mut game, &mut rng);
        reach_choose(&mut game, &mut rng);
        game.choose(game.target).unwrap();
        let expected_position = [game.objects[game.target].x, game.objects[game.target].y];
        let mut save = serde_json::to_value(game).unwrap();
        for field in [
            "helpResume",
            "feedbackLoops",
            "feedbackExit",
            "feedbackFinished",
            "feedbackVisible",
            "feedbackFrame",
            "exitPosition",
            "exitDrawPosition",
            "summaryY",
            "summaryExitRequested",
            "summaryFinished",
            "shakeFrame",
            "shuffleWaitObjects",
            "animations",
        ] {
            save.as_object_mut().unwrap().remove(field);
        }
        let mut restored: TrackingGame = serde_json::from_value(save).unwrap();
        restored.tick(16, &mut rng).unwrap();
        assert_eq!(restored.exit_position, expected_position);
        for _ in 0..300 {
            if restored.phase != TrackingPhase::RoundResult {
                break;
            }
            restored.tick(17, &mut rng).unwrap();
        }
        assert_eq!(restored.phase, TrackingPhase::Reveal);
        assert_eq!(restored.round, 2);
    }
}
