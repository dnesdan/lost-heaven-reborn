//! A single event path for an idle actor and the program currently on the
//! dispatch stack. The latter is leased out of ActorWorld for the entire call.
#![forbid(unsafe_code)]

use super::{
    read_game_clock, ActorReferenceId, CProgram, FlowParameter, GameClockSource,
    InstructionParameter, InstructionStorage, Process, ProgramVtable, ResetState, RuntimeBackend,
    RuntimeError, RuntimeStage, SetEventOutcome, MAX_GOSUB_DEPTH,
};
use crate::actor_world::ACTSTATE_ACTIVE;
use crate::entity_actor::{EntityCallback, EntityProcessState};

/// Immediate control transfers. Only a self-targeted ForceScript borrows the
/// issuing program. Other actors still own (and must mutate) their programs.
pub enum ScriptControl<'a> {
    ForceScript {
        actor: ActorReferenceId,
        active: Option<ScriptEventProgram<'a>>,
    },
    RemoveDriver {
        car: ActorReferenceId,
    },
    UseDetector {
        detector: ActorReferenceId,
    },
    Brainwash {
        actor: ActorReferenceId,
    },
}

/// Borrow just the live program fields consulted by isFakeScript and SetEvent.
/// The clock is read after the return stack, PC and saved command time change.
pub struct ScriptEventProgram<'a> {
    instructions: &'a InstructionStorage,
    pc: &'a mut u32,
    priority_bits: &'a mut u32,
    stack: &'a mut Vec<u32>,
    command_time: &'a mut u32,
    event_command_time: &'a mut u32,
    event_time: &'a mut u32,
    clock: &'a Option<GameClockSource>,
    stage: &'a mut RuntimeStage,
}

impl CProgram {
    pub(crate) fn event_program(&mut self) -> Result<Option<ScriptEventProgram<'_>>, String> {
        self.event_program_for(None)
    }

    fn event_program_for(
        &mut self,
        suspended: Option<super::SessionCommand>,
    ) -> Result<Option<ScriptEventProgram<'_>>, String> {
        if let Some(call) = suspended {
            call.validate(self)
                .map_err(|error| format!("SetEvent caller: {error:?}"))?;
        }
        let Some(runtime) = &mut self.runtime else {
            return Ok(None);
        };
        match runtime.stage {
            RuntimeStage::Done => return Ok(None),
            RuntimeStage::Ready => {}
            RuntimeStage::ProcessInterrupted if suspended.is_some() => {}
            _ => return Err("runtime not ready for event".into()),
        }
        let fields = &mut runtime.fields;
        Ok(Some(ScriptEventProgram {
            instructions: &runtime.instructions,
            pc: &mut fields.scheduler.program_counter,
            priority_bits: &mut fields.command_budget_bits,
            stack: &mut fields.gosub_stack,
            command_time: &mut fields.command_time,
            event_command_time: &mut fields.event_command_time,
            event_time: &mut fields.event_time,
            clock: &fields.game_clock,
            stage: &mut runtime.stage,
        }))
    }

    pub(crate) fn set_actor_event(
        &mut self,
        id: i32,
        process: Option<&mut EntityProcessState>,
        suspended: Option<super::SessionCommand>,
    ) -> Result<SetEventOutcome, String> {
        let Some(mut view) = self.event_program_for(suspended)? else {
            return Ok(SetEventOutcome::NoEvent);
        };
        let outcome = match process {
            Some(process) => view.set_entity_event(id, process)?,
            None => view.set_event(id, || Ok(()))?,
        };
        if let (Some(call), SetEventOutcome::Started) = (suspended, &outcome) {
            let entry = *view.pc;
            self.runtime
                .as_mut()
                .expect("validated caller")
                .session_event = Some((call, entry));
        }
        Ok(outcome)
    }

    /// Program-only entry. ActorWorld supplies the entity callback and the
    /// final SetActState when dispatching to an actor's embedded program.
    pub fn try_set_event(&mut self, event_id: i32) -> Result<SetEventOutcome, String> {
        match self.event_program()? {
            Some(mut program) => program.set_event(event_id, || Ok(())),
            None => Ok(SetEventOutcome::NoEvent),
        }
    }
}

impl ScriptEventProgram<'_> {
    pub(crate) fn ai_priority(&self) -> f32 {
        f32::from_bits(*self.priority_bits)
    }

    pub(crate) fn begin_ai(
        &mut self,
        process: &mut EntityProcessState,
    ) -> Result<SetEventOutcome, String> {
        self.set_entity_event(super::event_parameters::EVENT_ENEMY_TO_AI, process)
    }

    /// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:11943-11973. Only the
    /// literal, nonempty loop back to this LABEL qualifies. A PC beyond the
    /// instruction bank also clears C_program's priority (not ai_state_priority).
    pub(crate) fn is_fake_script(&mut self) -> Result<bool, String> {
        let code = self.instructions.active();
        let pc = *self.pc as usize;
        let Some(instruction) = code.get(pc) else {
            *self.priority_bits = 0;
            return Ok(true);
        };
        let start = match instruction.opcode {
            0 => Some(pc),
            4 => pc.checked_sub(1),
            1 => pc.checked_sub(2),
            _ => None,
        };
        let Some([label, wait, jump]) = start.and_then(|i| code.get(i..i + 3)) else {
            return Ok(false);
        };
        if (label.opcode, wait.opcode, jump.opcode) != (0, 4, 1) {
            return Ok(false);
        }
        let Some(FlowParameter::Goto(branch)) = jump
            .parameter
            .as_ref()
            .and_then(InstructionParameter::flow_parameter)
        else {
            return Err("isFakeScript: missing GOTO operand".into());
        };
        if branch.label.is_empty() {
            return Ok(false);
        }
        let Some(FlowParameter::Label(name)) = label
            .parameter
            .as_ref()
            .and_then(InstructionParameter::flow_parameter)
        else {
            return Err("isFakeScript: missing LABEL operand".into());
        };
        Ok(branch.label.eq_ignore_ascii_case(name))
    }

    pub(crate) fn set_entity_event(
        &mut self,
        id: i32,
        process: &mut EntityProcessState,
    ) -> Result<SetEventOutcome, String> {
        self.set_event(id, || {
            process.call_back(EntityCallback::EventBegin);
            Ok(())
        })
    }

    /// C_program::SetEvent, Game.exe RVA 0x6cd90. See mafia-re 2a0d9f5
    /// game/mission/C_program.cpp:2797-2827, game/mission/C_program.h:429-433,804.
    /// Keep the host stack limit. Native entries are unsigned 16-bit words.
    fn set_event(
        &mut self,
        id: i32,
        begin: impl FnOnce() -> Result<(), String>,
    ) -> Result<SetEventOutcome, String> {
        let found = self.instructions.active().iter().rposition(|instruction| {
            instruction.opcode == 73
                && instruction
                    .parameter
                    .as_ref()
                    .and_then(InstructionParameter::event_parameter)
                    .and_then(|event| event.id())
                    == Some(id)
        });
        let Some(entry) = found else {
            return Ok(SetEventOutcome::NoEvent);
        };
        if self.stack.iter().any(|ret| ret & 0x8000 != 0) {
            return Ok(SetEventOutcome::Busy);
        }
        if self.stack.len() >= MAX_GOSUB_DEPTH {
            return Err("gosub stack overflow".into());
        }
        begin()?;
        self.stack.push((*self.pc & 0x3fff) | 0xc000);
        *self.pc = entry as u32;
        *self.event_command_time = *self.command_time;
        *self.event_time = read_game_clock(self.clock).map_err(|error| {
            *self.stage = RuntimeStage::ProcessInterrupted;
            format!("{error:?}")
        })?;
        *self.command_time = 0;
        Ok(SetEventOutcome::Started)
    }
}

fn entity_callback<B: RuntimeBackend>(
    backend: &mut B,
    owner: Option<ActorReferenceId>,
    action: EntityCallback,
) -> Result<(), RuntimeError> {
    let world = backend.lookup_world().map_err(RuntimeError::Lookup)?;
    let mut process = world
        .load_entity_process_state(owner)
        .map_err(RuntimeError::Lookup)?;
    process.call_back(action);
    world
        .store_entity_process_state(owner, &process)
        .map_err(RuntimeError::Lookup)
}

impl<B: RuntimeBackend> Process<'_, B> {
    /// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:9830-9846, checked against
    /// Game.exe SHA-256 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27,
    /// REA ev_de8ea02106 RVAs 0x11fde6-0x11fe13. NEXT skips the held
    /// command inside this dispatch. An event defers the skip until RETURN.
    pub(super) fn consume_entity_next(
        &mut self,
        state: &mut ResetState,
    ) -> Result<(), RuntimeError> {
        use crate::ai_entity_core::{ESCRIPTF_JOB_DONE, ESCRIPTF_NEXT};
        let world = self.backend.lookup_world().map_err(RuntimeError::Lookup)?;
        let owner = *self.owner;
        let flags = world
            .load_entity_process_state(owner)
            .map_err(RuntimeError::Lookup)?
            .process_flags;
        if flags & (ESCRIPTF_NEXT | ESCRIPTF_JOB_DONE) != ESCRIPTF_NEXT {
            return Ok(());
        }
        super::Advance::Next.apply(state, self.last_pc, self.elapsed, self.command_time, 0);
        let mut process = world
            .load_entity_process_state(owner)
            .map_err(RuntimeError::Lookup)?;
        process.process_flags &= !ESCRIPTF_NEXT;
        world
            .store_entity_process_state(owner, &process)
            .map_err(RuntimeError::Lookup)?;
        // The native switch reads the new slot without a second bounds
        // check. Keep its effects but refuse to read beyond owned storage.
        if state.program_counter as usize >= self.instructions.active().len() {
            return Err(RuntimeError::Domain("entity NEXT beyond instruction bank"));
        }
        Ok(())
    }

    fn active_event_program<'a>(
        &'a mut self,
        state: &'a mut ResetState,
    ) -> (ScriptEventProgram<'a>, &'a mut B) {
        (
            ScriptEventProgram {
                instructions: self.instructions,
                pc: &mut state.program_counter,
                priority_bits: self.command_budget_bits,
                stack: self.gosub_stack,
                command_time: self.command_time,
                event_command_time: self.event_command_time,
                event_time: self.event_time,
                clock: self.game_clock,
                stage: self.stage,
            },
            self.backend,
        )
    }

    /// ForceAI can enter ENEMY_TO_AI on this same leased program before
    /// the ordinary entity NextCommand tail (mafia-re 2a0d9f5
    /// game/ai/jp_ai_entity.cpp:11311-11321,11910-11915).
    pub(super) fn dispatch_officer_arrest(
        &mut self,
        state: &mut ResetState,
    ) -> Result<super::Advance, RuntimeError> {
        let officer = self.owner.ok_or(RuntimeError::Domain(
            "ENEMY_ARREST_PLAYER without entity owner",
        ))?;
        let (active, backend) = self.active_event_program(state);
        backend.script_officer_arrest(officer, active)?;
        Ok(super::Advance::EntityNext)
    }

    /// mafia-re 2a0d9f5 game/mission/C_program.cpp:4579-4586,5671-5678.
    /// Both guards use the signed count before touching a slot. The ordinary
    /// NextCommand tail runs on the then-current PC, even after a self-event.
    pub(super) fn dispatch_control(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
    ) -> Result<(), RuntimeError> {
        let register = self.value_at(state)?;
        let Some(actor) =
            super::presentation::reference(register, *self.actor_count, self.actors.as_deref())?
        else {
            return Ok(());
        };
        if opcode == 172 {
            return self
                .backend
                .script_control(ScriptControl::RemoveDriver { car: actor });
        }
        if self.vtable == ProgramVtable::Entity && *self.owner == Some(actor) {
            let (program, backend) = self.active_event_program(state);
            backend.script_control(ScriptControl::ForceScript {
                actor,
                active: Some(program),
            })
        } else {
            self.backend.script_control(ScriptControl::ForceScript {
                actor,
                active: None,
            })
        }
    }

    pub(super) fn set_event_target(
        &mut self,
        state: &mut ResetState,
        actor: ActorReferenceId,
        id: i32,
    ) -> Result<bool, RuntimeError> {
        let entity = self.vtable == ProgramVtable::Entity;
        if *self.owner != Some(actor) || !(entity || self.vtable == ProgramVtable::Detector) {
            return self
                .backend
                .set_program_event(actor, id)
                .map_err(RuntimeError::Lookup);
        }
        let (mut program, backend) = self.active_event_program(state);
        let outcome = program
            .set_event(id, || {
                if entity {
                    entity_callback(backend, Some(actor), EntityCallback::EventBegin)
                        .map_err(|error| format!("{error:?}"))?;
                }
                Ok(())
            })
            .map_err(RuntimeError::Effect)?;
        if outcome == SetEventOutcome::Started {
            backend
                .set_actor_act_state(actor, ACTSTATE_ACTIVE)
                .map_err(RuntimeError::Lookup)?;
        }
        Ok(outcome != SetEventOutcome::Busy)
    }

    /// mafia-re 2a0d9f5 game/mission/C_program.cpp:3094-3103. The callback
    /// runs before the pop, so a failed binding keeps the return command.
    pub(super) fn end_entity_event(&mut self) -> Result<(), RuntimeError> {
        if self.vtable == ProgramVtable::Entity {
            entity_callback(self.backend, *self.owner, EntityCallback::EventEnd)?;
        }
        Ok(())
    }
}
