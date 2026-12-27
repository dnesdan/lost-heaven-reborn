//! C_program box instructions and their live session boundary.
//! mafia-re 2a0d9f5 game/mission/C_program.cpp:5498-5539.
#![forbid(unsafe_code)]

use super::{InstructionParameter, Process, ResetState, RuntimeBackend, RuntimeError};

/// IDs select groups, including negative values. Only the second operand
/// of a count instruction addresses a VM register.
#[derive(Debug)]
pub enum ScriptBoxCommand<'a> {
    Add { id: i32, name: &'a [u8] },
    AddDestination { id: i32, name: &'a [u8] },
    Recompile,
    CountBoxes { id: i32, output: &'a mut f32 },
    CountDestinations { id: i32, output: &'a mut f32 },
    Move { id: i32 },
}

impl<B: RuntimeBackend> Process<'_, B> {
    pub(super) fn dispatch_boxes(
        &mut self,
        state: &ResetState,
        opcode: u32,
    ) -> Result<(), RuntimeError> {
        use ScriptBoxCommand::*;
        let command = match opcode {
            153 | 155 => {
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|i| i.parameter.as_ref())
                    .and_then(InstructionParameter::name_parameter)
                    .ok_or(RuntimeError::Domain("box name parameter unavailable"))?;
                let id = param
                    .register()
                    .ok_or(RuntimeError::Domain("box ID unavailable"))?;
                let name = param
                    .name()
                    .ok_or(RuntimeError::Domain("box frame name unavailable"))?;
                if opcode == 153 {
                    Add { id, name }
                } else {
                    AddDestination { id, name }
                }
            }
            154 => Recompile,
            157 | 158 => {
                let [id, reg] = self.pair_ints(state)?;
                if !(0..*self.float_count as i32).contains(&reg) {
                    return Ok(());
                }
                let output = self
                    .floats
                    .as_deref_mut()
                    .and_then(|bank| bank.get_mut(reg as usize))
                    .ok_or(RuntimeError::Domain("box count float storage unavailable"))?;
                if opcode == 157 {
                    CountBoxes { id, output }
                } else {
                    CountDestinations { id, output }
                }
            }
            159 => Move {
                id: self.value_at(state)?,
            },
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        };
        self.backend.script_box_command(command)
    }
}
