//! Control-flow, arithmetic, register, timer, and event opcodes for `Process::execute`.
#![forbid(unsafe_code)]

use super::*;

impl<B: RuntimeBackend> Process<'_, B> {
    /// Dispatch control-flow, label/jump/wait, comparison/arithmetic, event,
    /// register-bank, and subroutine opcodes.
    pub(super) fn dispatch_flow(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
        delta: i32,
        advance: &mut Advance,
    ) -> Result<ExecuteControl, RuntimeError> {
        match opcode {
            34 => {
                let value = self.value_at(state)?;
                state.continuation = u8::from(value != 0);
            }
            11 | 12 => {
                let value = self.value_at(state)?;
                let requested = value as u32;
                let actors = opcode == 12;
                let current = if actors {
                    *self.actor_count
                } else {
                    *self.frame_count
                };
                if requested == 0 || (current as i32) < value {
                    let allocated = if actors {
                        self.actors.is_some()
                    } else {
                        self.frames.is_some()
                    };
                    if allocated {
                        self.effect(
                            state,
                            if actors {
                                RuntimeEffect::ReleaseActors
                            } else {
                                RuntimeEffect::ReleaseFrames
                            },
                        )?;
                        if actors {
                            *self.actors = None
                        } else {
                            *self.frames = None
                        }
                    }
                    // Original reloads current PC/instruction parameter after release callback.
                    let requested = self.value_at(state)? as u32;
                    if actors {
                        *self.actor_count = requested
                    } else {
                        *self.frame_count = requested
                    }
                    if requested != 0 {
                        // Host allocation admission is reached only after the
                        // native free/pointer-clear/live reload/count store.
                        if requested > 65536 {
                            return Err(RuntimeError::ReferenceCount(requested));
                        }
                        self.effect(
                            state,
                            if actors {
                                RuntimeEffect::AllocateActors(requested)
                            } else {
                                RuntimeEffect::AllocateFrames(requested)
                            },
                        )?;
                        if actors {
                            *self.actors = Some(
                                vec![RuntimeReferenceSlot::Uninitialized; requested as usize]
                                    .into_boxed_slice(),
                            )
                        } else {
                            *self.frames = Some(
                                vec![RuntimeReferenceSlot::Uninitialized; requested as usize]
                                    .into_boxed_slice(),
                            )
                        }
                        // Native publishes allocation then rereads live count for zero fill.
                        let zero_count = if actors {
                            *self.actor_count
                        } else {
                            *self.frame_count
                        };
                        // Original SHL2 then SHR2 converts the live32-bit
                        // count to the reached number of zeroed reference words.
                        let zero_count = zero_count & 0x3fff_ffff;
                        for index in 0..zero_count as usize {
                            if actors {
                                let slot = self.actors.as_mut().unwrap().get_mut(index).ok_or(
                                    RuntimeError::Domain("zero fill reached beyond allocation"),
                                )?;
                                *slot = RuntimeReferenceSlot::Empty;
                            } else {
                                let slot = self.frames.as_mut().unwrap().get_mut(index).ok_or(
                                    RuntimeError::Domain("zero fill reached beyond allocation"),
                                )?;
                                *slot = RuntimeReferenceSlot::Empty;
                            }
                        }
                    }
                }
            }
            0 => {
                // LABEL has no Process case; the common tail advances past it.
            }
            70 | 71 => {
                *advance = self.dispatch_block(state, opcode == 70)?;
            }
            20 => {
                *advance = self.dispatch_ifflt_inrange(state)?;
            }
            5 | 56 | 171 | 236 => {
                // BEEP (5) / DEBUG_TEXT (56) / [BREAK] (171) / [DEBUG_ME] (236):
                // record debug/diagnostic marker and advance cleanly without stalling.
                let (text, len) = match self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                {
                    Some(&ExtendedParameter::DebugText { text, len }) => (text, len),
                    _ => ([0u8; 64], 0u8),
                };
                self.effect(state, RuntimeEffect::DebugText { opcode, text, len })?;
            }
            35 => match self.flow_payload(state)? {
                FlowParameter::CallSubroutine(Some(name)) => {
                    return Ok(ExecuteControl::Return(Some(name)));
                }
                _ => return Err(RuntimeError::Domain("current subroutine name unavailable")),
            },
            1 | 2 => {
                if opcode == 2 {
                    if self.gosub_stack.len() >= MAX_GOSUB_DEPTH {
                        return Err(RuntimeError::Domain("gosub stack overflow"));
                    }
                    self.gosub_stack.push(state.program_counter.wrapping_add(1));
                }
                let goto = match self.flow_payload(state)? {
                    FlowParameter::Goto(goto) => goto,
                    _ => {
                        return Err(RuntimeError::Domain("current goto parameter unavailable"));
                    }
                };
                if !goto.label.is_empty() {
                    if let Some(target) = self.jump_to_label(&goto.label) {
                        *advance = Advance::Jump(target);
                    }
                } else {
                    // Register-indirect jumps always carry a register: the
                    // label form never leaves the label empty. Anything else
                    // would read out of bounds in the original.
                    if goto.target.register < 0 {
                        return Err(RuntimeError::Domain(
                            "register-indirect jump without register",
                        ));
                    }
                    // Native signed-count guard precedes the bank read.
                    // GOSUB's return push above remains visible on a skipped jump.
                    if (*self.float_count as i32) > goto.target.register {
                        let value = self.resolve_float(goto.target.register, goto.target.value)?;
                        let name = Self::indirect_label(value);
                        if let Some(target) = self.jump_to_label(name.as_bytes()) {
                            *advance = Advance::Jump(target);
                        }
                    }
                }
            }
            3 => {
                if let Some(&ret) = self.gosub_stack.last() {
                    let is_event = ret & 0x8000 != 0;
                    let back_in_time = ret & 0x4000 != 0;
                    if is_event {
                        self.end_entity_event()?;
                    }
                    self.gosub_stack.pop();
                    self.flags.entity_command_state = None;
                    let target = ret & 0x3FFF;
                    // Native does NextCommand(NULL) (prev=cur, command_time=0, cur++)
                    // then cur=ret, then optional time restore and stop_at_return.
                    // We model the same: last_pc becomes RETURN's PC, command_time
                    // cleared, cur set to target, then LeaveCompactBlock check.
                    *self.last_pc = state.program_counter;
                    *self.elapsed = 0;
                    *self.command_time = 0;
                    state.program_counter = target;
                    // EVENT_USE_CB can set the time bit on a nested ordinary
                    // GOSUB too (mafia-re 2a0d9f5 game/mission/C_program.cpp:3094-3110).
                    if back_in_time && !self.leave_compact_block(state, false) {
                        *self.command_time = self.event_command_time.wrapping_add(
                            read_game_clock(self.game_clock)?.wrapping_sub(*self.event_time),
                        );
                    }
                    if self.flags.stop_at_return {
                        self.flags.stop_at_return = false;
                        state.continuation = 0;
                    }
                    return Ok(ExecuteControl::Return(None));
                }
            }
            4 => {
                let operand = match self.flow_payload(state)? {
                    FlowParameter::Wait(operand) => operand,
                    _ => {
                        return Err(RuntimeError::Domain("current wait parameter unavailable"));
                    }
                };
                // Native WAIT defaults to zero when the register's upper
                // bound fails; neither backing nor operand value is read then.
                let wait =
                    if operand.register == -1 || (*self.float_count as i32) > operand.register {
                        Self::wait_word(self.resolve_float(operand.register, operand.value)?)
                    } else {
                        0
                    };
                if *self.command_time < wait {
                    *advance = Advance::Stay;
                }
            }
            6 => {
                // Fresh programs have no saved code. ClearAfterEnd still parks
                // the owner (mafia-re 2a0d9f5 game/mission/C_program.cpp:2781-2795).
                if let Some(actor) = *self.owner {
                    self.backend
                        .set_actor_act_state(actor, crate::actor_world::ACTSTATE_NONE)
                        .map_err(RuntimeError::Lookup)?;
                }
                *advance = Advance::Stay;
            }
            7 => {
                let value = self.value_at(state)?;
                let requested = value as u32;
                let current = *self.float_count;
                if requested == 0 || (current as i32) < value {
                    let allocated = self.floats.is_some();
                    if allocated {
                        self.effect(state, RuntimeEffect::ReleaseFloats)?;
                        *self.floats = None;
                    }
                    // Original reloads current PC/instruction parameter after
                    // the release callback.
                    let requested = self.value_at(state)? as u32;
                    *self.float_count = requested;
                    if requested != 0 {
                        // Host allocation admission is reached only after the
                        // native free/count store, matching the bank arms.
                        if requested > 65536 {
                            return Err(RuntimeError::ReferenceCount(requested));
                        }
                        self.effect(state, RuntimeEffect::AllocateFloats(requested))?;
                        *self.floats = Some(vec![0.0f32; requested as usize].into_boxed_slice());
                    }
                }
            }
            8 => {
                let let_param = match self.flow_payload(state)? {
                    FlowParameter::Let(let_param) => let_param,
                    _ => {
                        return Err(RuntimeError::Domain("current let parameter unavailable"));
                    }
                };
                let num = *self.float_count as i32;
                if num > let_param.dest
                    && let_param.dest >= 0
                    && num > let_param.a.register
                    && num > let_param.b.register
                {
                    // Native register guards precede source operand reads.
                    let a = self.resolve_float(let_param.a.register, let_param.a.value)?;
                    let b = self.resolve_float(let_param.b.register, let_param.b.value)?;
                    let result = match let_param.op {
                        LetOp::None => a,
                        LetOp::Add => a + b,
                        LetOp::Sub => a - b,
                        LetOp::Mul => a * b,
                        LetOp::Div => {
                            if b.abs() < MRG_ZERO {
                                0.0
                            } else {
                                a / b
                            }
                        }
                    };
                    let bank = self
                        .floats
                        .as_mut()
                        .ok_or(RuntimeError::Domain("float bank unavailable for store"))?;
                    let slot =
                        bank.get_mut(let_param.dest as usize)
                            .ok_or(RuntimeError::Domain(
                                "float destination outside admitted bank",
                            ))?;
                    *slot = result;
                }
            }
            9 => {
                let if_param = match self.flow_payload(state)? {
                    FlowParameter::If(if_param) => if_param,
                    _ => {
                        return Err(RuntimeError::Domain("current if parameter unavailable"));
                    }
                };
                let num = *self.float_count as i32;
                if num > if_param.a.register && num > if_param.b.register {
                    // An invalid register skips IF without touching either source.
                    let a = self.resolve_float(if_param.a.register, if_param.a.value)?;
                    let b = self.resolve_float(if_param.b.register, if_param.b.value)?;
                    let result = match if_param.op {
                        IfOp::Less => a < b,
                        IfOp::Greater => a > b,
                        IfOp::Equal => a == b,
                        IfOp::NotEqual => a != b,
                    };
                    let label = if result {
                        &if_param.label1
                    } else {
                        &if_param.label2
                    };
                    // NextCommand falls through to the next instruction when
                    // the label is missing; only a found label jumps.
                    if let Some(target) = self.jump_to_label(label) {
                        *advance = Advance::Jump(target);
                    }
                }
            }
            10 => {
                let pair = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|i| i.parameter.as_ref())
                    .and_then(|p| p.pair_parameter())
                    .and_then(|p| p.values().into_iter().collect::<Option<Vec<_>>>())
                    .ok_or(RuntimeError::Domain("current rnd parameter unavailable"))?;
                let (reg, range) = (pair[0], pair[1]);
                if reg < 0 {
                    return Err(RuntimeError::Domain("rnd target outside admitted bank"));
                }
                let num = *self.float_count as i32;
                if num > reg {
                    // The original calls rnd(range) for range > 1 and the
                    // float rnd() otherwise; rnd(int) itself guards n < 1,
                    // which the range check already excludes here.
                    let raw = self
                        .random_source
                        .as_ref()
                        .cloned()
                        .and_then(|mut source| source.next_raw())
                        .ok_or(RuntimeError::Domain("game random owner unavailable"))?;
                    let sample = if range > 1 {
                        (raw % (range as u32)) as f32
                    } else {
                        raw as f32 * RAND_MAX_RECIPROCAL
                    };
                    let bank = self
                        .floats
                        .as_mut()
                        .ok_or(RuntimeError::Domain("float bank unavailable for store"))?;
                    let slot = bank
                        .get_mut(reg as usize)
                        .ok_or(RuntimeError::Domain("rnd target outside admitted bank"))?;
                    *slot = sample;
                }
            }
            73 => {
                // Original CMD_EVENT: no Process case; the common tail
                // advances past the marker. Treat as a no-op (like LABEL).
            }
            74 => {
                // Original CMD_SETEVENT: the event of an AI human's or
                // detector's script; where it can't begin now, jump to the
                // label. Bad or missing actor registers advance without effect;
                // non-entity/detector actors also advance; only the
                // target's SetEvent decides the jump.
                let (register, event_id, label) = self.set_event_payload(state)?;
                let target_actor = if register < 0 {
                    None
                } else {
                    self.actor_register(register)
                };
                if let Some(actor) = target_actor {
                    let ok = self.set_event_target(state, actor, event_id)?;
                    if ok {
                        *advance = Advance::Next;
                    } else if !label.is_empty() {
                        if let Some(target) = self.jump_to_label(&label) {
                            *advance = Advance::Jump(target);
                        }
                    }
                }
            }
            75 => {
                // Original CMD_EVENT_USE_CB: toggles GOSUB_EVENT_TIME on the
                // top of the gosub stack. Empty stack advances without effect.
                let value = self.value_at(state)?;
                if let Some(top) = self.gosub_stack.last_mut() {
                    if value != 0 {
                        *top |= 0x4000;
                    } else {
                        *top &= !0x4000;
                    }
                }
            }
            27 => {
                // Original CMD_DETECTOR_ISSIGNAL (mafia-re 113b5b6
                // game/mission/C_program.cpp:3351-3365, dispatching
                // C_program::Process GAME 0x46d3b0; read
                // C_detector::GetSignal, mafia-re game/actors/C_detector.h:60-64,
                // GAME 0x47b750): with a negative register keeps the script's
                // actor, else the register's actor (in-range slot wins,
                // out-of-range keeps the owner). A detector jumps to label1
                // when its signal bit reads set, else to label2, like
                // NextCommand (an empty or missing label advances instead). A missing actor
                // or a non-detector advances without effect; only a refusing
                // world stops dispatch.
                let (register, label1, label2) = self.detector_signal_payload(state)?;
                if let Some(actor) = self.detector_actor(register) {
                    let signal = self
                        .backend
                        .lookup_world()
                        .map_err(RuntimeError::Lookup)?
                        .detector_signal(actor)
                        .map_err(RuntimeError::Lookup)?;
                    if let Some(signal) = signal {
                        let label = if signal { &label1 } else { &label2 };
                        if !label.is_empty() {
                            if let Some(target) = self.jump_to_label(label) {
                                *advance = Advance::Jump(target);
                            }
                        }
                    }
                }
            }
            28 => {
                // Original CMD_DETECTOR_SETSIGNAL (mafia-re 113b5b6
                // game/mission/C_program.cpp:3341-3350, same Process 0x46d3b0;
                // store C_detector::SetSignal, mafia-re
                // game/actors/C_detector.h:65-71, GAME 0x47b760): with a
                // negative register keeps the script's actor, else the
                // register's actor (in-range slot wins, out-of-range keeps
                // the owner). Only a
                // detector stores p[1] != 0 (the world applies the silent type
                // gate, then clears the base +0x65 byte with the +0xdc bit).
                // An unresolved actor advances without effect; host defects
                // propagate.
                let pair = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.pair_parameter())
                    .map(|parameter| parameter.values())
                    .ok_or(RuntimeError::Domain(
                        "current setsignal parameter unavailable",
                    ))?;
                let (register, on) = (
                    pair[0].ok_or(RuntimeError::Domain(
                        "current setsignal register unavailable",
                    ))?,
                    pair[1].ok_or(RuntimeError::Domain("current setsignal switch unavailable"))?,
                );
                if let Some(actor) = self.detector_actor(register) {
                    self.backend
                        .lookup_world()
                        .map_err(RuntimeError::Lookup)?
                        .set_detector_signal(actor, on != 0)
                        .map_err(RuntimeError::Lookup)?;
                }
            }
            29 => {
                // detector_inrange in a base program: the base Process switch
                // has no case for it, so the original falls through to the
                // next command. Detector-vtable programs never reach this
                // arm: the C_detector::Process guard above runs the live
                // INRANGE scan (GAME RVA 0x33d10) instead.
            }
            241..=246 => {
                // MATH_COS (241) / MATH_SIN (242) / MATH_ACOS (243) /
                // MATH_ASIN (244) / MATH_ATAN (245) / MATH_ABS (246)
                // (C_program.cpp:6225-6273): in-place degree math on float_regs[reg].
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.float_count as i32) > reg {
                    if let Some(bank) = self.floats.as_mut() {
                        if let Some(slot) = bank.get_mut(reg as usize) {
                            let val = *slot;
                            let deg_to_rad = std::f32::consts::PI / 180.0;
                            let rad_to_deg = 180.0 / std::f32::consts::PI;
                            *slot = match opcode {
                                241 => ((val * deg_to_rad) as f64).cos() as f32,
                                242 => ((val * deg_to_rad) as f64).sin() as f32,
                                243 => ((val as f64).clamp(-1.0, 1.0).acos() as f32) * rad_to_deg,
                                244 => ((val as f64).clamp(-1.0, 1.0).asin() as f32) * rad_to_deg,
                                245 => ((val as f64).atan() as f32) * rad_to_deg,
                                _ => val.abs(),
                            };
                        }
                    }
                }
            }
            308 => {
                // COMPAREACTORS (C_program.cpp:6989-6997):
                // float_regs[p[2]] = (actor_regs[p[0]] == actor_regs[p[1]]) ? 1.0f : 0.0f.
                let Some(&ExtendedParameter::TripleInt(a0, a1, freg)) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current compareactors parameter unavailable",
                    ));
                };
                let act_num = *self.actor_count as i32;
                let flt_num = *self.float_count as i32;
                if a0 >= 0 && a0 < act_num && a1 >= 0 && a1 < act_num && freg >= 0 && freg < flt_num
                {
                    let equal = self.actor_register(a0) == self.actor_register(a1);
                    if let Some(bank) = self.floats.as_mut() {
                        if let Some(slot) = bank.get_mut(freg as usize) {
                            *slot = if equal { 1.0 } else { 0.0 };
                        }
                    }
                }
            }
            309 => {
                // SETNULLACTOR (C_program.cpp:6970-6977): actor_regs[p[0]] = NULL.
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.actor_count as i32) > reg {
                    if let Some(bank) = self.actors.as_mut() {
                        if let Some(slot) = bank.get_mut(reg as usize) {
                            *slot = RuntimeReferenceSlot::Empty;
                        }
                    }
                }
            }
            310 => {
                // COMPAREFRAMES (C_program.cpp:6998-7009):
                // float_regs[p[2]] = (frame_regs[p[0]] == frame_regs[p[1]]) ? 1.0f : 0.0f.
                let Some(&ExtendedParameter::TripleInt(f0, f1, freg)) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current compareframes parameter unavailable",
                    ));
                };
                let frm_num = *self.frame_count as i32;
                let flt_num = *self.float_count as i32;
                if f0 >= 0 && f0 < frm_num && f1 >= 0 && f1 < frm_num && freg >= 0 && freg < flt_num
                {
                    let equal = self.frame_register(f0) == self.frame_register(f1);
                    if let Some(bank) = self.floats.as_mut() {
                        if let Some(slot) = bank.get_mut(freg as usize) {
                            *slot = if equal { 1.0 } else { 0.0 };
                        }
                    }
                }
            }
            311 => {
                // SETNULLFRAME (C_program.cpp:6978-6985): frame_regs[p[0]] = NULL.
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.frame_count as i32) > reg {
                    if let Some(bank) = self.frames.as_mut() {
                        if let Some(slot) = bank.get_mut(reg as usize) {
                            *slot = RuntimeReferenceSlot::Empty;
                        }
                    }
                }
            }
            353 | 354 => {
                // VERSION_IS_GERMANY (353) / VERSION_IS_EDITOR (354)
                // (C_program.cpp:7448-7456): stores 0.0f on retail PC.
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.float_count as i32) > reg {
                    if let Some(bank) = self.floats.as_mut() {
                        if let Some(slot) = bank.get_mut(reg as usize) {
                            *slot = 0.0;
                        }
                    }
                }
            }
            209 => {
                // GETTICKTIME: float_regs[reg] = delta
                let reg = self.value_at(state)?;
                if reg >= 0 {
                    if let Some(bank) = self.floats.as_mut() {
                        if let Some(slot) = bank.get_mut(reg as usize) {
                            *slot = delta as f32;
                        }
                    }
                }
            }
            210 => {
                // GETGAMETIME: float_regs[reg] = game_time
                let reg = self.value_at(state)?;
                if reg >= 0 {
                    if let Some(bank) = self.floats.as_mut() {
                        if let Some(slot) = bank.get_mut(reg as usize) {
                            *slot = (read_game_clock(self.game_clock)? as i32) as f32;
                        }
                    }
                }
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        }
        Ok(ExecuteControl::Continue)
    }
}
