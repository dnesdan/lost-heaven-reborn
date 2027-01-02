//! Decomposed `C_entity::Process` owner-command dispatch (`GAME 0x51fda0`).
#![forbid(unsafe_code)]

use super::*;

/// C_entity::DecodeParams yes/no word decoding shared by the SHUT_UP,
/// NAPRDELIVAUTE and FOLLOWPLAYER arms. "yes" decodes to 1, "no" to 0; any
/// other admitted word is fail-closed to 0 (the native fallthrough keeps an
/// incidentally matching value there, which no shipped line exercises).
fn decode_entity_yes_no(word: &[u8]) -> u32 {
    u32::from(word.eq_ignore_ascii_case(b"yes"))
}

/// C_entity::DecodeParams NAPRDELIVAUTE/FOLLOWPLAYER word decoding, including
/// the native fallthrough: "yes" stores 1, "no" stores 0, any other admitted
/// word keeps the preseeded 1.
fn decode_entity_yes_no_other(word: &[u8]) -> u32 {
    if word.eq_ignore_ascii_case(b"yes") {
        1
    } else if word.eq_ignore_ascii_case(b"no") {
        0
    } else {
        1
    }
}

/// C_entity::DecodeParams VIDIM word decoding: the comparator maps "0" and
/// "<|>" to 1.0 and everything else to 0.0, and the Process compares the
/// float bits, so only 0.0 clears the blind bit while the 1 branch is dead
/// by decode. Both stages are mirrored exactly.
fn decode_entity_vidim_bits(word: &[u8]) -> u32 {
    if word.eq_ignore_ascii_case(b"0") || word.eq_ignore_ascii_case(b"<|>") {
        0x3f800000
    } else {
        0
    }
}

/// C_entity::DecodeParams SETSTATE keyword mapping (jp_ai_entity.cpp:8708-8750).
fn decode_entity_setstate_keyword(word: &[u8]) -> (u32, u32) {
    if word.eq_ignore_ascii_case(b"sleep") {
        (0, 2)
    } else if word.eq_ignore_ascii_case(b"freeze") {
        (4, 1)
    } else if word.eq_ignore_ascii_case(b"runaway") {
        (4, 0)
    } else if word.eq_ignore_ascii_case(b"hostile") {
        (2, 2)
    } else if word.eq_ignore_ascii_case(b"search") {
        (2, 0)
    } else {
        (0, 0)
    }
}

/// C_entity::DecodeParams LOCKSTATE keyword mapping (jp_ai_entity.cpp:8765-8810).
fn decode_entity_lockstate_keyword(word: &[u8]) -> (u32, u32) {
    if word.eq_ignore_ascii_case(b"fight_dogfight") {
        (3, 0)
    } else if word.eq_ignore_ascii_case(b"fight_guard") {
        (3, 6)
    } else if word.eq_ignore_ascii_case(b"fight_guard_stand") {
        (3, 7)
    } else if word.eq_ignore_ascii_case(b"fight_guard_nohostile") {
        (3, 5)
    } else if word.eq_ignore_ascii_case(b"panic_freeze") {
        (4, 1)
    } else if word.eq_ignore_ascii_case(b"panic_runaway") {
        (4, 0)
    } else if word.eq_ignore_ascii_case(b"hostile_hostile") {
        (2, 2)
    } else if word.eq_ignore_ascii_case(b"hostile_search") {
        (2, 0)
    } else {
        (0, 0)
    }
}

impl<B: RuntimeBackend> Process<'_, B> {
    /// C_entity::Process owner-command dispatch (GAME 0x51fda0) for the
    /// commands whose effects are fully evidenced: WAIT parks on the flag
    /// protocol, VIDIM/SHUT_UP/NAPRDELIVAUTE/FOLLOWPLAYER apply their words.
    /// The actor stays the authoritative state owner: every value is loaded
    /// through the lookup backend and round-tripped back after the command.
    /// Host orders publish the live movement and speech flags during
    /// dispatch, including before a WAIT inside the same command block.
    pub(super) fn dispatch_entity(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
    ) -> Result<Advance, RuntimeError> {
        let owner = *self.owner;
        let world = self.backend.lookup_world().map_err(RuntimeError::Lookup)?;
        let process = world
            .load_entity_process_state(owner)
            .map_err(RuntimeError::Lookup)?;
        match opcode {
            0x1000 | 0x1001 | 0x1003 | 0x100b | 0x100d | 0x1013 | 0x1015 | 0x1017 | 0x1018
            | 0x101b | 0x101c | 0x101e | 0x101f | 0x1020 => {
                self.dispatch_entity_movement(state, opcode, owner, process)
            }
            0x1019 | 0x101d | 0x1021 | 0x1022 | 0x1023 | 0x1025 | 0x1026 | 0x1035 => {
                self.dispatch_entity_combat(state, opcode, owner, process)
            }
            0x102a | 0x102b | 0x102c | 0x1036 | 0x1037 | 0x1038 => {
                self.dispatch_entity_groups(state, opcode, owner, process)
            }
            0x1004 | 0x101a | 0x1030 | 0x1031 | 0x1034 | 0x103a | 0x103b | 0x103c | 0x103d
            | 0x103e | 0x103f => self.dispatch_entity_flags(state, opcode, owner, process),
            _ => Err(RuntimeError::UnsupportedCommand(opcode)),
        }
    }

    fn dispatch_entity_movement(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
        owner: Option<ActorReferenceId>,
        mut process: crate::entity_actor::EntityProcessState,
    ) -> Result<Advance, RuntimeError> {
        match opcode {
            0x1000 => {
                // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8018,9848.
                // Game.exe RVAs 0x11fe33-0x11ff5a: test the signed register
                // bound and the full converted -1 before FindNodeID(u16).
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let word0 = param.word(0).ok_or(RuntimeError::Domain(
                    "current entity move target unavailable",
                ))?;
                let run = param
                    .word(1)
                    .is_some_and(|w| w.eq_ignore_ascii_case(b"run"));
                let mut buf = word0.to_vec();
                buf.push(0);
                let operand = flow_parameters::decode_flow_operand(&mut buf)
                    .map_err(|error| RuntimeError::Parameter(error.to_string()))?
                    .ok_or(RuntimeError::Domain("invalid MOVE operand"))?;
                if operand.register >= *self.float_count as i32 {
                    return Ok(Advance::Next);
                }
                let value = if operand.register < 0 {
                    operand.value
                } else {
                    self.resolve_float(operand.register, operand.value)?
                };
                if !(-2_147_483_648.0..2_147_483_648.0).contains(&value) {
                    return Err(RuntimeError::Domain(
                        "MOVE node outside signed integer range",
                    ));
                }
                let node_id = value as i32;
                if node_id == -1 {
                    return Ok(Advance::Next);
                }
                let actor = owner.ok_or(RuntimeError::Domain("MOVE without entity owner"))?;
                // Host scheduling in place of the native ForceAI/ScriptSwitch
                // round trip. Adjacent MOVE instructions must visit both
                // points. Leave the second on the VM until the first retires
                // so its route starts at the actual position after collision.
                if process.process_flags & crate::ai_entity_core::ESCRIPTF_JOB_RUNNING != 0
                    && self.backend.script_move_in_progress(actor)?
                {
                    state.continuation = 0;
                    return Ok(Advance::Stay);
                }
                self.effect(
                    state,
                    RuntimeEffect::EntityMove {
                        actor,
                        node_id,
                        run,
                    },
                )?;
                self.effect(
                    state,
                    RuntimeEffect::EntityAction {
                        actor,
                        action: ScriptEntityAction::Move {
                            node_id: node_id as u16,
                            run,
                        },
                    },
                )?;
                Ok(Advance::Next)
            }
            0x1001 => {
                // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:9907-9921.
                // Game.exe RVAs 0x11ff5f..0x11ffe6 (REA ev_de8ea02106).
                // SetAnim and the optional duration write precede the flag.
                let actor =
                    owner.ok_or(RuntimeError::Domain("ENEMY_PLAYANIM requires an entity"))?;
                self.effect(
                    state,
                    RuntimeEffect::Presentation(ScriptPresentationCommand::EntityPlayAnim(actor)),
                )?;
                let world = self.backend.lookup_world().map_err(RuntimeError::Lookup)?;
                let mut live = world
                    .load_entity_process_state(owner)
                    .map_err(RuntimeError::Lookup)?;
                live.process_flags |= crate::ai_entity_core::ESCRIPTF_ANIM;
                world
                    .store_entity_process_state(owner, &live)
                    .map_err(RuntimeError::Lookup)?;
                Ok(Advance::Next)
            }
            0x1003 => {
                // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8057-8065,9931-9938.
                // Numeric LOOKTO names a web point. Explicit bank syntax
                // is a host extension and must never shadow a numeric ID.
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let word0 = param.word(0).ok_or(RuntimeError::Domain(
                    "current entity look target unavailable",
                ))?;
                let trimmed = trim_ascii_whitespace(word0);
                let target = if let Some(act_reg) = parse_indexed(trimmed, b"act") {
                    if act_reg >= 0 && (*self.actor_count as i32) > act_reg {
                        self.actor_register(act_reg).map(ScriptLookTarget::Actor)
                    } else {
                        None
                    }
                } else if let Some(frm_reg) = parse_indexed(trimmed, b"frm") {
                    if frm_reg >= 0 && (*self.frame_count as i32) > frm_reg {
                        self.frame_register(frm_reg).map(ScriptLookTarget::Frame)
                    } else {
                        None
                    }
                } else if let Some(reg) = parse_indexed(trimmed, b"flt") {
                    if reg >= 0 && reg < *self.float_count as i32 {
                        let raw = self.resolve_float(reg, 0.0)?;
                        (-2_147_483_648.0..2_147_483_648.0)
                            .contains(&raw)
                            .then_some(ScriptLookTarget::Node(raw as i32 as u16))
                    } else {
                        None
                    }
                } else {
                    parse_strict_int(trimmed).map(|id| ScriptLookTarget::Node(id as u16))
                };
                let actor = owner.ok_or(RuntimeError::Domain("LOOKTO without entity owner"))?;
                self.effect(state, RuntimeEffect::EntityLookTo { actor, target })?;
                if let Some(target) = target {
                    self.effect(
                        state,
                        RuntimeEffect::EntityAction {
                            actor,
                            action: ScriptEntityAction::LookTo { target },
                        },
                    )?;
                }
                Ok(Advance::Next)
            }
            0x100b => {
                // ENEMY_MOVE_TO_CAR (jp_ai_entity.cpp:8243, 10228):
                // word(0) = car actor reg, word(1) = seat index,
                // word(2) = optional "run" keyword or MOVETOCARF_* bitmask.
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let car_reg = param
                    .word(0)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"act").or_else(|| parse_strict_int(trimmed))
                    })
                    .unwrap_or(-1);
                let car = if car_reg >= 0 && (*self.actor_count as i32) > car_reg {
                    self.actor_register(car_reg)
                } else {
                    None
                };
                let seat = param
                    .word(1)
                    .and_then(|w| ascii_integer_prefix(w).ok())
                    .unwrap_or(0);
                let run = param.word(2).is_some_and(|w| {
                    w.eq_ignore_ascii_case(b"run")
                        || ascii_integer_prefix(w).is_ok_and(|flags| (flags & 1) != 0)
                });
                if run {
                    process.process_flags |= 0x4;
                } else {
                    process.process_flags &= !0x4;
                }
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::EntityMoveToCar {
                            actor,
                            car,
                            seat,
                            run,
                        },
                    )?;
                    // Legacy seat-intent diagnostics also accept non-car actors.
                    // Only a live car can produce an approach job.
                    if let Some(car) = car {
                        if self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .car_speed(car)
                            .map_err(RuntimeError::Lookup)?
                            .is_some()
                        {
                            self.effect(
                                state,
                                RuntimeEffect::EntityAction {
                                    actor,
                                    action: ScriptEntityAction::ApproachCar { car, seat, run },
                                },
                            )?;
                        }
                    }
                }
                Ok(Advance::Next)
            }
            0x100d => {
                // ENEMY_CAR_ESCAPE (mafia-re game/ai/jp_ai_entity.cpp:8213-8263, 10213-10259):
                // Blocks on the escape order (`ESCRIPTF_JOB_RUNNING = 0x800`) until
                // `tick_car_escape_orders` marks completion (`ESCRIPTF_JOB_DONE2 = 0x400`),
                // matching native `command_state == 1` + `C_sledovacka::ActionStatus`.
                const ESCAPE_RUNNING: u32 = 0x800;
                const ESCAPE_DONE: u32 = 0x400;
                if process.process_flags & ESCAPE_RUNNING != 0 {
                    if process.process_flags & ESCAPE_DONE != 0 {
                        process.process_flags &= !(ESCAPE_RUNNING | ESCAPE_DONE);
                        self.backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .store_entity_process_state(owner, &process)
                            .map_err(RuntimeError::Lookup)?;
                        return Ok(Advance::Next);
                    }
                    state.continuation = 0;
                    return Ok(Advance::Stay);
                }
                // count 3: car, target, frame (defaults: stop=false, speed=30, dist=1000, factor=1)
                // count 4: car, target, frame, "stop"
                // count 6: car, target, frame, speed, dist, factor
                // count 7: car, target, frame, "stop", speed, dist, factor
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let car_reg = param
                    .word(0)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"act")
                            .or_else(|| ascii_integer_prefix(trimmed).ok())
                    })
                    .unwrap_or(-1);
                let target_reg = param
                    .word(1)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"act")
                            .or_else(|| ascii_integer_prefix(trimmed).ok())
                    })
                    .unwrap_or(-1);
                let frame_reg = param
                    .word(2)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"frm")
                            .or_else(|| ascii_integer_prefix(trimmed).ok())
                    })
                    .unwrap_or(-1);
                let count = param.count();
                let stop = matches!(count, 4 | 7)
                    && param
                        .word(3)
                        .map(trim_ascii_whitespace)
                        .is_some_and(|w| w.eq_ignore_ascii_case(b"stop"));
                let (speed, dist, factor) = match count {
                    6 => (
                        param
                            .word(3)
                            .and_then(|w| ascii_float_prefix(w).ok())
                            .filter(|v| v.is_finite())
                            .unwrap_or(30.0),
                        param
                            .word(4)
                            .and_then(|w| ascii_float_prefix(w).ok())
                            .filter(|v| v.is_finite())
                            .unwrap_or(1000.0),
                        param
                            .word(5)
                            .and_then(|w| ascii_float_prefix(w).ok())
                            .filter(|v| v.is_finite())
                            .unwrap_or(1.0),
                    ),
                    7 => (
                        param
                            .word(4)
                            .and_then(|w| ascii_float_prefix(w).ok())
                            .filter(|v| v.is_finite())
                            .unwrap_or(30.0),
                        param
                            .word(5)
                            .and_then(|w| ascii_float_prefix(w).ok())
                            .filter(|v| v.is_finite())
                            .unwrap_or(1000.0),
                        param
                            .word(6)
                            .and_then(|w| ascii_float_prefix(w).ok())
                            .filter(|v| v.is_finite())
                            .unwrap_or(1.0),
                    ),
                    _ => (30.0, 1000.0, 1.0),
                };
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                let mut issued = false;
                if let Some(actor) = owner {
                    if (car_reg as u32) < *self.actor_count
                        && (target_reg as u32) < *self.actor_count
                        && (frame_reg as u32) < *self.frame_count
                    {
                        if let (Some(car), Some(target), Some(destination)) = (
                            self.actor_register(car_reg),
                            self.actor_register(target_reg),
                            self.frame_register(frame_reg),
                        ) {
                            process.process_flags =
                                (process.process_flags & !ESCAPE_DONE) | ESCAPE_RUNNING;
                            self.backend
                                .lookup_world()
                                .map_err(RuntimeError::Lookup)?
                                .store_entity_process_state(owner, &process)
                                .map_err(RuntimeError::Lookup)?;
                            self.effect(
                                state,
                                RuntimeEffect::EntityCarEscape {
                                    actor,
                                    car,
                                    target,
                                    destination,
                                    stop,
                                    speed_bits: speed.to_bits(),
                                    dist_bits: dist.to_bits(),
                                    factor_bits: factor.to_bits(),
                                },
                            )?;
                            issued = true;
                        }
                    }
                }
                if issued {
                    state.continuation = 0;
                    Ok(Advance::Stay)
                } else {
                    Ok(Advance::Next)
                }
            }
            0x1013 => {
                // ENEMY_ENTER_DOOR (mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8410,10402):
                // word(0) = door actor reg, word(1) = optional "CLOSE".
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let door_reg = param
                    .word(0)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"act")
                            .or_else(|| ascii_integer_prefix(trimmed).ok())
                    })
                    .unwrap_or(-1);
                let door = if door_reg >= 0 && (*self.actor_count as i32) > door_reg {
                    self.actor_register(door_reg)
                } else {
                    None
                };
                let close = param
                    .word(1)
                    .is_some_and(|w| w.eq_ignore_ascii_case(b"close"));
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(state, RuntimeEffect::EntityEnterDoor { actor, door, close })?;
                }
                Ok(Advance::Next)
            }
            0x1015 => {
                // ENEMY_USE_RAILWAY / ENTITY_USE_RAILWAY
                // (mafia-re game/ai/jp_ai_entity.cpp:8454-8467, 10590-10719):
                // word(0) = search radius float; DecodeParams stores `d * d`.
                let radius = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .and_then(|parameter| parameter.word(0))
                    .map(trim_ascii_whitespace)
                    .and_then(|w| ascii_float_prefix(w).ok())
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0);
                let radius_sq = (f64::from(radius) * f64::from(radius)) as f32;
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::SetpieceOp {
                            op: SetpieceOpKind::EntityUseRailway,
                            target: SetpieceTarget::Actor(actor),
                            arg0: 0,
                            arg1: 0,
                            arg2_bits: radius_sq.to_bits(),
                        },
                    )?;
                }
                Ok(Advance::Next)
            }
            0x101b => {
                // ENEMY_EXIT_RAILWAY / ENTITY_EXIT_RAILWAY
                // (mafia-re game/ai/jp_ai_entity.cpp:8560-8561, 10862-10921).
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::SetpieceOp {
                            op: SetpieceOpKind::EntityExitRailway,
                            target: SetpieceTarget::Actor(actor),
                            arg0: 0,
                            arg1: 0,
                            arg2_bits: 0,
                        },
                    )?;
                }
                Ok(Advance::Next)
            }
            0x101c => {
                // ENEMY_MOVE_TO_FRAME (mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8562,10922):
                // word(0) = frame reg, word(1) = stop distance, word(2) = optional "run".
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let frame_reg = param
                    .word(0)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"frm")
                            .or_else(|| ascii_integer_prefix(trimmed).ok())
                    })
                    .unwrap_or(-1);
                let frame = if frame_reg >= 0 && (*self.frame_count as i32) > frame_reg {
                    self.frame_register(frame_reg)
                } else {
                    None
                };
                let distance = param
                    .word(1)
                    .and_then(|w| ascii_float_prefix(w).ok())
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0);
                let run = param
                    .word(2)
                    .is_some_and(|w| w.eq_ignore_ascii_case(b"run"));
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::EntityMoveToFrame {
                            actor,
                            frame,
                            distance_bits: distance.to_bits(),
                            run,
                        },
                    )?;
                }
                Ok(Advance::Next)
            }
            0x101e => {
                // ENEMY_BOX_GOTO / ENTITY_BOX_GOTO
                // (mafia-re game/ai/jp_ai_entity.cpp:8598-8617, 10983-11016):
                // word(0) = box group id, optional word(1) = stop distance (default 2.0).
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let box_group = param
                    .word(0)
                    .map(trim_ascii_whitespace)
                    .and_then(|w| ascii_integer_prefix(w).ok())
                    .unwrap_or(0);
                let stop_dist = if param.count() >= 2 {
                    param
                        .word(1)
                        .map(trim_ascii_whitespace)
                        .and_then(|w| ascii_float_prefix(w).ok())
                        .filter(|v| v.is_finite())
                        .unwrap_or(0.0)
                } else {
                    2.0
                };
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::SetpieceOp {
                            op: SetpieceOpKind::EntityBoxGoto,
                            target: SetpieceTarget::Actor(actor),
                            arg0: box_group,
                            arg1: 0,
                            arg2_bits: stop_dist.to_bits(),
                        },
                    )?;
                }
                Ok(Advance::Next)
            }
            0x101f => {
                // ENEMY_BOX_TAKE / ENTITY_BOX_TAKE
                // (mafia-re game/ai/jp_ai_entity.cpp:8618-8630, 11017-11035):
                // word(0) = box group id.
                let box_group = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .and_then(|parameter| parameter.word(0))
                    .map(trim_ascii_whitespace)
                    .and_then(|w| ascii_integer_prefix(w).ok())
                    .unwrap_or(0);
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::SetpieceOp {
                            op: SetpieceOpKind::EntityBoxTake,
                            target: SetpieceTarget::Actor(actor),
                            arg0: box_group,
                            arg1: 0,
                            arg2_bits: 0,
                        },
                    )?;
                }
                Ok(Advance::Next)
            }
            0x1020 => {
                // ENEMY_BOX_PUT / ENTITY_BOX_PUT
                // (mafia-re game/ai/jp_ai_entity.cpp:8631-8633, 11036-11050).
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::SetpieceOp {
                            op: SetpieceOpKind::EntityBoxPut,
                            target: SetpieceTarget::Actor(actor),
                            arg0: 0,
                            arg1: 0,
                            arg2_bits: 0,
                        },
                    )?;
                }
                Ok(Advance::Next)
            }
            0x1017 | 0x1018 => self.dispatch_entity_look_job(state, opcode, owner, process),
            _ => Err(RuntimeError::UnsupportedCommand(opcode)),
        }
    }

    fn dispatch_entity_combat(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
        owner: Option<ActorReferenceId>,
        mut process: crate::entity_actor::EntityProcessState,
    ) -> Result<Advance, RuntimeError> {
        let advance = match opcode {
            0x1025 => {
                // ENTITY_SETSTATE / ENEMY_SETSTATE (mafia-re
                // game/ai/jp_ai_entity.cpp:8704-8758, 11148-11155):
                // word(0) = "SLEEP" | "FREEZE" | "RUNAWAY" | "HOSTILE" | "SEARCH",
                // optional word(1) = time (only when count == 2).
                // Calls ForceAI(state, substate, 0, time) and sets ai_flags = ENTITYF_NOSTATESWITCH.
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let (ai_state, substate) = param
                    .word(0)
                    .map(trim_ascii_whitespace)
                    .map(decode_entity_setstate_keyword)
                    .unwrap_or((0, 0));
                let time = if param.count() == 2 {
                    param
                        .word(1)
                        .and_then(|w| ascii_float_prefix(w).ok())
                        .filter(|v| v.is_finite())
                        .unwrap_or(0.0)
                } else {
                    0.0
                };
                process.visibility_bits |= crate::entity_actor::game_init::ENTITYF_NOSTATESWITCH;
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::EntitySetState {
                            actor,
                            state: ai_state,
                            substate,
                            time_bits: time.to_bits(),
                        },
                    )?;
                }
                return Ok(Advance::Next);
            }
            0x1026 => {
                // ENEMY_LOCKSTATE (jp_ai_entity.cpp:8759, 11156):
                // word(0) = state keyword, word(1) = optional time float,
                // word(2) = optional "NOW" | "UNLOCK".
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let (ai_state, substate) = param
                    .word(0)
                    .map(decode_entity_lockstate_keyword)
                    .unwrap_or((0, 0));
                let time = param
                    .word(1)
                    .and_then(|w| crate::program_parameters::ascii_float_prefix(w).ok())
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0);
                let lock_mode: u8 = match param.word(2) {
                    Some(w) if w.eq_ignore_ascii_case(b"now") => 1,
                    Some(w) if w.eq_ignore_ascii_case(b"unlock") => 2,
                    _ => 0,
                };
                // Guard fight substates set ESCRIPTF_IGNORE_CORPSE (0x100000).
                if lock_mode != 2 && ai_state == 3 && matches!(substate, 5..=7) {
                    process.process_flags |= 0x100000;
                }
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::EntityLockState {
                            actor,
                            state: ai_state,
                            substate,
                            lock_mode,
                            time_bits: time.to_bits(),
                        },
                    )?;
                }
                return Ok(Advance::Next);
            }
            0x1019 => {
                // ENEMY_ACTION_RUNCLOSERTO (mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8520,10812):
                // word(0) = target actor reg, word(1) = min_dist, word(2) = max_dist.
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let target_reg = param
                    .word(0)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"act")
                            .or_else(|| ascii_integer_prefix(trimmed).ok())
                    })
                    .unwrap_or(-1);
                let target = if target_reg >= 0 && (*self.actor_count as i32) > target_reg {
                    self.actor_register(target_reg)
                } else {
                    None
                };
                let min_dist = param
                    .word(1)
                    .and_then(|w| ascii_float_prefix(w).ok())
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0);
                let max_dist = param
                    .word(2)
                    .and_then(|w| ascii_float_prefix(w).ok())
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0);
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::EntityRunCloserTo {
                            actor,
                            target,
                            min_dist_bits: min_dist.to_bits(),
                            max_dist_bits: max_dist.to_bits(),
                        },
                    )?;
                }
                return Ok(Advance::Next);
            }
            0x101d => {
                // ENEMY_GETSTATE (mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8585,10957-10982):
                // word(0) = float register receiving current normalized entity AI state.
                let float_reg = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .and_then(|parameter| parameter.word(0))
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"flt")
                            .or_else(|| ascii_integer_prefix(trimmed).ok())
                    })
                    .unwrap_or(-1);
                if float_reg >= 0 && (*self.float_count as i32) > float_reg {
                    let mut ai_state = if let Some(actor) = owner {
                        self.backend.enemy_state(actor)?
                    } else {
                        0
                    };
                    if ai_state >= crate::ai_entity_core::ENTITY_STATE_STOPPED {
                        ai_state -= crate::ai_entity_core::ENTITY_STATE_STOPPED;
                    }
                    if ai_state >= crate::ai_entity_core::ENTITY_STATE_BLOCKED {
                        ai_state -= crate::ai_entity_core::ENTITY_STATE_BLOCKED;
                    }
                    if let Some(slot) = self
                        .floats
                        .as_deref_mut()
                        .and_then(|bank| bank.get_mut(float_reg as usize))
                    {
                        *slot = ai_state as f32;
                    }
                }
                Advance::Next
            }
            0x1021 => {
                // ENEMY_ACTION_STEPAWAY (mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8634,11051):
                // word(0) = target actor reg.
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let target_reg = param
                    .word(0)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"act")
                            .or_else(|| ascii_integer_prefix(trimmed).ok())
                    })
                    .unwrap_or(-1);
                let target = if target_reg >= 0 && (*self.actor_count as i32) > target_reg {
                    self.actor_register(target_reg)
                } else {
                    None
                };
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(state, RuntimeEffect::EntityStepAway { actor, target })?;
                }
                return Ok(Advance::Next);
            }
            0x1022 => {
                // ENEMY_ACTION_STRAFE (mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8641,11085):
                // word(0) = duration/distance float, word(1..) = STRAFEF_* flag keywords.
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let time = param
                    .word(0)
                    .and_then(|w| ascii_float_prefix(w).ok())
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0);
                let mut flags = 0u32;
                for i in 1..param.count() {
                    if let Some(w) = param.word(i) {
                        if w.eq_ignore_ascii_case(b"distance") {
                            flags |= crate::ai_entity_core::STRAFEF_DISTANCE;
                        }
                        if w.eq_ignore_ascii_case(b"run") {
                            flags |= crate::ai_entity_core::STRAFEF_RUN;
                        }
                        if w.eq_ignore_ascii_case(b"crouch") {
                            flags |= crate::ai_entity_core::STRAFEF_CROUCH;
                        }
                        if w.eq_ignore_ascii_case(b"left") {
                            flags |= crate::ai_entity_core::STRAFEF_LEFT;
                        }
                        if w.eq_ignore_ascii_case(b"right") {
                            flags |= crate::ai_entity_core::STRAFEF_RIGHT;
                        }
                        if w.eq_ignore_ascii_case(b"testcol") {
                            flags |= crate::ai_entity_core::STRAFEF_TESTCOL;
                        }
                        if w.eq_ignore_ascii_case(b"standup") {
                            flags |= crate::ai_entity_core::STRAFEF_STANDUP;
                        }
                    }
                }
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::EntityStrafe {
                            actor,
                            time_bits: time.to_bits(),
                            flags,
                        },
                    )?;
                }
                return Ok(Advance::Next);
            }
            0x1023 => {
                // ENEMY_ACTION_JUMP (mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8676,11111):
                // word(0..) = JUMPF_* flag keywords.
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let mut flags = 0u32;
                for i in 0..param.count() {
                    if let Some(w) = param.word(i) {
                        if w.eq_ignore_ascii_case(b"left") {
                            flags |= crate::ai_entity_core::JUMPF_LEFT;
                        }
                        if w.eq_ignore_ascii_case(b"right") {
                            flags |= crate::ai_entity_core::JUMPF_RIGHT;
                        }
                        if w.eq_ignore_ascii_case(b"front") {
                            flags |= crate::ai_entity_core::JUMPF_FRONT;
                        }
                        if w.eq_ignore_ascii_case(b"testcol") {
                            flags |= crate::ai_entity_core::JUMPF_TESTCOL;
                        }
                        if w.eq_ignore_ascii_case(b"standup") {
                            flags |= crate::ai_entity_core::JUMPF_STANDUP;
                        }
                    }
                }
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(state, RuntimeEffect::EntityJump { actor, flags })?;
                }
                return Ok(Advance::Next);
            }
            0x1035 => {
                // ENEMY_WATCH (mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:9038,11411-11581):
                // word(0) = watcher_reg, word(1) = target_reg, word(2) = result_reg,
                // word(3) = threshold (fov_cos), word(4) = range (max_dist).
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let watcher_reg = param
                    .word(0)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"act")
                            .or_else(|| ascii_integer_prefix(trimmed).ok())
                    })
                    .unwrap_or(-1);
                let target_reg = param
                    .word(1)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"act")
                            .or_else(|| ascii_integer_prefix(trimmed).ok())
                    })
                    .unwrap_or(-1);
                let result_reg = param
                    .word(2)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"flt")
                            .or_else(|| ascii_integer_prefix(trimmed).ok())
                    })
                    .unwrap_or(-1);
                let fov_cos = param
                    .word(3)
                    .and_then(|w| ascii_float_prefix(w).ok())
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0);
                let max_dist = param
                    .word(4)
                    .and_then(|w| ascii_float_prefix(w).ok())
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0);
                if watcher_reg >= 0
                    && (*self.actor_count as i32) > watcher_reg
                    && target_reg >= 0
                    && (*self.actor_count as i32) > target_reg
                    && result_reg >= 0
                    && (*self.float_count as i32) > result_reg
                {
                    if let (Some(observer), Some(target)) = (
                        self.actor_register(watcher_reg),
                        self.actor_register(target_reg),
                    ) {
                        let visible = self
                            .backend
                            .enemy_can_see(observer, target, max_dist, fov_cos)?;
                        if let Some(slot) = self
                            .floats
                            .as_deref_mut()
                            .and_then(|bank| bank.get_mut(result_reg as usize))
                        {
                            *slot = if visible { 1.0 } else { 0.0 };
                        }
                    }
                }
                Advance::Next
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        };
        self.backend
            .lookup_world()
            .map_err(RuntimeError::Lookup)?
            .store_entity_process_state(owner, &process)
            .map_err(RuntimeError::Lookup)?;
        Ok(advance)
    }

    fn dispatch_entity_groups(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
        owner: Option<ActorReferenceId>,
        process: crate::entity_actor::EntityProcessState,
    ) -> Result<Advance, RuntimeError> {
        match opcode {
            0x102a => {
                // ENEMY_GROUP_NEW (jp_ai_entity.cpp:8861, 11264):
                // word(0) = float register index receiving newly allocated group ID.
                let reg = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .and_then(|parameter| parameter.word(0))
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"flt").or_else(|| parse_strict_int(trimmed))
                    })
                    .unwrap_or(-1);
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    if reg >= 0 && (*self.float_count as i32) > reg {
                        self.effect(
                            state,
                            RuntimeEffect::EntityGroupNew {
                                actor,
                                float_register: reg as usize,
                            },
                        )?;
                    }
                }
                Ok(Advance::Next)
            }
            0x102b => {
                // ENEMY_GROUP_ADD (jp_ai_entity.cpp:8875, 11294):
                // word(0) = group float register (or direct ID), word(1) = member actor reg,
                // word(2) = optional role/priority.
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let word0 = param.word(0).ok_or(RuntimeError::Domain(
                    "current entity group operand unavailable",
                ))?;
                let trimmed0 = trim_ascii_whitespace(word0);
                let group_id = if let Some(flt_reg) = parse_indexed(trimmed0, b"flt") {
                    if flt_reg >= 0 && (*self.float_count as i32) > flt_reg {
                        let raw = self.resolve_float(flt_reg, 0.0).unwrap_or(0.0);
                        if raw.is_finite() && raw >= 0.0 {
                            raw as u32
                        } else {
                            0
                        }
                    } else {
                        0
                    }
                } else {
                    let raw_idx = parse_strict_int(trimmed0).unwrap_or(-1);
                    if raw_idx >= 0 && (*self.float_count as i32) > raw_idx {
                        let stored = self
                            .floats
                            .as_deref()
                            .and_then(|bank| bank.get(raw_idx as usize).copied())
                            .unwrap_or(0.0);
                        if stored.is_finite() && stored >= 0.0 {
                            stored as u32
                        } else {
                            0
                        }
                    } else if raw_idx >= 0 {
                        raw_idx as u32
                    } else {
                        0
                    }
                };
                let member_reg = param
                    .word(1)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"act").or_else(|| parse_strict_int(trimmed))
                    })
                    .unwrap_or(-1);
                let member = if member_reg >= 0 && (*self.actor_count as i32) > member_reg {
                    self.actor_register(member_reg)
                } else {
                    None
                };
                let priority = param
                    .word(2)
                    .and_then(|w| ascii_integer_prefix(w).ok())
                    .unwrap_or(0);
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::EntityGroupAdd {
                            actor,
                            group_id,
                            member,
                            priority,
                        },
                    )?;
                }
                Ok(Advance::Next)
            }
            0x1036 => {
                // ENEMY_GROUP_ADDCAR / ENTITY_GROUP_ADDCAR
                // (mafia-re game/ai/jp_ai_entity.cpp:9055-9076, 11583-11600):
                // word(0) = group float reg, word(1) = car actor reg,
                // optional word(2) = factor float (stored in hundredths, default 100 -> 1.0).
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let group_reg = param
                    .word(0)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"flt").or_else(|| parse_strict_int(trimmed))
                    })
                    .unwrap_or(-1);
                let car_reg = param
                    .word(1)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"act").or_else(|| parse_strict_int(trimmed))
                    })
                    .unwrap_or(-1);
                let factor_hundredths = match param.word(2) {
                    Some(w) => {
                        let raw = ascii_float_prefix(w)
                            .ok()
                            .filter(|v| v.is_finite())
                            .unwrap_or(1.0);
                        (f64::from(raw) * 100.0) as i32
                    }
                    None => 100,
                };
                let factor = (factor_hundredths as f32) * 0.01;
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    if (group_reg as u32) < *self.float_count
                        && (car_reg as u32) < *self.actor_count
                    {
                        if let Some(car) = self.actor_register(car_reg) {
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
                                RuntimeEffect::EntityGroupAddCar {
                                    actor,
                                    group_id,
                                    car,
                                    factor_bits: factor.to_bits(),
                                },
                            )?;
                        }
                    }
                }
                Ok(Advance::Next)
            }
            0x1037 => {
                // ENEMY_GROUP_CHCIPNI_HAJZLE / ENTITY_GROUP_CHCIPNI_HAJZLE
                // (mafia-re game/ai/jp_ai_entity.cpp:9077-9090, 11601-11619):
                // word(0) = group float reg, word(1) = target actor reg.
                // Fires ENTITY_EVENT_UNDER_ATTACK (damage=1000) and group->UnderAttack(owner, target, 100).
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let group_reg = param
                    .word(0)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"flt").or_else(|| parse_strict_int(trimmed))
                    })
                    .unwrap_or(-1);
                let target_reg = param
                    .word(1)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"act").or_else(|| parse_strict_int(trimmed))
                    })
                    .unwrap_or(-1);
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    if (group_reg as u32) < *self.float_count
                        && (target_reg as u32) < *self.actor_count
                    {
                        if let Some(target) = self.actor_register(target_reg) {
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
                                RuntimeEffect::EntityGroupChcipniHajzle {
                                    actor,
                                    group_id,
                                    target,
                                },
                            )?;
                        }
                    }
                }
                Ok(Advance::Next)
            }
            0x102c | 0x1038 => self.dispatch_entity_group_or_corner(state, opcode, owner, &process),
            _ => Err(RuntimeError::UnsupportedCommand(opcode)),
        }
    }

    fn dispatch_entity_flags(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
        owner: Option<ActorReferenceId>,
        mut process: crate::entity_actor::EntityProcessState,
    ) -> Result<Advance, RuntimeError> {
        let advance = match opcode {
            0x1004 => {
                // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:9959-9980.
                // Game.exe RVAs 0x1200ff-0x120161. The host speech clock
                // owns TALKING independently of the motion owner's STOPPED.
                if process.process_flags & 0x20 != 0 || process.process_flags & 0x10 == 0 {
                    state.continuation = 0;
                    Advance::Stay
                } else {
                    Advance::Next
                }
            }
            0x101a | 0x1031 | 0x1034 | 0x103a | 0x103b => {
                let word = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .and_then(|parameter| parameter.word(0))
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                match opcode {
                    0x101a => {
                        let bits = decode_entity_vidim_bits(word);
                        if bits == 0 {
                            process.visibility_bits &= !2;
                        } else if bits == 1 {
                            process.visibility_bits |= 2;
                        }
                    }
                    0x1031 => {
                        process.shut_up = u8::from(decode_entity_yes_no(word) == 0);
                    }
                    0x1034 => {
                        if word.eq_ignore_ascii_case(b"tretera") {
                            process.process_flags |= 0x4000;
                        } else {
                            process.process_flags &= !0x4000;
                        }
                    }
                    0x103a => {
                        if decode_entity_yes_no_other(word) == 1 {
                            process.process_flags |= 0x8000;
                        } else {
                            process.process_flags &= !0x8000;
                        }
                    }
                    _ => {
                        if decode_entity_yes_no_other(word) == 1 {
                            process.process_flags |= 0x10000;
                        } else {
                            process.process_flags &= !0x10000;
                        }
                    }
                }
                Advance::Next
            }
            0x1030 => {
                // ENTITY_BLOCK_CHECKPOINT / ENEMY_BLOCK_CHECKPOINT
                // (mafia-re game/ai/jp_ai_entity.cpp:8940-8952, 11350-11367):
                // word(0) = web-path node ID (u16) to mark WEBF_BLOCKED.
                let node_id = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .and_then(|parameter| parameter.word(0))
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        if let Some(flt_reg) = parse_indexed(trimmed, b"flt") {
                            if flt_reg >= 0 && (*self.float_count as i32) > flt_reg {
                                self.resolve_float(flt_reg, 0.0)
                                    .ok()
                                    .filter(|v| v.is_finite())
                                    .map(|v| (v as i32) as u16)
                            } else {
                                None
                            }
                        } else {
                            ascii_integer_prefix(trimmed).ok().map(|v| v as u16)
                        }
                    });
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let (Some(actor), Some(node_id)) = (owner, node_id) {
                    self.effect(
                        state,
                        RuntimeEffect::EntityBlockCheckpoint { actor, node_id },
                    )?;
                }
                return Ok(Advance::Next);
            }
            0x103c => {
                // ENTITY_AZ_PO_PANICE_HOVNO (mafia-re game/ai/jp_ai_entity.cpp:11683):
                // sets ESCRIPTF_AZ_PO_PANICE (0x40000) on the entity's script flags.
                process.process_flags |= crate::ai_entity_core::ESCRIPTF_AZ_PO_PANICE;
                Advance::Next
            }
            0x103d => {
                // ENEMY_NEVYHAZUJ (mafia-re game/ai/jp_ai_entity.cpp:11690):
                // sets ESCRIPTF_NEVYHAZUJ (0x80000) on the entity's script flags.
                process.process_flags |= crate::ai_entity_core::ESCRIPTF_NEVYHAZUJ;
                Advance::Next
            }
            0x103e => {
                // ENEMY_IGNORE_CORPSE (mafia-re game/ai/jp_ai_entity.cpp:11697):
                // sets ESCRIPTF_IGNORE_CORPSE (0x100000) on the entity's script flags.
                process.process_flags |= crate::ai_entity_core::ESCRIPTF_IGNORE_CORPSE;
                Advance::Next
            }
            0x103f => {
                // ENEMY_BLASTFIRE (mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:11704):
                // sets ESCRIPTF_BLASTFIRE on the entity's script flags.
                process.process_flags |= crate::ai_entity_core::ESCRIPTF_BLASTFIRE;
                Advance::Next
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        };
        self.backend
            .lookup_world()
            .map_err(RuntimeError::Lookup)?
            .store_entity_process_state(owner, &process)
            .map_err(RuntimeError::Lookup)?;
        Ok(advance)
    }
}
