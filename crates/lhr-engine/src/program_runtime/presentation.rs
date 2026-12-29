//! Synchronous presentation instructions in C_program::Process (GAME RVA 0x6d3b0).
//! Resolve VM registers at dispatch. Long names and per-command options remain
//! borrowed from the instruction through RuntimeView until the effect returns.
#![forbid(unsafe_code)]

use super::{
    ftol_low_word, ActorReferenceId, ExtendedParameter, FrameReferenceId, InstructionParameter,
    Process, ResetState, RuntimeBackend, RuntimeEffect, RuntimeError, RuntimeReferenceSlot,
};

/// The scene reference can change during earlier callbacks. Resolve it only
/// for operations that actually need the selected scene.
pub struct ScriptPresentationWorld<'a> {
    pub actors: &'a mut crate::actor_world::ActorWorld,
    pub arena: &'a mut crate::model_loading::ModelArena,
    pub scene: FrameReferenceId,
}

/// One SOUNDFADE request. The executing program owns the clock, including
/// when the frame register is empty or outside its signed bounds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScriptSoundFade {
    pub frame: Option<FrameReferenceId>,
    pub duration_ms: i32,
    pub from_vol_bits: u32,
    pub to_vol_bits: u32,
}

impl ScriptSoundFade {
    pub(crate) fn finished(self, command_time: u32) -> bool {
        // GAME RVA 0x6e839 compares the same duration as an unsigned word.
        command_time >= self.duration_ms as u32
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptPresentationCommand {
    LockCamera(Option<FrameReferenceId>),
    UnlockCamera,
    MissionEndSound,
    SetCameraFov {
        radians_bits: u32,
    },
    SetCameraRange {
        near_bits: u32,
        far_bits: u32,
    },
    PlaySound {
        parent: Option<FrameReferenceId>,
    },
    StopSound {
        number: i32,
        fade_bits: u32,
    },
    PlaySoundEx {
        frame: FrameReferenceId,
        table_id: u32,
    },
    EmitParticle {
        parent: FrameReferenceId,
        effect_index: i32,
        result_reg: i32,
    },
    StopParticle(i32),
    SetSoundVolume(FrameReferenceId),
    ModelPlayAnim(FrameReferenceId),
    SoundFade(ScriptSoundFade),
    EnemyChangeAnim(ActorReferenceId),
    HumanChangeAnim(ActorReferenceId),
    PersonPlayAnim(ActorReferenceId),
    EntityPlayAnim(ActorReferenceId),
    PersonStopAnim(ActorReferenceId),
}

impl<'a> super::RuntimeView<'a> {
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:7671-7681. A bad index
    // selects zero, but a missing admitted bank is a host interruption.
    pub(crate) fn sound_volume(&self) -> Result<f32, String> {
        let Some(ExtendedParameter::SoundSetVolume { volume, .. }) = self.extended() else {
            return Err("SOUND_SETVOLUME parameters unavailable".into());
        };
        let operand = volume.ok_or("SOUND_SETVOLUME literal is uninitialized")?;
        let value = if operand.register == -1 {
            operand.value
        } else if (0..*self.float_count as i32).contains(&operand.register) {
            *self
                .floats
                .as_deref()
                .and_then(|bank| bank.get(operand.register as usize))
                .ok_or("SOUND_SETVOLUME float register storage unavailable")?
        } else {
            0.0
        };
        Ok(value.clamp(0.0, 1.0))
    }

    pub(crate) fn mission_end_sound(&self) -> Result<&'a [u8], String> {
        let p = self
            .parameter
            .and_then(InstructionParameter::end_of_mission_parameter)
            .ok_or("ENDOFMISSION parameters unavailable")?;
        Ok(p.name().unwrap_or_default())
    }

    /// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8032-8055. The second
    /// token always goes through atoi. Only the third can request SIMPLE.
    pub(crate) fn entity_animation(&self) -> Result<(&'a [u8], i32, bool), String> {
        let p = self
            .parameter
            .and_then(InstructionParameter::entity_parameter)
            .ok_or("ENEMY_PLAYANIM parameters unavailable")?;
        let name = p
            .word(0)
            .and_then(|word| word.strip_prefix(b"\""))
            .and_then(|s| s.iter().position(|&b| b == b'"').map(|end| &s[..end]))
            .unwrap_or(b"unknown");
        let register = p
            .word(1)
            .map(super::ascii_integer_prefix)
            .transpose()
            .map_err(|why| format!("ENEMY_PLAYANIM result register: {why:?}"))?
            .unwrap_or(-1);
        let simple = p.word(2).is_some_and(|s| s.eq_ignore_ascii_case(b"SIMPLE"));
        Ok((name, register, simple))
    }
}

// mafia-re 2a0d9f5 game/mission/C_program.cpp:447-465,1695-1709.
// DecodeOperand leaves the literal untouched for a register spelling. A
// literal read through FLT[-1] must fail only if a sound actually needs it.
pub(super) fn decode_sound_volume(
    args: &mut super::ExtendedTokens<'_>,
) -> Result<Option<ExtendedParameter>, RuntimeError> {
    let frame_reg = args.integer(0)?;
    let register_form = args
        .token(1)?
        .get(..4)
        .is_some_and(|s| s.eq_ignore_ascii_case(b"flt["));
    let Some(operand) = args.operand(1)? else {
        return Ok(None);
    };
    Ok(Some(ExtendedParameter::SoundSetVolume {
        frame_reg,
        volume: (!register_form || operand.register != -1).then_some(operand),
    }))
}

/// Both sound instructions store the rate once at compile time. Their
/// token conversions differ (float for start, integer for stop).
pub(super) fn fade_rate(duration: f32) -> f32 {
    if duration > 1.0 {
        crate::native_precision::div(1.0, duration)
    } else {
        duration
    }
}

// A null register is a normal script operand. A missing allocation or
// untouched slot inside an admitted bank means the host cannot read it.
pub(super) fn reference<T: Copy>(
    register: i32,
    count: u32,
    bank: Option<&[RuntimeReferenceSlot<T>]>,
) -> Result<Option<T>, RuntimeError> {
    if !(0..count as i32).contains(&register) {
        return Ok(None);
    }
    bank.and_then(|slots| slots.get(register as usize))
        .ok_or(RuntimeError::Domain(
            "presentation register storage unavailable",
        ))?
        .reference()
        .map(|value| value.copied())
        .map_err(|_| RuntimeError::Domain("presentation register is uninitialized"))
}

impl<B: RuntimeBackend> Process<'_, B> {
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:3735-3755. Re-read the
    // frame each time. The wait test follows the synchronous sound update
    // and still runs if no sound was selected.
    pub(super) fn dispatch_sound_fade(
        &mut self,
        state: &mut ResetState,
    ) -> Result<bool, RuntimeError> {
        let parameter = self.instructions.active()[state.program_counter as usize]
            .parameter
            .as_ref();
        let Some(&ExtendedParameter::Fade {
            value1,
            value2,
            value3,
            value4,
        }) = parameter.and_then(InstructionParameter::extended_parameter)
        else {
            return Err(RuntimeError::Domain("SOUNDFADE parameters unavailable"));
        };
        let fade = ScriptSoundFade {
            frame: reference(value1, *self.frame_count, self.frames.as_deref())?,
            duration_ms: value2,
            from_vol_bits: value3.to_bits(),
            to_vol_bits: value4.to_bits(),
        };
        self.effect(
            state,
            RuntimeEffect::Presentation(ScriptPresentationCommand::SoundFade(fade)),
        )?;
        Ok(fade.finished(*self.command_time))
    }

    /// `CMD_SOUND_GETVOLUME` (`325`, `C_program.cpp:7656-7664`): reads a live
    /// sound frame's volume into `float_regs[flt_reg]`, leaving the register
    /// untouched when out of range, null, or not a sound frame.
    pub(super) fn dispatch_sound_get_volume(
        &mut self,
        state: &ResetState,
    ) -> Result<(), RuntimeError> {
        let [frame_reg, flt_reg] = self.pair_ints(state)?;
        if !(0..*self.float_count as i32).contains(&flt_reg) {
            return Ok(());
        }
        let Some(frame) = reference(frame_reg, *self.frame_count, self.frames.as_deref())? else {
            return Ok(());
        };
        if let Some(volume) = self.backend.script_sound_volume(frame)? {
            let slot = self
                .floats
                .as_deref_mut()
                .and_then(|bank| bank.get_mut(flt_reg as usize))
                .ok_or(RuntimeError::Domain(
                    "SOUND_GETVOLUME float register unavailable",
                ))?;
            *slot = volume;
        }
        Ok(())
    }

    pub(super) fn dispatch_presentation(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
    ) -> Result<(), RuntimeError> {
        use ScriptPresentationCommand::*;
        let parameter = self.instructions.active()[state.program_counter as usize]
            .parameter
            .as_ref();
        let extended = parameter.and_then(InstructionParameter::extended_parameter);
        let frame = |reg| reference(reg, *self.frame_count, self.frames.as_deref());
        let command = match opcode {
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:3491-3510.
            // A null in-range slot falls back to the owner, too. Only an
            // existing actor with no frame can pass null to Play3DSound.
            21 => {
                let Some(ExtendedParameter::PlaySound { frame_reg, .. }) = extended else {
                    return Err(RuntimeError::Domain("PLAYSOUND parameters unavailable"));
                };
                let parent = match frame(*frame_reg)? {
                    Some(parent) => Some(parent),
                    None => {
                        let owner = self.owner.ok_or(RuntimeError::Domain(
                            "PLAYSOUND requires a frame or program actor",
                        ))?;
                        self.backend
                            .lookup_world()
                            .and_then(|world| world.actor_frame(owner))
                            .map_err(RuntimeError::Lookup)?
                    }
                };
                PlaySound { parent }
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:1323-1338,3512-3525.
            // The handle uses the PC's truncating _ftol result.
            22 => {
                let Some(ExtendedParameter::PlaySoundStop { number_reg, fade }) = extended else {
                    return Err(RuntimeError::Domain("PLAYSOUNDSTOP parameters unavailable"));
                };
                if !(0..*self.float_count as i32).contains(number_reg) {
                    return Ok(());
                }
                StopSound {
                    number: ftol_low_word(self.resolve_float(*number_reg, 0.0)?),
                    fade_bits: fade.to_bits(),
                }
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:5197-5210.
            23 => {
                let [reg, table_id] = self.pair_ints(state)?;
                let Some(frame) = frame(reg)? else {
                    return Ok(());
                };
                PlaySoundEx {
                    frame,
                    table_id: table_id as u32,
                }
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:4119-4148,4527-4541.
            76 => EnemyChangeAnim(self.owner.ok_or(RuntimeError::Domain(
                "ENEMY_CHANGEANIM requires a program actor",
            ))?),
            77 => {
                let Some(ExtendedParameter::HumanChangeAnim { actor_reg, .. }) = extended else {
                    return Err(RuntimeError::Domain(
                        "HUMAN_CHANGEANIM parameters unavailable",
                    ));
                };
                let Some(actor) = reference(*actor_reg, *self.actor_count, self.actors.as_deref())?
                else {
                    return Ok(());
                };
                HumanChangeAnim(actor)
            }
            96 => {
                let Some(ExtendedParameter::PersonPlayAnim { actor_reg, .. }) = extended else {
                    return Err(RuntimeError::Domain(
                        "PERSON_PLAYANIM parameters unavailable",
                    ));
                };
                let Some(actor) = reference(*actor_reg, *self.actor_count, self.actors.as_deref())?
                else {
                    return Ok(());
                };
                PersonPlayAnim(actor)
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:4542-4551.
            97 => {
                let reg = self.value_at(state)?;
                let Some(actor) = reference(reg, *self.actor_count, self.actors.as_deref())? else {
                    return Ok(());
                };
                PersonStopAnim(actor)
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:4868-4894.
            // A suppressed request leaves the optional result untouched.
            113 => {
                let words = parameter
                    .and_then(InstructionParameter::remaining_parameter)
                    .ok_or(RuntimeError::Domain("EMITPARTICLE parameters unavailable"))?;
                let [Some(reg), Some(effect_index), Some(result_reg)] = words.values()[..] else {
                    return Err(RuntimeError::Domain("EMITPARTICLE parameters incomplete"));
                };
                let level = self.backend.particles_option().ok_or(RuntimeError::Domain(
                    "EMITPARTICLE mission options unavailable",
                ))?;
                if level < crate::mission_options::OPTION_MEDIUM
                    && effect_index != crate::mission_effects::EFFECT_DYMOVNICE
                {
                    return Ok(());
                }
                let Some(parent) = frame(reg)? else {
                    return Ok(());
                };
                EmitParticle {
                    parent,
                    effect_index,
                    result_reg,
                }
            }
            114 => {
                let reg = self.value_at(state)?;
                if !(0..*self.float_count as i32).contains(&reg) {
                    return Ok(());
                }
                StopParticle(ftol_low_word(self.resolve_float(reg, 0.0)?))
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:5017-5033.
            // An empty register skips only LockAt. Repair and recomputation
            // still run in the session.
            119 => LockCamera(frame(self.value_at(state)?)?),
            120 => UnlockCamera,
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:6239-6244.
            218 => {
                let Some(ExtendedParameter::FloatPair(near, far)) = extended else {
                    return Err(RuntimeError::Domain(
                        "CAMERA_SETRANGE parameters unavailable",
                    ));
                };
                SetCameraRange {
                    near_bits: near.to_bits(),
                    far_bits: far.to_bits(),
                }
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:7665-7685.
            326 => {
                let Some(ExtendedParameter::SoundSetVolume { frame_reg, .. }) = extended else {
                    return Err(RuntimeError::Domain(
                        "SOUND_SETVOLUME parameters unavailable",
                    ));
                };
                let Some(frame) = frame(*frame_reg)? else {
                    return Ok(());
                };
                SetSoundVolume(frame)
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:8125-8136.
            358 => {
                let Some(ExtendedParameter::Operand(operand)) = extended else {
                    return Err(RuntimeError::Domain("CAMERA_SETFOV operand unavailable"));
                };
                if operand.register != -1 && operand.register >= *self.float_count as i32 {
                    return Ok(());
                }
                let degrees = self.resolve_float(operand.register, operand.value)?;
                let radians = crate::native_precision::mul(degrees, std::f32::consts::PI / 180.0);
                SetCameraFov {
                    radians_bits: radians.to_bits(),
                }
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        };
        self.effect(state, RuntimeEffect::Presentation(command))
    }
}
