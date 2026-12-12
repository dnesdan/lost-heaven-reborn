//! Owned C_program::DecodeParams branches for HUMAN_SETPROPERTY (102) and
//! HUMAN_GETPROPERTY (103).
//!
//! Reference: mafia-re c894500 game/mission/C_program.cpp DecodeParams
//! (:1593-1636) and the `_human_property_` name table (:570-590, GAME
//! 0x624150; the fifteen 16-byte names were read from the binary at file
//! offset 0x224150). Both commands take exactly three words. SETPROPERTY
//! reads the actor register, then a float operand (a literal or `flt[n]`),
//! then a property name; GETPROPERTY reads the actor register, the
//! destination float register and a property name. Names compare
//! case-insensitively and are searched from the last entry. An unknown name
//! or an undecodable operand rejects the instruction.
//! This module reconstructs source decoding only, not command execution.
#![forbid(unsafe_code)]

use super::flow_parameters::{decode_flow_operand, FlowOperand};
use crate::program_parameters::ascii_integer_prefix;
use crate::program_parser::{c_length, extrude_params, ProgramParserError};

/// The fifteen names HUMAN_SETPROPERTY and HUMAN_GETPROPERTY accept, by
/// property index (`HUMAN_PROPERTY_*`). The sixteenth bank float (morale) has
/// no script name. "Strenght" is the original spelling.
pub const HUMAN_PROPERTY_NAMES: [&[u8]; 15] = [
    b"Strenght",
    b"Energy",
    b"EnergyHandL",
    b"EnergyHandR",
    b"EnergyLegL",
    b"EnergyLegR",
    b"Reactions",
    b"Speed",
    b"Aggresivity",
    b"Intelligence",
    b"Shooting",
    b"Sight",
    b"Hearing",
    b"Driving",
    b"Mass",
];

/// Property index for a script name, searched from the last entry like the
/// original loop. None is the native rejection of an unknown name.
pub fn human_property_index(name: &[u8]) -> Option<usize> {
    HUMAN_PROPERTY_NAMES
        .iter()
        .rposition(|candidate| candidate.eq_ignore_ascii_case(name))
}

/// Decoded payload. Mirrors S_setproperty_params { reg, value_reg, property,
/// value } for SETPROPERTY, and the three-int array for GETPROPERTY.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HumanPropertyParameter {
    Set {
        actor: i32,
        value: FlowOperand,
        property: usize,
    },
    Get {
        actor: i32,
        float_register: i32,
        property: usize,
    },
}

pub trait HumanPropertyParameterBackend {
    type Error;
    /// Observes the instruction-owned allocation before any conversion.
    fn allocate_human_property(&mut self) -> Result<(), Self::Error>;
    /// Observes each word conversion, in original order.
    fn convert_human_property(&mut self, index: usize) -> Result<(), Self::Error>;
}

#[derive(Default)]
pub struct AsciiHumanPropertyParameterBackend;

impl HumanPropertyParameterBackend for AsciiHumanPropertyParameterBackend {
    type Error = ProgramParserError;
    fn allocate_human_property(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
    fn convert_human_property(&mut self, _index: usize) -> Result<(), Self::Error> {
        Ok(())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum HumanPropertyDecodeError<E> {
    AlreadyEntered,
    Parser(ProgramParserError),
    UnsupportedOpcode(u32),
    Backend(E),
}

/// One instruction-owned parameter. Entered is latched before tokenization.
/// A rejected instruction keeps no payload.
#[derive(Debug, Default)]
pub struct HumanPropertyParameterSlot {
    entered: bool,
    parameter: Option<HumanPropertyParameter>,
}

impl HumanPropertyParameterSlot {
    pub fn parameter(&self) -> Option<&HumanPropertyParameter> {
        self.parameter.as_ref()
    }

    pub fn decode<B: HumanPropertyParameterBackend>(
        &mut self,
        opcode: u32,
        source: &mut [u8],
        backend: &mut B,
    ) -> Result<bool, HumanPropertyDecodeError<B::Error>> {
        if self.entered {
            return Err(HumanPropertyDecodeError::AlreadyEntered);
        }
        self.entered = true;
        let parameters = extrude_params(source).map_err(HumanPropertyDecodeError::Parser)?;
        if !supports_human_property_opcode(opcode) {
            return Err(HumanPropertyDecodeError::UnsupportedOpcode(opcode));
        }
        if parameters.count != 3 {
            return Ok(false);
        }
        let word = |index: usize| parameters.offsets[index].expect("counted parameter token");
        backend
            .allocate_human_property()
            .map_err(HumanPropertyDecodeError::Backend)?;
        let token = |source: &[u8], start: usize| -> Result<Vec<u8>, ProgramParserError> {
            let length = c_length(&source[start..])?;
            Ok(source[start..start + length].to_vec())
        };
        backend
            .convert_human_property(0)
            .map_err(HumanPropertyDecodeError::Backend)?;
        let actor = ascii_integer_prefix(
            &token(source, word(0)).map_err(HumanPropertyDecodeError::Parser)?,
        )
        .map_err(HumanPropertyDecodeError::Parser)?;
        backend
            .convert_human_property(1)
            .map_err(HumanPropertyDecodeError::Backend)?;
        let second = word(1);
        let set_value = if opcode == 102 {
            let end =
                second + c_length(&source[second..]).map_err(HumanPropertyDecodeError::Parser)?;
            match decode_flow_operand(&mut source[second..=end])
                .map_err(HumanPropertyDecodeError::Parser)?
            {
                Some(operand) => Some(operand),
                None => return Ok(false),
            }
        } else {
            None
        };
        let float_register = if opcode == 103 {
            ascii_integer_prefix(&token(source, second).map_err(HumanPropertyDecodeError::Parser)?)
                .map_err(HumanPropertyDecodeError::Parser)?
        } else {
            0
        };
        backend
            .convert_human_property(2)
            .map_err(HumanPropertyDecodeError::Backend)?;
        let name = token(source, word(2)).map_err(HumanPropertyDecodeError::Parser)?;
        let Some(property) = human_property_index(&name) else {
            return Ok(false);
        };
        self.parameter = Some(match set_value {
            Some(value) => HumanPropertyParameter::Set {
                actor,
                value,
                property,
            },
            None => HumanPropertyParameter::Get {
                actor,
                float_register,
                property,
            },
        });
        Ok(true)
    }
}

pub fn supports_human_property_opcode(opcode: u32) -> bool {
    matches!(opcode, 102 | 103)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(opcode: u32, text: &str) -> Option<HumanPropertyParameter> {
        let mut source = text.as_bytes().to_vec();
        source.push(0);
        let mut slot = HumanPropertyParameterSlot::default();
        let admitted = slot
            .decode(opcode, &mut source, &mut AsciiHumanPropertyParameterBackend)
            .unwrap();
        assert_eq!(admitted, slot.parameter().is_some());
        slot.parameter().copied()
    }

    #[test]
    fn set_reads_register_operand_and_name() {
        assert_eq!(
            decode(102, "1,80,Energy"),
            Some(HumanPropertyParameter::Set {
                actor: 1,
                value: FlowOperand {
                    register: -1,
                    value: 80.0
                },
                property: 1
            })
        );
        assert_eq!(
            decode(102, "3, flt[7] , mass"),
            Some(HumanPropertyParameter::Set {
                actor: 3,
                value: FlowOperand {
                    register: 7,
                    value: 0.0
                },
                property: 14
            })
        );
        // A register operand without its bracket fails DecodeOperand.
        assert_eq!(decode(102, "1,flt[7,Energy"), None);
    }

    #[test]
    fn get_reads_three_words_and_name() {
        assert_eq!(
            decode(103, "7,0,Energy"),
            Some(HumanPropertyParameter::Get {
                actor: 7,
                float_register: 0,
                property: 1
            })
        );
        assert_eq!(
            decode(103, "0,2,STRENGHT"),
            Some(HumanPropertyParameter::Get {
                actor: 0,
                float_register: 2,
                property: 0
            })
        );
    }

    #[test]
    fn unknown_names_and_wrong_counts_reject() {
        assert_eq!(decode(103, "0,0,Strength"), None);
        assert_eq!(decode(103, "0,0,Morale"), None);
        assert_eq!(decode(102, "0,10"), None);
        assert_eq!(decode(103, "0,0,Energy,1"), None);
        let mut source = b"1\0".to_vec();
        let mut slot = HumanPropertyParameterSlot::default();
        assert_eq!(
            slot.decode(57, &mut source, &mut AsciiHumanPropertyParameterBackend),
            Err(HumanPropertyDecodeError::UnsupportedOpcode(57))
        );
    }
}
