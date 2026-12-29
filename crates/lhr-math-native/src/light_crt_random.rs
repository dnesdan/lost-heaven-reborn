//! Descriptive owner for the original CRT rand stream used by light creation.
//! It is explicit state, not a fixed random result or system RNG substitution.
#![forbid(unsafe_code)]

/// Descriptive owner for the original CRT rand stream used by light creation.
/// It is explicit state, not a fixed random result or system RNG substitution.
#[derive(Debug)]
pub struct LightCrtRandom {
    state: u32,
}

impl Default for LightCrtRandom {
    fn default() -> Self {
        Self { state: 1 }
    }
}

impl LightCrtRandom {
    pub fn seed(&mut self, state: u32) {
        self.state = state;
    }

    pub fn state(&self) -> u32 {
        self.state
    }

    pub fn next_value(&mut self) -> u32 {
        self.state = self.state.wrapping_mul(214013).wrapping_add(2531011);
        (self.state >> 16) & 0x7fff
    }
}
