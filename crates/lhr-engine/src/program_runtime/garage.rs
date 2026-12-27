//! Garage instructions in C_program::Process (GAME RVA 0x6d3b0).
//! The script owns its registers. The mission owner supplies the actual cars,
//! profile, database and garage before NextCommand.
#![forbid(unsafe_code)]

use super::menu::ScriptMenuKind;
use super::{
    ActorReferenceId, ExtendedParameter, GarageManagerTicket, InstructionParameter, Process,
    ResetState, RuntimeBackend, RuntimeError, RuntimeReferenceSlot,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScriptGarageCommand {
    AddCar(ActorReferenceId),
    AddByIndex {
        index: u32,
        color: u32,
        level: u32,
    },
    RemoveCar(ActorReferenceId),
    Manager {
        ticket: GarageManagerTicket,
        owner: Option<ActorReferenceId>,
        pc: u32,
    },
    EnableSteal(u8),
    FreerideEnableCar(u8),
    SetFreeride(u32),
    CanSteal {
        actor: ActorReferenceId,
        destination_in_range: bool,
    },
    AddLastStolen,
    ShowResults,
    ProtectCar(ActorReferenceId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptGarageResult {
    Complete,
    /// None is the original non-car or invalid destination guard.
    CanSteal(Option<bool>),
    WaitingForManager,
}

impl<B: RuntimeBackend> Process<'_, B> {
    fn garage_actor(&self, register: i32) -> Result<Option<ActorReferenceId>, RuntimeError> {
        if !(0..*self.actor_count as i32).contains(&register) {
            return Ok(None);
        }
        match self
            .actors
            .as_deref()
            .and_then(|bank| bank.get(register as usize))
        {
            Some(RuntimeReferenceSlot::Empty) => Ok(None),
            Some(RuntimeReferenceSlot::Reference(actor)) => Ok(Some(*actor)),
            _ => Err(RuntimeError::Domain("garage actor register unavailable")),
        }
    }

    /// mafia-re 2a0d9f5 game/mission/C_program.cpp:4458-4517,4834-4837,
    /// 6000-6009,6124-6131,8058-8065. Only an out-of-range register picks
    /// the current player's car. A valid null register suppresses that read.
    pub(super) fn dispatch_garage(
        &mut self,
        state: &ResetState,
        opcode: u32,
    ) -> Result<(), RuntimeError> {
        use ScriptGarageCommand::*;
        let command = match opcode {
            89 | 91 => {
                let register = self.value_at(state)?;
                let car = if (0..*self.actor_count as i32).contains(&register) {
                    self.garage_actor(register)?
                } else if let Some(player) = self.backend.script_player()? {
                    self.backend
                        .lookup_world()
                        .and_then(|world| world.human_car(player))
                        .map_err(RuntimeError::Lookup)?
                        .ok_or(RuntimeError::Domain("garage player is not human"))?
                } else {
                    None
                };
                let Some(car) = car else { return Ok(()) };
                if opcode == 89 {
                    AddCar(car)
                } else {
                    RemoveCar(car)
                }
            }
            90 => {
                let words = self.instructions.active()[state.program_counter as usize]
                    .parameter
                    .as_ref()
                    .and_then(InstructionParameter::remaining_parameter)
                    .ok_or(RuntimeError::Domain("garage index parameters unavailable"))?
                    .values();
                let &[Some(index), Some(color), Some(level)] = words else {
                    return Err(RuntimeError::Domain("garage index requires three words"));
                };
                AddByIndex {
                    index: index as u32,
                    color: color as u32,
                    level: level as u32,
                }
            }
            // Both PC calls fold to the empty function at GAME VA 0x4aabe0.
            // mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:2972-2980.
            92 | 93 => return Ok(()),
            94 => {
                let ticket = self.flags.script_menu.clone().unwrap_or_else(|| {
                    GarageManagerTicket::new(
                        ScriptMenuKind::Garage,
                        *self.owner,
                        state.program_counter,
                    )
                });
                let result = self.backend.script_garage(Manager {
                    ticket: ticket.clone(),
                    owner: *self.owner,
                    pc: state.program_counter,
                })?;
                self.flags.script_menu = match result {
                    ScriptGarageResult::WaitingForManager => Some(ticket),
                    ScriptGarageResult::Complete => None,
                    _ => return Err(RuntimeError::Domain("invalid garage manager response")),
                };
                return Ok(());
            }
            111 | 380 => {
                let Some(ExtendedParameter::CarPermissionLetter(letter)) =
                    self.instructions.active()[state.program_counter as usize]
                        .parameter
                        .as_ref()
                        .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain("car permission letter unavailable"));
                };
                if opcode == 111 {
                    EnableSteal(*letter)
                } else {
                    FreerideEnableCar(*letter)
                }
            }
            200 => {
                let [source, destination] = self.pair_ints(state)?;
                let Some(actor) = self.garage_actor(source)? else {
                    return Ok(());
                };
                // The native guard still reaches GetType on a non-null
                // actor before considering the float register bounds.
                let ScriptGarageResult::CanSteal(value) = self.backend.script_garage(CanSteal {
                    actor,
                    destination_in_range: (0..*self.float_count as i32).contains(&destination),
                })?
                else {
                    return Err(RuntimeError::Domain("invalid garage steal response"));
                };
                if let Some(allowed) = value {
                    let slot = self
                        .floats
                        .as_deref_mut()
                        .and_then(|bank| bank.get_mut(destination as usize))
                        .ok_or(RuntimeError::Domain("garage float register unavailable"))?;
                    *slot = if allowed { 1.0 } else { 0.0 };
                }
                return Ok(());
            }
            201 => AddLastStolen,
            202 => ShowResults,
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:7514-7520.
            // Preserve all bits of the signed parameter passed as a uint.
            312 => SetFreeride(self.value_at(state)? as u32),
            355 => {
                let Some(car) = self.garage_actor(self.value_at(state)?)? else {
                    return Ok(());
                };
                ProtectCar(car)
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        };
        match self.backend.script_garage(command)? {
            ScriptGarageResult::Complete => Ok(()),
            _ => Err(RuntimeError::Domain("invalid garage command response")),
        }
    }
}
