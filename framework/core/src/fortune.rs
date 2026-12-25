//! Original fortune.dat questionnaires and their native scoring behavior.
//! Runtime parsing and bounded outcomes repair the original fixed-stride
//! and overlapping-storage defects while preserving the raw catalog.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FortuneQuestion {
    pub prompt: String,
    pub options: Vec<String>,
    #[serde(default)]
    pub percentages: Vec<[i16; 4]>,
    #[serde(default)]
    pub explanations: Vec<String>,
    #[serde(default)]
    pub scores: Vec<i16>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FortuneRecord {
    pub id: usize,
    pub format: u8,
    pub title: String,
    pub questions: Vec<FortuneQuestion>,
    #[serde(default)]
    pub percentages: Vec<[i16; 4]>,
    #[serde(default)]
    pub explanations: Vec<String>,
    #[serde(default)]
    pub thresholds: Vec<i16>,
    pub runtime_compatible: bool,
    #[serde(default)]
    pub issues: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub raw_scores: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum FortunePhase {
    Question,
    Explanation,
    Finished,
    Cancelled,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FortuneGame {
    pub record: FortuneRecord,
    pub phase: FortunePhase,
    pub question_index: usize,
    pub answers: Vec<usize>,
    pub score: i32,
    pub explanation: String,
    /// morality, intelligence, stamina, charm; original signed 16-bit values.
    pub percentages: [i16; 4],
    pub display_outcome: Option<usize>,
    pub statistic_outcome: Option<usize>,
}

impl FortuneGame {
    pub fn new(mut record: FortuneRecord) -> Result<Self, String> {
        if record.format == 2 && !record.raw_scores.is_empty() {
            // Record 33 has three questions: retain its surplus score rows as
            // evidence, without inventing four additional questions.
            let rows = record
                .raw_scores
                .strip_prefix('#')
                .ok_or("Invalid fortune score rows")?
                .split('#')
                .collect::<Vec<_>>();
            if rows.len() < record.questions.len() {
                return Err("Missing fortune score row".into());
            }
            for (question, row) in record.questions.iter_mut().zip(rows) {
                question.scores = row
                    .split(',')
                    .filter(|value| !value.is_empty())
                    .map(|value| {
                        value
                            .parse::<i16>()
                            .map_err(|_| "Invalid fortune answer score".to_string())
                    })
                    .collect::<Result<Vec<_>, _>>()?;
            }
            record.runtime_compatible = true;
        }
        if !record.runtime_compatible {
            return Err("Invalid fortune questionnaire".into());
        }
        if !matches!(record.format, 1 | 2)
            || record.questions.is_empty()
            || record.questions.len() > 20
        {
            return Err("Invalid original fortune questionnaire".into());
        }
        for question in &record.questions {
            if question.options.is_empty()
                || question.options.len() > if record.format == 1 { 12 } else { 5 }
            {
                return Err("Fortune choice count exceeds original storage".into());
            }
            if record.format == 1 && question.percentages.len() < question.options.len() {
                return Err("Fortune answer has no original percentage row".into());
            }
            if record.format == 2 && question.scores.len() < question.options.len() {
                return Err("Fortune answer has no initialized original score".into());
            }
        }
        if record.format == 2
            && (record.percentages.len() < 2
                || record.explanations.len() != record.percentages.len()
                || record.thresholds.len() < record.percentages.len() - 1
                || record.thresholds.windows(2).any(|pair| pair[0] > pair[1]))
        {
            return Err("Fortune outcome table is incomplete".into());
        }
        Ok(Self {
            record,
            phase: FortunePhase::Question,
            question_index: 0,
            answers: Vec::new(),
            score: 0,
            explanation: String::new(),
            percentages: [0; 4],
            display_outcome: None,
            statistic_outcome: None,
        })
    }

    pub fn answer(&mut self, answer: usize) -> Result<(), String> {
        if self.phase != FortunePhase::Question {
            return Err("The questionnaire is not accepting an answer".into());
        }
        let question = self
            .record
            .questions
            .get(self.question_index)
            .ok_or("Invalid fortune question index")?;
        if answer >= question.options.len() {
            return Err("Fortune answer is out of range".into());
        }
        self.answers.push(answer);
        if self.record.format == 1 {
            for (total, percent) in self
                .percentages
                .iter_mut()
                .zip(question.percentages[answer])
            {
                *total = total.wrapping_add(percent);
            }
            self.explanation = explanation_line(&question.explanations, answer);
            self.phase = FortunePhase::Explanation;
        } else {
            self.score = self.score.wrapping_add(i32::from(question.scores[answer]));
            if self.answers.len() == self.record.questions.len() {
                self.finish_type_two()?;
                self.phase = FortunePhase::Explanation;
            } else {
                self.question_index += 1;
            }
        }
        Ok(())
    }

    fn finish_type_two(&mut self) -> Result<(), String> {
        // A single bounded outcome selects the explanation and reward.
        // Record 32 has two outcomes, record 38 has four; adjacent packed
        // fields are never interpreted as thresholds or percentages.
        let outcome = self
            .record
            .thresholds
            .iter()
            .take(self.record.percentages.len() - 1)
            .take_while(|threshold| self.score >= i32::from(**threshold))
            .count();
        self.display_outcome = Some(outcome);
        self.statistic_outcome = Some(outcome);
        self.explanation = self.record.explanations[outcome].clone();
        self.percentages = self.record.percentages[outcome];
        Ok(())
    }

    pub fn advance(&mut self) -> Result<(), String> {
        if self.phase != FortunePhase::Explanation {
            return Err("There is no fortune explanation to advance".into());
        }
        if self.answers.len() == self.record.questions.len() {
            self.phase = FortunePhase::Finished;
        } else {
            self.question_index += 1;
            self.explanation.clear();
            self.phase = FortunePhase::Question;
        }
        Ok(())
    }

    pub fn cancel(&mut self) -> Result<(), String> {
        if matches!(self.phase, FortunePhase::Finished | FortunePhase::Cancelled) {
            return Err("The fortune questionnaire already ended".into());
        }
        self.phase = FortunePhase::Cancelled;
        Ok(())
    }

    /// FUN_00437360 narrows the percentage delta to int16, then clamps the
    /// proposed sum BEFORE animated addition. This differs from other rewards.
    pub fn final_stats(&self, current: [i16; 4]) -> Result<[i16; 4], String> {
        if self.phase != FortunePhase::Finished {
            return Err("Fortune effects are not ready".into());
        }
        Ok(std::array::from_fn(|index| {
            let delta =
                (i32::from(current[index]) * i32::from(self.percentages[index]) / 100) as i16;
            (i32::from(current[index]) + i32::from(delta)).clamp(0, 9999) as i16
        }))
    }
}

fn explanation_line(lines: &[String], index: usize) -> String {
    lines
        .get(index)
        .or_else(|| lines.last())
        .cloned()
        .unwrap_or_default()
}

#[cfg(all(test, framework_regression))]
crate::regression!("fortune");
