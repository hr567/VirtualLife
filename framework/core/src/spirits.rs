//! Map spirits: placement (0x0041e130/0x0041e280), attachment duration
//! (0x00420200), and timed slot effects (0x0041f5c0).
use crate::{character::LegacyPlayer, engine::Coordinate, rng::ReplayRng};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Spirits {
    pub positions: [Coordinate; 5],
    pub active: Option<usize>,
    pub expires_turn: i32,
}

impl Default for Spirits {
    fn default() -> Self {
        Self {
            positions: std::array::from_fn(|_| Coordinate {
                row: -1,
                column: -1,
            }),
            active: None,
            expires_turn: 0,
        }
    }
}

impl Spirits {
    pub const DURATIONS: [i32; 5] = [8, 15, 10, 6, 6];

    pub fn initialize(
        pool: &[Coordinate],
        player: &Coordinate,
        rng: &mut ReplayRng,
    ) -> Result<Self, String> {
        let mut spirits = Self::default();
        if pool
            .iter()
            .filter(|point| *point != player)
            .map(|point| (point.row, point.column))
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            < 5
        {
            return Err("Original spirit pool has fewer than five available positions".into());
        }
        for index in 0..5 {
            spirits.reposition(index, pool, player, rng)?;
        }
        Ok(spirits)
    }

    pub fn reposition(
        &mut self,
        index: usize,
        pool: &[Coordinate],
        player: &Coordinate,
        rng: &mut ReplayRng,
    ) -> Result<(), String> {
        if index >= 5
            || !pool.iter().any(|point| {
                point != player
                    && self
                        .positions
                        .iter()
                        .enumerate()
                        .all(|(other, position)| other == index || position != point)
            })
        {
            return Err("Original spirit position pool has no unoccupied tile".into());
        }
        loop {
            let point = &pool[rng.next_rand() as usize % pool.len()];
            if point != player
                && self
                    .positions
                    .iter()
                    .enumerate()
                    .all(|(other, position)| other == index || position != point)
            {
                self.positions[index] = point.clone();
                return Ok(());
            }
        }
    }

    pub fn change_map(
        &mut self,
        pool: &[Coordinate],
        player: &Coordinate,
        rng: &mut ReplayRng,
    ) -> Result<(), String> {
        for index in 0..5 {
            if self.active != Some(index) {
                self.reposition(index, pool, player, rng)?;
            }
        }
        Ok(())
    }

    pub fn encounter(&self, player: &Coordinate) -> Option<usize> {
        self.positions
            .iter()
            .enumerate()
            .find(|(index, position)| self.active != Some(*index) && *position == player)
            .map(|(index, _)| index)
    }

    pub fn attach(
        &mut self,
        index: usize,
        total_turn: i16,
        pool: &[Coordinate],
        player: &Coordinate,
        rng: &mut ReplayRng,
    ) -> Result<(), String> {
        if index >= 5 {
            return Err("Original spirit identifier is out of range".into());
        }
        if let Some(previous) = self.active {
            self.reposition(previous, pool, player, rng)?;
        }
        self.active = Some(index);
        self.expires_turn = i32::from(total_turn) + Self::DURATIONS[index];
        Ok(())
    }

    pub fn expire(
        &mut self,
        total_turn: i16,
        pool: &[Coordinate],
        player: &Coordinate,
        rng: &mut ReplayRng,
    ) -> Result<Option<usize>, String> {
        if let Some(index) = self.active
            && self.expires_turn <= i32::from(total_turn)
        {
            self.reposition(index, pool, player, rng)?;
            self.active = None;
            return Ok(Some(index));
        }
        Ok(None)
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SpiritLotteryPhase {
    Spinning,
    Stopping,
    Result,
    Finished,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SpiritDigit {
    pub value: i32,
    pub interval: u32,
    pub last_tick: u32,
    pub initial_frame: bool,
    pub frame_count: i32,
}
impl SpiritDigit {
    fn new(value: i32, interval: u32, frame_count: i32) -> Self {
        Self {
            value,
            interval,
            last_tick: 0,
            initial_frame: true,
            frame_count,
        }
    }
    /// FUN_0045a990 updates at most once per original frame, with a strict >.
    pub fn tick(&mut self, now: u32) {
        if now.wrapping_sub(self.last_tick) > self.interval {
            self.last_tick = now;
            if self.initial_frame {
                self.initial_frame = false;
            } else {
                self.value = (self.value + 1) % self.frame_count;
            }
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SpiritLottery {
    pub spirit: usize,
    pub positive_money: bool,
    pub phase: SpiritLotteryPhase,
    pub clock_ms: u32,
    pub result_at: u32,
    pub digits: [SpiritDigit; 4],
    pub attribute: SpiritDigit,
    pub stopping_digit: i8,
    pub changes: i16,
    pub delay: i32,
    pub leading_range: [i32; 2],
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    stop_requested: bool,
}
impl SpiritLottery {
    pub fn new(spirit: usize, positive_money: bool, rng: &mut ReplayRng) -> Result<Self, String> {
        if !(2..=4).contains(&spirit) {
            return Err("This original spirit has no slot effect".into());
        }
        Ok(Self {
            spirit,
            positive_money,
            phase: SpiritLotteryPhase::Spinning,
            clock_ms: 0,
            result_at: 0,
            digits: std::array::from_fn(|_| {
                SpiritDigit::new((rng.next_rand() % 10) as i32, 40, 10)
            }),
            attribute: SpiritDigit::new(0, 100, 4),
            stopping_digit: 3,
            changes: 0,
            delay: 0,
            leading_range: [0, 0],
            stop_requested: false,
        })
    }
    pub fn request_stop(&mut self) -> Result<(), String> {
        if self.phase != SpiritLotteryPhase::Spinning {
            return Err("Spirit slots have already stopped".into());
        }
        self.stop_requested = true;
        Ok(())
    }
    pub fn tick(&mut self, elapsed_ms: u32, rng: &mut ReplayRng) -> Result<(), String> {
        if self.phase == SpiritLotteryPhase::Finished {
            return Err("Spirit slots have finished".into());
        }
        self.clock_ms = self.clock_ms.wrapping_add(elapsed_ms);
        if self.phase == SpiritLotteryPhase::Result {
            if self.clock_ms.wrapping_sub(self.result_at) >= 1000 {
                self.phase = SpiritLotteryPhase::Finished;
            }
            return Ok(());
        }
        let first = if self.spirit == 2 { 0 } else { 1 };
        if self.phase == SpiritLotteryPhase::Spinning {
            if self.spirit != 2 {
                self.attribute.tick(self.clock_ms);
            }
            for digit in &mut self.digits[first..] {
                digit.tick(self.clock_ms);
            }
            // 0041FAA6 submits the final spinning digits before the stop
            // is accepted. Their current positions seed the slowdown.
            if std::mem::take(&mut self.stop_requested) {
                self.leading_range = match rng.next_rand() % 1000 {
                    0..=499 => [1, 2],
                    500..=799 => [3, 4],
                    800..=899 => [5, 5],
                    900..=949 => [6, 9],
                    _ => [0, 0],
                };
                self.phase = SpiritLotteryPhase::Stopping;
            }
        } else {
            for index in first..=self.stopping_digit as usize {
                let digit = &mut self.digits[index];
                let previous = digit.value;
                digit.tick(self.clock_ms);
                if index == self.stopping_digit as usize && digit.value != previous {
                    self.changes = self.changes.wrapping_add(1);
                    self.delay += i32::from(self.changes) * if self.spirit == 2 { 10 } else { 5 };
                    digit.interval = self.delay as u32;
                }
            }
            let complete = if self.spirit != 2 && self.stopping_digit == 1 {
                (self.leading_range[0]..=self.leading_range[1]).contains(&self.digits[1].value)
            } else if self.changes > 3 {
                self.changes = 0;
                self.delay = 0;
                self.stopping_digit -= 1;
                self.stopping_digit < first as i8
            } else {
                false
            };
            if complete {
                self.phase = SpiritLotteryPhase::Result;
                self.result_at = self.clock_ms;
            }
        }
        Ok(())
    }
    pub fn amount(&self) -> i32 {
        if self.spirit == 2 {
            self.digits
                .iter()
                .fold(0, |value, digit| value * 10 + digit.value)
        } else {
            self.digits[1..]
                .iter()
                .fold(0, |value, digit| value * 10 + digit.value)
        }
    }
    pub fn apply(&self, player: &mut LegacyPlayer) -> Result<(), String> {
        if self.phase != SpiritLotteryPhase::Finished {
            return Err("Spirit slot result has not completed".into());
        }
        if self.spirit == 2 {
            let amount = self.amount() * if self.positive_money { 1 } else { -1 };
            player.set_i32(
                0x4b648a,
                player
                    .i32(0x4b648a)?
                    .wrapping_add(amount)
                    .clamp(0, 99_999_999),
            )?;
        } else {
            let address = *[0x4b6492, 0x4b6490, 0x4b6494, 0x4b648e]
                .get(self.attribute.value as usize)
                .ok_or("Invalid original spirit attribute")?;
            let current = player.i16(address)?;
            let amount = self.amount() as i16;
            let result = if self.spirit == 3 {
                current.wrapping_add(amount).min(9999)
            } else {
                current.wrapping_sub(amount).max(0)
            };
            player.set_i16(address, result)?;
        }
        Ok(())
    }
}

#[cfg(all(test, framework_regression))]
crate::regression!("spirits");
