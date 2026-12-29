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
        } else if opcode == 385 {
            // CMD_GROUP_DISBAND (mafia-re game/mission/C_program.cpp:964-974):
            // requires exactly 1 integer register and allocates 3 words
            // [reg, 0, 0] (step counter + cached car pointer).
            if params.count != 1 {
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
            let source_index = if opcode == 222 && i == 2 { 1 } else { i };
            let s = params.offsets[source_index].unwrap();
            let l = c_length(&source[s..]).map_err(RemainingDecodeError::Parser)?;
            let token = &source[s..s + l];
            let v = match (opcode, i) {
                (86, 2) => i32::from(token.eq_ignore_ascii_case(b"LEFT")),
                (86, 3) => i32::from(token.eq_ignore_ascii_case(b"DONT_MOVE")),
                (116, 2) => find_near_actor_type(token),
                (297 | 298, 1) => ctrl_read_type(token),
                _ => backend
                    .convert_remaining(i, token, p)
                    .map_err(|e| RemainingDecodeError::Conversion { index: i, error: e })?,
            };
            p.values[i] = Some(v);
            if matches!(opcode, 90 | 385) && i == 0 {
                // Both defaults are visible before either optional atoi (90)
                // or as the initial state/car words of GROUP_DISBAND (385).
                p.values[1..3].fill(Some(0));
            }
            if i == 1 {
                if matches!(opcode, 86..=88) {
                    // All defaults precede the first optional conversion.
                    p.values[2..words].fill(Some(0));
                }
                // EMITPARTICLE publishes -1 before an explicit conversion.
                // POLICEMANAGER_FORCEARREST (139) and HUMAN_HAVEBOX (222) write
                // their defaults only for an omitted third argument
                // (mafia-re 2a0d9f5 game/mission/C_program.cpp:1040-1052,1293-1306).
                if let Some(default) =
                    third_default.filter(|_| !matches!(opcode, 139 | 222) || params.count == 2)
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
/// - 2 words: CTRL_READ (297), CTRL_READEX (298) (`C_program.cpp:1232-1250`).
/// - 3 words: HUMAN_CANADDWEAPON (60), HUMAN_ISWEAPON (62),
///   HUMAN_FORCE_SETTOCAR (106), FINDNEARACTOR (116), WINGMAN_SETINDICATOR (122),
///   GETANGLEACTORTOACTOR (212), ACTOR_DUPLICATE (219), GET_REMOTE_FLOAT (227),
///   GET_REMOTE_FRAME (228), GET_REMOTE_ACTOR (229), SET_REMOTE_FLOAT (230),
///   SET_REMOTE_FRAME (231), SET_REMOTE_ACTOR (232), ISPOINTINAREA (323),
///   HUMAN_ENTERTOTRUCK (338), PHOBJ_IMPULS (349), CAR_DISABLE_UO (387),
///   POCZKURVENYCHBEDENCAR (390)
///   (mafia-re 2a0d9f5 game/mission/C_program.cpp:1251-1270,1307-1325).
fn exact_word_count(opcode: u32) -> Option<usize> {
    match opcode {
        297 | 298 => Some(2),
        60 | 62 | 106 | 116 | 122 | 212 | 219 | 227 | 228 | 229 | 230 | 231 | 232 | 323 | 338
        | 349 | 387 | 390 => Some(3),
        _ => None,
    }
}

/// Exact `_ctrls_type_` table for `CMD_CTRL_READ` (297) and `CMD_CTRL_READEX` (298)
/// (mafia-re `game/mission/C_program.cpp:643-693,1232-1250`,
/// `game/ui/g_loadsave.h:14-50`). The trailing three zero-initialized slots in
/// `_ctrls_type_[50]` match `""` with `0`; unknown non-empty names decode to `-1`.
pub const CTRL_READ_TYPES: [(&[u8], i32); 47] = [
    (b"UP", 0x00),
    (b"UP1", 0x01),
    (b"DOWN", 0x02),
    (b"DOWN1", 0x03),
    (b"LEFT", 0x04),
    (b"LEFT1", 0x05),
    (b"RIGHT", 0x06),
    (b"RIGHT1", 0x07),
    (b"RUN", 0x08),
    (b"RUN1", 0x09),
    (b"ACTION", 0x0a),
    (b"ACTION1", 0x0b),
    (b"FIRE", 0x0c),
    (b"FIRE1", 0x0d),
    (b"CROUCH", 0x0e),
    (b"CROUCH1", 0x0f),
    (b"JUMP", 0x10),
    (b"JUMP1", 0x11),
    (b"DRVUP", 0x00),
    (b"DRVUP1", 0x01),
    (b"DRVDOWN", 0x02),
    (b"DRVDOWN1", 0x03),
    (b"DRVLEFT", 0x04),
    (b"DRVLEFT1", 0x05),
    (b"DRVRIGHT", 0x06),
    (b"DRVRIGHT1", 0x07),
    (b"HANDBRAKE", 0x29),
    (b"HANDBRAKE1", 0x2a),
    (b"MOTORSWITCH", 0x39),
    (b"GEARUP", 0x2d),
    (b"GEARUP1", 0x2e),
    (b"GEARDOWN", 0x2f),
    (b"GEARDOWN1", 0x30),
    (b"HORN", 0x31),
    (b"HORN1", 0x32),
    (b"CLUTCH", 0x37),
    (b"CLUTCH1", 0x38),
    (b"INVENTORY", 0x18),
    (b"HOLSTER", 0x19),
    (b"WEAPONDROP", 0x1a),
    (b"RUNSWITCH", 0x1b),
    (b"RELOAD", 0x1c),
    (b"SNIPERMODE", 0x1d),
    (b"OBJECTIVES", 0x1e),
    (b"MAP", 0x1f),
    (b"SPEEDLIMIT", 0x2b),
    (b"SPEEDLIMIT1", 0x2c),
];

pub fn ctrl_read_type(token: &[u8]) -> i32 {
    if token.is_empty() {
        return 0;
    }
    for &(name, value) in &CTRL_READ_TYPES {
        if token.eq_ignore_ascii_case(name) {
            return value;
        }
    }
    -1
}

/// Exact `_actor_type_` table for `CMD_FINDNEARACTOR` (116)
/// (mafia-re `game/mission/C_program.cpp:620-639,1251-1270`,
/// `game/actors/C_actor.h:18-47`). Unknown names decode to `-1`.
pub const FINDNEARACTOR_ACTOR_TYPES: [(&[u8], i32); 16] = [
    (b"Player", 2),
    (b"Enemy", 0x1b),
    (b"Car", 4),
    (b"Detector", 5),
    (b"Door", 6),
    (b"Railway", 8),
    (b"Box", 9),
    (b"Bottle", 0xa),
    (b"Traffic_person", 0x12),
    (b"Traffic_car", 0xc),
    (b"Bridge", 0x14),
    (b"Dog", 0x15),
    (b"Airplane", 0x16),
    (b"Turnout", 0x18),
    (b"Pumper", 0x19),
    (b"Race camera", 0x1c),
];

pub fn find_near_actor_type(token: &[u8]) -> i32 {
    for &(name, value) in &FINDNEARACTOR_ACTOR_TYPES {
        if token.eq_ignore_ascii_case(name) {
            return value;
        }
    }
    -1
}

fn optional_third_default(opcode: u32) -> Option<i32> {
    match opcode {
        113 | 222 => Some(-1),
        139 => Some(0),
        _ => None,
    }
}

pub const REMAINING_OPCODE_IDS: [u32; 53] = [
    29, 32, 60, 62, 82, 83, 86, 87, 88, 90, 106, 113, 116, 122, 126, 129, 130, 139, 142, 208, 212,
    219, 222, 227, 228, 229, 230, 231, 232, 234, 237, 273, 274, 275, 282, 283, 284, 289, 291, 297,
    298, 305, 320, 322, 323, 338, 349, 356, 373, 385, 387, 390, 395,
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
            if matches!(opcode, 32 | 86..=88 | 385)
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
        // Opcodes 5, 53, 54, 128, 141, 148, 171, 199, 263, 342, 345 moved to
        // ExtendedParameter so they never hit the legacy integer fallback.
        for opcode in [5, 53, 54, 128, 141, 148, 171, 199, 263, 342, 345] {
            assert!(!supports_remaining_opcode(opcode), "opcode {opcode}");
        }
        assert!(REMAINING_OPCODE_IDS.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn m63a_phobj_impuls_uses_exact_three_word_layout() {
        let mut slot = RemainingParameterSlot::default();
        assert_eq!(
            slot.decode(
                349,
                &mut b"1, 3, 6\0".to_vec(),
                &mut AsciiRemainingParameterBackend
            ),
            Ok(true)
        );
        assert_eq!(
            slot.parameter().unwrap().values(),
            &[Some(1), Some(3), Some(6)]
        );
        for bad in [b"\0".as_slice(), b"1\0", b"1, 3\0", b"1, 3, 6, 9\0"] {
            let mut slot = RemainingParameterSlot::default();
            assert_eq!(
                slot.decode(349, &mut bad.to_vec(), &mut AsciiRemainingParameterBackend),
                Ok(false),
                "bad {bad:?}"
            );
        }
    }

    #[test]
    fn m62a_remaining_opcodes_use_exact_layouts() {
        // Exact 3-word integer opcodes: ACTOR_DUPLICATE (219),
        // GET_REMOTE_FRAME/ACTOR (228..=229), SET_REMOTE_FLOAT/FRAME/ACTOR (230..=232),
        // HUMAN_ENTERTOTRUCK (338), POCZKURVENYCHBEDENCAR (390).
        for opcode in [219, 228, 229, 230, 231, 232, 338, 390] {
            let mut slot = RemainingParameterSlot::default();
            assert_eq!(
                slot.decode(
                    opcode,
                    &mut b"1, 2, -3\0".to_vec(),
                    &mut AsciiRemainingParameterBackend
                ),
                Ok(true),
                "opcode {opcode}"
            );
            assert_eq!(
                slot.parameter().unwrap().values(),
                &[Some(1), Some(2), Some(-3)]
            );
            for bad in [b"\0".as_slice(), b"1\0", b"1, 2\0", b"1, 2, 3, 4\0"] {
                let mut slot = RemainingParameterSlot::default();
                assert_eq!(
                    slot.decode(
                        opcode,
                        &mut bad.to_vec(),
                        &mut AsciiRemainingParameterBackend
                    ),
                    Ok(false),
                    "opcode {opcode} bad {bad:?}"
                );
            }
        }

        // HUMAN_HAVEBOX (222): 2 args -> [p0, p1, -1]; 3 args -> [p0, p1, p1]
        // (faithful to mafia-re C_program.cpp:1040-1052).
        let mut slot = RemainingParameterSlot::default();
        assert_eq!(
            slot.decode(
                222,
                &mut b"0, 4\0".to_vec(),
                &mut AsciiRemainingParameterBackend
            ),
            Ok(true)
        );
        assert_eq!(
            slot.parameter().unwrap().values(),
            &[Some(0), Some(4), Some(-1)]
        );
        let mut slot = RemainingParameterSlot::default();
        assert_eq!(
            slot.decode(
                222,
                &mut b"0, 4, 7\0".to_vec(),
                &mut AsciiRemainingParameterBackend
            ),
            Ok(true)
        );
        assert_eq!(
            slot.parameter().unwrap().values(),
            &[Some(0), Some(4), Some(4)]
        );
        for bad in [b"\0".as_slice(), b"0\0", b"0, 1, 2, 3\0"] {
            let mut slot = RemainingParameterSlot::default();
            assert_eq!(
                slot.decode(222, &mut bad.to_vec(), &mut AsciiRemainingParameterBackend),
                Ok(false)
            );
        }

        // CTRL_READ (297) and CTRL_READEX (298): exact 2 words, second maps _ctrls_type_.
        for opcode in [297, 298] {
            for (name, expected) in [
                (b"UP".as_slice(), 0x00),
                (b"fire", 0x0c),
                (b"FIRE1", 0x0d),
                (b"DRVUP", 0x00),
                (b"handbrake", 0x29),
                (b"MOTORSWITCH", 0x39),
                (b"HORN1", 0x32),
                (b"SNIPERMODE", 0x1d),
                (b"SPEEDLIMIT1", 0x2c),
                (b"NotAControl", -1),
            ] {
                let mut buf = Vec::new();
                buf.extend_from_slice(b"3, ");
                buf.extend_from_slice(name);
                buf.push(0);
                let mut slot = RemainingParameterSlot::default();
                assert_eq!(
                    slot.decode(opcode, &mut buf, &mut AsciiRemainingParameterBackend),
                    Ok(true)
                );
                assert_eq!(
                    slot.parameter().unwrap().values(),
                    &[Some(3), Some(expected)]
                );
            }
            for bad in [b"\0".as_slice(), b"0\0", b"0, UP, extra\0"] {
                let mut slot = RemainingParameterSlot::default();
                assert_eq!(
                    slot.decode(
                        opcode,
                        &mut bad.to_vec(),
                        &mut AsciiRemainingParameterBackend
                    ),
                    Ok(false)
                );
            }
        }
    }

    #[test]
    fn findnearactor_ispointinarea_and_group_disband_use_exact_layouts() {
        // FINDNEARACTOR (116): exact 3 words; word 2 maps _actor_type_ case-insensitively.
        for (name, expected_type) in [
            (b"Car".as_slice(), 4),
            (b"ENEMY", 0x1b),
            (b"player", 2),
            (b"Race camera", 0x1c),
            (b"Traffic_person", 0x12),
            (b"UnknownType", -1),
        ] {
            let mut buf = Vec::new();
            buf.extend_from_slice(b"1, 2, ");
            buf.extend_from_slice(name);
            buf.push(0);
            let mut slot = RemainingParameterSlot::default();
            assert_eq!(
                slot.decode(116, &mut buf, &mut AsciiRemainingParameterBackend),
                Ok(true)
            );
            assert_eq!(
                slot.parameter().unwrap().values(),
                &[Some(1), Some(2), Some(expected_type)]
            );
        }
        for bad in [b"0\0".as_slice(), b"0, 1\0", b"0, 1, Car, extra\0"] {
            let mut slot = RemainingParameterSlot::default();
            assert_eq!(
                slot.decode(116, &mut bad.to_vec(), &mut AsciiRemainingParameterBackend),
                Ok(false)
            );
        }

        // ISPOINTINAREA (323): exact 3 integer words.
        let mut slot = RemainingParameterSlot::default();
        assert_eq!(
            slot.decode(
                323,
                &mut b"0, 2, 5\0".to_vec(),
                &mut AsciiRemainingParameterBackend
            ),
            Ok(true)
        );
        assert_eq!(
            slot.parameter().unwrap().values(),
            &[Some(0), Some(2), Some(5)]
        );
        for bad in [b"0\0".as_slice(), b"0, 1\0", b"0, 1, 2, 3\0"] {
            let mut slot = RemainingParameterSlot::default();
            assert_eq!(
                slot.decode(323, &mut bad.to_vec(), &mut AsciiRemainingParameterBackend),
                Ok(false)
            );
        }

        // GROUP_DISBAND (385): exact 1 integer word, allocating [reg, 0, 0].
        let mut slot = RemainingParameterSlot::default();
        assert_eq!(
            slot.decode(
                385,
                &mut b"4\0".to_vec(),
                &mut AsciiRemainingParameterBackend
            ),
            Ok(true)
        );
        assert_eq!(
            slot.parameter().unwrap().values(),
            &[Some(4), Some(0), Some(0)]
        );
        for bad in [b"\0".as_slice(), b"4, 1\0", b"4, 1, 2\0"] {
            let mut slot = RemainingParameterSlot::default();
            assert_eq!(
                slot.decode(385, &mut bad.to_vec(), &mut AsciiRemainingParameterBackend),
                Ok(false)
            );
        }
    }
}

#[cfg(test)]
#[path = "program_optional_pair_tests.rs"]
mod optional_pair_tests;
