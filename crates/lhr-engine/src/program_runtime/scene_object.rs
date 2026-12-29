//! Immediate scene mutations. Registers belong to the executing C_program.
//! The command borrows the session only after the native register guards pass.
#![forbid(unsafe_code)]

use super::{
    presentation::reference, ActorReferenceId, ExtendedParameter, FrameReferenceId,
    InstructionParameter, Process, ResetState, RuntimeBackend, RuntimeEffect, RuntimeError,
    ScriptPresentationWorld,
};

/// Only a mission with its own actor storage can allocate temporary actors.
pub struct ScriptObjectWorld<'a> {
    pub view: ScriptPresentationWorld<'a>,
    pub lists: Option<&'a mut crate::game_actor_lists::GameActorLists>,
    pub(crate) factory: Option<&'a mut crate::mission_content_loading::ContentMemory>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptActorPlacement {
    SetDir(FrameReferenceId),
    SetPos(FrameReferenceId),
    SetPlacement(FrameReferenceId),
    UpdateFromFrame,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptHandAction {
    Link {
        left: bool,
        keep_world: bool,
    },
    Unlink {
        item_id: i32,
        loaded: i32,
        spare: i32,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptObjectCommand {
    /// Reborrow the live rig after an inventory write or a FIRE selection.
    ChangeWeaponModel {
        human: ActorReferenceId,
        force: bool,
    },
    HandModel {
        human: ActorReferenceId,
        frame: FrameReferenceId,
        action: ScriptHandAction,
    },
    ActorPlacement {
        actor: ActorReferenceId,
        operation: ScriptActorPlacement,
    },
    CalmCar {
        car: ActorReferenceId,
    },
    EntityBlock {
        block: bool,
    },
    DoorOpen {
        door: ActorReferenceId,
        open: bool,
        user: Option<ActorReferenceId>,
    },
    DoorEnableUse {
        door: ActorReferenceId,
        enabled: bool,
    },
    DoorSetOpenPose {
        door: ActorReferenceId,
        percent_bits: u32,
    },
    CreateWeaponFromFrame {
        frame: FrameReferenceId,
        item_id: i32,
        loaded: i32,
        spare: i32,
    },
    DropInventoryItems {
        human: ActorReferenceId,
        first: usize,
    },
    CreatePhysicalObject {
        frame: FrameReferenceId,
        impulse: bool,
        vertical_speed_bits: u32,
        weight_bits: u32,
    },
}

impl<B: RuntimeBackend> Process<'_, B> {
    pub(super) fn dispatch_scene_object(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
    ) -> Result<(), RuntimeError> {
        use ScriptObjectCommand::*;
        let actor = |reg| reference(reg, *self.actor_count, self.actors.as_deref());
        let extended = self.instructions.active()[state.program_counter as usize]
            .parameter
            .as_ref()
            .and_then(InstructionParameter::extended_parameter);
        let command = match opcode {
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:3626-3655.
            40 | 41 => {
                let [reg, value] = self.pair_ints(state)?;
                let Some(door) = actor(reg)? else {
                    return Ok(());
                };
                if opcode == 40 {
                    DoorOpen {
                        door,
                        open: value != 0,
                        user: *self.owner,
                    }
                } else {
                    DoorEnableUse {
                        door,
                        enabled: value != 0,
                    }
                }
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:4306-4406.
            // A non-human skips the frame bank. A negative actor register
            // never substitutes the program owner for either command.
            86 | 87 => {
                let words = self.instructions.active()[state.program_counter as usize]
                    .parameter
                    .as_ref()
                    .and_then(InstructionParameter::remaining_parameter)
                    .map(|p| p.values());
                let (reg, target, action) = match (opcode, words) {
                    (86, Some(&[Some(a), Some(f), Some(left), Some(keep)])) => (
                        a,
                        f,
                        ScriptHandAction::Link {
                            left: left != 0,
                            keep_world: keep != 0,
                        },
                    ),
                    (87, Some(&[Some(a), Some(f), Some(item_id), Some(loaded), Some(spare)])) => (
                        a,
                        f,
                        ScriptHandAction::Unlink {
                            item_id,
                            loaded,
                            spare,
                        },
                    ),
                    _ => return Err(RuntimeError::Domain("hand model parameters unavailable")),
                };
                let Some(human) = actor(reg)? else {
                    return Ok(());
                };
                if !self
                    .backend
                    .lookup_world()
                    .and_then(|world| world.is_human(human))
                    .map_err(RuntimeError::Lookup)?
                {
                    return Ok(());
                }
                let Some(frame) = reference(target, *self.frame_count, self.frames.as_deref())?
                else {
                    return Ok(());
                };
                HandModel {
                    human,
                    frame,
                    action,
                }
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:4407-4457.
            // The signed item gate follows the check of the live frame kind.
            88 => {
                let words = self.instructions.active()[state.program_counter as usize]
                    .parameter
                    .as_ref()
                    .and_then(InstructionParameter::remaining_parameter)
                    .map(|p| p.values());
                let Some(&[Some(reg), Some(item_id), Some(loaded), Some(spare)]) = words else {
                    return Err(RuntimeError::Domain(
                        "CREATEWEAPONFROMFRAME parameters unavailable",
                    ));
                };
                let Some(frame) = reference(reg, *self.frame_count, self.frames.as_deref())? else {
                    return Ok(());
                };
                CreateWeaponFromFrame {
                    frame,
                    item_id,
                    loaded,
                    spare,
                }
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:4728-4828.
            // A null actor skips even the read of the target frame slot.
            108..=110 => {
                let [reg, target] = self.pair_ints(state)?;
                let Some(actor) = actor(reg)? else {
                    return Ok(());
                };
                let Some(frame) = reference(target, *self.frame_count, self.frames.as_deref())?
                else {
                    return Ok(());
                };
                ActorPlacement {
                    actor,
                    operation: match opcode {
                        108 => ScriptActorPlacement::SetDir(frame),
                        109 => ScriptActorPlacement::SetPos(frame),
                        _ => ScriptActorPlacement::SetPlacement(frame),
                    },
                }
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:5393-5408.
            144 => {
                let Some(ExtendedParameter::DoorSetOpenPose { actor_reg, percent }) = extended
                else {
                    return Err(RuntimeError::Domain(
                        "DOOR_SETOPENPOSE parameters unavailable",
                    ));
                };
                let Some(door) = actor(*actor_reg)? else {
                    return Ok(());
                };
                DoorSetOpenPose {
                    door,
                    percent_bits: percent.to_bits(),
                }
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:6040-6063.
            205 => {
                let Some(ExtendedParameter::CreatePhysicalObject {
                    frame_reg,
                    impulse,
                    vertical_speed,
                    weight,
                }) = extended
                else {
                    return Err(RuntimeError::Domain(
                        "CREATE_PHYSICALOBJECT parameters unavailable",
                    ));
                };
                let Some(frame) = reference(*frame_reg, *self.frame_count, self.frames.as_deref())?
                else {
                    return Ok(());
                };
                CreatePhysicalObject {
                    frame,
                    impulse: *impulse != 0,
                    vertical_speed_bits: vertical_speed.to_bits(),
                    weight_bits: weight.to_bits(),
                }
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:6385-6392. Both
            // commands affect the game's entity lists before NextCommand.
            225 | 226 => EntityBlock {
                block: opcode == 225,
            },
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:7418-7428.
            300 => {
                let Some(actor) = actor(self.value_at(state)?)? else {
                    return Ok(());
                };
                ActorPlacement {
                    actor,
                    operation: ScriptActorPlacement::UpdateFromFrame,
                }
            }
            // mafia-re game/mission/C_program.cpp:8021-8034 (PHOBJ_IMPULS).
            // p[0] = actor_reg (ACTOR_BOX_NEW), p[1] = point vec3 reg,
            // p[2] = impulse vec3 reg. Native calls ExternalImpuls(impulse, point).
            349 => {
                let words = self.current_remaining_words(state)?;
                let [Some(actor_reg), Some(point_reg), Some(impulse_reg)] = words[..] else {
                    return Err(RuntimeError::Domain("PHOBJ_IMPULS parameters unavailable"));
                };
                let Some(target_actor) = actor(actor_reg)? else {
                    return Ok(());
                };
                let count = *self.float_count as usize;
                let vector = |reg: i32| {
                    let start = usize::try_from(reg).ok()?;
                    (start.checked_add(3)? <= count).then_some(start)
                };
                let (Some(point_start), Some(impulse_start)) =
                    (vector(point_reg), vector(impulse_reg))
                else {
                    return Ok(());
                };
                let bank = self
                    .floats
                    .as_deref()
                    .ok_or(RuntimeError::Domain("PHOBJ_IMPULS float bank unavailable"))?;
                if bank.len() < count {
                    return Err(RuntimeError::Domain(
                        "PHOBJ_IMPULS incomplete register bank",
                    ));
                }
                let point_bits = [
                    bank[point_start].to_bits(),
                    bank[point_start + 1].to_bits(),
                    bank[point_start + 2].to_bits(),
                ];
                let impulse_bits = [
                    bank[impulse_start].to_bits(),
                    bank[impulse_start + 1].to_bits(),
                    bank[impulse_start + 2].to_bits(),
                ];
                return self.effect(
                    state,
                    RuntimeEffect::PhObjImpuls {
                        actor: target_actor,
                        point_bits,
                        impulse_bits,
                    },
                );
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        };
        self.effect(state, RuntimeEffect::SceneObject(command))
    }
}
