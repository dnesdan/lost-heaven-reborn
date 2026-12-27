//! Owned C_program::DecodeParams branches for remaining MISE01 commands
//! that are not yet covered by other families. This module reconstructs
//! source decoding only, not command execution, native allocation failure, or
//! original-runtime equivalence.
//!
//! AUTOSAVEGAME, AUTOSAVEGAMEFULL and ZATMYSE follow DecodeParams at
//! Marvisak/mafia-re fe7e74643f5415c358aa312dd4e7d9da5f60ddcc,
//! game/mission/C_program.cpp (DecodeParams): two owned words, with an
//! optional second argument defaulting to 500 after the first conversion.
//! HUMAN_SETFIRETARGET defaults its second word to -1. EMITPARTICLE owns
//! three words and publishes the third-word default (-1) after conversion
//! of the second word, before any explicit third-word conversion.
//! WINGMAN_SETINDICATOR admits exactly three words. DETECTOR_WAITFORUSE
//! always owns a pair, with zeroes for omitted arguments. GARAGE_ADDCARIDX
//! stores the index followed by the optional color and level. CREATEWEAPONFROMFRAME
//! stores a frame, item id and two optional ammunition words. HUMAN_LINKTOHAND
//! uses two keyword flags, HUMAN_UNLINKFROMHAND three optional integers. Other selectors
//! retain the legacy 1-3-integer fallback. That fallback
//! is not evidence of their original parameter layouts or execution.

#![forbid(unsafe_code)]

use crate::program_parameters::ascii_integer_prefix;
use crate::program_parser::{c_length, extrude_params, ProgramParserError};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct RemainingParameter {
    pub values: Vec<Option<i32>>,
}

impl RemainingParameter {
    pub fn values(&self) -> &[Option<i32>] {
        &self.values
    }
}

pub trait RemainingParameterBackend {
    type Error;
    fn allocate_remaining(
        &mut self,
        count: usize,
    ) -> Result<Option<Box<RemainingParameter>>, Self::Error>;
    fn convert_remaining(
        &mut self,
        index: usize,
        token: &[u8],
        published: &RemainingParameter,
    ) -> Result<i32, Self::Error>;
}

#[derive(Default)]
pub struct AsciiRemainingParameterBackend;
impl RemainingParameterBackend for AsciiRemainingParameterBackend {
    type Error = ProgramParserError;
    fn allocate_remaining(
        &mut self,
        count: usize,
    ) -> Result<Option<Box<RemainingParameter>>, Self::Error> {
        Ok(Some(Box::new(RemainingParameter {
            values: vec![None; count],
        })))
    }
    fn convert_remaining(
        &mut self,
        _: usize,
        token: &[u8],
        _: &RemainingParameter,
    ) -> Result<i32, Self::Error> {
        ascii_integer_prefix(token)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum RemainingDecodeError<E> {
    AlreadyEntered,
    Parser(ProgramParserError),
    UnsupportedOpcode(u32),
    Allocation(E),
    NullAllocation,
    Conversion { index: usize, error: E },
}

#[derive(Debug, Default)]
pub struct RemainingParameterSlot {
    entered: bool,
    parameter: Option<Box<RemainingParameter>>,
}

impl RemainingParameterSlot {
    pub fn parameter(&self) -> Option<&RemainingParameter> {
        self.parameter.as_deref()
    }

    pub fn decode<B: RemainingParameterBackend>(
        &mut self,
        opcode: u32,
        source: &mut [u8],
        backend: &mut B,
    ) -> Result<bool, RemainingDecodeError<B::Error>> {
        if self.entered {
            return Err(RemainingDecodeError::AlreadyEntered);
        }
        self.entered = true;
        let params = extrude_params(source).map_err(RemainingDecodeError::Parser)?;
        if !supports_remaining_opcode(opcode) {
            return Err(RemainingDecodeError::UnsupportedOpcode(opcode));
        }
        let second_default = optional_second_default(opcode);
        let third_default = optional_third_default(opcode);
        let words = if opcode == 32 {
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:815-834.
            if params.count > 2 {
                return Ok(false);
            }
            2
        } else if matches!(opcode, 86..=88) {
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:1528-1580.
            let size = if opcode == 87 { 5 } else { 4 };
            if !(2..=size).contains(&params.count) {
                return Ok(false);
            }
            size
        } else if opcode == 90 {
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:1178-1190.
            if !(1..=3).contains(&params.count) {
                return Ok(false);
            }
            3
        } else if second_default.is_some() {
            if params.count != 1 && params.count != 2 {
                return Ok(false);
            }
            2
        } else if third_default.is_some() {
            if params.count != 2 && params.count != 3 {
                return Ok(false);
            }
            3
        } else if let Some(exact) = exact_word_count(opcode) {
            if params.count != exact {
                return Ok(false);
            }
            exact
        } else {
            // Legacy admission for selectors whose layouts are still unaudited.
            if params.count < 1 || params.count > 3 {
                return Ok(false);
            }
            params.count
        };
        self.parameter = backend
            .allocate_remaining(words)
            .map_err(RemainingDecodeError::Allocation)?;
        let p = self
            .parameter
            .as_mut()
            .ok_or(RemainingDecodeError::NullAllocation)?;
        for i in 0..params.count {
            let s = params.offsets[i].unwrap();
            let l = c_length(&source[s..]).map_err(RemainingDecodeError::Parser)?;
            let token = &source[s..s + l];
            let v = match (opcode, i) {
                (86, 2) => i32::from(token.eq_ignore_ascii_case(b"LEFT")),
                (86, 3) => i32::from(token.eq_ignore_ascii_case(b"DONT_MOVE")),
                _ => backend
                    .convert_remaining(i, token, p)
                    .map_err(|e| RemainingDecodeError::Conversion { index: i, error: e })?,
            };
            p.values[i] = Some(v);
            if opcode == 90 && i == 0 {
                // Both defaults are visible before either optional atoi.
                p.values[1..3].fill(Some(0));
            }
            if i == 1 {
                if matches!(opcode, 86..=88) {
                    // All defaults precede the first optional conversion.
                    p.values[2..words].fill(Some(0));
                }
                // EMITPARTICLE publishes -1 before an explicit conversion.
                // POLICEMANAGER_FORCEARREST writes zero only for an omitted
                // alert (mafia-re 2a0d9f5 game/mission/C_program.cpp:1293-1306).
                if let Some(default) = third_default.filter(|_| opcode != 139 || params.count == 2)
                {
                    p.values[2] = Some(default);
                }
            }
        }
        // Do not publish the default before conversion of the first word, or
        // before an explicit second-word conversion that can fail or unwind.
        if opcode == 32 {
            p.values[params.count..].fill(Some(0));
        } else if params.count == 1 {
            if let Some(default) = second_default {
                p.values[1] = Some(default);
            }
        }
        Ok(true)
    }
}

fn optional_second_default(opcode: u32) -> Option<i32> {
    match opcode {
        129 | 130 | 234 => Some(500),
        142 => Some(-1),
        _ => None,
    }
}

/// Selectors whose DecodeParams arm admits exactly this many words:
/// HUMAN_CANADDWEAPON, HUMAN_ISWEAPON, HUMAN_FORCE_SETTOCAR,
/// WINGMAN_SETINDICATOR, GETANGLEACTORTOACTOR, GET_REMOTE_FLOAT, CAR_DISABLE_UO
/// (mafia-re 2a0d9f5 game/mission/C_program.cpp:1307-1325).
fn exact_word_count(opcode: u32) -> Option<usize> {
    match opcode {
        60 | 62 | 106 | 122 | 212 | 227 | 387 => Some(3),
        _ => None,
    }
}

fn optional_third_default(opcode: u32) -> Option<i32> {
    match opcode {
        113 => Some(-1),
        139 => Some(0),
        _ => None,
    }
}

pub const REMAINING_OPCODE_IDS: [u32; 64] = [
    5, 29, 32, 53, 54, 60, 62, 82, 83, 86, 87, 88, 90, 106, 113, 116, 122, 126, 128, 129, 130, 139,
    141, 142, 148, 171, 199, 208, 212, 219, 222, 227, 228, 229, 230, 231, 232, 234, 237, 263, 273,
    274, 275, 282, 283, 284, 289, 291, 297, 298, 305, 320, 322, 323, 338, 342, 345, 349, 356, 373,
    385, 387, 390, 395,
];

pub fn supports_remaining_opcode(opcode: u32) -> bool {
    REMAINING_OPCODE_IDS.binary_search(&opcode).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_remaining_accepts_one_to_three_ints() {
        for opcode in REMAINING_OPCODE_IDS {
            if matches!(opcode, 32 | 86..=88)
                || optional_second_default(opcode).is_some()
                || optional_third_default(opcode).is_some()
                || exact_word_count(opcode).is_some()
            {
                continue;
            }
            let mut buf = b"1,2,3\0".to_vec();
            let mut slot = RemainingParameterSlot::default();
            assert_eq!(
                slot.decode(opcode, &mut buf, &mut AsciiRemainingParameterBackend),
                Ok(true)
            );
            assert_eq!(
                slot.parameter().unwrap().values(),
                &[Some(1), Some(2), Some(3)]
            );
        }
        for opcode in [0, 1, 14, 20, 26, 27, 37, 52, 57, 70, 71, 73, 78, 132, 999] {
            assert!(!supports_remaining_opcode(opcode));
        }
        // Opcode 27 left Remaining for its own DetectorSignal family: the
        // Remaining slot now refuses it instead of admitting an empty word.
        let mut buf = b"\0".to_vec();
        let mut slot = RemainingParameterSlot::default();
        assert_eq!(
            slot.decode(27, &mut buf, &mut AsciiRemainingParameterBackend),
            Err(RemainingDecodeError::UnsupportedOpcode(27))
        );
        // Opcode 57 left Remaining for its own GetActorsDist family (3-or-4
        // words with defaulted fourth): Remaining now refuses it.
        let mut buf = b"\0".to_vec();
        let mut slot = RemainingParameterSlot::default();
        assert_eq!(
            slot.decode(57, &mut buf, &mut AsciiRemainingParameterBackend),
            Err(RemainingDecodeError::UnsupportedOpcode(57))
        );
    }
}

#[cfg(test)]
#[path = "program_optional_pair_tests.rs"]
mod optional_pair_tests;
