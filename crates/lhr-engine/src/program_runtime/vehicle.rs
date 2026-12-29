//! Vehicle instructions in C_program::Process (GAME RVA 0x6d3b0).
//! The instruction reads its own registers. The mission binding validates the
//! referenced live actors and applies the command before NextCommand.
#![forbid(unsafe_code)]

use super::{
    ftol_low_word, ActorReferenceId, ExtendedParameter, InstructionParameter, Process, ResetState,
    RuntimeBackend, RuntimeEffect, RuntimeError, SetpieceOpKind, SetpieceTarget,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptLightMode {
    Off,
    On,
    Projected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptCarLight {
    Main(ScriptLightMode),
    Light(ScriptLightMode),
    Left(ScriptLightMode),
    Right(ScriptLightMode),
    IndicatorsOff { automatic: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptVehicleCommand {
    /// Keep unresolved registers in the existing seat-request diagnostic.
    ForceSeat {
        human: Option<ActorReferenceId>,
        car: Option<ActorReferenceId>,
        seat: i32,
    },
    DestroyMotor {
        car: ActorReferenceId,
        enabled: bool,
    },
    EnableUse {
        car: ActorReferenceId,
        enabled: bool,
    },
    Explosion {
        car: ActorReferenceId,
    },
    Invisible {
        car: ActorReferenceId,
        hidden: bool,
    },
    Lights {
        car: ActorReferenceId,
        command: ScriptCarLight,
    },
    Lock {
        car: ActorReferenceId,
        owner: Option<ActorReferenceId>,
        all: bool,
        lock: bool,
    },
    MustSteal {
        car: ActorReferenceId,
        enabled: bool,
    },
    SetAxis {
        car: ActorReferenceId,
    },
    SetLevel {
        car: ActorReferenceId,
        level: i32,
    },
    SetSeatUse {
        car: ActorReferenceId,
        seat: i32,
        enabled: bool,
    },
    ShowDamage {
        car: ActorReferenceId,
        show: bool,
    },
    SwitchShowEnergy {
        car: ActorReferenceId,
        selector: i32,
    },
}

impl<B: RuntimeBackend> Process<'_, B> {
    pub(super) fn vehicle_command(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
    ) -> Result<(), RuntimeError> {
        use ScriptVehicleCommand::*;
        let actor = |reg: i32| -> Result<Option<ActorReferenceId>, RuntimeError> {
            if !(0..*self.actor_count as i32).contains(&reg) {
                return Ok(None);
            }
            self.actors
                .as_deref()
                .and_then(|bank| bank.get(reg as usize))
                .ok_or(RuntimeError::Domain("vehicle actor register unavailable"))?
                .reference()
                .map(|value| value.copied())
                .map_err(|_| RuntimeError::Domain("vehicle actor register uninitialized"))
        };
        let parameter = self
            .instructions
            .active()
            .get(state.program_counter as usize)
            .and_then(|instruction| instruction.parameter.as_ref());
        let command = match opcode {
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:3900-3914.
            // The zero is observable even when a subsequent live read fails.
            58 => {
                let [source, destination] = self.pair_ints(state)?;
                if !(0..*self.float_count as i32).contains(&destination) {
                    return Ok(());
                }
                let slot = self
                    .floats
                    .as_deref_mut()
                    .and_then(|bank| bank.get_mut(destination as usize))
                    .ok_or(RuntimeError::Domain("vehicle float register unavailable"))?;
                *slot = 0.0;
                if let Some(car) = actor(source)? {
                    if let Some(energy) = self
                        .backend
                        .lookup_world()
                        .and_then(|world| world.car_energy(car))
                        .map_err(RuntimeError::Lookup)?
                    {
                        *slot = energy;
                    }
                }
                return Ok(());
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:4705-4727,8512-8525.
            // SetEnterProtect1 sets the bit on a nonzero argument. The
            // allowed-seat mask uses one for enabled despite the opcode name.
            106 | 387 => {
                let words = parameter
                    .and_then(InstructionParameter::remaining_parameter)
                    .ok_or(RuntimeError::Domain("vehicle parameters unavailable"))?
                    .values();
                let &[Some(first), Some(second), Some(third)] = words else {
                    return Err(RuntimeError::Domain(
                        "vehicle instruction requires three words",
                    ));
                };
                if opcode == 106 {
                    ForceSeat {
                        human: actor(first)?,
                        car: actor(second)?,
                        seat: third,
                    }
                } else {
                    let Some(car) = actor(first)? else {
                        return Ok(());
                    };
                    SetSeatUse {
                        car,
                        seat: second,
                        enabled: third != 0,
                    }
                }
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:5639-5646,8594-8601.
            169 | 392 => {
                let Some(car) = actor(self.value_at(state)?)? else {
                    return Ok(());
                };
                if opcode == 169 {
                    if self.backend.supports_car_explosion_session() {
                        return Err(RuntimeError::CarExplosionRequiresSession {
                            issuer: *self.owner,
                            pc: state.program_counter,
                            car,
                        });
                    }
                    Explosion { car }
                } else {
                    SetAxis { car }
                }
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:5869-5991.
            193..=197 => {
                let [reg, value] = self.pair_ints(state)?;
                let Some(car) = actor(reg)? else {
                    return Ok(());
                };
                let mode = match value {
                    1 => ScriptLightMode::On,
                    2 => ScriptLightMode::Projected,
                    _ => ScriptLightMode::Off,
                };
                let command = match opcode {
                    193 => ScriptCarLight::Main(mode),
                    194 => ScriptCarLight::Light(mode),
                    195 => ScriptCarLight::Left(mode),
                    196 => ScriptCarLight::Right(mode),
                    _ => ScriptCarLight::IndicatorsOff {
                        automatic: value != 0,
                    },
                };
                Lights { car, command }
            }
            // mafia-re game/mission/C_program.cpp:6019-6030 (CAR_SETPROJECTOR).
            199 => {
                let Some(&ExtendedParameter::VectorSet {
                    start: actor_reg,
                    value,
                }) = parameter.and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "CAR_SETPROJECTOR parameters unavailable",
                    ));
                };
                let Some(car) = actor(actor_reg)? else {
                    return Ok(());
                };
                if let Ok(world) = self.backend.lookup_world() {
                    if matches!(world.is_car(car), Ok(false)) {
                        return Ok(());
                    }
                }
                return self.effect(
                    state,
                    RuntimeEffect::SetpieceOp {
                        op: SetpieceOpKind::CarSetProjector,
                        target: SetpieceTarget::Actor(car),
                        arg0: value[0].to_bits() as i32,
                        arg1: value[1].to_bits() as i32,
                        arg2_bits: value[2].to_bits(),
                    },
                );
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:6557-6579.
            // The game player can differ from either player lookup slot.
            // A missing player leaves the old value in the destination.
            238 => {
                let [source, destination] = self.pair_ints(state)?;
                let Some(car) = actor(source)? else {
                    return Ok(());
                };
                let is_car = self
                    .backend
                    .lookup_world()
                    .and_then(|world| world.is_car(car))
                    .map_err(RuntimeError::Lookup)?;
                if !is_car || !(0..*self.float_count as i32).contains(&destination) {
                    return Ok(());
                }
                let Some(player) = self.backend.script_player()? else {
                    return Ok(());
                };
                let stealing = self
                    .backend
                    .lookup_world()
                    .and_then(|world| world.stealing_car(player))
                    .map_err(RuntimeError::Lookup)?;
                let slot = self
                    .floats
                    .as_deref_mut()
                    .and_then(|bank| bank.get_mut(destination as usize))
                    .ok_or(RuntimeError::Domain("vehicle float register unavailable"))?;
                *slot = if stealing == Some(car) { 1.0 } else { 0.0 };
                return Ok(());
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:7564-7572.
            // CalmVehicle updates the frame's sector. Borrow the current
            // mission scene along with the actor and collision owners.
            315 => {
                let Some(car) = actor(self.value_at(state)?)? else {
                    return Ok(());
                };
                return self.effect(
                    state,
                    RuntimeEffect::SceneObject(super::ScriptObjectCommand::CalmCar { car }),
                );
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:7765-7786.
            337 => {
                let [source, destination] = self.pair_ints(state)?;
                let Some(human) = actor(source)? else {
                    return Ok(());
                };
                if !(0..*self.float_count as i32).contains(&destination) {
                    return Ok(());
                }
                if let Some(seat) = self.backend.script_human_seat_index(human)? {
                    let slot = self
                        .floats
                        .as_deref_mut()
                        .and_then(|bank| bank.get_mut(destination as usize))
                        .ok_or(RuntimeError::Domain("vehicle float register unavailable"))?;
                    *slot = seat as f32;
                    crate::native_precision::record_binary32_store(f64::from(seat), *slot);
                }
                return Ok(());
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:7944-7954.
            343 => {
                let [source, destination] = self.pair_ints(state)?;
                let Some(car) = actor(source)? else {
                    return Ok(());
                };
                if !(0..*self.float_count as i32).contains(&destination) {
                    return Ok(());
                }
                if let Some(seats) = self.backend.script_car_seat_count(car)? {
                    let slot = self
                        .floats
                        .as_deref_mut()
                        .and_then(|bank| bank.get_mut(destination as usize))
                        .ok_or(RuntimeError::Domain("vehicle float register unavailable"))?;
                    *slot = seats as f32;
                    crate::native_precision::record_binary32_store(seats as f64, *slot);
                }
                return Ok(());
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:8013-8020.
            348 => {
                let [reg, value] = self.pair_ints(state)?;
                let Some(car) = actor(reg)? else {
                    return Ok(());
                };
                return self.effect(
                    state,
                    RuntimeEffect::CarUnbreakable {
                        car,
                        unbreakable: value != 0,
                    },
                );
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:8342-8349.
            376 => {
                let Some(car) = actor(self.value_at(state)?)? else {
                    return Ok(());
                };
                return self.effect(state, RuntimeEffect::CarRepair { car });
            }
            // mafia-re game/mission/C_program.cpp:8386-8398 (GETCARLINENUMFROMTABLE).
            381 => {
                let [source, destination] = self.pair_ints(state)?;
                let Some(car) = actor(source)? else {
                    return Ok(());
                };
                if !(0..*self.float_count as i32).contains(&destination) {
                    return Ok(());
                }
                if let Ok(world) = self.backend.lookup_world() {
                    if matches!(world.is_car(car), Ok(false)) {
                        return Ok(());
                    }
                }
                if let Some(idx) = self.backend.script_car_table_line(car)? {
                    let slot = self
                        .floats
                        .as_deref_mut()
                        .and_then(|bank| bank.get_mut(destination as usize))
                        .ok_or(RuntimeError::Domain(
                            "GETCARLINENUMFROMTABLE float register unavailable",
                        ))?;
                    *slot = idx as f32;
                }
                return Ok(());
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:8172-8185.
            // An invalid float register selects level zero. An admitted
            // register still needs its live bank. Use the VM's PC _ftol.
            363 => {
                let Some(ExtendedParameter::CarSetActLevel { actor_reg, level }) =
                    parameter.and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain("car driving level unavailable"));
                };
                let Some(car) = actor(*actor_reg)? else {
                    return Ok(());
                };
                let level = if level.register == -1
                    || (0..*self.float_count as i32).contains(&level.register)
                {
                    ftol_low_word(self.resolve_float(level.register, level.value)?)
                } else {
                    0
                };
                SetLevel { car, level }
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:4720-4727,5328-5336,
            // 5992-5999,6228-6238,7433-7453,7723-7748.
            107 | 140 | 198 | 214 | 303 | 304 | 330 | 331 => {
                let [reg, value] = self.pair_ints(state)?;
                let Some(car) = actor(reg)? else {
                    return Ok(());
                };
                let on = value != 0;
                match opcode {
                    107 => DestroyMotor { car, enabled: on },
                    140 => EnableUse { car, enabled: on },
                    198 => MustSteal { car, enabled: on },
                    214 => ShowDamage { car, show: on },
                    303 => Invisible { car, hidden: on },
                    304 => SwitchShowEnergy {
                        car,
                        selector: value,
                    },
                    _ => Lock {
                        car,
                        owner: *self.owner,
                        all: opcode == 331,
                        lock: on,
                    },
                }
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        };
        self.effect(state, RuntimeEffect::Vehicle(command))
    }
}
