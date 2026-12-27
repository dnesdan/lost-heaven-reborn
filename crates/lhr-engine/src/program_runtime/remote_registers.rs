//! Register reads resolve the actor and its current program at dispatch.
//! Both derived interpreters forward 227 to C_program::Process
//! (mafia-re 2a0d9f5 game/actors/C_detector.cpp:489-490,
//! game/ai/jp_ai_entity.cpp:11712). The entity fallback outside 0x1000..=0x103f
//! is checked against Game.exe REA ev_de8ea02106, RVAs 0x11fe0d..0x11fe25
//! and 0x12322c..0x123240.
#![forbid(unsafe_code)]

use super::{
    presentation, CProgram, InstructionParameter, Process, ProgramPhase, ProgramVtable, ResetState,
    RuntimeBackend, RuntimeError, RuntimeStage, SessionCommand,
};

/// A leased program is accessible only through its own executing Process.
/// A manually detached program is an error at the actor boundary.
pub enum ScriptRegisterSource<'a> {
    Unscripted,
    Leased(ProgramVtable),
    Stored(&'a CProgram),
}

// mafia-re 2a0d9f5 game/mission/C_program.cpp:2650-2656 (Game.exe RVA 0x6ca80).
// Out-of-range reads return +0. An absent in-range slot is a host failure.
fn read_float(index: i32, count: u32, bank: Option<&[f32]>) -> Result<f32, RuntimeError> {
    if !(0..count as i32).contains(&index) {
        return Ok(0.0);
    }
    bank.and_then(|values| values.get(index as usize).copied())
        .ok_or(RuntimeError::Domain(
            "GET_REMOTE_FLOAT source storage unavailable",
        ))
}

fn stored_float(
    program: &CProgram,
    index: i32,
    suspended: Option<SessionCommand>,
) -> Result<f32, RuntimeError> {
    // Construction and completed Done both leave a zero-length bank.
    // Host discard and interrupted execution do not establish that state.
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:87-99,352-393.
    if suspended.is_none() && program.fresh_init_admitted() {
        return Ok(0.0);
    }
    // GET_REMOTE_FLOAT reads the live bank even during a synchronous Hit
    // (mafia-re 2a0d9f5 game/mission/C_program.cpp:6393-6414). Require the
    // outstanding call to match before admitting an interrupted host VM.
    let runtime = program
        .runtime()
        .filter(|runtime| {
            program.phase() == ProgramPhase::Source
                && match suspended {
                    Some(call) => call.validate(program).is_ok(),
                    None => matches!(runtime.stage, RuntimeStage::Ready | RuntimeStage::Done),
                }
        })
        .ok_or(RuntimeError::Domain(
            "GET_REMOTE_FLOAT source runtime unavailable",
        ))?;
    read_float(
        index,
        runtime.fields.float_count,
        runtime.fields.floats.as_deref(),
    )
}

impl<B: RuntimeBackend> Process<'_, B> {
    /// mafia-re 2a0d9f5 game/mission/C_program.cpp:1307-1321,6393-6414
    /// (Game.exe RVAs 0x61c70 and 0x6d3b0). Neither activity nor the source
    /// program counter gates a read. Only a resolved script can overwrite dst.
    pub(super) fn get_remote_float(&mut self, state: &ResetState) -> Result<(), RuntimeError> {
        let parameter = self.instructions.active()[state.program_counter as usize]
            .parameter
            .as_ref()
            .and_then(InstructionParameter::remaining_parameter)
            .ok_or(RuntimeError::Domain(
                "GET_REMOTE_FLOAT parameters unavailable",
            ))?;
        let [Some(dst), Some(actor_reg), Some(src)] = parameter.values()[..] else {
            return Err(RuntimeError::Domain(
                "GET_REMOTE_FLOAT requires three registers",
            ));
        };
        if !(0..*self.float_count as i32).contains(&dst) {
            return Ok(());
        }
        let Some(actor) =
            presentation::reference(actor_reg, *self.actor_count, self.actors.as_deref())?
        else {
            return Ok(());
        };
        let suspended = self.backend.suspended_session_command(actor);
        let value = match self.backend.script_register_source(actor)? {
            ScriptRegisterSource::Unscripted => return Ok(()),
            ScriptRegisterSource::Stored(program) => stored_float(program, src, suspended)?,
            ScriptRegisterSource::Leased(kind) => {
                if *self.owner != Some(actor) || self.vtable != kind {
                    return Err(RuntimeError::Domain(
                        "GET_REMOTE_FLOAT foreign dispatch lease",
                    ));
                }
                read_float(src, *self.float_count, self.floats.as_deref())?
            }
        };
        let destination = self
            .floats
            .as_deref_mut()
            .and_then(|values| values.get_mut(dst as usize))
            .ok_or(RuntimeError::Domain(
                "GET_REMOTE_FLOAT destination storage unavailable",
            ))?;
        *destination = value;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::original_program::{AsciiRemainingParameterBackend, RemainingParameterSlot};

    #[test]
    fn decode_requires_three_signed_integer_words() {
        for args in ["", "0", "0,1", "0,1,2,3"] {
            let mut slot = RemainingParameterSlot::default();
            let mut input = format!("{args}\0").into_bytes();
            assert_eq!(
                slot.decode(227, &mut input, &mut AsciiRemainingParameterBackend),
                Ok(false)
            );
            assert!(slot.parameter().is_none());
        }
        let mut slot = RemainingParameterSlot::default();
        let mut input = *b"1,2,-3\0";
        assert_eq!(
            slot.decode(227, &mut input, &mut AsciiRemainingParameterBackend),
            Ok(true)
        );
        assert_eq!(
            slot.parameter().unwrap().values(),
            [Some(1), Some(2), Some(-3)]
        );
    }

    #[test]
    fn signed_bounds_precede_storage_and_in_range_values_keep_their_bits() {
        let values = [-0.0, f32::from_bits(0x7fc0_1234)];
        for (index, value) in values.iter().enumerate() {
            assert_eq!(
                read_float(index as i32, 2, Some(&values))
                    .unwrap()
                    .to_bits(),
                value.to_bits()
            );
        }
        assert_eq!(read_float(-1, 2, None).unwrap().to_bits(), 0);
        assert_eq!(read_float(1, 1, Some(&values)).unwrap().to_bits(), 0);
        assert!(read_float(1, 2, None).is_err());
        assert!(read_float(1, 2, Some(&values[..1])).is_err());
    }
}
