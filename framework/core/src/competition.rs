//! Student competitions (0x004193e0, 0x0044c010): original scoring, clocks,
//! question draws, presentation order and prize settlement.
use crate::competition_run::{RunningContest, RunningPhase, RunningRules};
use crate::{
    original_rules::{ExamQuestion, SchoolExam},
    rng::ReplayRng,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CompetitionAnimation {
    pub resource: String,
    pub x: i32,
    pub y: i32,
    pub frame_count: i32,
    pub interval: u32,
    #[serde(default)]
    pub frame: i32,
    #[serde(default)]
    pub last_tick: u32,
    #[serde(default = "initial_frame")]
    pub initial_frame: bool,
}
fn initial_frame() -> bool {
    true
}
impl CompetitionAnimation {
    pub fn tick(&mut self, now: u32) {
        if now.wrapping_sub(self.last_tick) > self.interval {
            self.last_tick = now;
            if self.initial_frame {
                self.initial_frame = false;
            } else {
                self.frame = (self.frame + 1) % self.frame_count;
            }
        }
    }
    pub fn last(&self) -> bool {
        self.frame == self.frame_count - 1
    }
    pub fn reset(&mut self) {
        self.frame = 0;
    }

    fn begin_award(&mut self, now: u32) {
        self.last_tick = now;
        self.initial_frame = false;
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CompetitionRules {
    pub charm_thresholds: [[i16; 3]; 3],
    pub stamina_thresholds: [[i16; 3]; 3],
    pub prizes: [i16; 4],
    pub menu: Vec<Vec<String>>,
    pub beauty_intro: Vec<Vec<String>>,
    pub running_intro: Vec<Vec<String>>,
    pub beauty_opponents: Vec<Vec<String>>,
    pub running_opponents: Vec<Vec<String>>,
    pub quiz_text: Vec<String>,
    pub beauty_text: Vec<String>,
    pub running_text: Vec<String>,
    pub balloon: CompetitionAnimation,
    pub opening_animation: CompetitionAnimation,
    pub beauty_actors: Vec<Vec<Vec<CompetitionAnimation>>>,
    pub beauty_stage: CompetitionAnimation,
    pub judges: CompetitionAnimation,
    pub beauty_podium: CompetitionAnimation,
    pub podium_places: Vec<CompetitionAnimation>,
    pub rank_animations: Vec<CompetitionAnimation>,
    pub money_animation: CompetitionAnimation,
    pub quiz_feedback: Vec<CompetitionAnimation>,
    pub beauty_walk_step: f64,
    pub running: RunningRules,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum BeautyPhase {
    WalkIn,
    Pose,
    WalkOut,
    AfterWalk,
    Judges,
    Scores,
    Podium,
    Finished,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BeautyContest {
    pub phase: BeautyPhase,
    pub scores: [[i16; 3]; 4],
    pub totals: [i16; 4],
    pub winners: [usize; 3],
    pub place: usize,
    pub prize: i16,
    pub contestant: usize,
    pub walk_x: f64,
    pub walk_y: i32,
    pub phase_since: u32,
    pub podium_place: usize,
    pub actors: Vec<Vec<CompetitionAnimation>>,
    pub stage: CompetitionAnimation,
    pub judges: CompetitionAnimation,
    pub podium: CompetitionAnimation,
    pub podium_places: Vec<CompetitionAnimation>,
    pub walk_step: f64,
    pub layers: Vec<CompetitionAnimation>,
}
impl BeautyContest {
    pub fn new(
        stage: i16,
        sex: usize,
        charm: i16,
        rules: &CompetitionRules,
        rng: &mut ReplayRng,
    ) -> Self {
        let row = if (2..=4).contains(&stage) {
            (stage - 2) as usize
        } else {
            0
        };
        let place = rules.charm_thresholds[row]
            .iter()
            .filter(|&&threshold| charm > threshold)
            .count();
        let bases = [
            [60, 90, 80, 70],
            [70, 80, 90, 60],
            [80, 70, 90, 60],
            [90, 60, 70, 80],
        ][place];
        let mut scores = [[0; 3]; 4];
        for judge in 0..3 {
            for actor in 0..4 {
                scores[actor][judge] = bases[actor] + (rng.next_rand() % 10) as i16;
            }
        }
        let totals = scores.map(|row| row.iter().sum());
        let winners = [[1, 2, 3], [2, 1, 0], [2, 0, 1], [0, 3, 2]][place];
        Self {
            phase: BeautyPhase::WalkIn,
            scores,
            totals,
            winners,
            place,
            prize: if place == 0 { 0 } else { rules.prizes[place] },
            contestant: 0,
            walk_x: 435.0,
            walk_y: 0,
            phase_since: 0,
            podium_place: 0,
            actors: rules.beauty_actors[sex].clone(),
            stage: rules.beauty_stage.clone(),
            judges: rules.judges.clone(),
            podium: rules.beauty_podium.clone(),
            podium_places: rules.podium_places.clone(),
            walk_step: rules.beauty_walk_step,
            layers: vec![],
        }
    }
    pub fn tick(&mut self, now: u32) {
        if self.phase != BeautyPhase::AfterWalk {
            self.layers.clear();
        }
        match self.phase {
            BeautyPhase::WalkIn | BeautyPhase::Pose | BeautyPhase::WalkOut => {
                self.stage.tick(now);
                let state = match self.phase {
                    BeautyPhase::WalkIn => 0,
                    BeautyPhase::Pose => 1,
                    _ => 2,
                };
                let actor = &mut self.actors[self.contestant][state];
                actor.x = self.walk_x as i32;
                actor.y = self.walk_y;
                actor.tick(now);
                self.layers.extend([self.stage.clone(), actor.clone()]);
                match self.phase {
                    BeautyPhase::WalkIn => {
                        self.walk_x -= self.walk_step;
                        if self.walk_y < 110 {
                            self.walk_y += 1;
                        }
                        if self.walk_y == 110 {
                            self.phase = BeautyPhase::Pose;
                            let pose = &mut self.actors[self.contestant][1];
                            pose.x = self.walk_x as i32;
                            pose.y = 110;
                            if pose.last() {
                                self.phase = BeautyPhase::WalkOut;
                                let out = &mut self.actors[self.contestant][2];
                                out.x = self.walk_x as i32;
                                out.y = 110;
                            }
                        }
                    }
                    BeautyPhase::Pose => {
                        if actor.last() {
                            self.phase = BeautyPhase::WalkOut;
                            let out = &mut self.actors[self.contestant][2];
                            out.x = self.walk_x as i32;
                            out.y = self.walk_y;
                        }
                    }
                    _ => {
                        self.walk_x += self.walk_step;
                        if self.walk_y > 0 {
                            self.walk_y -= 1;
                        }
                        if self.walk_y == 0 {
                            self.phase = BeautyPhase::AfterWalk;
                        }
                    }
                }
            }
            // The nested 0x44a150 loop flips its final frame before returning;
            // the caller then flips once more without advancing any FLC.
            BeautyPhase::AfterWalk => {
                self.phase = BeautyPhase::Judges;
                self.judges.reset();
            }
            BeautyPhase::Judges => {
                self.judges.tick(now);
                self.layers.push(self.judges.clone());
                if self.judges.last() {
                    self.phase = BeautyPhase::Scores;
                    self.phase_since = now;
                }
            }
            BeautyPhase::Scores => {
                if now.wrapping_sub(self.phase_since) >= 2000 {
                    self.contestant += 1;
                    if self.contestant == 4 {
                        self.phase = BeautyPhase::Podium;
                        self.phase_since = now;
                    } else {
                        self.phase = BeautyPhase::WalkIn;
                        self.walk_x = 435.0;
                        self.walk_y = 0;
                    }
                } else {
                    self.layers.push(self.judges.clone());
                }
            }
            BeautyPhase::Podium => {
                if !self.podium.last() {
                    self.podium.tick(now);
                }
                self.layers.push(self.podium.clone());
                for index in 0..self.podium_place {
                    self.layers.push(self.podium_places[2 - index].clone());
                }
                if self.podium_place < 3 {
                    let entry = &mut self.podium_places[2 - self.podium_place];
                    entry.tick(now);
                    self.layers.push(entry.clone());
                    if entry.last() {
                        self.podium_place += 1;
                    }
                }
                if now.wrapping_sub(self.phase_since) >= 10000 {
                    self.phase = BeautyPhase::Finished;
                }
            }
            BeautyPhase::Finished => {}
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CompetitionPhase {
    Arrival,
    Opening,
    Menu,
    Intro,
    Beauty,
    Running,
    QuizIntro,
    QuizQuestion,
    QuizFeedback,
    QuizResult,
    RankPrize,
    MoneyPrize,
    Finished,
}

/// The final drawing of an award loop, before the caller takes over.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CompetitionAwardFrame {
    pub phase: CompetitionPhase,
    pub animation: CompetitionAnimation,
    pub clock_ms: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StudentCompetition {
    pub phase: CompetitionPhase,
    pub clock_ms: u32,
    pub phase_since: u32,
    pub stage: i16,
    pub sex: usize,
    pub name: String,
    pub charm: i16,
    pub stamina: i16,
    pub selected: Option<usize>,
    pub intro_page: usize,
    pub place: usize,
    pub prize: i16,
    pub prize_paid: bool,
    pub beauty: Option<BeautyContest>,
    pub exam: Option<SchoolExam>,
    pub last_correct: bool,
    pub feedback: Vec<CompetitionAnimation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered_question: Option<ExamQuestion>,
    // The original commentary textbox retains its last assigned text. Older
    // web saves lack this state; their previous visible text is the only
    // recoverable fallback, rather than guessing scores at earlier questions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quiz_commentary: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub running: Option<RunningContest>,
    pub animation: Option<CompetitionAnimation>,
    pub rules: CompetitionRules,
}
impl StudentCompetition {
    pub fn new(
        stage: i16,
        sex: usize,
        name: String,
        charm: i16,
        stamina: i16,
        rules: CompetitionRules,
    ) -> Self {
        Self {
            phase: CompetitionPhase::Arrival,
            clock_ms: 0,
            phase_since: 0,
            stage,
            sex,
            name,
            charm,
            stamina,
            selected: None,
            intro_page: 0,
            place: 0,
            prize: 0,
            prize_paid: false,
            beauty: None,
            exam: None,
            last_correct: false,
            feedback: rules.quiz_feedback.clone(),
            answered_question: None,
            quiz_commentary: None,
            running: None,
            animation: Some(rules.balloon.clone()),
            rules,
        }
    }
    pub fn select(
        &mut self,
        index: usize,
        questions: &[ExamQuestion],
        rng: &mut ReplayRng,
    ) -> Result<(), String> {
        if self.phase != CompetitionPhase::Menu || index >= 3 {
            return Err("请选择学生大赛的比赛项目。".into());
        }
        self.selected = Some(index);
        self.phase_since = self.clock_ms;
        self.animation = None;
        if index == 2 {
            self.exam = Some(SchoolExam::new(questions, rng)?);
            self.phase = CompetitionPhase::QuizIntro;
        } else {
            self.phase = CompetitionPhase::Intro;
            self.intro_page = 0;
        }
        Ok(())
    }
    fn next_intro(&mut self, rng: &mut ReplayRng) -> Result<(), String> {
        self.intro_page += 1;
        self.phase_since = self.clock_ms;
        if self.intro_page == 6 {
            if self.selected == Some(0) {
                self.beauty = Some(BeautyContest::new(
                    self.stage,
                    self.sex,
                    self.charm,
                    &self.rules,
                    rng,
                ));
                self.phase = CompetitionPhase::Beauty;
            } else {
                let mut running = RunningContest::new(
                    self.stage,
                    self.sex,
                    self.stamina,
                    &self.rules,
                    rng,
                    self.clock_ms,
                );
                // The original enters the first running draw in this same iteration.
                running.tick(self.clock_ms);
                self.running = Some(running);
                self.phase = CompetitionPhase::Running;
            }
        }
        Ok(())
    }
    pub fn continue_action(&mut self, rng: &mut ReplayRng) -> Result<(), String> {
        match self.phase {
            CompetitionPhase::Intro => self.next_intro(rng)?,
            CompetitionPhase::QuizIntro => {
                self.exam.as_mut().unwrap().started = true;
                self.phase = CompetitionPhase::QuizQuestion;
                self.phase_since = self.clock_ms;
                self.quiz_commentary = Some(1);
            }
            CompetitionPhase::QuizResult => self.start_award(),
            _ => return Err("请等待当前比赛动画。".into()),
        }
        Ok(())
    }
    pub fn answer(
        &mut self,
        index: usize,
        questions: &[ExamQuestion],
        rng: &mut ReplayRng,
    ) -> Result<(), String> {
        if self.phase != CompetitionPhase::QuizQuestion {
            return Err("当前不在答题阶段。".into());
        }
        // 0x44aed0 fills the question text before advancing the question bank;
        // 0x44b260 reuses that text through the answer feedback animation.
        let answered_question = self.exam.as_ref().unwrap().current.clone();
        self.last_correct = self.exam.as_mut().unwrap().answer(index, questions, rng)?;
        self.answered_question = Some(answered_question);
        self.feedback[0].reset();
        self.feedback[1].reset();
        // 0044B7F2/0044B836 update the chosen animation in the answer poll.
        // Resetting its index keeps the previous tick and initial-decode flag.
        self.feedback[usize::from(self.last_correct)].tick(self.clock_ms);
        self.phase = CompetitionPhase::QuizFeedback;
        self.update_quiz_commentary();
        Ok(())
    }
    pub fn running_input(&mut self, left: bool, right: bool) -> Result<(), String> {
        if self.phase != CompetitionPhase::Running {
            return Err("当前不在飞人大赛中。".into());
        }
        self.running.as_mut().unwrap().input(left, right);
        Ok(())
    }
    pub fn start_award(&mut self) {
        if self.place > 0 {
            let mut animation = self.rules.rank_animations[self.place - 1].clone();
            animation.begin_award(self.clock_ms);
            self.animation = Some(animation);
            self.phase = CompetitionPhase::RankPrize;
        } else {
            self.start_money();
        }
    }
    fn start_money(&mut self) {
        if self.prize > 0 {
            let mut animation = self.rules.money_animation.clone();
            animation.begin_award(self.clock_ms);
            self.animation = Some(animation);
            self.phase = CompetitionPhase::MoneyPrize;
        } else {
            self.animation = None;
            self.phase = CompetitionPhase::Finished;
        }
    }
    pub fn take_prize(&mut self) -> Option<i32> {
        if self.phase == CompetitionPhase::MoneyPrize && !self.prize_paid {
            self.prize_paid = true;
            Some(i32::from(self.prize))
        } else {
            None
        }
    }
    pub fn tick(&mut self, elapsed_ms: u32, rng: &mut ReplayRng) -> Result<(), String> {
        self.tick_with_award_frame(elapsed_ms, rng).map(|_| ())
    }
    pub fn tick_with_award_frame(
        &mut self,
        elapsed_ms: u32,
        rng: &mut ReplayRng,
    ) -> Result<Option<CompetitionAwardFrame>, String> {
        if matches!(
            self.phase,
            CompetitionPhase::RankPrize | CompetitionPhase::MoneyPrize
        ) {
            let animation = self.animation.as_mut().unwrap();
            if self.phase == CompetitionPhase::RankPrize && animation.last() {
                // 0044C5BD flips the rank surface before 0044C5E7 credits the prize.
                self.start_money();
                return Ok(None);
            }
            // Older saves could contain a visible award frame zero whose
            // first poll had not yet been recorded.
            if animation.initial_frame {
                animation.begin_award(self.clock_ms);
            }
        }
        self.clock_ms = self.clock_ms.wrapping_add(elapsed_ms);
        let now = self.clock_ms;
        let mut submitted = None;
        match self.phase {
            CompetitionPhase::Arrival => {
                if now.wrapping_sub(self.phase_since) >= 100 {
                    self.phase_since = now;
                    let animation = self.animation.as_mut().unwrap();
                    animation.frame += 1;
                    if animation.frame == 18 {
                        self.phase = CompetitionPhase::Opening;
                        self.animation = Some(self.rules.opening_animation.clone());
                    }
                }
            }
            CompetitionPhase::Opening => {
                let animation = self.animation.as_mut().unwrap();
                animation.tick(now);
                if animation.last() {
                    self.phase = CompetitionPhase::Menu;
                }
            }
            CompetitionPhase::Intro => {
                if now.wrapping_sub(self.phase_since) >= 8000 {
                    self.next_intro(rng)?;
                }
            }
            CompetitionPhase::Beauty => {
                let beauty = self.beauty.as_mut().unwrap();
                beauty.tick(now);
                if beauty.phase == BeautyPhase::Finished {
                    self.place = beauty.place;
                    self.prize = beauty.prize;
                    self.start_award();
                }
            }
            CompetitionPhase::Running => {
                let running = self.running.as_mut().unwrap();
                running.tick(now);
                if running.phase == RunningPhase::Finished {
                    self.place = running.place;
                    self.prize = running.prize;
                    self.start_award();
                }
            }
            CompetitionPhase::QuizIntro => {
                if now.wrapping_sub(self.phase_since) >= 4000 {
                    self.continue_action(rng)?;
                }
            }
            CompetitionPhase::QuizFeedback => {
                let feedback = &mut self.feedback[usize::from(self.last_correct)];
                feedback.tick(now);
                if feedback.last() {
                    if !self.last_correct {
                        feedback.reset();
                    }
                    let exam = self.exam.as_ref().unwrap();
                    if exam.answered == 10 {
                        self.place = match exam.score {
                            90.. => 3,
                            80.. => 2,
                            61.. => 1,
                            _ => 0,
                        };
                        self.prize = if self.place == 0 {
                            0
                        } else {
                            self.rules.prizes[self.place]
                        };
                        self.phase = CompetitionPhase::QuizResult;
                        self.phase_since = now;
                    } else {
                        self.phase = CompetitionPhase::QuizQuestion;
                    }
                }
            }
            CompetitionPhase::QuizResult => {
                if now.wrapping_sub(self.phase_since) >= 4000 {
                    self.start_award();
                }
            }
            CompetitionPhase::RankPrize | CompetitionPhase::MoneyPrize => {
                let animation = self.animation.as_mut().unwrap();
                animation.tick(now);
                if animation.last() {
                    // 0044C5B2/BD and 0044C7AE/B9 draw and Flip after the
                    // terminal check, before either loop returns to its caller.
                    submitted = Some(CompetitionAwardFrame {
                        phase: self.phase,
                        animation: animation.clone(),
                        clock_ms: now,
                    });
                    if self.phase == CompetitionPhase::MoneyPrize {
                        self.phase = CompetitionPhase::Finished;
                        self.animation = None;
                    }
                }
            }
            _ => {}
        }
        self.update_quiz_commentary();
        Ok(submitted)
    }
    fn legacy_quiz_commentary(&self) -> usize {
        let exam = self.exam.as_ref().unwrap();
        match (exam.answered, exam.score) {
            (5, 40..) => 3,
            (5, ..30) => 4,
            (8, ..50) => 6,
            (8, _) => 5,
            _ => 1,
        }
    }
    fn update_quiz_commentary(&mut self) {
        if !matches!(
            self.phase,
            CompetitionPhase::QuizQuestion | CompetitionPhase::QuizFeedback
        ) {
            return;
        }
        if self.quiz_commentary.is_none() {
            self.quiz_commentary = Some(self.legacy_quiz_commentary());
        }
        // 0044B771..0044B79D assigns quizText[2] only in this one-second
        // window. 0044B876..0044B8E4 may then replace it at answers 5 and 8.
        let elapsed = self.clock_ms.wrapping_sub(self.phase_since);
        if (2000..3000).contains(&elapsed) {
            self.quiz_commentary = Some(2);
        }
        let exam = self.exam.as_ref().unwrap();
        match (exam.answered, exam.score) {
            (5, 40..) => self.quiz_commentary = Some(3),
            (5, ..30) => self.quiz_commentary = Some(4),
            (8, ..50) => self.quiz_commentary = Some(6),
            (8, _) => self.quiz_commentary = Some(5),
            _ => {}
        }
    }
    pub fn text(&self) -> String {
        match self.phase {
            CompetitionPhase::Arrival | CompetitionPhase::Opening => "学生大赛开始了！".into(),
            CompetitionPhase::Menu => {
                self.rules.menu[(self.stage - 2).clamp(0, 2) as usize][0].clone()
            }
            CompetitionPhase::Intro => {
                let texts = if self.selected == Some(0) {
                    &self.rules.beauty_intro[self.sex]
                } else {
                    &self.rules.running_intro[self.sex]
                };
                match self.intro_page {
                    0 => texts[0].clone(),
                    1 => format!("{}{}{}", texts[1], self.name, texts[2]),
                    page => texts[page + 1].clone(),
                }
            }
            CompetitionPhase::Beauty => {
                let game = self.beauty.as_ref().unwrap();
                let index = match game.phase {
                    BeautyPhase::WalkIn
                    | BeautyPhase::Pose
                    | BeautyPhase::WalkOut
                    | BeautyPhase::AfterWalk => game.contestant,
                    BeautyPhase::Judges | BeautyPhase::Scores => 4,
                    _ => 6,
                };
                self.rules.beauty_text[index].clone()
            }
            CompetitionPhase::QuizIntro => self.rules.quiz_text[0].clone(),
            CompetitionPhase::QuizQuestion | CompetitionPhase::QuizFeedback => self.rules.quiz_text
                [self
                    .quiz_commentary
                    .unwrap_or_else(|| self.legacy_quiz_commentary())]
            .clone(),
            CompetitionPhase::QuizResult => self.rules.quiz_text[7 + self.place].clone(),
            CompetitionPhase::RankPrize | CompetitionPhase::MoneyPrize => format!(
                "{}，获得奖金 {} 元。",
                if self.place == 0 {
                    "比赛结束"
                } else {
                    ["", "第三名", "第二名", "第一名"][self.place]
                },
                self.prize
            ),
            CompetitionPhase::Running => {
                let index = self.running.as_ref().unwrap().displayed_text;
                if index < self.rules.running_text.len() {
                    self.rules.running_text[index].clone()
                } else {
                    self.rules.running.score_pause_text.clone()
                }
            }
            CompetitionPhase::Finished => "比赛结束。".into(),
        }
    }
}
