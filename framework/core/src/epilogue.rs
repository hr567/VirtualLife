//! The original narrated ending (00452260) and staff scroll (00452de0).
//! Clocks advance once per rendered frame; they never catch up skipped frames.
use crate::ending_summary::EndingSummary;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum EndingPhase {
    Summary,
    Movie,
    Credits,
    EndImage,
    Reincarnation,
    Finished,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EndingFlow {
    pub victory: bool,
    pub phase: EndingPhase,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<EndingSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub movie: Option<EndingMovie>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credits: Option<EndingCredits>,
}
impl EndingFlow {
    pub fn new(victory: bool, summary: Option<EndingSummary>, rules: &EpilogueRules) -> Self {
        let phase = if summary.is_some() {
            EndingPhase::Summary
        } else {
            EndingPhase::Movie
        };
        let movie = if summary.is_none() {
            Some(EndingMovie::new(victory, rules))
        } else {
            None
        };
        Self {
            victory,
            phase,
            summary,
            movie,
            credits: None,
        }
    }
    pub fn tick(&mut self, elapsed_ms: u32, rules: &EpilogueRules) {
        match self.phase {
            EndingPhase::Summary => {
                let summary = self.summary.as_mut().unwrap();
                summary.tick(elapsed_ms);
                if summary.finished {
                    self.summary = None;
                    self.movie = Some(EndingMovie::new(self.victory, rules));
                    self.phase = EndingPhase::Movie;
                }
            }
            EndingPhase::Movie => {
                let movie = self.movie.as_mut().unwrap();
                movie.tick(elapsed_ms, rules);
                if movie.phase == MoviePhase::Finished {
                    self.movie = None;
                    if self.victory {
                        self.credits = Some(EndingCredits::new(&rules.credits));
                        self.phase = EndingPhase::Credits;
                    } else {
                        self.phase = EndingPhase::Finished;
                    }
                }
            }
            EndingPhase::Credits => {
                let credits = self.credits.as_mut().unwrap();
                credits.tick(elapsed_ms, &rules.credits);
                if credits.finished {
                    if credits.before_rotation.is_none() {
                        self.credits = None;
                    }
                    self.phase = EndingPhase::EndImage;
                }
            }
            _ => {}
        }
    }
    pub fn action(&mut self, action: &str) -> Result<(), String> {
        match self.phase {
            EndingPhase::Summary => {
                let summary = self.summary.as_mut().unwrap();
                match action {
                    "continue" => summary.input(true, false, false),
                    "escape" => summary.input_escape(),
                    "sDown" => summary.input(false, true, false),
                    "sUp" => summary.input(false, false, true),
                    _ => return Err("无效的人生回顾操作。".into()),
                }
            }
            EndingPhase::Movie => {
                if action != "escape" {
                    return Err("按 Escape 跳过结局影片。".into());
                }
                self.movie.as_mut().unwrap().escape_released = true;
            }
            EndingPhase::Credits => {
                let credits = self.credits.as_mut().unwrap();
                match action {
                    "escape" => credits.input_escape(),
                    "sDown" => credits.input_s(true),
                    "sUp" => credits.input_s(false),
                    _ => return Err("无效的片尾名单操作。".into()),
                }
            }
            EndingPhase::EndImage => {
                if action != "continue" && action != "escape" {
                    return Err("请继续查看转世选择。".into());
                }
                self.credits = None;
                self.phase = EndingPhase::Reincarnation;
            }
            _ => return Err("当前结局阶段不接受此操作。".into()),
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpilogueRules {
    pub subtitles: [Vec<Subtitle>; 2],
    pub segments: Vec<Segment>,
    pub credits: CreditsRules,
    pub movie_metadata: VideoMetadata,
    pub outro_metadata: VideoMetadata,
    pub loss_outro_metadata: VideoMetadata,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subtitle {
    pub text: String,
    pub segment: usize,
    pub duration_ms: u32,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub start_ms: u32,
    pub end_ms: u32,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoMetadata {
    pub duration_ms: u32,
}
#[derive(Clone, Debug, Deserialize)]
pub struct CreditsRules {
    pub rect: [i32; 4],
    pub paragraphs: Vec<CreditsParagraph>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct CreditsParagraph {
    pub y: i32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MoviePhase {
    Subtitles,
    Outro,
    Finished,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EndingMovie {
    pub phase: MoviePhase,
    pub victory: bool,
    pub clock_ms: u32,
    pub subtitle_index: usize,
    pub displayed_subtitle: Option<usize>,
    pub segment: usize,
    pub video_time_ms: u32,
    pub displayed_video_time_ms: u32,
    pub narration_started: bool,
    pub narration_started_ms: u32,
    pub last_subtitle_ms: u32,
    pub seek_serial: u32,
    pub escape_released: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outgoing_video_time_ms: Option<u32>,
}
impl EndingMovie {
    pub fn new(victory: bool, rules: &EpilogueRules) -> Self {
        let segment = rules.subtitles[usize::from(victory)][0].segment;
        Self {
            phase: MoviePhase::Subtitles,
            victory,
            clock_ms: 0,
            subtitle_index: 0,
            displayed_subtitle: None,
            segment,
            video_time_ms: rules.segments[segment].start_ms,
            displayed_video_time_ms: rules.segments[segment].start_ms,
            narration_started: false,
            narration_started_ms: 0,
            last_subtitle_ms: 0,
            seek_serial: 0,
            escape_released: false,
            outgoing_video_time_ms: None,
        }
    }
    pub fn tick(&mut self, elapsed_ms: u32, rules: &EpilogueRules) {
        if self.phase == MoviePhase::Finished {
            return;
        }
        self.outgoing_video_time_ms = None;
        self.clock_ms = self.clock_ms.wrapping_add(elapsed_ms);
        if std::mem::take(&mut self.escape_released) {
            self.phase = MoviePhase::Finished;
            return;
        }
        self.video_time_ms = self.video_time_ms.saturating_add(elapsed_ms);
        // 00451B50 leaves the video surface intact at stream EOF. The segment's
        // seek and subtitle update below still run on this iteration.
        if self.phase == MoviePhase::Outro || self.video_time_ms < rules.movie_metadata.duration_ms
        {
            self.displayed_video_time_ms = self.video_time_ms;
        }
        match self.phase {
            MoviePhase::Subtitles => {
                let segment = &rules.segments[self.segment];
                if self.video_time_ms >= segment.end_ms {
                    self.video_time_ms = segment.start_ms;
                    self.seek_serial = self.seek_serial.wrapping_add(1);
                }
                if !self.narration_started && self.clock_ms > 200 {
                    self.narration_started = true;
                    self.narration_started_ms = self.clock_ms;
                    self.last_subtitle_ms = self.clock_ms;
                }
                let rows = &rules.subtitles[usize::from(self.victory)];
                if let Some(row) = rows.get(self.subtitle_index) {
                    self.displayed_subtitle = Some(self.subtitle_index);
                    if self.clock_ms.wrapping_sub(self.last_subtitle_ms) > row.duration_ms {
                        self.last_subtitle_ms = self.clock_ms;
                        self.subtitle_index += 1;
                        if let Some(next) = rows.get(self.subtitle_index)
                            && next.segment != self.segment
                        {
                            self.segment = next.segment;
                            self.video_time_ms = rules.segments[self.segment].start_ms;
                            self.seek_serial = self.seek_serial.wrapping_add(1);
                        }
                    }
                } else {
                    // 00452428 draws the subtitle clip before 00452779 opens the outro.
                    self.outgoing_video_time_ms = Some(self.displayed_video_time_ms);
                    self.phase = MoviePhase::Outro;
                    self.video_time_ms = 0;
                    self.displayed_video_time_ms = 0;
                    self.displayed_subtitle = None;
                    self.seek_serial = self.seek_serial.wrapping_add(1);
                }
            }
            MoviePhase::Outro => {
                let duration = if self.victory {
                    rules.outro_metadata.duration_ms
                } else {
                    rules.loss_outro_metadata.duration_ms
                };
                if self.video_time_ms >= duration {
                    self.phase = MoviePhase::Finished;
                }
            }
            MoviePhase::Finished => {}
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EndingCredits {
    pub clock_ms: u32,
    pub offset: i32,
    pub speed: i32,
    pub last_scroll_ms: u32,
    pub fade_started_ms: u32,
    pub fading_in: bool,
    pub fading_out: bool,
    pub brightness: u8,
    pub finished: bool,
    pub escape_released: bool,
    pub s_pressed: bool,
    pub s_released: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    palette_cycle: Option<CreditsPaletteCycle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_rotation: Option<CreditsPicture>,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct CreditsPaletteCycle {
    stage: CreditsPaletteStage,
    started_ms: u32,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum CreditsPaletteStage {
    #[default]
    Rising,
    Holding,
    Falling,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CreditsPicture {
    pub offset: i32,
    pub brightness: u8,
}

impl EndingCredits {
    pub fn new(rules: &CreditsRules) -> Self {
        Self {
            clock_ms: 0,
            offset: rules.rect[3] - rules.rect[1],
            speed: -1,
            last_scroll_ms: 0,
            fade_started_ms: 0,
            fading_in: true,
            fading_out: false,
            brightness: 0,
            finished: false,
            escape_released: false,
            s_pressed: false,
            s_released: false,
            palette_cycle: Some(CreditsPaletteCycle::default()),
            before_rotation: None,
        }
    }
    /// 004597a0 replaces the keyboard event buffer each frame; 00459b60/ba0
    /// inspect its final event. A newer S edge supersedes an earlier one.
    pub fn input_s(&mut self, pressed: bool) {
        self.s_pressed = pressed;
        self.s_released = !pressed;
        self.escape_released = false;
    }
    pub fn input_escape(&mut self) {
        self.escape_released = true;
        self.s_pressed = false;
        self.s_released = false;
    }
    pub fn tick(&mut self, elapsed_ms: u32, rules: &CreditsRules) {
        if self.finished {
            return;
        }
        let old_picture = CreditsPicture {
            offset: self.offset,
            brightness: self.brightness,
        };
        let cycle = self.palette_cycle.get_or_insert(CreditsPaletteCycle {
            // A legacy snapshot lacks the phase and the time of its last palette change.
            started_ms: self.clock_ms,
            ..Default::default()
        });
        self.before_rotation = None;
        self.clock_ms = self.clock_ms.wrapping_add(elapsed_ms);
        if std::mem::take(&mut self.escape_released) && !self.fading_in && !self.fading_out {
            self.fading_out = true;
            self.fade_started_ms = self.clock_ms;
        }
        let s_pressed = std::mem::take(&mut self.s_pressed);
        let s_released = std::mem::take(&mut self.s_released);
        if self.speed == -1 {
            if s_pressed {
                self.speed = -40;
            }
        } else if s_released {
            self.speed = -1;
        }
        if self.clock_ms.wrapping_sub(self.last_scroll_ms) > 50 {
            self.offset = self.offset.wrapping_add(self.speed);
            if !self.fading_out
                && rules
                    .paragraphs
                    .last()
                    .is_some_and(|row| row.y.wrapping_add(self.offset) < 80)
            {
                self.fading_out = true;
                self.fade_started_ms = self.clock_ms;
            }
            self.last_scroll_ms = self.clock_ms;
        }
        // 00452DE0 advances at most one palette stage per poll. At the falling
        // boundary it submits the retained text with the still-installed palette.
        let palette_ms = self.clock_ms.wrapping_sub(cycle.started_ms);
        let next_stage = match cycle.stage {
            CreditsPaletteStage::Rising if palette_ms >= 2_000 => {
                Some(CreditsPaletteStage::Holding)
            }
            CreditsPaletteStage::Holding if palette_ms > 1_000 => {
                Some(CreditsPaletteStage::Falling)
            }
            CreditsPaletteStage::Falling if palette_ms > 2_000 => {
                self.before_rotation = Some(old_picture);
                Some(CreditsPaletteStage::Rising)
            }
            _ => None,
        };
        if let Some(stage) = next_stage {
            cycle.stage = stage;
            cycle.started_ms = self.clock_ms;
        }
        let elapsed = self.clock_ms.wrapping_sub(self.fade_started_ms);
        if self.fading_in {
            if elapsed < 2500 {
                self.brightness = (224 * elapsed / 2500) as u8;
            } else {
                self.brightness = 224;
                self.fading_in = false;
            }
        } else if self.fading_out {
            if elapsed > 2500 {
                self.finished = true;
            } else {
                self.brightness = (224 * (2500 - elapsed) / 2500) as u8;
            }
        } else {
            self.brightness = 224;
        }
    }
}
