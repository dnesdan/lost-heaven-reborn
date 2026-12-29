//! Immediate C_entity commands that do not install an action-manager job.
#![forbid(unsafe_code)]

use super::{
    ascii_integer_prefix, parse_indexed, parse_strict_int, trim_ascii_whitespace, ActorReferenceId,
    Advance, InstructionParameter, Process, ResetState, RuntimeBackend, RuntimeEffect,
    RuntimeError, ScriptControl, SetpieceOpKind, SetpieceTarget,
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

    /// `CMD_ENTITY_GROUP_DEL` (`0x102c`, `jp_ai_entity.cpp:8902-8913, 11289-11309`)
    /// and `CMD_ENTITY_NAROHYSEVYSER` (`0x1038`, `jp_ai_entity.cpp:11620-11628`).
    pub(super) fn dispatch_entity_group_or_corner(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
        owner: Option<ActorReferenceId>,
        process: &crate::entity_actor::EntityProcessState,
    ) -> Result<Advance, RuntimeError> {
        match opcode {
            0x102c => {
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::entity_parameter)
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let group_reg = param
                    .word(0)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"flt").or_else(|| parse_strict_int(trimmed))
                    })
                    .unwrap_or(-1);
                let member_reg = param
                    .word(1)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"act").or_else(|| parse_strict_int(trimmed))
                    })
                    .unwrap_or(-1);
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, process)
                    .map_err(RuntimeError::Lookup)?;
                if (group_reg as u32) < *self.float_count && (member_reg as u32) < *self.actor_count
                {
                    if let Some(member) = self.actor_register(member_reg) {
                        let raw_group = self
                            .floats
                            .as_deref()
                            .and_then(|bank| bank.get(group_reg as usize).copied())
                            .unwrap_or(0.0);
                        let group_id = if raw_group.is_finite() && raw_group >= 0.0 {
                            raw_group as u32
                        } else {
                            0
                        };
                        self.effect(
                            state,
                            RuntimeEffect::SetpieceOp {
                                op: SetpieceOpKind::EntityGroupDel,
                                target: SetpieceTarget::Actor(member),
                                arg0: group_id as i32,
                                arg1: 0,
                                arg2_bits: group_id,
                            },
                        )?;
                    }
                }
                Ok(Advance::Next)
            }
            0x1038 => {
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::SetpieceOp {
                            op: SetpieceOpKind::EnemyIgnoreCorners,
                            target: SetpieceTarget::Actor(actor),
                            arg0: 0,
                            arg1: 0,
                            arg2_bits: 0,
                        },
                    )?;
                }
                Ok(Advance::Next)
            }
            _ => Err(RuntimeError::UnsupportedCommand(opcode)),
        }
    }
}
