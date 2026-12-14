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

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> Vec<FortuneRecord> {
        let value: serde_json::Value =
            serde_json::from_str(include_str!("../../../assets/catalog/questionnaires.json"))
                .unwrap();
        serde_json::from_value(value["fortune"]["records"].clone()).unwrap()
    }

    fn complete(record: FortuneRecord, answer: usize) -> FortuneGame {
        let mut game = FortuneGame::new(record).unwrap();
        while game.phase != FortunePhase::Finished {
            match game.phase {
                FortunePhase::Question => {
                    let choice =
                        answer.min(game.record.questions[game.question_index].options.len() - 1);
                    game.answer(choice).unwrap();
                }
                FortunePhase::Explanation => game.advance().unwrap(),
                _ => unreachable!(),
            }
        }
        game
    }

    #[test]
    fn corrected_corpus_completes_every_questionnaire() {
        let records = catalog();
        let blocked: Vec<usize> = records
            .iter()
            .filter(|record| FortuneGame::new((*record).clone()).is_err())
            .map(|record| record.id)
            .collect();
        assert!(blocked.is_empty());
        for record in records {
            for answer in 0..5 {
                let game = complete(record.clone(), answer);
                assert_eq!(game.answers.len(), game.record.questions.len());
                assert!(
                    game.final_stats([1000; 4])
                        .unwrap()
                        .iter()
                        .all(|value| (0..=9999).contains(value))
                );
            }
        }
    }

    #[test]
    fn every_valid_answer_combination_matches_independent_original_tables() {
        fn rows(raw: &str) -> Vec<Vec<i32>> {
            raw.split('#')
                .skip(1)
                .map(|row| {
                    row.split(',')
                        .filter(|value| !value.is_empty())
                        .map(|value| value.parse().unwrap())
                        .collect()
                })
                .collect()
        }
        fn rewards(raw: &str) -> Vec<[i32; 4]> {
            rows(raw)
                .into_iter()
                .map(|row| row.try_into().unwrap())
                .collect()
        }

        // These products are independently counted from the original options.
        // No state-space reduction is necessary: the largest record has 7,776
        // paths, so every full answer sequence can use the public API directly.
        const COMBINATIONS: [usize; 50] = [
            10, 8, 3, 4, 6, 6, 2, 6, 54, 5, 5, 5, 18, 4, 4, 6, 3, 5, 729, 8, 4, 4, 256, 4, 1024, 4,
            4, 6561, 6561, 243, 27, 4, 64, 27, 27, 729, 729, 2187, 243, 6561, 6561, 6561, 6561,
            6561, 2187, 6561, 6561, 7776, 12, 4,
        ];
        let catalog: serde_json::Value =
            serde_json::from_str(include_str!("../../../assets/catalog/questionnaires.json"))
                .unwrap();
        let source = catalog["fortune"]["records"].as_array().unwrap();
        assert_eq!(source.len(), COMBINATIONS.len());
        let mut covered = [0_usize; 2];
        let mut record_counts = [0_usize; 2];
        for (id, raw) in source.iter().enumerate() {
            let record: FortuneRecord = serde_json::from_value(raw.clone()).unwrap();
            assert_eq!(record.id, id);
            let counts: Vec<_> = record.questions.iter().map(|q| q.options.len()).collect();
            assert_eq!(
                counts.iter().product::<usize>(),
                COMBINATIONS[id],
                "record {id}"
            );
            let format = usize::from(record.format - 1);
            record_counts[format] += 1;
            // The oracle reads original strings, never the runtime's repaired
            // question.scores or its selected percentages/outcome fields.
            let scores = if format == 1 {
                rows(raw["rawScores"].as_str().unwrap())
            } else {
                vec![]
            };
            let question_rewards: Vec<_> = if format == 0 {
                raw["questions"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|q| rewards(q["rawPercentages"].as_str().unwrap()))
                    .collect()
            } else {
                vec![]
            };
            let result_rewards = if format == 1 {
                rewards(raw["rawPercentages"].as_str().unwrap())
            } else {
                vec![]
            };
            let mut outcome_counts = vec![0_usize; result_rewards.len()];
            for path in 0..COMBINATIONS[id] {
                let mut quotient = path;
                let answers: Vec<_> = counts
                    .iter()
                    .map(|&radix| {
                        let choice = quotient % radix;
                        quotient /= radix;
                        choice
                    })
                    .collect();
                assert_eq!(quotient, 0);
                let mut game = FortuneGame::new(record.clone()).unwrap();
                let mut expected_score = 0;
                let mut expected_rewards = [0_i32; 4];
                for (question, &answer) in answers.iter().enumerate() {
                    assert_eq!(
                        game.phase,
                        FortunePhase::Question,
                        "record {id} path {path}"
                    );
                    assert_eq!(game.question_index, question);
                    game.answer(answer).unwrap();
                    assert_eq!(game.answers, answers[..=question]);
                    if format == 0 {
                        for (total, delta) in expected_rewards
                            .iter_mut()
                            .zip(question_rewards[question][answer])
                        {
                            *total += delta;
                        }
                        assert_eq!(
                            game.percentages.map(i32::from),
                            expected_rewards,
                            "record {id} path {path} question {question}"
                        );
                        let explanations = raw["questions"][question]["explanations"]
                            .as_array()
                            .unwrap();
                        let text = explanations
                            .get(answer)
                            .or_else(|| explanations.last())
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        assert_eq!(game.explanation, text);
                        assert_eq!(game.phase, FortunePhase::Explanation);
                        game.advance().unwrap();
                    } else {
                        expected_score += scores[question][answer];
                        assert_eq!(
                            game.score, expected_score,
                            "record {id} path {path} question {question}"
                        );
                    }
                }
                if format == 1 {
                    // Partition the number line into disjoint intervals from
                    // the source result count. Record 32's extra threshold is
                    // not an outcome; record 38 has four genuine intervals.
                    let interval = (0..result_rewards.len())
                        .find(|&index| {
                            let above_lower = index == 0
                                || i64::from(expected_score)
                                    >= raw["thresholds"][index - 1].as_i64().unwrap();
                            let below_upper = index + 1 == result_rewards.len()
                                || i64::from(expected_score)
                                    < raw["thresholds"][index].as_i64().unwrap();
                            above_lower && below_upper
                        })
                        .unwrap();
                    expected_rewards = result_rewards[interval];
                    assert_eq!(
                        game.display_outcome,
                        Some(interval),
                        "record {id} path {path}"
                    );
                    assert_eq!(game.statistic_outcome, Some(interval));
                    assert_eq!(game.percentages.map(i32::from), expected_rewards);
                    assert_eq!(
                        game.explanation,
                        raw["explanations"][interval].as_str().unwrap()
                    );
                    assert_eq!(game.phase, FortunePhase::Explanation);
                    outcome_counts[interval] += 1;
                    game.advance().unwrap();
                }
                assert_eq!(game.phase, FortunePhase::Finished);
                assert_eq!(game.answers.len(), counts.len());
                // At a baseline of 1,000 the original percentage table means
                // exactly ten attribute points per percent; no division or
                // runtime reward-index calculation is reused by this oracle.
                let expected = expected_rewards.map(|percent| {
                    i16::try_from(percent * 10).unwrap();
                    (1000 + percent * 10).clamp(0, 9999) as i16
                });
                assert_eq!(
                    game.final_stats([1000; 4]).unwrap(),
                    expected,
                    "record {id} path {path}"
                );
                covered[format] += 1;
            }
            match id {
                32 => assert_eq!(outcome_counts, [45, 19]),
                33 => assert_eq!(outcome_counts, [20, 7, 0]),
                37 => assert_eq!(outcome_counts, [481, 1699, 7]),
                38 => assert_eq!(outcome_counts, [6, 90, 96, 51]),
                _ => {}
            }
        }
        assert_eq!(record_counts, [28, 22]);
        assert_eq!(covered, [7978, 67521]);
        assert_eq!(covered.iter().sum::<usize>(), 75499);
        println!(
            "Exhaustive fortune coverage: 50 records, 75,499 complete answer sequences (28 type-one / 7,978 paths; 22 type-two / 67,521 paths); record 32 outcomes [45,19], 33 [20,7,0], 37 [481,1699,7], 38 [6,90,96,51]."
        );
    }

    #[test]
    fn type_two_uses_a_single_bounded_outcome() {
        let game = complete(catalog()[24].clone(), 0);
        assert_eq!(game.statistic_outcome, game.display_outcome);
        assert_eq!(
            game.percentages,
            game.record.percentages[game.display_outcome.unwrap()]
        );
        let game = complete(catalog()[18].clone(), 0);
        assert_eq!(game.statistic_outcome, game.display_outcome);
        assert_eq!(
            game.percentages,
            game.record.percentages[game.display_outcome.unwrap()]
        );
    }

    #[test]
    fn questionnaire_save_preserves_answers_and_cancel_never_applies_partial_rewards() {
        let mut game = FortuneGame::new(catalog()[0].clone()).unwrap();
        game.answer(0).unwrap();
        let mut restored: FortuneGame =
            serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        assert_eq!(game, restored);
        restored.cancel().unwrap();
        assert!(restored.final_stats([1000; 4]).is_err());
    }

    #[test]
    fn fortune_matches_original_x86_score_outcome_and_clamp_vectors() {
        let records = catalog();
        let vectors: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/original-fortune.json"
        ))
        .unwrap();
        for case in vectors["cases"].as_array().unwrap() {
            // Original type-two samples document the repaired defect.
            if records[case["recordId"].as_u64().unwrap() as usize].format == 2 {
                continue;
            }
            let game = complete(
                records[case["recordId"].as_u64().unwrap() as usize].clone(),
                case["choice"].as_u64().unwrap() as usize,
            );
            assert_eq!(game.score, case["score"].as_i64().unwrap() as i32);
            assert_eq!(
                serde_json::to_value(&game.answers).unwrap(),
                case["answers"]
            );
            assert_eq!(
                serde_json::to_value(game.percentages).unwrap(),
                case["percentages"]
            );
            assert_eq!(
                serde_json::to_value(game.statistic_outcome).unwrap(),
                case["outcome"]
            );
            let before: [i16; 4] = serde_json::from_value(case["before"].clone()).unwrap();
            assert_eq!(
                serde_json::to_value(game.final_stats(before).unwrap()).unwrap(),
                case["after"]
            );
        }
    }
    #[test]
    fn repaired_score_rows_and_threshold_boundaries_are_explicit() {
        for (id, cases) in [
            (32, vec![(6, 0), (7, 1), (12, 1)]),
            (37, vec![(29, 0), (30, 1), (68, 1), (69, 2)]),
            (38, vec![(8, 0), (9, 1), (13, 1), (14, 2), (18, 2), (19, 3)]),
        ] {
            let mut game = FortuneGame::new(catalog()[id].clone()).unwrap();
            for (score, outcome) in cases {
                game.score = score;
                game.finish_type_two().unwrap();
                assert_eq!(game.display_outcome, Some(outcome));
                assert_eq!(game.statistic_outcome, Some(outcome));
                assert_eq!(game.percentages, game.record.percentages[outcome]);
            }
        }
        let record = catalog()[33].clone();
        for a in 0..3 {
            for b in 0..3 {
                for c in 0..3 {
                    let mut game = FortuneGame::new(record.clone()).unwrap();
                    for answer in [a, b, c] {
                        game.answer(answer).unwrap();
                    }
                    let expected = [3, 0, 1][a] + [1, 3, 0][b] + [3, 1, 0][c];
                    assert_eq!(game.score, expected);
                    assert_eq!(game.statistic_outcome, Some(usize::from(expected >= 6)));
                    assert_eq!(game.record.questions.len(), 3);
                }
            }
        }
        let game = FortuneGame::new(catalog()[37].clone()).unwrap();
        assert_eq!(&game.record.questions[0].scores[..3], &[10, 6, 0]);
        assert_eq!(&game.record.questions[3].scores[..3], &[7, 15, 0]);
    }
}
