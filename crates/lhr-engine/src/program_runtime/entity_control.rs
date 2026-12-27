//! Immediate C_entity commands that do not install an action-manager job.
#![forbid(unsafe_code)]

use super::{
    ascii_integer_prefix, Advance, InstructionParameter, Process, ResetState, RuntimeBackend,
    RuntimeError, ScriptControl,
};

impl<B: RuntimeBackend> Process<'_, B> {
    /// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8697-8703,11137-11147,
    /// 11220-11229,11717-11720. The incomplete Process map was checked
    /// against Game.exe SHA-256
    /// 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27,
    /// REA ev_de8ea02106, RVAs 0x1232d0, 0x1232e0, 0x122117-0x122141,
    /// 0x122383-0x122412 and the NextCommand/time tail at 0x120007.
    pub(super) fn dispatch_entity_control(
        &mut self,
        state: &ResetState,
        opcode: u32,
    ) -> Result<Advance, RuntimeError> {
        match opcode {
            0x1024 => {
                let word = self.instructions.active()[state.program_counter as usize]
                    .parameter
                    .as_ref()
                    .and_then(InstructionParameter::entity_parameter)
                    .and_then(|params| params.word(0))
                    .ok_or(RuntimeError::Domain("missing USE_DETECTOR register"))?;
                let register = ascii_integer_prefix(word)
                    .map_err(|_| RuntimeError::Domain("invalid USE_DETECTOR register"))?
                    as u32;
                // The unsigned guard precedes the bank read. A null slot is a
                // normal skip, unlike unavailable or never-initialized storage.
                if register < *self.actor_count {
                    let slot = self
                        .actors
                        .as_deref()
                        .and_then(|bank| bank.get(register as usize))
                        .ok_or(RuntimeError::Domain("missing USE_DETECTOR actor bank"))?;
                    if let Some(&detector) = slot
                        .reference()
                        .map_err(|_| RuntimeError::Domain("uninitialized USE_DETECTOR register"))?
                    {
                        self.backend
                            .script_control(ScriptControl::UseDetector { detector })?;
                    }
                }
            }
            0x1028 => {
                let actor = self
                    .owner
                    .ok_or(RuntimeError::Domain("BRAINWASH without entity owner"))?;
                self.backend
                    .script_control(ScriptControl::Brainwash { actor })?;
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        }
        Ok(Advance::EntityNext)
    }
}
