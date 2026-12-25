use serde::{Deserialize, Serialize};

/// Original MSVC runtime random stream, recovered from N2Game.exe at 0x0045dec1.
/// The exact 32-bit wrap and 15-bit result preserve the original modulo behavior.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReplayRng {
    pub state: u32,
    pub draws: u64,
}

impl ReplayRng {
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed as u32,
            draws: 0,
        }
    }
    pub fn next_rand(&mut self) -> u32 {
        self.state = self.state.wrapping_mul(0x343fd).wrapping_add(0x269ec3);
        self.draws += 1;
        (self.state >> 16) & 0x7fff
    }
    /// Original inclusive helper at 0x0040b9b0. Equal endpoints consume no draw.
    pub fn inclusive(&mut self, low: i32, high: i32) -> Result<i32, String> {
        if low == high {
            return Ok(low);
        }
        let width = high
            .checked_sub(low)
            .and_then(|difference| difference.checked_add(1))
            .filter(|width| *width > 0)
            .ok_or("Invalid legacy random range")?;
        Ok(self.next_rand() as i32 % width + low)
    }
}
