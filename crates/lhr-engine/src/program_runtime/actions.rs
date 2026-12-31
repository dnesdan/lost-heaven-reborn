//! Resolved entity orders for live script dispatch. Decoder contracts from
//! mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8074,8109,8365,8434,8468.
//! C_entity::Process is incomplete in the reference. The branch observations
//! below are independent static checks of Game.exe SHA-256
//! 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27.
//! Movement, combat, speech timing and seat transitions are host behavior.
#![forbid(unsafe_code)]

use super::{
    ascii_float_prefix, ascii_integer_prefix, parse_indexed, program_set_ai_priority,
    trim_ascii_whitespace, ActorReferenceId, Advance, EntityParameter, ExtendedParameter,
    FrameReferenceId, InstructionParameter, InstructionStorage, Process, ProgramVtable, ResetState,
    RuntimeBackend, RuntimeEffect, RuntimeError, SetpieceOpKind, SetpieceTarget,
};

/// Immediate actor writes, independent of the action manager's current job.
/// A running entity has lent its program to the VM. Borrow that same instruction
/// list for self-targeted CREATEAB so the event is read after DelUsingObject.
#[derive(Debug)]
pub enum ScriptHumanAction<'a> {
    SetNoAnimHit(bool),
    ResetActions,
    EraseActionButton,
    CreateActionButton {
        own_program: Option<&'a InstructionStorage>,
    },
    StopEntityAnimation,
    UnderAttack {
        target: ActorReferenceId,
        damage: f32,
    },
    SniffLatest {
        target: ActorReferenceId,
    },
}

/// One visit to an entity driving command. The chase manager owns the
/// ongoing order, independently of the entity action-manager queues.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptDriveOrder {
    Hunt {
        target: ActorReferenceId,
        flags: u32,
    },
    MoveTo {
        destination: FrameReferenceId,
        backwards: bool,
        stop: bool,
        flags: u32,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptDriveStatus {
    Running,
    Done,
    Failed,
    DriverDead,
}

// The decoder leaves this sentinel in place even for long HUNT forms.
const HUNT_RESULT: usize = 666;

/// RemoveCar has run. The issuing program must be back on its actor for
/// Death's synchronous event, before writing the result and advancing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScriptDriveDeath {
    pub(crate) issuer: ActorReferenceId,
    pub(super) pc: u32,
    pub(super) opcode: u32,
    // A fatal hit on the driver can settle the order outside Process.
    delta: Option<i32>,
}

impl super::CProgram {
    /// A killed script driver may no longer be polled. An officer's chase,
    /// a different order or an event's own wait must not consume this PC.
    pub(crate) fn held_drive_death(&self, car: ActorReferenceId) -> Option<ScriptDriveDeath> {
        let runtime = self
            .runtime()
            .filter(|r| r.stage == super::RuntimeStage::Ready)?;
        let pc = runtime.fields.program_counter();
        let instruction = runtime.instructions.active().get(pc as usize)?;
        if !matches!(instruction.opcode, 0x100c | 0x100e) {
            return None;
        }
        let params = instruction.parameter.as_ref()?.entity_parameter()?;
        let register = integer(params, 0).ok()?;
        (runtime.fields.get_actor_reg(register) == Some(car)).then_some(ScriptDriveDeath {
            issuer: self.owner()?,
            pc,
            opcode: instruction.opcode,
            delta: None,
        })
    }

    /// A destructive hit has to return past the instruction which issued
    /// it. DRIVER_DEAD already removed its element and returns to a held
    /// command. Its NextCommand runs only after Death (Game.exe RVAs
    /// 0x120788-0x1207d5 and 0x120a8d-0x120ac2).
    pub(crate) fn prepare_session_death(
        &mut self,
        command: super::SessionCommand,
    ) -> Result<(), RuntimeError> {
        if matches!(command, super::SessionCommand::DriveDeath(_)) {
            command.validate(self)?;
            self.runtime.as_mut().expect("validated drive").stage = super::RuntimeStage::Ready;
        } else {
            self.complete_session_command(command)?;
        }
        Ok(())
    }

    pub(crate) fn finish_drive_death(
        &mut self,
        call: ScriptDriveDeath,
    ) -> Result<(), RuntimeError> {
        if self.owner() != Some(call.issuer) {
            return Err(RuntimeError::Domain("drive death owner changed"));
        }
        // Without an EVENT_DEATH handler, Process is still suspended at
        // its original instruction. A callback can have changed the PC,
        // clock and float bank, so only consult the live program here.
        match self.runtime().map(|r| r.stage) {
            Some(super::RuntimeStage::ProcessInterrupted) if call.delta.is_some() => {
                super::SessionCommand::DriveDeath(call).validate(self)?;
            }
            Some(super::RuntimeStage::Ready) => {}
            _ => return Err(RuntimeError::Domain("drive death runtime unavailable")),
        }
        let runtime = self.runtime.as_mut().expect("checked drive death runtime");
        let fields = &mut runtime.fields;
        if call.opcode == 0x100c && HUNT_RESULT < fields.float_count as usize {
            fields.set_float_reg(HUNT_RESULT as i32, 2.0);
        }
        // A direct hit has no enclosing Process to advance a callback that
        // yielded elsewhere. Only settle its still-held driving instruction.
        if call.delta.is_some() || fields.program_counter() == call.pc {
            Advance::EntityNext.apply(
                &mut fields.scheduler,
                &mut fields.last_pc,
                &mut fields.elapsed,
                &mut fields.command_time,
                call.delta.unwrap_or_default(),
            );
        }
        runtime.stage = super::RuntimeStage::Ready;
        Ok(())
    }
}

/// One script command may issue once, hold its PC or consume the AI return.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptJobPoll {
    Issue,
    Pending,
    Complete,
}

/// An in-range empty actor slot waits. An omitted or out-of-range index
/// asks the human to get out of their current vehicle.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptCarUse {
    Enter {
        target: Option<ActorReferenceId>,
        seat: i32,
    },
    Leave,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptCarStep {
    Advance,
    Wait,
    Issue(ScriptEntityAction),
}

/// Finite, nonnegative binary32 distance, kept bit-exact across effect dispatch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScriptDistance(u32);

impl ScriptDistance {
    fn new(value: f32) -> Result<Self, RuntimeError> {
        if !value.is_finite() || value < 0.0 {
            return Err(RuntimeError::Domain("invalid entity action distance"));
        }
        Ok(Self(value.to_bits()))
    }

    pub fn metres(self) -> f32 {
        f32::from_bits(self.0)
    }
}

/// Actor and frame registers are resolved at dispatch. The live action owner
/// keeps generation-bearing references, never a borrowed VM bank or a raw ID.
/// RETURN is retained for an eventual AI event owner. The host does not
/// synthesize native return callbacks, drive-to-destination AI or speech
/// variants from TALK's third word.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptEntityAction {
    Move {
        node_id: u16,
        run: bool,
    },
    LookTo {
        target: super::ScriptLookTarget,
    },
    Follow {
        target: ActorReferenceId,
        distance: ScriptDistance,
        crouch: bool,
        return_requested: bool,
        link: bool,
        no_next: bool,
        destination: Option<FrameReferenceId>,
    },
    Fire {
        target: ActorReferenceId,
        /// A negative or omitted operand selects the weapon's best range.
        range: Option<ScriptDistance>,
    },
    RunAway {
        source: ActorReferenceId,
        distance: ScriptDistance,
        return_requested: bool,
    },
    ApproachCar {
        car: ActorReferenceId,
        seat: i32,
        run: bool,
    },
    EnterCar {
        car: ActorReferenceId,
        seat: i32,
    },
    LeaveCar {
        car: ActorReferenceId,
    },
    Look {
        target: ActorReferenceId,
    },
    Talk {
        speaker: ActorReferenceId,
        speech_id: u32,
        kind: i32,
    },
    Stop,
    Clear,
}

fn integer(params: &EntityParameter, n: usize) -> Result<i32, RuntimeError> {
    let word = params
        .word(n)
        .ok_or(RuntimeError::Domain("missing entity integer"))?;
    ascii_integer_prefix(word).map_err(|_| RuntimeError::Domain("invalid entity integer"))
}

fn distance_operand(params: &EntityParameter) -> Result<f32, RuntimeError> {
    let word = params
        .word(1)
        .ok_or(RuntimeError::Domain("missing entity distance"))?;
    ascii_float_prefix(word)
        .ok()
        .filter(|value| value.is_finite())
        .ok_or(RuntimeError::Domain("invalid entity action distance"))
}

impl<B: RuntimeBackend> Process<'_, B> {
    /// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:9848-9906,10129-10160,
    /// 10352-10400,10538-10589,10720-10746. Game.exe RVAs 0x11fe33-0x11ff5a,
    /// 0x120608-0x1206b4,0x120bc1-0x120d32,0x121353-0x1214bd,
    /// 0x12197a-0x1219cd,0x122463-0x122483,0x12313f-0x12317b (REA ev_de8ea02106).
    /// Poll before decoding operands. A held command cannot read a different
    /// register, select a second weapon or issue another job on re-entry.
    pub(super) fn dispatch_entity_job(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
    ) -> Result<Advance, RuntimeError> {
        let owner = self
            .owner
            .ok_or(RuntimeError::Domain("entity job without owner"))?;
        let process = self
            .backend
            .lookup_world()
            .map_err(RuntimeError::Lookup)?
            .load_entity_process_state(Some(owner))
            .map_err(RuntimeError::Lookup)?;
        let event = process.process_flags & crate::ai_entity_core::ESCRIPTF_JOB_DONE != 0;
        if event {
            match self.backend.poll_event_job(owner, state.program_counter)? {
                ScriptJobPoll::Pending => return Ok(park_job(state)),
                ScriptJobPoll::Complete => return Ok(Advance::Next),
                ScriptJobPoll::Issue => {}
            }
        }
        let advance = match opcode {
            0x1000 | 0x100b => self.dispatch_entity(state, opcode)?,
            0x1012 | 0x1014 | 0x1016 => self.dispatch_entity_action(state, opcode)?,
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        };
        // A missing MOVE web point, for instance, did not issue a job.
        if event
            && advance == Advance::Next
            && self.backend.poll_event_job(owner, state.program_counter)? == ScriptJobPoll::Pending
        {
            return Ok(park_job(state));
        }
        Ok(advance)
    }

    fn action_actor(&self, register: i32) -> Result<Option<ActorReferenceId>, RuntimeError> {
        super::presentation::reference(register, *self.actor_count, self.actors.as_deref())
    }

    /// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8173-8212,8264-8323,
    /// 9217-9228,10162-10212,10260-10308, game/ai/jp_ai_entity.h:1600-1641.
    /// Process verified at Game.exe RVAs 0x1206b5-0x12084d and
    /// 0x1209af-0x120b09. Out-of-range registers leave the PC parked.
    pub(super) fn dispatch_drive(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
        delta: i32,
    ) -> Result<Advance, RuntimeError> {
        use crate::sledovacka::{
            SLEDF_BOKOVKA, SLEDF_NATVRDO, SLEDF_ROBERTEK, SLEDF_SLEDOVANI, SLEDF_ZPET_NI_KROK,
        };
        let owner = self
            .owner
            .ok_or(RuntimeError::Domain("car order without entity owner"))?;
        let params = self.instructions.active()[state.program_counter as usize]
            .parameter
            .as_ref()
            .and_then(InstructionParameter::entity_parameter)
            .ok_or(RuntimeError::Domain("missing car order operands"))?;
        let car_reg = integer(params, 0)?;
        let goal_reg = integer(params, 1)?;
        let hunt = opcode == 0x100c;
        let goal_count = if hunt {
            *self.actor_count
        } else {
            *self.frame_count
        };
        let park = |state: &mut ResetState| {
            state.continuation = 0;
            Ok(Advance::Stay)
        };
        if car_reg as u32 >= *self.actor_count || goal_reg as u32 >= goal_count {
            return park(state);
        }
        let car = self.action_actor(car_reg)?;
        if !hunt {
            // MOVETO skips an unoccupied or different vehicle before loading
            // the frame. An empty car slot also takes this branch.
            let current = self
                .backend
                .lookup_world()
                .map_err(RuntimeError::Lookup)?
                .human_car(owner)
                .map_err(RuntimeError::Lookup)?
                .ok_or(RuntimeError::Domain("MOVETO owner is not a human"))?;
            if current.is_none() || current != car {
                return Ok(Advance::Next);
            }
        }
        let Some(car) = car else { return park(state) };
        let order = if hunt {
            let Some(target) = self.action_actor(goal_reg)? else {
                return park(state);
            };
            // All forms with >= 3 words return before the time and factor
            // assignments. Only the third word changes HUNT's defaults.
            let word = trim_ascii_whitespace(params.word(2).unwrap_or_default());
            let flags = if word.eq_ignore_ascii_case(b"robertek") {
                SLEDF_ROBERTEK
            } else if word.eq_ignore_ascii_case(b"bokovka") {
                SLEDF_BOKOVKA
            } else if word.eq_ignore_ascii_case(b"zpet ni krok") {
                SLEDF_ZPET_NI_KROK
            } else {
                SLEDF_SLEDOVANI
            };
            ScriptDriveOrder::Hunt { target, flags }
        } else {
            let Some(destination) = super::presentation::reference(
                goal_reg,
                *self.frame_count,
                self.frames.as_deref(),
            )?
            else {
                return park(state);
            };
            // Four words replace the third word with the fourth. Options
            // are mutually exclusive, including the combined STOPVZAD.
            let word = if params.count() > 2 {
                trim_ascii_whitespace(params.word(params.count() - 1).unwrap_or_default())
            } else {
                b""
            };
            let both = word.eq_ignore_ascii_case(b"stopvzad");
            ScriptDriveOrder::MoveTo {
                destination,
                backwards: both || word.eq_ignore_ascii_case(b"vzad"),
                stop: both || word.eq_ignore_ascii_case(b"stop"),
                flags: if word.eq_ignore_ascii_case(b"natvrdo") {
                    SLEDF_NATVRDO
                } else {
                    0
                },
            }
        };
        let status = self.backend.script_drive(owner, car, order)?;
        let result = match status {
            ScriptDriveStatus::Running => return park(state),
            ScriptDriveStatus::Done => 0.0,
            ScriptDriveStatus::Failed => 1.0,
            ScriptDriveStatus::DriverDead => {
                return Err(RuntimeError::DriveDeathRequiresSession(ScriptDriveDeath {
                    issuer: owner,
                    pc: state.program_counter,
                    opcode,
                    delta: Some(delta),
                }));
            }
        };
        if hunt && HUNT_RESULT < *self.float_count as usize {
            *self
                .floats
                .as_deref_mut()
                .and_then(|bank| bank.get_mut(HUNT_RESULT))
                .ok_or(RuntimeError::Domain("missing HUNT result register"))? = result;
        }
        if status == ScriptDriveStatus::Failed {
            park(state)
        } else {
            Ok(Advance::Next)
        }
    }

    /// mafia-re 2a0d9f5 game/mission/C_program.cpp:5258-5282,5860-5868,6324-6334.
    /// Both script kinds address actor registers. STOPANIM instead acts on
    /// the executing entity even when the actor bank has not been allocated.
    pub(super) fn dispatch_human_action(
        &mut self,
        state: &ResetState,
        opcode: u32,
    ) -> Result<(), RuntimeError> {
        use ScriptHumanAction::*;
        let (actor, action) = match opcode {
            133 | 134 | 221 => {
                let Some(actor) = self.action_actor(self.value_at(state)?)? else {
                    return Ok(());
                };
                let action = match opcode {
                    133 => EraseActionButton,
                    221 => ResetActions,
                    _ => CreateActionButton {
                        own_program: (self.vtable == ProgramVtable::Entity
                            && *self.owner == Some(actor))
                        .then_some(self.instructions),
                    },
                };
                (actor, action)
            }
            192 => {
                let [register, value] = self.pair_ints(state)?;
                let Some(actor) = self.action_actor(register)? else {
                    return Ok(());
                };
                (actor, SetNoAnimHit(value != 0))
            }
            0x1002 => (
                self.owner
                    .ok_or(RuntimeError::Domain("STOPANIM without entity owner"))?,
                StopEntityAnimation,
            ),
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        };
        self.backend.script_human_action(actor, action)
    }

    /// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8918-8937,9347-9350,
    /// 11323-11342. Process verified at Game.exe RVAs 0x122656-0x1226c1:
    /// an absent actor advances, and the second event re-reads the register.
    pub(super) fn dispatch_naserse(&mut self, state: &ResetState) -> Result<(), RuntimeError> {
        let owner = self
            .owner
            .ok_or(RuntimeError::Domain("NASERSE without entity owner"))?;
        let params = self.instructions.active()[state.program_counter as usize]
            .parameter
            .as_ref()
            .and_then(InstructionParameter::entity_parameter)
            .ok_or(RuntimeError::Domain("missing NASERSE operands"))?;
        let reg = integer(params, 0)?;
        let damage = match params.count() {
            1 => 50.0,
            2 => ascii_float_prefix(
                params
                    .word(1)
                    .ok_or(RuntimeError::Domain("missing NASERSE damage"))?,
            )
            .ok()
            .filter(|v| v.is_finite())
            .ok_or(RuntimeError::Domain("invalid NASERSE damage"))?,
            _ => return Err(RuntimeError::Domain("bad NASERSE operands")),
        };
        if let Some(actor) = self.action_actor(reg)? {
            self.backend.script_human_action(
                owner,
                ScriptHumanAction::UnderAttack {
                    target: actor,
                    damage,
                },
            )?;
            let actor = self
                .action_actor(reg)?
                .ok_or(RuntimeError::Domain("NASERSE actor disappeared"))?;
            self.backend
                .script_human_action(owner, ScriptHumanAction::SniffLatest { target: actor })?;
        }
        Ok(())
    }

    /// mafia-re 2a0d9f5 game/mission/C_program.cpp:4077. This is the actual
    /// program word, independent of the entity AI state's own priority.
    /// The immutable instruction stores the source operand. Reapplying its
    /// clamp on each visit gives the same value to SetAIPriority.
    pub(super) fn dispatch_ai_priority(&mut self, state: &ResetState) -> Result<(), RuntimeError> {
        let Some(ExtendedParameter::SetAiPriority(value)) = self.instructions.active()
            [state.program_counter as usize]
            .parameter
            .as_ref()
            .and_then(InstructionParameter::extended_parameter)
        else {
            return Err(RuntimeError::Domain("SETAIPRIORITY parameter unavailable"));
        };
        let mut slot = f32::from_bits(*self.command_budget_bits);
        program_set_ai_priority(&mut slot, (100.0 - value.clamp(0.0, 100.0)) * 0.01);
        *self.command_budget_bits = slot.to_bits();
        Ok(())
    }

    /// mafia-re 2a0d9f5 game/mission/C_program.cpp:5409 and
    /// mafia-re 2a0d9f5 game/ai/jp_ai_entity.h:1963. The entity's AI flags
    /// share the live visibility word. Other bits survive this change.
    pub(super) fn dispatch_return_from_panic(
        &mut self,
        state: &ResetState,
    ) -> Result<(), RuntimeError> {
        use crate::entity_actor::game_init::ENTITYF_NORETURNFROMPANIC;
        let [register, enabled] = self.pair_ints(state)?;
        let Some(actor) = self.actor_register(register) else {
            return Ok(());
        };
        let world = self.backend.lookup_world().map_err(RuntimeError::Lookup)?;
        if world
            .entity_ai_state(actor)
            .map_err(RuntimeError::Lookup)?
            .is_some()
        {
            let mut process = world
                .load_entity_process_state(Some(actor))
                .map_err(RuntimeError::Lookup)?;
            if enabled == 0 {
                process.visibility_bits |= ENTITYF_NORETURNFROMPANIC;
            } else {
                process.visibility_bits &= !ENTITYF_NORETURNFROMPANIC;
            }
            world
                .store_entity_process_state(Some(actor), &process)
                .map_err(RuntimeError::Lookup)?;
        }
        Ok(())
    }

    pub(super) fn dispatch_entity_action(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
    ) -> Result<Advance, RuntimeError> {
        use ScriptEntityAction::*;
        let owner = self
            .owner
            .ok_or(RuntimeError::Domain("entity action without owner"))?;
        let params = self.instructions.active()[state.program_counter as usize]
            .parameter
            .as_ref()
            .and_then(InstructionParameter::entity_parameter);
        let permissive = self
            .backend
            .lookup_world()
            .is_ok_and(|world| world.permissive_original_data());
        let parameters = || params.ok_or(RuntimeError::Domain("missing entity action operands"));
        let target = |reg| {
            self.actor_register(reg)
                .ok_or(RuntimeError::Domain("empty entity action actor register"))
        };
        let mut wait = false;
        let action = match opcode {
            // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8069-8077,
            // 9194-9196,9940-9958. Game.exe RVAs 0x120061-0x1200ff:
            // out-of-range, null actor and null frame all branch to
            // NextCommand at 0x123175 without changing look_pos or flags.
            0x1005 => {
                let Some(target) = self.action_actor(integer(parameters()?, 0)?)? else {
                    return Ok(Advance::Next);
                };
                Look { target }
            }
            // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:9982-10015,11343-11347.
            // Game.exe RVAs 0x120166-0x120272 and 0x1226c1-0x1226cd
            // (REA ev_de8ea02106). TALK, STOP and ACTIONSCLEAR share the tail.
            0x1006 => {
                let p = parameters()?;
                let (speaker, speech, kind) = match p.count() {
                    1 => (owner, integer(p, 0)?, 0),
                    2 | 3 => {
                        let reg = integer(p, 0)?;
                        let speaker = if reg == -1 { owner } else { target(reg)? };
                        (
                            speaker,
                            integer(p, 1)?,
                            if p.count() == 3 { integer(p, 2)? } else { 0 },
                        )
                    }
                    _ => return Err(RuntimeError::Domain("bad entity speech operands")),
                };
                if speech <= 0 {
                    return Err(RuntimeError::Domain("invalid entity speech ID"));
                }
                Talk {
                    speaker,
                    speech_id: speech as u32,
                    kind,
                }
            }
            0x1007 => Stop,
            0x102f => Clear,
            // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:10016-10074.
            // Game.exe RVAs 0x120277-0x120451 (REA ev_de8ea02106).
            0x1008 => {
                let p = parameters()?;
                let (reg, seat) = if p.count() == 0 {
                    (-1, 0)
                } else {
                    (integer(p, 0)?, integer(p, 1)?)
                };
                let request = if reg < 0 || reg as u32 >= *self.actor_count {
                    ScriptCarUse::Leave
                } else {
                    ScriptCarUse::Enter {
                        target: self.action_actor(reg)?,
                        seat,
                    }
                };
                match self
                    .backend
                    .script_car_use(owner, state.program_counter, request)?
                {
                    ScriptCarStep::Advance => return Ok(Advance::Next),
                    ScriptCarStep::Wait => return Ok(park_job(state)),
                    ScriptCarStep::Issue(action) => {
                        wait = true;
                        action
                    }
                }
            }
            // Game.exe RVA 0x120456 and mafia-re 2a0d9f5
            // game/ai/jp_ai_entity.cpp:8127. Both labels are signed decimal
            // numbers. An in-range empty actor slot compares equal to no car.
            0x1009 => {
                let p = parameters()?;
                let reg = integer(p, 0)?;
                if reg < 0 || reg as u32 >= *self.actor_count {
                    return Ok(Advance::Next);
                }
                let current = self
                    .backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .entity_comparison_owner(owner)
                    .map_err(RuntimeError::Lookup)?;
                let label = integer(
                    p,
                    if current == self.actor_register(reg) {
                        1
                    } else {
                        2
                    },
                )?;
                return Ok(self
                    .jump_to_label(label.to_string().as_bytes())
                    .map_or(Advance::Next, Advance::Jump));
            }
            // Game.exe RVA 0x120bc1, jp_ai_entity.cpp:10409-10427. In retail
            // permissive mode, out-of-range or null actor register advances to
            // NextCommand(NULL) and a null TARGET frame falls back to None.
            0x1012 => {
                let p = parameters()?;
                let actor = if permissive {
                    let Some(actor) = self.action_actor(integer(p, 0)?)? else {
                        return Ok(Advance::Next);
                    };
                    actor
                } else {
                    target(integer(p, 0)?)?
                };
                let distance = ScriptDistance::new(distance_operand(p)?)?;
                let mut crouch = false;
                let mut return_requested = false;
                let mut link = true;
                let mut destination_reg = None;
                for i in 2..p.count() {
                    let word = trim_ascii_whitespace(p.word(i).unwrap());
                    if word.eq_ignore_ascii_case(b"CROUCH") {
                        crouch = true;
                    } else if word.eq_ignore_ascii_case(b"RETURN") {
                        return_requested = true;
                    } else if word.eq_ignore_ascii_case(b"NOLINK") {
                        link = false;
                    } else if word.eq_ignore_ascii_case(b"NONEXT") {
                        wait = true;
                    } else if word.eq_ignore_ascii_case(b"TARGET") && i + 1 < p.count() {
                        destination_reg = Some(integer(p, i + 1)?);
                    }
                }
                let destination = if permissive {
                    destination_reg.and_then(|reg| self.frame_register(reg))
                } else {
                    destination_reg
                        .map(|reg| {
                            self.frame_register(reg)
                                .ok_or(RuntimeError::Domain("empty FOLLOW frame register"))
                        })
                        .transpose()?
                };
                Follow {
                    target: actor,
                    distance,
                    crouch,
                    return_requested,
                    link,
                    no_next: wait,
                    destination,
                }
            }
            // Game.exe RVA 0x121353, jp_ai_entity.cpp:10593-10615. In retail
            // permissive mode, out-of-range or null actor register advances to
            // NextCommand(NULL).
            0x1014 => {
                let p = parameters()?;
                let actor = if permissive {
                    let Some(actor) = self.action_actor(integer(p, 0)?)? else {
                        return Ok(Advance::Next);
                    };
                    actor
                } else {
                    target(integer(p, 0)?)?
                };
                let range = if p.count() == 1 {
                    -1.0
                } else {
                    distance_operand(p)?
                };
                Fire {
                    target: actor,
                    range: if range < 0.0 {
                        None
                    } else {
                        Some(ScriptDistance::new(range)?)
                    },
                }
            }
            // Game.exe RVA 0x12197a, jp_ai_entity.cpp:10777-10785 & 12659.
            // In retail permissive mode, out-of-range or null actor register
            // advances to NextCommand(NULL).
            0x1016 => {
                let p = parameters()?;
                let source = if permissive {
                    let Some(source) = self.action_actor(integer(p, 0)?)? else {
                        return Ok(Advance::Next);
                    };
                    source
                } else {
                    target(integer(p, 0)?)?
                };
                let distance = distance_operand(p)?;
                RunAway {
                    source,
                    distance: ScriptDistance::new(if distance > 1.0 { distance } else { 20.0 })?,
                    return_requested: p
                        .word(2)
                        .is_some_and(|s| trim_ascii_whitespace(s).eq_ignore_ascii_case(b"RETURN")),
                }
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        };
        self.effect(
            state,
            RuntimeEffect::EntityAction {
                actor: owner,
                action,
            },
        )?;
        // Never burn the whole actor dispatch budget by revisiting a parked
        // order inside COMMANDBLOCK. Re-entry keeps the same live job.
        Ok(if wait { park_job(state) } else { Advance::Next })
    }

    /// `CMD_HUMAN_LOOKTOFRAME` (`83`, `C_program.cpp:906-919, 4251-4283`):
    /// p[0] = actor_reg, p[1] = optional frame_reg (default -1),
    /// p[2] = optional mode (default 0: `PoseSetPoseNormal(frame.world_pos)`
    /// with NO `+1.7` Y offset; nonzero: `SetLookFrame(frame)`).
    /// Out-of-range `frame_reg` clears look target (`PoseNullRotate`); an
    /// in-range empty frame slot does nothing.
    pub(super) fn dispatch_human_look_to_frame(
        &mut self,
        state: &mut ResetState,
    ) -> Result<(), RuntimeError> {
        let values = self.current_remaining_words(state)?;
        let actor_reg = values.first().copied().flatten().unwrap_or(-1);
        let frame_reg = values.get(1).copied().flatten().unwrap_or(-1);
        let mode = values.get(2).copied().flatten().unwrap_or(0);
        if !(0..*self.actor_count as i32).contains(&actor_reg) {
            return Ok(());
        }
        let Some(actor) = self.actor_register(actor_reg) else {
            return Ok(());
        };
        if let Ok(world) = self.backend.lookup_world() {
            if matches!(world.is_human(actor), Ok(false)) {
                return Ok(());
            }
        }
        if (0..*self.frame_count as i32).contains(&frame_reg) {
            if let Some(frame) = self.frame_operand("HUMAN_LOOKTOFRAME", frame_reg)? {
                self.effect(
                    state,
                    RuntimeEffect::SetpieceOp {
                        op: SetpieceOpKind::HumanLookToFrame,
                        target: SetpieceTarget::ActorFrame(actor, frame),
                        arg0: i32::from(mode != 0),
                        arg1: 1,
                        arg2_bits: 0,
                    },
                )?;
            }
        } else {
            self.effect(
                state,
                RuntimeEffect::SetpieceOp {
                    op: SetpieceOpKind::HumanLookToFrame,
                    target: SetpieceTarget::Actor(actor),
                    arg0: 0,
                    arg1: 0,
                    arg2_bits: 0,
                },
            )?;
        }
        Ok(())
    }

    /// `CMD_HUMAN_THROWGRENADE` (`345`, `C_program.cpp:1723-1735, 7986-8012`):
    /// preserves the exact PC quirk (`angle < -45.0 => 45.0`, `> 80.0 => 80.0`).
    pub(super) fn dispatch_human_throw_grenade(
        &mut self,
        state: &mut ResetState,
    ) -> Result<(), RuntimeError> {
        let Some(&ExtendedParameter::HumanThrowGrenade {
            actor_reg,
            angle_deg,
            speed,
        }) = self.instructions.active()[state.program_counter as usize]
            .parameter
            .as_ref()
            .and_then(InstructionParameter::extended_parameter)
        else {
            return Err(RuntimeError::Domain(
                "HUMAN_THROWGRENADE parameters unavailable",
            ));
        };
        let clamped_angle = if angle_deg < -45.0 {
            45.0
        } else if angle_deg > 80.0 {
            80.0
        } else {
            angle_deg
        };
        if !(0..*self.actor_count as i32).contains(&actor_reg) {
            return Ok(());
        }
        let Some(actor) = self.actor_register(actor_reg) else {
            return Ok(());
        };
        if let Ok(world) = self.backend.lookup_world() {
            if matches!(world.is_human(actor), Ok(false)) {
                return Ok(());
            }
        }
        self.effect(
            state,
            RuntimeEffect::SetpieceOp {
                op: SetpieceOpKind::HumanThrowGrenade,
                target: SetpieceTarget::Actor(actor),
                arg0: clamped_angle.to_bits() as i32,
                arg1: 0,
                arg2_bits: speed.to_bits(),
            },
        )
    }

    /// `CMD_NPC_SHUTUP` (`379`, `C_program.cpp:8373-8376`):
    /// `arg0` = `valid_scream` (`1` when script arg `== 0`, `0` when `!= 0`);
    /// `arg1` = `shut_up` (`1` when script arg `!= 0`, `0` when `== 0`).
    pub(super) fn dispatch_npc_shutup(
        &mut self,
        state: &mut ResetState,
    ) -> Result<(), RuntimeError> {
        let value = self.value_at(state)?;
        self.effect(
            state,
            RuntimeEffect::SetpieceOp {
                op: SetpieceOpKind::NpcShutUp,
                target: SetpieceTarget::None,
                arg0: i32::from(value == 0),
                arg1: i32::from(value != 0),
                arg2_bits: 0,
            },
        )
    }

    /// `CMD_ENEMY_GETHOSTILESTATE` (`382`, `C_program.cpp:8400-8417`):
    /// writes `1.0` when `actor` is `ACTOR_ENTITY` whose base job is
    /// `AIACTION_NORMALFIGHT` in `NORMALFIGHT_STATE_WATCH`, `0.0` for any other
    /// `ACTOR_ENTITY`, or leaves the register untouched for non-entities.
    pub(super) fn dispatch_enemy_get_hostile_state(
        &mut self,
        state: &ResetState,
    ) -> Result<(), RuntimeError> {
        let [actor_reg, flt_reg] = self.pair_ints(state)?;
        if !(0..*self.actor_count as i32).contains(&actor_reg)
            || !(0..*self.float_count as i32).contains(&flt_reg)
        {
            return Ok(());
        }
        let Some(actor) = self.actor_register(actor_reg) else {
            return Ok(());
        };
        if let Some(hostile) = self.backend.script_enemy_hostile_state(actor)? {
            let slot = self
                .floats
                .as_deref_mut()
                .and_then(|bank| bank.get_mut(flt_reg as usize))
                .ok_or(RuntimeError::Domain(
                    "ENEMY_GETHOSTILESTATE float bank unavailable",
                ))?;
            *slot = if hostile { 1.0 } else { 0.0 };
        }
        Ok(())
    }

    /// `CMD_HUMAN_SHUTUP` (`383`, `C_program.cpp:8418-8427`):
    /// calls `((C_human *)actor)->SetShutUp(shut_up != 0)`.
    pub(super) fn dispatch_human_shutup(
        &mut self,
        state: &mut ResetState,
    ) -> Result<(), RuntimeError> {
        let [actor_reg, shut_up] = self.pair_ints(state)?;
        if !(0..*self.actor_count as i32).contains(&actor_reg) {
            return Ok(());
        }
        let Some(actor) = self.actor_register(actor_reg) else {
            return Ok(());
        };
        if let Ok(world) = self.backend.lookup_world() {
            if matches!(world.is_human(actor), Ok(false)) {
                return Ok(());
            }
        }
        self.effect(
            state,
            RuntimeEffect::SetpieceOp {
                op: SetpieceOpKind::HumanShutUp,
                target: SetpieceTarget::Actor(actor),
                arg0: i32::from(shut_up != 0),
                arg1: 0,
                arg2_bits: 0,
            },
        )
    }

    /// `CMD_ENTITY_ACTION_SIDELOOK` (`0x1017`, `jp_ai_entity.cpp:8493-8506, 10747-10776`)
    /// and `CMD_ENTITY_ACTION_BACKLOOK` (`0x1018`, `jp_ai_entity.cpp:8507-8518, 10777-10808`).
    /// Follows the exact native `command_state` + `ESCRIPTF_JOB_RUNNING` +
    /// `ESCRIPTF_JOB_DONE` / `ESCRIPTF_JOB_DONE2` event-job tail.
    pub(super) fn dispatch_entity_look_job(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
        owner: Option<ActorReferenceId>,
        mut process: crate::entity_actor::EntityProcessState,
    ) -> Result<Advance, RuntimeError> {
        use crate::ai_entity_core::{ESCRIPTF_JOB_DONE, ESCRIPTF_JOB_DONE2, ESCRIPTF_JOB_RUNNING};
        let pc = state.program_counter;
        let already_issued = self.flags.entity_command_state == Some(pc);
        if !already_issued {
            match opcode {
                0x1017 => {
                    let param = self
                        .instructions
                        .active()
                        .get(pc as usize)
                        .and_then(|instruction| instruction.parameter.as_ref())
                        .and_then(InstructionParameter::entity_parameter)
                        .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                    let actor_reg = param
                        .word(0)
                        .map(trim_ascii_whitespace)
                        .and_then(|trimmed| {
                            parse_indexed(trimmed, b"act")
                                .or_else(|| ascii_integer_prefix(trimmed).ok())
                        })
                        .unwrap_or(-1);
                    let duration_ms = param
                        .word(1)
                        .map(trim_ascii_whitespace)
                        .and_then(|w| ascii_integer_prefix(w).ok())
                        .unwrap_or(0);
                    if let Some(actor) = owner {
                        if (actor_reg as u32) < *self.actor_count {
                            if let Some(target_actor) = self.actor_register(actor_reg) {
                                process.process_flags |= ESCRIPTF_JOB_RUNNING;
                                self.backend
                                    .lookup_world()
                                    .map_err(RuntimeError::Lookup)?
                                    .store_entity_process_state(owner, &process)
                                    .map_err(RuntimeError::Lookup)?;
                                self.effect(
                                    state,
                                    RuntimeEffect::SetpieceOp {
                                        op: SetpieceOpKind::EntitySideLook,
                                        target: SetpieceTarget::ActorPair(actor, target_actor),
                                        arg0: duration_ms,
                                        arg1: 0,
                                        arg2_bits: 0,
                                    },
                                )?;
                                self.flags.entity_command_state = Some(pc);
                                process = self
                                    .backend
                                    .lookup_world()
                                    .map_err(RuntimeError::Lookup)?
                                    .load_entity_process_state(owner)
                                    .map_err(RuntimeError::Lookup)?;
                            }
                        }
                    }
                }
                0x1018 => {
                    // Native jp_ai_entity.cpp:10783 draws rnd(2) once before
                    // queueing AIACTION_HOSTILECOVERAGE with fixed 2000ms.
                    if let Some(mut source) = self.random_source.as_ref().cloned() {
                        let _ = source.next_raw();
                    }
                    if let Some(actor) = owner {
                        process.process_flags |= ESCRIPTF_JOB_RUNNING;
                        self.backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .store_entity_process_state(owner, &process)
                            .map_err(RuntimeError::Lookup)?;
                        self.effect(
                            state,
                            RuntimeEffect::SetpieceOp {
                                op: SetpieceOpKind::EntityBackLook,
                                target: SetpieceTarget::Actor(actor),
                                arg0: 2000,
                                arg1: 0,
                                arg2_bits: 0,
                            },
                        )?;
                        self.flags.entity_command_state = Some(pc);
                        process = self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .load_entity_process_state(owner)
                            .map_err(RuntimeError::Lookup)?;
                    }
                }
                _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
            }
        }
        if process.process_flags & ESCRIPTF_JOB_DONE != 0 {
            if process.process_flags & ESCRIPTF_JOB_DONE2 == 0 {
                return Ok(park_job(state));
            }
            process.process_flags &= !(ESCRIPTF_JOB_DONE2 | ESCRIPTF_JOB_RUNNING);
            self.flags.entity_command_state = None;
            self.backend
                .lookup_world()
                .map_err(RuntimeError::Lookup)?
                .store_entity_process_state(owner, &process)
                .map_err(RuntimeError::Lookup)?;
            return Ok(Advance::Next);
        }
        self.flags.entity_command_state = None;
        Ok(Advance::Next)
    }
}

fn park_job(state: &mut ResetState) -> Advance {
    state.continuation = 0;
    Advance::Stay
}
