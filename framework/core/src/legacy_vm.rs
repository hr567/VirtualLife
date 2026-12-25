//! Interpreter for the original N1 Group event program.
//!
//! Recovered from N2Game.exe FUN_0040c2e0 and its resource/rendering helpers.
//! The original loader scans for the first matching signed node ID; duplicate
//! IDs are intentionally retained with first-match semantics. Native gameplay
//! calls yield explicit host requests rather than being silently skipped.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize)]
struct WordRecord {
    words: Vec<u16>,
}
#[derive(Clone, Debug, Default, Deserialize)]
struct WordTable {
    #[serde(default)]
    records: Vec<WordRecord>,
}
#[derive(Clone, Debug, Deserialize)]
struct TextRecord {
    id: u16,
    #[serde(default)]
    text: String,
}
#[derive(Clone, Debug, Default, Deserialize)]
struct TextTable {
    #[serde(default)]
    records: Vec<TextRecord>,
}
#[derive(Clone, Debug, Default, Deserialize)]
struct ProgramTable {
    #[serde(default)]
    nodes: Vec<WordRecord>,
}
#[derive(Clone, Debug, Deserialize)]
struct EventCatalog {
    program: ProgramTable,
    #[serde(default)]
    dialogues: TextTable,
    #[serde(default)]
    portraits: TextTable,
    #[serde(default)]
    backgrounds: TextTable,
    #[serde(default)]
    abc: WordTable,
    #[serde(default)]
    conditions: WordTable,
    #[serde(default)]
    results: WordTable,
}

#[derive(Clone, Debug)]
pub struct LegacyProgram {
    nodes: BTreeMap<i32, [u16; 6]>,
    dialogues: BTreeMap<i32, String>,
    portraits: BTreeMap<i32, String>,
    backgrounds: BTreeMap<i32, String>,
    choices: BTreeMap<i32, [u16; 5]>,
    conditions: BTreeMap<i32, Vec<u16>>,
    results: BTreeMap<i32, Vec<u16>>,
    last_result: Option<Vec<u16>>,
    pub source_node_count: usize,
    pub duplicate_node_count: usize,
}

fn signed(word: u16) -> i32 {
    word as i16 as i32
}
fn int32(words: &[u16], index: usize) -> i32 {
    (u32::from(words[index]) | (u32::from(words[index + 1]) << 16)) as i32
}

impl LegacyProgram {
    pub fn from_json(json: &str) -> Result<Self, String> {
        let catalog: EventCatalog = serde_json::from_str(json)
            .map_err(|e| format!("Invalid original event catalog: {e}"))?;
        let source_node_count = catalog.program.nodes.len();
        let mut nodes = BTreeMap::new();
        for record in catalog.program.nodes {
            let words: [u16; 6] = record
                .words
                .try_into()
                .map_err(|_| "N1 node must contain six uint16 words")?;
            nodes.entry(signed(words[0])).or_insert(words);
        }
        let mut choices = BTreeMap::new();
        for record in catalog.abc.records {
            let words: [u16; 5] = record
                .words
                .try_into()
                .map_err(|_| "ABC choice record must contain five uint16 words")?;
            choices.entry(signed(words[0])).or_insert(words);
        }
        fn text_index(table: TextTable) -> BTreeMap<i32, String> {
            let mut result = BTreeMap::new();
            for record in table.records {
                result.entry(signed(record.id)).or_insert(record.text);
            }
            result
        }
        fn words_index(table: WordTable, width: usize) -> Result<BTreeMap<i32, Vec<u16>>, String> {
            let mut result = BTreeMap::new();
            for record in table.records {
                if record.words.len() != width {
                    return Err(format!("Expected a {width}-word legacy table record"));
                }
                result
                    .entry(signed(record.words[0]))
                    .or_insert(record.words);
            }
            Ok(result)
        }
        let last_result = catalog
            .results
            .records
            .last()
            .map(|record| record.words.clone());
        Ok(Self {
            duplicate_node_count: source_node_count - nodes.len(),
            source_node_count,
            nodes,
            choices,
            dialogues: text_index(catalog.dialogues),
            portraits: text_index(catalog.portraits),
            backgrounds: text_index(catalog.backgrounds),
            conditions: words_index(catalog.conditions, 29)?,
            results: words_index(catalog.results, 59)?,
            last_result,
        })
    }

    pub fn has_node(&self, id: i32) -> bool {
        self.nodes.contains_key(&id)
    }
    /// Apply only reviewed exact-record repairs, without changing source data.
    pub fn with_corrections(mut self) -> Self {
        for words in self.nodes.values_mut() {
            *words = crate::corrections::corrected_event_node(*words);
        }
        self
    }
    pub fn node_words(&self, id: i32) -> Option<[u16; 6]> {
        self.nodes.get(&id).copied()
    }
    pub fn dialogue(&self, id: i32) -> Option<&str> {
        self.dialogues.get(&id).map(String::as_str)
    }
    pub fn background_resource(&self, id: i32) -> Option<String> {
        self.background_resource_in(id, "bmp")
    }
    pub(crate) fn mission_background_resource(&self, id: i32) -> Option<String> {
        self.background_resource_in(id, "mission")
    }
    fn background_resource_in(&self, id: i32, directory: &str) -> Option<String> {
        self.backgrounds.get(&id).map(|name| {
            format!(
                "install/{directory}/{}",
                name.replace('\\', "/").to_lowercase()
            )
        })
    }
    pub fn portrait_resource(&self, id: i32) -> Option<String> {
        self.portraits
            .get(&id)
            .map(|name| format!("install/bmp/{}", name.replace('\\', "/").to_lowercase()))
    }
    pub fn result_delta(&self, id: i32) -> Result<ResultDelta, String> {
        // 00409C20 reads into one buffer. At EOF a failed read leaves the
        // final physical record there for 0040BB10 to apply.
        let words = self
            .results
            .get(&id)
            .or(self.last_result.as_ref())
            .ok_or_else(|| format!("Original result record {id} is missing"))?;
        Ok(ResultDelta::from_words(signed(words[0]), words))
    }
    pub fn condition_setup(&self, id: i32) -> Result<ConditionSetup, String> {
        let words = self
            .conditions
            .get(&id)
            .ok_or_else(|| format!("Original condition record {id} is missing"))?;
        Ok(ConditionSetup::from_words(id, words))
    }
    /// FUN_0040bc30 is the mission reward handler, distinct from opcode 12.
    /// Pass 1 when the task is inactive; only positive rewards are multiplied.
    pub fn mission_result_effects(
        &self,
        id: i32,
        multiplier: i32,
        read_memory: &dyn Fn(u32) -> Option<i32>,
    ) -> Result<MissionResultEffects, String> {
        let words = self
            .results
            .get(&id)
            .ok_or_else(|| format!("Original mission result record {id} is missing"))?;
        MissionResultEffects::from_words(id, words, multiplier, read_memory)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VariableDelta {
    pub address: u32,
    pub name: String,
    pub delta: i32,
    pub wrapping_bits: u8,
    pub minimum: i32,
    pub maximum: i32,
}

impl VariableDelta {
    /// Original code stores to its int16/int32 field before calling its clamp.
    pub fn apply(&self, current: i32) -> i32 {
        let value = if self.wrapping_bits == 16 {
            (current as i16).wrapping_add(self.delta as i16) as i32
        } else {
            current.wrapping_add(self.delta)
        };
        value.clamp(self.minimum, self.maximum)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ResultDelta {
    pub result_id: i32,
    pub changes: Vec<VariableDelta>,
    /// FUN_0040bb10: result word 15 == 21 unlocks career 24 unless already there.
    pub unlock_career: Option<i16>,
    pub original_words: Vec<u16>,
}

impl ResultDelta {
    fn from_words(id: i32, words: &[u16]) -> Self {
        let mut changes = Vec::new();
        let money = int32(words, 7);
        if money != -4096 {
            changes.push(VariableDelta {
                address: 0x004b648a,
                name: "money".into(),
                delta: money,
                wrapping_bits: 32,
                minimum: 0,
                maximum: 99_999_999,
            });
        }
        for (index, address, name) in [
            (9, 0x004b6492, "intelligence"),
            (10, 0x004b6494, "charm"),
            (11, 0x004b6490, "morality"),
            (12, 0x004b648e, "stamina"),
        ] {
            let delta = signed(words[index]);
            if delta != -4096 {
                changes.push(VariableDelta {
                    address,
                    name: name.into(),
                    delta: delta * 10,
                    wrapping_bits: 16,
                    minimum: 0,
                    maximum: 9999,
                });
            }
        }
        let romance = int32(words, 31);
        if romance != -4096 {
            changes.push(VariableDelta {
                address: 0x004b6496,
                name: "romance".into(),
                delta: romance as i16 as i32,
                wrapping_bits: 16,
                minimum: 0,
                maximum: 99,
            });
        }
        Self {
            result_id: id,
            changes,
            unlock_career: (signed(words[15]) == 21).then_some(24),
            original_words: words.to_vec(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConditionTarget {
    pub base_address: u32,
    pub delta: i32,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MissionSetup {
    pub kind: i32,
    pub target: i32,
    pub progress: i32,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConditionSetup {
    pub condition_id: i32,
    pub deadline_base_address: u32,
    pub deadline_delta: i32,
    pub stat_target: Option<ConditionTarget>,
    pub mission: Option<MissionSetup>,
    pub original_words: Vec<u16>,
}
impl ConditionSetup {
    fn from_words(id: i32, words: &[u16]) -> Self {
        // Preserve the original ordered early returns in FUN_0040b9e0.
        let target = [
            (0x004b6492, signed(words[2])),
            (0x004b6490, signed(words[3])),
            (0x004b648a, int32(words, 5)),
            (0x004b648e, signed(words[7])),
            (0x004b6494, signed(words[8])),
        ]
        .into_iter()
        .find(|(_, delta)| *delta > 0)
        .map(|(base_address, delta)| ConditionTarget {
            base_address,
            delta,
        });
        let kind = signed(words[24]);
        let mission = if target.is_none() && kind > 0 {
            Some(MissionSetup {
                kind,
                target: match kind {
                    2 => signed(words[22]),
                    11 => signed(words[25]),
                    _ => 999,
                },
                progress: 0,
            })
        } else {
            None
        };
        Self {
            condition_id: id,
            deadline_base_address: 0x004b64aa,
            deadline_delta: signed(words[23]) + 1,
            stat_target: target,
            mission,
            original_words: words.to_vec(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ActiveCondition {
    pub setup: ConditionSetup,
    pub deadline: i32,
    pub stat_threshold: Option<i32>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ConditionOutcome {
    Waiting,
    Succeeded,
    Failed,
}

impl ActiveCondition {
    /// Capture targets when FUN_0040b9e0 accepts the mission, not on each turn.
    pub fn from_setup(
        setup: &ConditionSetup,
        read_memory: &dyn Fn(u32) -> Option<i32>,
    ) -> Result<Self, String> {
        let turn = read_memory(setup.deadline_base_address)
            .ok_or("Original total-turn field 0x004b64aa is unavailable")? as i16
            as i32;
        let stat_threshold = if let Some(target) = &setup.stat_target {
            Some(
                read_memory(target.base_address)
                    .ok_or_else(|| {
                        format!(
                            "Original task stat 0x{:08x} is unavailable",
                            target.base_address
                        )
                    })?
                    .wrapping_add(target.delta),
            )
        } else {
            None
        };
        if stat_threshold.is_none() && setup.mission.is_none() {
            return Err(
                "Original task has neither an established stat target nor mission kind".into(),
            );
        }
        Ok(Self {
            setup: setup.clone(),
            deadline: turn + setup.deadline_delta,
            stat_threshold,
        })
    }

    /// Call after the landed event and before incrementing the original turn.
    /// FUN_00419110 deliberately casts money to signed int16 before comparing.
    pub fn evaluate(
        &self,
        read_memory: &dyn Fn(u32) -> Option<i32>,
    ) -> Result<ConditionOutcome, String> {
        let turn = read_memory(0x004b64aa).ok_or("Original total-turn field is unavailable")? as i16
            as i32;
        let successful = if self.setup.mission.is_some() {
            read_memory(0x004b64d0).ok_or("Original mission-progress flag is unavailable")? == 1
        } else {
            let target = self
                .setup
                .stat_target
                .as_ref()
                .ok_or("Missing original stat target")?;
            let value = read_memory(target.base_address)
                .ok_or("Original task stat is unavailable")? as i16 as i32;
            value
                >= self
                    .stat_threshold
                    .ok_or("Missing captured task threshold")?
        };
        Ok(if successful {
            ConditionOutcome::Succeeded
        } else if turn + 1 < self.deadline {
            ConditionOutcome::Waiting
        } else {
            ConditionOutcome::Failed
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MemoryWrite {
    pub address: u32,
    pub value: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MissionResultEffects {
    pub result_id: i32,
    pub writes: Vec<MemoryWrite>,
    pub amplified_positive_reward: bool,
    pub lost_level: bool,
    pub item_id: Option<i16>,
    pub item_quantity: i16,
}

impl MissionResultEffects {
    fn from_words(
        id: i32,
        original: &[u16],
        multiplier: i32,
        read: &dyn Fn(u32) -> Option<i32>,
    ) -> Result<Self, String> {
        fn get(read: &dyn Fn(u32) -> Option<i32>, address: u32) -> Result<i32, String> {
            read(address).ok_or_else(|| {
                format!("Original mission result field 0x{address:08x} is unavailable")
            })
        }
        let mut words = original.to_vec();
        let mut amplified_positive_reward = false;
        if multiplier > 1 {
            for index in [7, 31] {
                let value = int32(&words, index);
                if value > 0 {
                    let value = value.wrapping_mul(multiplier) as u32;
                    words[index] = value as u16;
                    words[index + 1] = (value >> 16) as u16;
                    amplified_positive_reward = true;
                }
            }
            for index in 9..=12 {
                if signed(words[index]) > 0 {
                    words[index] = (words[index] as i16).wrapping_mul(multiplier as i16) as u16;
                    amplified_positive_reward = true;
                }
            }
        }
        let result = ResultDelta::from_words(id, &words);
        let mut values = BTreeMap::new();
        for field in [
            0x004b6484, 0x004b6486, 0x004b6488, 0x004b648a, 0x004b648e, 0x004b6490, 0x004b6492,
            0x004b6494, 0x004b6496,
        ] {
            values.insert(field, get(read, field)?);
        }
        for change in result.changes {
            values.insert(change.address, change.apply(values[&change.address]));
        }
        let lost_level = signed(words[5]) != -4096 && get(read, 0x004b64a4)? > 1;
        if lost_level {
            values.insert(
                0x004b64a4,
                (get(read, 0x004b64a4)? as i16).wrapping_sub(1) as i32,
            );
            values.insert(
                0x004b6484,
                (values[&0x004b6484] as i16).wrapping_sub(18) as i32,
            );
            values.insert(
                0x004b6488,
                (values[&0x004b6488] as i16).wrapping_sub(200) as i32,
            );
        }
        values.insert(
            0x004b6486,
            values[&0x004b6486].min(values[&0x004b6484]).max(0),
        );
        for (field, maximum) in [
            (0x004b6488, 9999),
            (0x004b648a, 99_999_999),
            (0x004b648e, 9999),
            (0x004b6490, 9999),
            (0x004b6492, 9999),
            (0x004b6494, 9999),
            (0x004b6496, 99),
        ] {
            values.insert(field, values[&field].clamp(0, maximum));
        }
        let item_kind = signed(words[15]);
        let mut item_id = None;
        let mut item_quantity = 0;
        if item_kind > 0 {
            const IDS: [i16; 26] = [
                -1, 999, 9, 5, 2, 1, -1, 6, 4, 0, 3, 7, 8, 10, 11, 12, 100, 101, 106, 110, 120,
                121, 122, 123, 126, 1000,
            ];
            let id = *IDS
                .get(item_kind as usize)
                .ok_or("Original mission item kind is outside its table")?;
            if id < 0 {
                return Err(
                    "Original mission item kind points outside the supported inventory".into(),
                );
            }
            item_id = Some(id);
            let quantity = words[14] as i16;
            let (address, amount) = match id {
                999 => (0x004b64e2, quantity),
                1000 => (0x004b64e4, quantity),
                _ => {
                    let (base, count) = if id < 100 {
                        (0x004b9ef8, 13)
                    } else {
                        (0x004b9f14, 27)
                    };
                    let mut total = 0_i16;
                    for index in 0..count {
                        total = total.wrapping_add(get(read, base + index * 2)? as i16);
                    }
                    let capacity = 8 - i32::from(total);
                    let amount = i32::from(quantity).min(capacity) as i16;
                    (
                        if id < 100 {
                            0x004b9ef8 + id as u32 * 2
                        } else {
                            0x004b9e4c + id as u32 * 2
                        },
                        amount,
                    )
                }
            };
            item_quantity = amount;
            values.insert(
                address,
                (get(read, address)? as i16).wrapping_add(amount) as i32,
            );
        }
        let writes = values
            .into_iter()
            .filter(|(address, value)| read(*address) != Some(*value))
            .map(|(address, value)| MemoryWrite { address, value })
            .collect();
        Ok(Self {
            result_id: id,
            writes,
            amplified_positive_reward,
            lost_level,
            item_id,
            item_quantity,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EventSelection {
    pub next_node: i32,
    pub writes: Vec<MemoryWrite>,
    /// The caller applies FUN_0041c2a0(1) after these writes, before the node.
    pub skill_trigger: i16,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MissionSelection {
    pub mission_index: Option<i16>,
    pub writes: Vec<MemoryWrite>,
}

/// FUN_00418040, called by opcode 26 only when no mission is active. Receiving
/// the task sets its multiplier to 1; a later visit while active increments it.
pub fn select_mission(
    read: &dyn Fn(u32) -> Option<i32>,
    next_random: &mut dyn FnMut() -> u32,
) -> Result<MissionSelection, String> {
    let completed =
        read(0x004b64d4).ok_or("Original completed-mission count is unavailable")? as i16;
    if completed >= 50 {
        return Ok(MissionSelection {
            mission_index: None,
            writes: if completed > 50 {
                vec![MemoryWrite {
                    address: 0x004b64d4,
                    value: 50,
                }]
            } else {
                vec![]
            },
        });
    }
    let stage = read(0x004b649e).ok_or("Original life stage is unavailable")? as i16;
    let mut writes = Vec::new();
    let mission_index = if (0..6).contains(&stage) {
        (next_random() % 12) as i16
    } else if stage == 6 {
        // 0x004b64da is a packed int32 flag, spanning words 64da and 64dc.
        let draw = next_random();
        let exhausted =
            read(0x004b64da).ok_or("Original adult-mission completion flag is unavailable")? == 1;
        if draw % 100 < 20 || exhausted {
            (next_random() % 27 + 12) as i16
        } else {
            let index =
                read(0x004b64d8).ok_or("Original next adult mission is unavailable")? as i16;
            let next = index.wrapping_add(1);
            writes.push(MemoryWrite {
                address: 0x004b64d8,
                value: next as i32,
            });
            if next > 48 {
                writes.push(MemoryWrite {
                    address: 0x004b64da,
                    value: 1,
                });
                writes.push(MemoryWrite {
                    address: 0x004b64dc,
                    value: 0,
                });
            }
            index
        }
    } else {
        return Err(format!(
            "Original mission selection does not establish a task for stage {stage}"
        ));
    };
    Ok(MissionSelection {
        mission_index: Some(mission_index),
        writes,
    })
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkillDefinition {
    pub id: usize,
    pub trigger: i32,
    pub attribute: i32,
    pub level_values: [i16; 4],
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkillActivation {
    pub skill_id: usize,
    pub level: i16,
    pub name: String,
    pub address: u32,
    pub amount: i16,
    pub percentage: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkillEffects {
    pub activations: Vec<SkillActivation>,
    pub writes: Vec<MemoryWrite>,
}

/// Numeric effects of FUN_0041c2a0, in original skill-index order. A clamp of
/// every tracked stat follows each activation. Skill 25 is student-only.
pub fn skill_effects(
    trigger: i16,
    skills: &[SkillDefinition],
    levels: &[i16; 26],
    read_memory: &dyn Fn(u32) -> Option<i32>,
) -> Result<SkillEffects, String> {
    let career = read_memory(0x004b64a2).ok_or("Original career field is unavailable")? as i16;
    let mut values = BTreeMap::new();
    let mut activations = Vec::new();
    let mut ordered = skills.iter().collect::<Vec<_>>();
    ordered.sort_by_key(|skill| skill.id);
    for skill in ordered {
        let level = *levels.get(skill.id).ok_or("Invalid original skill ID")?;
        if level <= 0 || skill.trigger != i32::from(trigger) || (skill.id == 25 && career != -1) {
            continue;
        }
        let amount = *skill
            .level_values
            .get((level - 1) as usize)
            .ok_or("Original skill level is outside the exported table")?;
        let address = *[
            0x004b6486, 0x004b6488, 0x004b648a, 0x004b6492, 0x004b6490, 0x004b6494, 0x004b648e,
        ]
        .get(skill.attribute as usize)
        .ok_or("Original skill attribute is unavailable")?;
        for field in [
            0x004b6484, 0x004b6486, 0x004b6488, 0x004b648a, 0x004b648e, 0x004b6490, 0x004b6492,
            0x004b6494, 0x004b6496,
        ] {
            if let std::collections::btree_map::Entry::Vacant(entry) = values.entry(field) {
                entry.insert(
                    read_memory(field).ok_or_else(|| {
                        format!("Original skill stat 0x{field:08x} is unavailable")
                    })?,
                );
            }
        }
        let current = values[&address];
        let percentage = trigger == 4;
        let next = if address == 0x004b648a {
            if percentage {
                // 0x41c77d: FILD amount; FIMUL money; FMUL qword 0.01;
                // FIADD money; __ftol. Legal table amounts are nonnegative.
                ((i64::from(current) * (100 + i64::from(amount))) / 100) as i32
            } else {
                current.wrapping_add(i32::from(amount))
            }
        } else {
            let current = current as i16;
            let delta = if percentage {
                (i32::from(current) * i32::from(amount) / 100) as i16
            } else {
                amount
            };
            current.wrapping_add(delta) as i32
        };
        values.insert(address, next);
        let hp = values[&0x004b6486].min(values[&0x004b6484]).max(0);
        values.insert(0x004b6486, hp);
        for (field, maximum) in [
            (0x004b6488, 9999),
            (0x004b648a, 99_999_999),
            (0x004b648e, 9999),
            (0x004b6490, 9999),
            (0x004b6492, 9999),
            (0x004b6494, 9999),
            (0x004b6496, 99),
        ] {
            values.insert(field, values[&field].clamp(0, maximum));
        }
        activations.push(SkillActivation {
            skill_id: skill.id,
            level,
            // 0041C2A0 branches before the 25-entry career name table.
            // Its next pointer belongs to the doctor's first rank. 0041CD20
            // names this slot 学生, and the award screen uses the current stage.
            name: if skill.id == 25 {
                "学生".into()
            } else {
                skill.name.clone()
            },
            address,
            amount,
            percentage,
        });
    }
    let writes = values
        .into_iter()
        .filter(|(address, value)| read_memory(*address) != Some(*value))
        .map(|(address, value)| MemoryWrite { address, value })
        .collect();
    Ok(SkillEffects {
        activations,
        writes,
    })
}

/// Opcode 28 in FUN_0040c2e0. All reads are signed player/table fields, except
/// money, which the host reads as int32. Table addresses are preserved exactly.
/// This retains every original RNG draw, including the draw before career 24.
pub fn select_ordinary_event(
    read_memory: &dyn Fn(u32) -> Option<i32>,
    read_table_i16: &dyn Fn(u32) -> Option<i16>,
    next_random: &mut dyn FnMut() -> u32,
) -> Result<EventSelection, String> {
    fn field(read: &dyn Fn(u32) -> Option<i32>, address: u32) -> Result<i32, String> {
        read(address).ok_or_else(|| format!("Original event field 0x{address:08x} is unavailable"))
    }
    fn range(read: &dyn Fn(u32) -> Option<i16>, address: i32) -> Result<(i32, i32), String> {
        let address =
            u32::try_from(address).map_err(|_| "Original event table address underflow")?;
        Ok((
            read(address)
                .ok_or_else(|| format!("Original event table 0x{address:08x} is unavailable"))?
                as i32,
            read(address + 2).ok_or_else(|| {
                format!("Original event table 0x{:08x} is unavailable", address + 2)
            })? as i32,
        ))
    }
    let career = field(read_memory, 0x004b64a2)? as i16 as i32;
    let complete = field(read_memory, 0x004b64c2)? as i16 == 1;
    let mut writes = Vec::new();
    let use_random = if complete || career == 24 {
        // This draw is deliberately consumed even when career == 24.
        next_random() % 10 < 6 && career != 24
    } else {
        let mut story = field(read_memory, 0x004b64ca)? as i16;
        if story == 1500 {
            return Ok(EventSelection {
                next_node: 1500,
                writes: vec![MemoryWrite {
                    address: 0x004b64ca,
                    value: 1501,
                }],
                skill_trigger: 1,
            });
        }
        if next_random() % 10 < 4 || (story == 1510 && field(read_memory, 0x004b648a)? < 500_001) {
            next_random() % 10 < 6
        } else {
            let accepted = field(read_memory, 0x004b64c6)? as i16;
            if story == 1502 && accepted != 1 {
                story = 1507;
            }
            let next = story.wrapping_add(1);
            writes.push(MemoryWrite {
                address: 0x004b64ca,
                value: next as i32,
            });
            if (next >= 1507 && accepted == 1) || (next > 1511 && accepted == 0) {
                writes.push(MemoryWrite {
                    address: 0x004b64c2,
                    value: 1,
                });
            }
            return Ok(EventSelection {
                next_node: story as i32,
                writes,
                skill_trigger: 1,
            });
        }
    };
    let stage = field(read_memory, 0x004b649e)? as i16 as i32;
    let (start, end) = if use_random {
        if next_random() % 10 < 5 {
            (0x5e25, 0x5e3f)
        } else {
            range(read_table_i16, 0x004738fc + stage * 4)?
        }
    } else {
        let sex = field(read_memory, 0x004b6498)? as i16 as i32;
        if career == -1 {
            range(read_table_i16, 0x00477578 + (sex * 31 + stage) * 20)?
        } else {
            let level = field(read_memory, 0x004b64a6)? as i16 as i32;
            range(
                read_table_i16,
                0x00477574 + ((sex * 31 + stage + career) * 5 + level) * 4,
            )?
        }
    };
    let next_node = if start == end {
        start
    } else {
        let width = end
            .checked_sub(start)
            .and_then(|n| n.checked_add(1))
            .filter(|n| *n > 0)
            .ok_or("Invalid original ordinary-event range")?;
        start + (next_random() % width as u32) as i32
    };
    Ok(EventSelection {
        next_node,
        writes,
        skill_trigger: 1,
    })
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DialogueSpeaker {
    Player,
    Named { name: String },
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DialogueText {
    pub speaker: Option<DialogueSpeaker>,
    pub text: String,
    pub raw_text: String,
}

/// FUN_00409d70 recognizes the full-width ／ and ０ bytes in the GBK text.
pub fn split_dialogue(raw: &str) -> DialogueText {
    let (speaker, text) = match raw
        .strip_prefix('／')
        .and_then(|rest| rest.split_once('／'))
    {
        Some(("０", text)) => (Some(DialogueSpeaker::Player), text),
        Some((name, text)) => (Some(DialogueSpeaker::Named { name: name.into() }), text),
        None => (None, raw),
    };
    DialogueText {
        speaker,
        text: text.into(),
        raw_text: raw.into(),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChoiceOption {
    pub index: usize,
    pub node_id: i32,
    pub dialogue_id: i32,
    pub text: String,
    pub next_node: i32,
}

// One source record per original 256-byte choice buffer. A miss in
// 00409AC0 leaves the existing record in that row's buffer.
pub(crate) type ChoiceTextSlots = [Option<i32>; 4];
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NativeCall {
    pub node_id: i32,
    pub opcode: u16,
    pub args: [i32; 3],
    pub original_next: i32,
    pub function_address: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum VmEffect {
    #[serde(rename_all = "camelCase")]
    Pattern {
        pattern_id: i32,
        scroll_mode: i32,
        resource_id: String,
    },
    #[serde(rename_all = "camelCase")]
    Background {
        background_id: i32,
        mode: i32,
        resource_id: String,
    },
    #[serde(rename_all = "camelCase")]
    Portraits {
        transition: i32,
        left_id: i32,
        right_id: i32,
    },
    #[serde(rename_all = "camelCase")]
    Dialogue {
        dialogue_id: i32,
        content: DialogueText,
        left_id: i32,
        right_id: i32,
    },
    #[serde(rename_all = "camelCase")]
    ClearPortraits {
        left: bool,
        right: bool,
        #[serde(default)]
        hold_frames: u16,
    },
    #[serde(rename_all = "camelCase")]
    Choice {
        group_id: i32,
        options: Vec<ChoiceOption>,
    },
    ApplyResult {
        result: ResultDelta,
    },
    ConfigureCondition {
        condition: ConditionSetup,
    },
    SetValue {
        address: u32,
        value: i32,
    },
    NativeCall {
        call: NativeCall,
    },
    Finished,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum NativeContinuation {
    Next { node: i32 },
    HostChosen,
    End,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum VmPending {
    #[serde(rename_all = "camelCase")]
    Dialogue { next_node: i32 },
    #[serde(rename_all = "camelCase")]
    Choice {
        group_id: i32,
        options: Vec<ChoiceOption>,
    },
    Native {
        call: NativeCall,
        continuation: NativeContinuation,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum VmInput {
    Continue,
    Choose {
        index: usize,
    },
    #[serde(rename_all = "camelCase")]
    HostReturned {
        next_node: Option<i32>,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VmBatch {
    pub effects: Vec<VmEffect>,
    pub pending: Option<VmPending>,
    pub finished: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LegacyVm {
    pub program_counter: i32,
    pub pending: Option<VmPending>,
    pub finished: bool,
    pub instructions_executed: u64,
    #[serde(default)]
    queued_effects: Vec<VmEffect>,
    #[serde(default)]
    relationship_nodes: Vec<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    choice_text_slots: Option<ChoiceTextSlots>,
}

impl LegacyVm {
    pub fn new(start_node: i32) -> Self {
        Self {
            program_counter: start_node,
            pending: None,
            finished: false,
            instructions_executed: 0,
            queued_effects: vec![],
            relationship_nodes: vec![],
            choice_text_slots: None,
        }
    }
    fn finish(&mut self, effects: &mut Vec<VmEffect>) {
        self.finished = true;
        self.pending = None;
        effects.push(VmEffect::Finished);
    }

    pub fn resume(&mut self, input: VmInput) -> Result<(), String> {
        let pending = self
            .pending
            .clone()
            .ok_or("The original event is not waiting for input")?;
        match (pending, input) {
            (VmPending::Dialogue { next_node }, VmInput::Continue) => {
                self.program_counter = next_node
            }
            (VmPending::Choice { group_id, options }, VmInput::Choose { index }) => {
                let option = options.get(index).ok_or("Choice index is out of range")?;
                self.program_counter = option.next_node;
                if group_id == 120 {
                    self.queued_effects.push(VmEffect::SetValue {
                        address: 0x004b64c6,
                        value: i32::from(index == 0),
                    });
                }
            }
            (VmPending::Native { continuation, .. }, VmInput::HostReturned { next_node }) => {
                match continuation {
                    NativeContinuation::Next { node } => {
                        self.program_counter = next_node.unwrap_or(node)
                    }
                    NativeContinuation::HostChosen => {
                        self.program_counter = next_node
                            .ok_or("This native event must return an original next-node ID")?
                    }
                    NativeContinuation::End => {
                        self.finished = true;
                        self.queued_effects.push(VmEffect::Finished);
                    }
                }
            }
            _ => return Err("Input does not match the original event's pending operation".into()),
        }
        self.pending = None;
        Ok(())
    }

    /// Native opcode 24 can schedule several new-contact stories. In the
    /// original dispatcher only opcode 12 advances that list; a condition,
    /// missing node or another terminating native operation ends it instead.
    /// Only return kind 1 replaces the original local contact-story list;
    /// dating/marriage/cancel inside a story preserve an existing remainder.
    pub fn resume_relationship(
        &mut self,
        event_nodes: Vec<i32>,
        return_kind: u8,
    ) -> Result<(), String> {
        let Some(VmPending::Native { call, .. }) = &self.pending else {
            return Err("The original event is not waiting for the relationship house".into());
        };
        if call.opcode != 24
            || return_kind > 4
            || event_nodes.len() > 8
            || event_nodes.iter().any(|&node| node <= 0)
            || (return_kind == 0 && !event_nodes.is_empty())
            || (return_kind > 0 && event_nodes.is_empty())
            || (return_kind > 1 && event_nodes.len() != 1)
        {
            return Err("Invalid original relationship continuation".into());
        }
        self.program_counter = event_nodes.first().copied().unwrap_or(call.original_next);
        if return_kind == 1 {
            self.relationship_nodes = event_nodes[1..].to_vec();
        }
        self.pending = None;
        Ok(())
    }

    pub fn advance(
        &mut self,
        program: &LegacyProgram,
        next_random: &mut dyn FnMut() -> u32,
    ) -> Result<VmBatch, String> {
        let mut slots = self.choice_text_slots.take();
        let batch = self.advance_with_choice_text(program, next_random, &mut slots);
        self.choice_text_slots = slots;
        batch
    }

    pub(crate) fn advance_with_choice_text(
        &mut self,
        program: &LegacyProgram,
        next_random: &mut dyn FnMut() -> u32,
        choice_text_slots: &mut Option<ChoiceTextSlots>,
    ) -> Result<VmBatch, String> {
        let mut effects = std::mem::take(&mut self.queued_effects);
        if self.pending.is_some() || self.finished {
            return Ok(VmBatch {
                effects,
                pending: self.pending.clone(),
                finished: self.finished,
            });
        }
        for _ in 0..1024 {
            let Some(words) = program.node_words(self.program_counter) else {
                self.finish(&mut effects);
                break;
            };
            let opcode = words[1];
            let next = signed(words[2]);
            let [a, b, c] = [signed(words[3]), signed(words[4]), signed(words[5])];
            self.instructions_executed += 1;
            match opcode {
                1 => {
                    if !(1..=6).contains(&a) {
                        return Err(format!("Invalid original background pattern {a}"));
                    }
                    effects.push(VmEffect::Pattern {
                        pattern_id: a,
                        scroll_mode: b,
                        resource_id: format!("install/bmp/bug{a:02}.bmp"),
                    });
                    self.program_counter = next;
                }
                2 => {
                    let resource_id = program
                        .background_resource(a)
                        .ok_or_else(|| format!("Original background {a} is missing"))?;
                    effects.push(VmEffect::Background {
                        background_id: a,
                        mode: b,
                        resource_id,
                    });
                    self.program_counter = next;
                }
                3 => {
                    effects.push(VmEffect::Portraits {
                        transition: a,
                        left_id: b,
                        right_id: c,
                    });
                    self.program_counter = next;
                }
                4 => {
                    // 00409D70 clears its local buffer before the lookup,
                    // then presents the dialogue even when that buffer stays empty.
                    let raw = program.dialogue(a).unwrap_or_default();
                    effects.push(VmEffect::Dialogue {
                        dialogue_id: a,
                        content: split_dialogue(raw),
                        left_id: b,
                        right_id: c,
                    });
                    self.pending = Some(VmPending::Dialogue { next_node: next });
                    break;
                }
                5 | 8 | 10 | 11 | 13 | 20 | 21 => self.program_counter = next,
                6 => {
                    effects.push(VmEffect::ClearPortraits {
                        left: b != 0,
                        right: c != 0,
                        hold_frames: 50,
                    });
                    self.program_counter = next;
                }
                7 => {
                    let group = program
                        .choices
                        .get(&c)
                        .ok_or_else(|| format!("Original choice group {c} is missing"))?;
                    let mut options = Vec::new();
                    let mut slots = choice_text_slots.unwrap_or_default();
                    for choice_node in group[1..].iter().copied().map(signed).filter(|id| *id > 0) {
                        let node = program.node_words(choice_node).ok_or_else(|| {
                            format!("Original choice node {choice_node} is missing")
                        })?;
                        let dialogue_id = signed(node[3]);
                        let index = options.len();
                        let text = if let Some(text) = program.dialogue(dialogue_id) {
                            slots[index] = Some(dialogue_id);
                            text
                        } else {
                            slots[index]
                                .and_then(|id| program.dialogue(id))
                                .unwrap_or_default()
                        };
                        options.push(ChoiceOption {
                            index,
                            node_id: choice_node,
                            dialogue_id,
                            text: text.into(),
                            next_node: signed(node[2]),
                        });
                    }
                    if options.is_empty() {
                        return Err(format!(
                            "Original choice group {c} has no positive node references"
                        ));
                    }
                    *choice_text_slots = Some(slots);
                    effects.push(VmEffect::Choice {
                        group_id: c,
                        options: options.clone(),
                    });
                    self.pending = Some(VmPending::Choice {
                        group_id: c,
                        options,
                    });
                    break;
                }
                9 => {
                    effects.push(VmEffect::ConfigureCondition {
                        condition: program.condition_setup(a)?,
                    });
                    self.finish(&mut effects);
                    break;
                }
                12 => {
                    if a > 0 {
                        effects.push(VmEffect::ApplyResult {
                            result: program.result_delta(a)?,
                        });
                    }
                    effects.push(VmEffect::ClearPortraits {
                        left: true,
                        right: true,
                        hold_frames: 0,
                    });
                    if self.relationship_nodes.is_empty() {
                        self.finish(&mut effects);
                        break;
                    }
                    self.program_counter = self.relationship_nodes.remove(0);
                }
                14 => {
                    self.program_counter = if b == 0 || a == b {
                        a
                    } else {
                        let width = b
                            .checked_sub(a)
                            .and_then(|n| n.checked_add(1))
                            .filter(|n| *n > 0)
                            .ok_or("Invalid original random-node range")?;
                        (next_random() % width as u32) as i32 + a
                    };
                }
                15..=19 | 22..=28 => {
                    let function_address = match opcode {
                        15 => Some(0x00433680),
                        16 => Some(0x0042c970),
                        17 => Some(0x0043b540),
                        18 => Some(0x0042a550),
                        19 => Some(0x00419590),
                        24 => Some(0x00438480),
                        25 => Some(0x00436b80),
                        27 => Some(0x0043d130),
                        _ => None,
                    };
                    let call = NativeCall {
                        node_id: self.program_counter,
                        opcode,
                        args: [a, b, c],
                        original_next: next,
                        function_address,
                    };
                    let continuation = match opcode {
                        24 | 28 => NativeContinuation::HostChosen,
                        26 => NativeContinuation::End,
                        _ => NativeContinuation::Next { node: next },
                    };
                    effects.push(VmEffect::NativeCall { call: call.clone() });
                    self.pending = Some(VmPending::Native { call, continuation });
                    break;
                }
                // The native default branch reloads the same node without
                // changing its ID. Report this original infinite loop instead
                // of hanging the browser or guessing a corrected next node.
                _ => {
                    return Err(format!(
                        "原版事件节点 {} 的操作码 {opcode} 会反复读取自身，无法继续。进度已保留。",
                        self.program_counter
                    ));
                }
            }
        }
        if self.pending.is_none() && !self.finished {
            return Err("Original event exceeded the 1024-instruction resume limit".into());
        }
        Ok(VmBatch {
            effects,
            pending: self.pending.clone(),
            finished: self.finished,
        })
    }
}

#[cfg(all(test, framework_regression))]
crate::regression!("legacy_vm");
