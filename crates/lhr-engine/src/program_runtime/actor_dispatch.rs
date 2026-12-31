//! Actor, human, frame, player, vehicle, and query opcodes for `Process::execute`.
#![forbid(unsafe_code)]

use super::*;

impl<B: RuntimeBackend> Process<'_, B> {
    /// Dispatch actor/human/frame/player/car lookup, pose, stats, and state opcodes.
    pub(super) fn dispatch_actor(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
        advance: &mut Advance,
    ) -> Result<(), RuntimeError> {
        match opcode {
            174 | 26 | 132 | 103 | 102 | 211 | 101 | 82 | 352 | 57 | 105 | 143 | 151 | 152
            | 215 | 216 | 339 | 340 | 112 | 115 | 117 | 116 | 128 | 131 | 170 | 224 | 222 | 338
            | 342 | 391 => self.dispatch_actor_human(state, opcode, advance),
            14
            | 17
            | 39
            | 125
            | 233
            | 299
            | 360
            | 250
            | 124
            | 58
            | 106
            | 107
            | 140
            | 169
            | 193..=199
            | 214
            | 238
            | 303
            | 304
            | 315
            | 330
            | 331
            | 337
            | 343
            | 348
            | 363
            | 376
            | 381
            | 387
            | 392
            | 147
            | 204
            | 149
            | 150
            | 148
            | 191
            | 206
            | 235
            | 249
            | 256
            | 16
            | 54
            | 55
            | 141
            | 145
            | 160
            | 161
            | 162
            | 173
            | 203
            | 219
            | 220
            | 341
            | 390 => self.dispatch_actor_vehicle_and_frame(state, opcode, advance),
            296 | 306 | 323 | 385 | 297 | 298 | 302 | 314 | 368 | 384 | 393 | 394 => {
                self.dispatch_actor_queries_and_misc(state, opcode)
            }
            _ => Err(RuntimeError::UnsupportedCommand(opcode)),
        }
    }

    fn dispatch_actor_human(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
        advance: &mut Advance,
    ) -> Result<(), RuntimeError> {
        match opcode {
            102 | 103 => self.dispatch_human_property_op(state, opcode),
            26 | 174 | 222 | 391 => self.dispatch_human_state_and_queries(state, opcode),
            82 | 128 | 131 | 132 | 224 | 352 => {
                self.dispatch_human_speech_model_and_life(state, opcode)
            }
            101 | 105 | 143 | 170 | 338 => self.dispatch_human_car_ops(state, opcode, advance),
            57 | 116 => self.dispatch_human_spatial_ops(state, opcode),
            112 | 115 | 117 | 151 | 152 | 211 | 215 | 216 | 339 | 340 | 342 => {
                self.dispatch_human_stack_and_events(state, opcode)
            }
            _ => Err(RuntimeError::UnsupportedCommand(opcode)),
        }
    }

    fn dispatch_human_property_op(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
    ) -> Result<(), RuntimeError> {
        match opcode {
            103 => {
                // HUMAN_GETPROPERTY (mafia-re c894500
                // game/mission/C_program.cpp:4438-4454): a bad actor
                // register, a non-human or a bad float register advance
                // without effect. Otherwise the float register gets the
                // property as a percentage of its maximum (0 for a zero
                // maximum), and a not-alive human reads 0 energy.
                let Some(&HumanPropertyParameter::Get {
                    actor,
                    float_register,
                    property,
                }) = self.current_human_property(state)
                else {
                    return Err(RuntimeError::Domain(
                        "current getproperty parameter unavailable",
                    ));
                };
                if let Some(read) = self.human_property_target(actor, property)? {
                    if float_register >= 0 && float_register < *self.float_count as i32 {
                        let mut value = if read.max == 0.0 {
                            0.0
                        } else {
                            read.current / read.max * 100.0
                        };
                        if property == crate::human_actor::HUMAN_PROPERTY_ENERGY && !read.alive {
                            value = 0.0;
                        }
                        let bank = self.floats.as_mut().ok_or(RuntimeError::Domain(
                            "float bank unavailable for admitted count",
                        ))?;
                        *bank
                            .get_mut(float_register as usize)
                            .ok_or(RuntimeError::Domain(
                                "float destination outside admitted bank",
                            ))? = value;
                    }
                }
            }
            102 => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:4629-4674.
                // A threshold crossing needs the target's frame, a virtual
                // Hit and fresh HUD reads. Return the lease before the store
                // so that the session owns that whole ordered sequence.
                let Some(&HumanPropertyParameter::Set {
                    actor,
                    value,
                    property,
                }) = self.current_human_property(state)
                else {
                    return Err(RuntimeError::Domain(
                        "current setproperty parameter unavailable",
                    ));
                };
                if let Some(read) = self.human_property_target(actor, property)? {
                    let mut percent = value.value;
                    if value.register >= 0 && value.register < *self.float_count as i32 {
                        percent = *self
                            .floats
                            .as_ref()
                            .and_then(|bank| bank.get(value.register as usize))
                            .ok_or(RuntimeError::Domain("float source outside admitted bank"))?;
                    }
                    let stored = percent * 0.01 * read.max;
                    let target = self.actor_register(actor).ok_or(RuntimeError::Domain(
                        "setproperty actor vanished after its read",
                    ))?;
                    // `!(x < .01)` keeps the original's NaN behaviour.
                    if property == crate::human_actor::HUMAN_PROPERTY_ENERGY
                        && read.energy.partial_cmp(&0.01) != Some(std::cmp::Ordering::Less)
                        && stored < 0.01
                    {
                        if !self.backend.supports_scripted_death() {
                            return Err(RuntimeError::UnsupportedCommand(opcode));
                        }
                        return Err(RuntimeError::EnergyRequiresSession(ScriptEnergyCommand {
                            issuer: self
                                .owner
                                .ok_or(RuntimeError::Domain("missing energy command owner"))?,
                            pc: state.program_counter,
                            target,
                            change: ScriptEnergyChange::SetEnergy {
                                stored_bits: stored.to_bits(),
                            },
                        }));
                    }
                    self.backend
                        .lookup_world()
                        .map_err(RuntimeError::Lookup)?
                        .set_human_property(target, property, stored)
                        .map_err(RuntimeError::Lookup)?;
                    if read.game_player || read.wingman > -1 {
                        let lives = self.hud_lives(target)?;
                        let effect = if read.game_player {
                            RuntimeEffect::HudPlayerLives(lives)
                        } else {
                            RuntimeEffect::HudWingmanLives(read.wingman as u32, lives)
                        };
                        self.effect(state, effect)?;
                    }
                }
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        }
        Ok(())
    }

    fn dispatch_human_state_and_queries(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
    ) -> Result<(), RuntimeError> {
        match opcode {
            174 => {
                // GETENEMYAISTATE (mafia-re C_program.cpp:5698-5712):
                // writes normalized `C_entity::GetAIState()` into `float_regs[p[1]]`.
                let [actor_reg, float_reg] = self.pair_ints(state)?;
                if actor_reg >= 0
                    && (*self.actor_count as i32) > actor_reg
                    && float_reg >= 0
                    && (*self.float_count as i32) > float_reg
                {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        if let Some(ai_state) = self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .entity_ai_state(actor)
                            .map_err(RuntimeError::Lookup)?
                        {
                            if let Some(bank) = self.floats.as_mut() {
                                if let Some(slot) = bank.get_mut(float_reg as usize) {
                                    *slot = ai_state as f32;
                                }
                            }
                        }
                    }
                }
            }
            26 => {
                // Original CMD_ACT_SETSTATE: the script's actor without a
                // register, else the register's actor. Unresolved actors
                // advance without effect; host defects propagate.
                let (register, act) = self.act_state_payload(state)?;
                // Out-of-range and negative registers keep the script's
                // owner; an in-range empty slot resolves to no actor (the
                // native overwrite with NULL), never back to the owner.
                let actor = if register < 0 {
                    *self.owner
                } else if let Some(slots) = self.actors.as_deref() {
                    if (register as usize) < slots.len() {
                        match &slots[register as usize] {
                            RuntimeReferenceSlot::Reference(actor) => Some(*actor),
                            _ => None,
                        }
                    } else {
                        *self.owner
                    }
                } else {
                    *self.owner
                };
                if let Some(actor) = actor {
                    // Upstream-assigned ACT_STATE_* decodes to ACTSTATE_2/0/1,
                    // not identity.
                    let native = match act {
                        ActState::None => 2,
                        ActState::Active => 0,
                        ActState::Inactive => 1,
                    };
                    self.backend
                        .set_actor_act_state(actor, native)
                        .map_err(RuntimeError::Lookup)?;
                }
            }
            222 => {
                // HUMAN_HAVEBOX (mafia-re game/mission/C_program.cpp:1040-1052, 6335-6359):
                // p[0] = human actor reg, p[1] = has_box float reg, p[2] = box_index float reg (-1 if omitted).
                let words = self.current_remaining_words(state)?;
                let [Some(actor_reg), Some(has_box_reg), Some(box_idx_reg)] = words[..] else {
                    return Err(RuntimeError::Domain(
                        "HUMAN_HAVEBOX requires three decoded slots",
                    ));
                };
                if actor_reg >= 0
                    && (*self.actor_count as i32) > actor_reg
                    && has_box_reg >= 0
                    && (*self.float_count as i32) > has_box_reg
                {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        if let Some(carried) = self.backend.script_human_have_box(actor)? {
                            let flt_count = *self.float_count as i32;
                            let bank = self.floats.as_deref_mut().ok_or(RuntimeError::Domain(
                                "HUMAN_HAVEBOX float bank unavailable",
                            ))?;
                            let slot =
                                bank.get_mut(has_box_reg as usize)
                                    .ok_or(RuntimeError::Domain(
                                        "HUMAN_HAVEBOX float register unavailable",
                                    ))?;
                            *slot = if carried.is_some() { 1.0 } else { 0.0 };
                            if box_idx_reg >= 0 && box_idx_reg < flt_count {
                                let idx_slot = bank.get_mut(box_idx_reg as usize).ok_or(
                                    RuntimeError::Domain(
                                        "HUMAN_HAVEBOX index register unavailable",
                                    ),
                                )?;
                                *idx_slot = carried.map_or(-1.0, |idx| idx as f32);
                            }
                        }
                    }
                }
            }
            391 => {
                // HUMAN_GETACTANIMID (mafia-re game/mission/C_program.cpp:8580-8593):
                // p[0] = human actor reg, p[1] = float reg.
                let [actor_reg, float_reg] = self.pair_ints(state)?;
                if actor_reg >= 0
                    && (*self.actor_count as i32) > actor_reg
                    && float_reg >= 0
                    && (*self.float_count as i32) > float_reg
                {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        if let Some(anim_id) = self.backend.script_human_act_anim_id(actor)? {
                            let slot = self
                                .floats
                                .as_deref_mut()
                                .and_then(|bank| bank.get_mut(float_reg as usize))
                                .ok_or(RuntimeError::Domain(
                                    "HUMAN_GETACTANIMID float bank unavailable",
                                ))?;
                            *slot = anim_id as f32;
                        }
                    }
                }
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        }
        Ok(())
    }

    fn dispatch_human_speech_model_and_life(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
    ) -> Result<(), RuntimeError> {
        match opcode {
            132 => {
                // HUMAN_TALK (mafia-re C_program.cpp:5230-5252):
                // p[0] = actor_reg, p[1] = speech_id, p[2] = kind.
                let values = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::human_talk_parameter)
                    .map(HumanTalkParameter::values)
                    .ok_or(RuntimeError::Domain(
                        "current human_talk parameter unavailable",
                    ))?;
                let actor_reg = values[0].unwrap_or(-1);
                let speech_id = values[1].unwrap_or(0) as u32;
                let kind = values[2].unwrap_or(0);
                let actor = if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    self.actor_register(actor_reg)
                } else {
                    None
                };
                self.effect(
                    state,
                    RuntimeEffect::HumanTalk {
                        actor,
                        speech_id,
                        kind,
                    },
                )?;
            }
            82 => {
                // HUMAN_LOOKTOACTOR (mafia-re C_program.cpp:4197):
                // p[0] = actor_reg, p[1] = optional target_actor_reg (default -1),
                // p[2] = optional flags (default 0).
                let values = self.current_remaining_words(state)?;
                let actor_reg = values.first().copied().flatten().unwrap_or(-1);
                let target_reg = values.get(1).copied().flatten().unwrap_or(-1);
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        let target = if target_reg >= 0 && (*self.actor_count as i32) > target_reg {
                            self.actor_register(target_reg)
                        } else {
                            None
                        };
                        self.effect(state, RuntimeEffect::HumanLookToActor { actor, target })?;
                    }
                }
            }
            352 => {
                // HUMAN_CANDIE (mafia-re C_program.cpp:7470):
                // scalar int flag toggling whether the program's owner human can die.
                let value = self.value_at(state)?;
                self.effect(
                    state,
                    RuntimeEffect::HumanCanDie {
                        actor: *self.owner,
                        can_die: value != 0,
                    },
                )?;
            }
            128 => {
                // HUMAN_CHANGEMODEL (mafia-re game/mission/C_program.cpp:5164-5172):
                // S_name_params: actor register + quoted model filename.
                let Some(&ExtendedParameter::HumanChangeModel {
                    register,
                    name: full_name,
                    name_len: full_len,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current human_changemodel parameter unavailable",
                    ));
                };
                if register >= 0 && (*self.actor_count as i32) > register {
                    if let Some(actor) = self.actor_register(register) {
                        let mut name = [0u8; 48];
                        let copy_len = (full_len as usize).min(name.len());
                        name[..copy_len].copy_from_slice(&full_name[..copy_len]);
                        self.effect(
                            state,
                            RuntimeEffect::HumanChangeModel {
                                actor,
                                name,
                                name_len: copy_len as u8,
                            },
                        )?;
                    }
                }
            }
            131 => {
                // HUMAN_DEATH (mafia-re game/mission/C_program.cpp:5187-5195):
                // scalar actor reg -> DeathActorAdd(actor).
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.actor_count as i32) > reg {
                    if let Some(actor) = self.actor_register(reg) {
                        self.effect(state, RuntimeEffect::HumanDeath { actor })?;
                    }
                }
            }
            224 => {
                // HUMAN_STOPTALK (mafia-re game/mission/C_program.cpp:6374-6384):
                // scalar human actor reg -> DeathHumanTalk(human).
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.actor_count as i32) > reg {
                    if let Some(actor) = self.actor_register(reg) {
                        self.effect(state, RuntimeEffect::HumanStopTalk { actor })?;
                    }
                }
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        }
        Ok(())
    }

    fn dispatch_human_car_ops(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
        advance: &mut Advance,
    ) -> Result<(), RuntimeError> {
        match opcode {
            101 => {
                // COMPAREOWNERWITHEX (mafia-re fe7e746
                // game/mission/C_program.cpp:4418-4437): compares human's live
                // car (`GetCar`) against `actor_regs[value2]` (including empty
                // slot == None) and jumps to `name1` if equal, `name2` if not.
                // Out-of-range registers, missing actor1, or non-human actor1
                // fall through (`NextCommand(NULL)`).
                let Some(ExtendedParameter::CompareOwner {
                    value1,
                    value2,
                    name1,
                    name2,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current compareownerwithex parameter unavailable",
                    ));
                };
                let (v1, v2) = (*value1, *value2);
                let num = *self.actor_count as i32;
                let mut target_label: Option<&[u8]> = None;
                if v1 >= 0 && v1 < num && v2 >= 0 && v2 < num {
                    if let Some(actor1) = self.actor_register(v1) {
                        if let Some(car) = self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .human_car(actor1)
                            .map_err(RuntimeError::Lookup)?
                        {
                            let actor2 = self.actor_register(v2);
                            target_label = Some(if car == actor2 {
                                name1.as_ref()
                            } else {
                                name2.as_ref()
                            });
                        }
                    }
                }
                if let Some(label) = target_label {
                    if let Some(target) = self.jump_to_label(label) {
                        *advance = Advance::Jump(target);
                    }
                }
            }
            105 => {
                // Original CMD_HUMAN_GETOWNER (mafia-re 113b5b6
                // game/mission/C_program.cpp:4325-4339, dispatching
                // C_program::Process GAME 0x46d3b0; C_human::GetCar GAME
                // 0x47b7b0): with out-of-range registers or a missing source
                // actor breaks leaving the destination untouched, like the
                // native register guards. A resolved non-human advances
                // without dest write (native type gate). A human writes its
                // live car latch (null becomes empty). The three-conjunct
                // nulling gate (GetCar()->GetType() == ACTOR_CAR plus
                // action_state != HUMAN_ACTION_CAR 9 per C_human.h:145 with
                // seat > -1) needs enter-car AI and stays DEFERRED: the car
                // latch is an untyped ActorReferenceId, so the type conjunct
                // is deferred with the seat/action writers. Only a refusing
                // world stops dispatch.
                let pair = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.pair_parameter())
                    .map(|parameter| parameter.values())
                    .ok_or(RuntimeError::Domain(
                        "current getowner parameter unavailable",
                    ))?;
                let (src, dst) = (
                    pair[0].ok_or(RuntimeError::Domain("current getowner source unavailable"))?,
                    pair[1].ok_or(RuntimeError::Domain(
                        "current getowner destination unavailable",
                    ))?,
                );
                if src < 0
                    || dst < 0
                    || (*self.actor_count as i32) <= src
                    || (*self.actor_count as i32) <= dst
                {
                    // Native register guards break first.
                } else if let Some(actor) = self.actor_register(src) {
                    let car = self
                        .backend
                        .lookup_world()
                        .map_err(RuntimeError::Lookup)?
                        .human_car(actor)
                        .map_err(RuntimeError::Lookup)?;
                    if let Some(car) = car {
                        let actors = self.actors.as_mut().ok_or(RuntimeError::Domain(
                            "actor bank unavailable for admitted count",
                        ))?;
                        let slot = actors.get_mut(dst as usize).ok_or(RuntimeError::Domain(
                            "actor destination outside admitted bank",
                        ))?;
                        *slot = car
                            .map_or(RuntimeReferenceSlot::Empty, RuntimeReferenceSlot::Reference);
                    }
                }
            }
            143 => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:5374-5380.
                // ISCARUSABLE stores 1.0 or 0.0. A missing register or
                // resolved non-car leaves the destination unchanged.
                let pair = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.pair_parameter())
                    .map(|parameter| parameter.values())
                    .ok_or(RuntimeError::Domain(
                        "current iscarusable parameter unavailable",
                    ))?;
                let (areg, freg) = (
                    pair[0].ok_or(RuntimeError::Domain(
                        "current iscarusable actor unavailable",
                    ))?,
                    pair[1].ok_or(RuntimeError::Domain(
                        "current iscarusable float register unavailable",
                    ))?,
                );
                if areg < 0
                    || freg < 0
                    || (*self.actor_count as i32) <= areg
                    || (*self.float_count as i32) <= freg
                {
                } else if let Some(actor) = self.actor_register(areg) {
                    let usable = self
                        .backend
                        .lookup_world()
                        .map_err(RuntimeError::Lookup)?
                        .is_car_usable(actor)
                        .map_err(RuntimeError::Lookup)?;
                    if let Some(usable) = usable {
                        let bank = self.floats.as_mut().ok_or(RuntimeError::Domain(
                            "float bank unavailable for admitted count",
                        ))?;
                        let slot = bank.get_mut(freg as usize).ok_or(RuntimeError::Domain(
                            "float destination outside admitted bank",
                        ))?;
                        *slot = if usable { 1.0 } else { 0.0 };
                    }
                }
            }
            170 => {
                // HUMAN_FROMCAR (mafia-re game/mission/C_program.cpp:5647-5670):
                // p[0] = human actor reg, p[1] = destination exit frame reg.
                let [actor_reg, frame_reg] = self.pair_ints(state)?;
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(human) = self.actor_register(actor_reg) {
                        if let Some(frame) = self.frame_operand("HUMAN_FROMCAR", frame_reg)? {
                            self.effect(state, RuntimeEffect::HumanFromCar { human, frame })?;
                        }
                    }
                }
            }
            338 => {
                // HUMAN_ENTERTOTRUCK (mafia-re game/mission/C_program.cpp:7859-7878):
                // p[0] = human actor reg, p[1] = truck actor reg, p[2] = enter flag.
                let words = self.current_remaining_words(state)?;
                let [Some(human_reg), Some(truck_reg), Some(enter)] = words[..] else {
                    return Err(RuntimeError::Domain(
                        "HUMAN_ENTERTOTRUCK requires three parameters",
                    ));
                };
                let act_count = *self.actor_count as i32;
                if human_reg >= 0
                    && human_reg < act_count
                    && truck_reg >= 0
                    && truck_reg < act_count
                {
                    if let (Some(human), Some(truck)) = (
                        self.actor_register(human_reg),
                        self.actor_register(truck_reg),
                    ) {
                        self.effect(
                            state,
                            RuntimeEffect::SetpieceOp {
                                op: SetpieceOpKind::HumanEnterToTruck,
                                target: SetpieceTarget::ActorPair(human, truck),
                                arg0: i32::from(enter != 0),
                                arg1: 0,
                                arg2_bits: 0,
                            },
                        )?;
                    }
                }
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        }
        Ok(())
    }

    fn dispatch_human_spatial_ops(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
    ) -> Result<(), RuntimeError> {
        match opcode {
            57 => {
                // Original CMD_GETACTORSDIST (mafia-re 113b5b6
                // game/mission/C_program.cpp:3631-3650, dispatching
                // C_program::Process GAME 0x46d3b0; S_vector::Magnitude):
                // with a bad float register breaks leaving the bank
                // untouched, else stores 0.0 first. Bad or missing actor
                // registers leave that 0.0 and advance. Live frames supply
                // world positions for the distance; a missing frame leaves
                // 0.0. With the fourth word set and the second actor dead,
                // the distance clamps to at least 0.1 then negates. Only a
                // refusing world stops dispatch.
                let values = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.getactorsdist_parameter())
                    .map(|parameter| parameter.values())
                    .ok_or(RuntimeError::Domain(
                        "current getactorsdist parameter unavailable",
                    ))?;
                let (areg_a, areg_b, freg, dead_flag) = (
                    values[0].ok_or(RuntimeError::Domain(
                        "current getactorsdist actor-a unavailable",
                    ))?,
                    values[1].ok_or(RuntimeError::Domain(
                        "current getactorsdist actor-b unavailable",
                    ))?,
                    values[2].ok_or(RuntimeError::Domain(
                        "current getactorsdist float register unavailable",
                    ))?,
                    values[3].ok_or(RuntimeError::Domain(
                        "current getactorsdist dead flag unavailable",
                    ))?,
                );
                if freg < 0 || (*self.float_count as i32) <= freg {
                    // Native float-register guard breaks first.
                } else {
                    let bank = self.floats.as_mut().ok_or(RuntimeError::Domain(
                        "float bank unavailable for admitted count",
                    ))?;
                    let slot = bank.get_mut(freg as usize).ok_or(RuntimeError::Domain(
                        "float destination outside admitted bank",
                    ))?;
                    *slot = 0.0;
                    if let (Some(actor_a), Some(actor_b)) =
                        (self.actor_register(areg_a), self.actor_register(areg_b))
                    {
                        let mut distance: Option<f32> = None;
                        // Resolve frames live; frameless actors are a host-only
                        // state with no native branch (the original
                        // dereferences GetFrame() unconditionally), so they
                        // keep the stored 0.0 instead of touching null.
                        let frame_a = self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .actor_frame(actor_a)
                            .map_err(RuntimeError::Lookup)?;
                        let frame_b = self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .actor_frame(actor_b)
                            .map_err(RuntimeError::Lookup)?;
                        if let (Some(frame_a), Some(frame_b)) = (frame_a, frame_b) {
                            let pos_a = self
                                .backend
                                .lookup_world()
                                .map_err(RuntimeError::Lookup)?
                                .frame_world_position(frame_a)
                                .map_err(RuntimeError::Lookup)?;
                            let pos_b = self
                                .backend
                                .lookup_world()
                                .map_err(RuntimeError::Lookup)?
                                .frame_world_position(frame_b)
                                .map_err(RuntimeError::Lookup)?;
                            let dx = pos_a[0] - pos_b[0];
                            let dy = pos_a[1] - pos_b[1];
                            let dz = pos_a[2] - pos_b[2];
                            distance = Some((dx * dx + dy * dy + dz * dz).sqrt());
                        }
                        if let Some(mut value) = distance {
                            if dead_flag != 0 {
                                let dead_b = self
                                    .backend
                                    .lookup_world()
                                    .map_err(RuntimeError::Lookup)?
                                    .actor_dead(actor_b)
                                    .map_err(RuntimeError::Lookup)?;
                                if dead_b {
                                    if value < 0.1 {
                                        value = 0.1;
                                    }
                                    value *= -1.0;
                                }
                            }
                            let bank = self.floats.as_mut().ok_or(RuntimeError::Domain(
                                "float bank unavailable for admitted count",
                            ))?;
                            let slot = bank.get_mut(freg as usize).ok_or(RuntimeError::Domain(
                                "float destination outside admitted bank",
                            ))?;
                            *slot = value;
                        }
                    }
                    // Bad or missing actor registers leave the stored 0.0.
                }
            }
            116 => {
                // FINDNEARACTOR (mafia-re game/mission/C_program.cpp:4895-4924):
                // p[0] = source actor reg, p[1] = dest actor reg, p[2] = ACTOR_* type code.
                let words = self.current_remaining_words(state)?;
                let [Some(src_reg), Some(dst_reg), Some(actor_type)] = words[..] else {
                    return Err(RuntimeError::Domain(
                        "FINDNEARACTOR requires three parameters",
                    ));
                };
                let act_count = *self.actor_count as i32;
                if src_reg >= 0 && src_reg < act_count && dst_reg >= 0 && dst_reg < act_count {
                    if let Some(source) = self.actor_register(src_reg) {
                        let found =
                            self.backend
                                .script_find_near_actor(source, actor_type, *self.owner)?;
                        let slot = self
                            .actors
                            .as_deref_mut()
                            .and_then(|bank| bank.get_mut(dst_reg as usize))
                            .ok_or(RuntimeError::Domain(
                                "FINDNEARACTOR destination actor bank unavailable",
                            ))?;
                        *slot = found
                            .map_or(RuntimeReferenceSlot::Empty, RuntimeReferenceSlot::Reference);
                    }
                }
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        }
        Ok(())
    }

    fn dispatch_human_stack_and_events(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
    ) -> Result<(), RuntimeError> {
        match opcode {
            211 => {
                // GETACTIVEPLAYER (C_program.cpp:5830-5837):
                // actor_regs[reg] = act_mission->GetGame()->GetPlayer().
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.actor_count as i32) > reg {
                    self.effect(state, RuntimeEffect::GetActivePlayer(reg as usize))?;
                }
            }
            151 | 152 | 215 | 216 => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:5436-5474.
                use ScriptStackCommand::*;
                if let Some(actor) = self.actor_register(self.value_at(state)?) {
                    let command = match opcode {
                        151 => PushInventory(actor),
                        152 => PopInventory(actor),
                        215 => PushCharacter(actor),
                        216 if self.backend.supports_scripted_death() => {
                            return Err(RuntimeError::EnergyRequiresSession(ScriptEnergyCommand {
                                issuer: self
                                    .owner
                                    .ok_or(RuntimeError::Domain("missing character pop owner"))?,
                                pc: state.program_counter,
                                target: actor,
                                change: ScriptEnergyChange::PopCharacter,
                            }));
                        }
                        216 => PopCharacter(actor),
                        _ => unreachable!(),
                    };
                    self.effect(state, RuntimeEffect::MissionStack(command))?;
                }
            }
            339 | 340 => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:7879-7894.
                let reg = self.value_at(state)?;
                if reg >= 0 && (reg as u32) < *self.float_count {
                    let command = if opcode == 339 {
                        ScriptStackCommand::PushFloat(reg as usize)
                    } else {
                        ScriptStackCommand::PopFloat(reg as usize)
                    };
                    self.effect(state, RuntimeEffect::MissionStack(command))?;
                }
            }
            112 | 115 | 117 => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:4838-4867,4977-4992.
                // A wrong actor type keeps the binding. A null register
                // clears it, with the original horn-to-fire quirk.
                use GameScriptEvent::{PlayerFire, PlayerHorn, Timeout};
                let [register, event] = self.pair_ints(state)?;
                let recipient = self.actor_register(register);
                let kind = match (opcode, recipient) {
                    (112, _) => Timeout,
                    (117, Some(_)) => PlayerHorn,
                    _ => PlayerFire,
                };
                match recipient {
                    None => self.effect(state, RuntimeEffect::RegisterEvent(kind, None, 0))?,
                    Some(actor)
                        if self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .has_event_program_type(actor)
                            .map_err(RuntimeError::Lookup)? =>
                    {
                        self.effect(
                            state,
                            RuntimeEffect::RegisterEvent(kind, Some(actor), event),
                        )?;
                    }
                    Some(_) => {}
                }
            }
            342 => {
                // SETNPCKILLEVENT (mafia-re game/mission/C_program.cpp:1214-1231, 7903-7915):
                // S_event_params: actor_reg, event_id, quoted NPC name pattern.
                let Some(&ExtendedParameter::SetNpcKillEvent {
                    actor_reg,
                    event_id,
                    name,
                    name_len,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current setnpckillevent parameter unavailable",
                    ));
                };
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        self.effect(
                            state,
                            RuntimeEffect::SetNpcKillEvent {
                                actor,
                                event_id,
                                name,
                                name_len,
                            },
                        )?;
                    }
                }
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        }
        Ok(())
    }

    fn dispatch_actor_vehicle_and_frame(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
        advance: &mut Advance,
    ) -> Result<(), RuntimeError> {
        match opcode {
            14 | 16 | 17 | 124 | 125 | 173 | 206 | 233 | 249 | 250 | 256 | 299 => {
                self.dispatch_frame_and_model_ops(state, opcode, advance)
            }
            58
            | 106
            | 107
            | 140
            | 169
            | 193..=199
            | 214
            | 238
            | 303
            | 304
            | 315
            | 330
            | 331
            | 337
            | 343
            | 348
            | 363
            | 376
            | 381
            | 387
            | 392 => self.vehicle_command(state, opcode),
            147 | 148 | 149 | 150 | 191 | 235 => {
                self.dispatch_car_physics_and_damage_ops(state, opcode)
            }
            141 | 162 | 203 | 390 => self.dispatch_car_doors_and_env_ops(state, opcode),
            54 | 55 | 145 | 160 | 161 | 341 => self.dispatch_airplane_and_wagon_ops(state, opcode),
            39 | 204 | 219 | 220 | 360 => {
                self.dispatch_door_and_actor_lifecycle_ops(state, opcode)
            }
            _ => Err(RuntimeError::UnsupportedCommand(opcode)),
        }
    }

    fn dispatch_frame_and_model_ops(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
        advance: &mut Advance,
    ) -> Result<(), RuntimeError> {
        match opcode {
            14 => {
                *advance = self.dispatch_frm_seton(state)?;
            }
            17 => {
                // FRM_LINKTO (mafia-re 2a0d9f5 game/mission/C_program.cpp:3438-3451):
                // links `frame_regs[p[0]]` to `frame_regs[p[1]]`, or to the
                // scene's primary sector when p[1] is out of range or empty.
                let [child_reg, parent_reg] = self.pair_ints(state)?;
                if let Some(child) = self.frame_operand("FRM_LINKTO", child_reg)? {
                    let parent = self.frame_operand("FRM_LINKTO", parent_reg)?;
                    self.backend
                        .lookup_world()
                        .and_then(|world| world.link_frame_to(child, parent))
                        .map_err(RuntimeError::Lookup)?;
                }
            }
            125 => {
                // MODEL_STOPANIM (mafia-re 2a0d9f5 game/mission/C_program.cpp:5153-5162):
                // stops slot-0 animation on `frame_regs[p[0]]` when it is a model.
                let reg = self.value_at(state)?;
                if let Some(frame) = self.frame_operand("MODEL_STOPANIM", reg)? {
                    self.backend
                        .lookup_world()
                        .and_then(|world| world.stop_model_anim(frame))
                        .map_err(RuntimeError::Lookup)?;
                    self.effect(state, RuntimeEffect::ModelStopAnim(frame))?;
                }
            }
            233 | 299 => {
                // GETACTORFRAME (233, C_program.cpp:6520): p[0] = actor_reg, p[1] = frame_reg.
                // GETFRAMEFROMACTOR (299, C_program.cpp:7407): p[0] = frame_reg, p[1] = actor_reg.
                let [p0, p1] = self.pair_ints(state)?;
                let (actor_reg, frame_reg) = if opcode == 233 { (p0, p1) } else { (p1, p0) };
                if actor_reg >= 0
                    && (*self.actor_count as i32) > actor_reg
                    && frame_reg >= 0
                    && (*self.frame_count as i32) > frame_reg
                {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        let frame = self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .actor_frame(actor)
                            .map_err(RuntimeError::Lookup)?;
                        let slot = self
                            .frames
                            .as_deref_mut()
                            .and_then(|bank| bank.get_mut(frame_reg as usize))
                            .ok_or(RuntimeError::Domain("frame register bank unavailable"))?;
                        *slot = match frame {
                            Some(id) => RuntimeReferenceSlot::Reference(id),
                            None => RuntimeReferenceSlot::Empty,
                        };
                    }
                }
            }
            250 => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:6690-6712.
                let [frame_reg, float_reg] = self.pair_ints(state)?;
                if let Some(frame) = self.frame_operand("FRM_SETPOS", frame_reg)? {
                    if float_reg >= 0
                        && float_reg
                            .checked_add(2)
                            .is_some_and(|last| last < *self.float_count as i32)
                    {
                        let idx = float_reg as usize;
                        let pos = self
                            .floats
                            .as_deref()
                            .and_then(|bank| bank.get(idx..idx + 3))
                            .ok_or(RuntimeError::Domain("FRM_SETPOS float bank unavailable"))?;
                        let pos_bits = [pos[0], pos[1], pos[2]].map(f32::to_bits);
                        self.effect(state, RuntimeEffect::FrameSetPos { frame, pos_bits })?;
                    }
                }
            }
            124 => {
                // Original CMD_MODEL_PLAYANIM (mafia-re 2a0d9f5
                // game/mission/C_program.cpp:5134-5152, dispatching
                // C_program::Process GAME 0x46d3b0):
                // if (reg >= 0 && reg < num_frame_regs && frame_regs[reg])
                //   anim_cache.Create(name); SetAnimation; AddAnimModel;
                let Some(&ExtendedParameter::ModelPlayAnim { register, .. }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current model_playanim parameter unavailable",
                    ));
                };
                if let Some(frame) = self.frame_operand("MODEL_PLAYANIM", register)? {
                    self.effect(
                        state,
                        RuntimeEffect::Presentation(ScriptPresentationCommand::ModelPlayAnim(
                            frame,
                        )),
                    )?;
                }
            }
            206 => {
                // DESTROY_PHYSICALOBJECT (mafia-re game/mission/C_program.cpp:7480-7497):
                // scalar frame reg identifying temporary ACTOR_PUBLIC_PHYSICS to remove.
                let reg = self.value_at(state)?;
                if let Some(frame) = self.frame_operand("DESTROY_PHYSICALOBJECT", reg)? {
                    self.effect(state, RuntimeEffect::DestroyPhysicalObject { frame })?;
                }
            }
            249 | 256 => {
                // FRM_GETPOS (249, C_program.cpp:6674-6689) and
                // FRM_GETWORLDPOS (256, C_program.cpp:7324-7334):
                // p[0] = frame reg, p[1] = start of 3 consecutive float regs [x, y, z].
                let [frame_reg, float_reg] = self.pair_ints(state)?;
                let op_name = if opcode == 249 {
                    "FRM_GETPOS"
                } else {
                    "FRM_GETWORLDPOS"
                };
                if let Some(frame) = self.frame_operand(op_name, frame_reg)? {
                    if float_reg >= 0
                        && float_reg
                            .checked_add(2)
                            .is_some_and(|last| last < *self.float_count as i32)
                    {
                        let pos = if opcode == 249 {
                            self.backend.script_frame_local_pos(frame)?
                        } else {
                            self.backend.script_frame_world_pos(frame)?
                        };
                        let idx = float_reg as usize;
                        let dst = self
                            .floats
                            .as_deref_mut()
                            .and_then(|bank| bank.get_mut(idx..idx + 3))
                            .ok_or(RuntimeError::Domain(
                                "frame position float bank unavailable",
                            ))?;
                        dst.copy_from_slice(&pos);
                    }
                }
            }
            16 => {
                // FRM_ISON (mafia-re game/mission/C_program.cpp:8602-8612):
                // p[0] = frame reg, p[1] = float reg (null frame leaves dst untouched).
                let [frame_reg, float_reg] = self.pair_ints(state)?;
                if let Some(frame) = self.frame_operand("FRM_ISON", frame_reg)? {
                    if float_reg >= 0 && (*self.float_count as i32) > float_reg {
                        let on = self.backend.script_frame_is_on(frame)?;
                        let slot = self
                            .floats
                            .as_deref_mut()
                            .and_then(|bank| bank.get_mut(float_reg as usize))
                            .ok_or(RuntimeError::Domain("FRM_ISON float bank unavailable"))?;
                        *slot = if on { 1.0 } else { 0.0 };
                    }
                }
            }
            173 => {
                // SETMODELTOCAR (mafia-re game/mission/C_program.cpp:5679-5697):
                // scalar frame reg identifying a FRAME_MODEL parented to a car model.
                let reg = self.value_at(state)?;
                if let Some(frame) = self.frame_operand("SETMODELTOCAR", reg)? {
                    self.effect(
                        state,
                        RuntimeEffect::SetpieceOp {
                            op: SetpieceOpKind::SetModelToCar,
                            target: SetpieceTarget::Frame(frame),
                            arg0: 0,
                            arg1: 0,
                            arg2_bits: 0,
                        },
                    )?;
                }
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        }
        Ok(())
    }

    fn dispatch_car_physics_and_damage_ops(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
    ) -> Result<(), RuntimeError> {
        match opcode {
            147 => {
                // Original CMD_CAR_GETSPEED (mafia-re 113b5b6
                // game/mission/C_program.cpp:4994-5000, dispatching
                // C_program::Process GAME 0x46d3b0; C_Vehicle::GetSpeed GAME
                // 0x47b0f0 reads speed at 0x59c m/s): with bad registers
                // breaks leaving the float bank untouched. A resolved non-car
                // advances without store (native type gate). A car stores
                // `speed * 3.6f` km/h. The dynamics producer (SetVelocity)
                // stays open. Only a refusing world stops dispatch.
                let pair = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.pair_parameter())
                    .map(|parameter| parameter.values())
                    .ok_or(RuntimeError::Domain(
                        "current getspeed parameter unavailable",
                    ))?;
                let (areg, freg) = (
                    pair[0].ok_or(RuntimeError::Domain("current getspeed actor unavailable"))?,
                    pair[1].ok_or(RuntimeError::Domain(
                        "current getspeed float register unavailable",
                    ))?,
                );
                if areg < 0
                    || freg < 0
                    || (*self.actor_count as i32) <= areg
                    || (*self.float_count as i32) <= freg
                {
                } else if let Some(actor) = self.actor_register(areg) {
                    let speed = self
                        .backend
                        .lookup_world()
                        .map_err(RuntimeError::Lookup)?
                        .car_speed(actor)
                        .map_err(RuntimeError::Lookup)?;
                    if let Some(speed) = speed {
                        let bank = self.floats.as_mut().ok_or(RuntimeError::Domain(
                            "float bank unavailable for admitted count",
                        ))?;
                        let slot = bank.get_mut(freg as usize).ok_or(RuntimeError::Domain(
                            "float destination outside admitted bank",
                        ))?;
                        *slot = speed * 3.6;
                    }
                }
            }
            149 => {
                // Original CMD_CAR_FORCESTOP (mafia-re 113b5b6
                // game/mission/C_program.cpp:5803-5814, dispatching
                // C_program::Process GAME 0x46d3b0: `Deactivate(0)` +
                // `Reset(0.0f, true)`): with a bad register or a missing
                // actor breaks. A resolved non-car advances without effect
                // (native type gate). A car latches the stop; the
                // physics/AI effects of those calls stay DEFERRED (needs
                // vehicle dynamics, camera, HUD). Only a refusing world stops
                // dispatch.
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.actor_count as i32) > reg {
                    if let Some(actor) = self.actor_register(reg) {
                        self.backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .force_stop_car(actor)
                            .map_err(RuntimeError::Lookup)?;
                    }
                }
            }
            150 => {
                // Original CMD_CAR_BREAKMOTOR (mafia-re 113b5b6
                // game/mission/C_program.cpp:5002-5008, dispatching
                // C_program::Process GAME 0x46d3b0; C_car::SetBreakMotor GAME
                // 0x47b3e0 stores break_motor at 0x210d): with a bad actor
                // register breaks. A resolved non-car advances without effect
                // (native type gate). A car stores `p[1]`. Only a refusing
                // world stops dispatch.
                let pair = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.pair_parameter())
                    .map(|parameter| parameter.values())
                    .ok_or(RuntimeError::Domain(
                        "current breakmotor parameter unavailable",
                    ))?;
                let (areg, on) = (
                    pair[0].ok_or(RuntimeError::Domain("current breakmotor actor unavailable"))?,
                    pair[1].ok_or(RuntimeError::Domain(
                        "current breakmotor switch unavailable",
                    ))?,
                );
                if areg >= 0 && (*self.actor_count as i32) > areg {
                    if let Some(actor) = self.actor_register(areg) {
                        self.backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .set_car_break_motor(actor, on != 0)
                            .map_err(RuntimeError::Lookup)?;
                    }
                }
            }
            148 => {
                // CAR_SETSPEED (mafia-re game/mission/C_program.cpp:6178-6195):
                // S_int_float_params: car actor reg + speed in km/h (divided by 3.6f -> m/s).
                let Some(&ExtendedParameter::CarSetSpeed {
                    actor_reg,
                    speed_kmh,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current car_setspeed parameter unavailable",
                    ));
                };
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(car) = self.actor_register(actor_reg) {
                        self.effect(
                            state,
                            RuntimeEffect::CarSetSpeed {
                                car,
                                speed_mps_bits: (speed_kmh / 3.6).to_bits(),
                            },
                        )?;
                    }
                }
            }
            191 => {
                // SETTANKHITCOUNT (mafia-re game/mission/C_program.cpp:5852-5859):
                // p[0] = car actor reg, p[1] = tank hit count.
                let [actor_reg, count] = self.pair_ints(state)?;
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(car) = self.actor_register(actor_reg) {
                        self.effect(state, RuntimeEffect::SetTankHitCount { car, count })?;
                    }
                }
            }
            235 => {
                // CARDAMAGEVISIBLE (mafia-re game/mission/C_program.cpp:6542-6556):
                // scalar flag toggling player car damage HUD visibility.
                let on = self.value_at(state)?;
                self.effect(state, RuntimeEffect::CarDamageVisible(on != 0))?;
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        }
        Ok(())
    }

    fn dispatch_car_doors_and_env_ops(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
    ) -> Result<(), RuntimeError> {
        match opcode {
            141 => {
                // CAR_SETDOOROPEN (mafia-re game/mission/C_program.cpp:1463-1472, 5337-5355):
                // value1 = car actor reg, value2 = seat index (>= 0),
                // value = open percentage (* 0.01f, clamped to [0.0, 1.0]).
                let Some(&ExtendedParameter::IntIntFloat {
                    value1: actor_reg,
                    value2: seat,
                    value: open_pct,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current car_setdooropen parameter unavailable",
                    ));
                };
                if seat >= 0 && actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(car) = self.actor_register(actor_reg) {
                        let open = (open_pct * 0.01f32).clamp(0.0, 1.0);
                        self.effect(
                            state,
                            RuntimeEffect::SetpieceOp {
                                op: SetpieceOpKind::CarSetDoorOpen,
                                target: SetpieceTarget::Actor(car),
                                arg0: seat,
                                arg1: 0,
                                arg2_bits: open.to_bits(),
                            },
                        )?;
                    }
                }
            }
            162 => {
                // CAR_SETSPECCOLL (mafia-re game/mission/C_program.cpp:5565-5590):
                // p[0] = car actor reg, p[1] = enable flag.
                let [actor_reg, enable] = self.pair_ints(state)?;
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(car) = self.actor_register(actor_reg) {
                        self.effect(
                            state,
                            RuntimeEffect::SetpieceOp {
                                op: SetpieceOpKind::CarSetSpecColl,
                                target: SetpieceTarget::Actor(car),
                                arg0: i32::from(enable != 0),
                                arg1: 0,
                                arg2_bits: 0,
                            },
                        )?;
                    }
                }
            }
            203 => {
                // CAR_INWATER (mafia-re game/mission/C_program.cpp:6010-6018):
                // p[0] = car actor reg, p[1] = float reg.
                let [actor_reg, float_reg] = self.pair_ints(state)?;
                if actor_reg >= 0
                    && (*self.actor_count as i32) > actor_reg
                    && float_reg >= 0
                    && (*self.float_count as i32) > float_reg
                {
                    if let Some(car) = self.actor_register(actor_reg) {
                        if let Some(in_water) = self.backend.script_car_in_water(car)? {
                            let slot = self
                                .floats
                                .as_deref_mut()
                                .and_then(|bank| bank.get_mut(float_reg as usize))
                                .ok_or(RuntimeError::Domain(
                                    "CAR_INWATER float bank unavailable",
                                ))?;
                            *slot = if in_water { 1.0 } else { 0.0 };
                        }
                    }
                }
            }
            390 => {
                // POCZKURVENYCHBEDENCAR (mafia-re game/mission/C_program.cpp:8552-8564):
                // p[0] = car actor reg, p[1] = float reg, p[2] = box group id.
                let words = self.current_remaining_words(state)?;
                let [Some(car_reg), Some(float_reg), Some(group_id)] = words[..] else {
                    return Err(RuntimeError::Domain(
                        "POCZKURVENYCHBEDENCAR requires three parameters",
                    ));
                };
                if float_reg >= 0
                    && (*self.float_count as i32) > float_reg
                    && car_reg >= 0
                    && (*self.actor_count as i32) > car_reg
                {
                    if let Some(car) = self.actor_register(car_reg) {
                        if let Some(count) = self.backend.script_car_box_count(car, group_id)? {
                            let slot = self
                                .floats
                                .as_deref_mut()
                                .and_then(|bank| bank.get_mut(float_reg as usize))
                                .ok_or(RuntimeError::Domain(
                                    "POCZKURVENYCHBEDENCAR float bank unavailable",
                                ))?;
                            *slot = count as f32;
                        }
                    }
                }
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        }
        Ok(())
    }

    fn dispatch_airplane_and_wagon_ops(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
    ) -> Result<(), RuntimeError> {
        match opcode {
            54 => {
                // AIRPLANE_START (mafia-re game/mission/C_program.cpp:1463-1472, 3860-3872):
                // value1 = actor reg, value2 = mode, value = speed in km/h (converted to m/s).
                let Some(&ExtendedParameter::IntIntFloat {
                    value1: actor_reg,
                    value2: mode,
                    value: speed_kmh,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current airplane_start parameter unavailable",
                    ));
                };
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(plane) = self.actor_register(actor_reg) {
                        self.effect(
                            state,
                            RuntimeEffect::SetpieceOp {
                                op: SetpieceOpKind::AirplaneStart,
                                target: SetpieceTarget::Actor(plane),
                                arg0: mode,
                                arg1: 0,
                                arg2_bits: (speed_kmh / 3.6f32).to_bits(),
                            },
                        )?;
                    }
                }
            }
            55 => {
                // AIRPLANE_START2 (mafia-re game/mission/C_program.cpp:5540-5547):
                // scalar actor reg -> ((C_airplane *)actor)->Start2().
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.actor_count as i32) > reg {
                    if let Some(plane) = self.actor_register(reg) {
                        self.effect(
                            state,
                            RuntimeEffect::SetpieceOp {
                                op: SetpieceOpKind::AirplaneStart2,
                                target: SetpieceTarget::Actor(plane),
                                arg0: 0,
                                arg1: 0,
                                arg2_bits: 0,
                            },
                        )?;
                    }
                }
            }
            145 => {
                // AIRPLANE_ISDESTROYED (mafia-re game/mission/C_program.cpp:5383-5390):
                // p[0] = airplane actor reg, p[1] = float reg.
                let [actor_reg, float_reg] = self.pair_ints(state)?;
                if actor_reg >= 0
                    && (*self.actor_count as i32) > actor_reg
                    && float_reg >= 0
                    && (*self.float_count as i32) > float_reg
                {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        if let Some(destroyed) = self.backend.script_airplane_is_destroyed(actor)? {
                            let slot = self
                                .floats
                                .as_deref_mut()
                                .and_then(|bank| bank.get_mut(float_reg as usize))
                                .ok_or(RuntimeError::Domain(
                                    "AIRPLANE_ISDESTROYED float bank unavailable",
                                ))?;
                            *slot = if destroyed { 1.0 } else { 0.0 };
                        }
                    }
                }
            }
            160 => {
                // WAGON_SETEVENT (mafia-re game/mission/C_program.cpp:5548-5555):
                // p[0] = wagon actor reg, p[1] = event id; binds to calling program `this`.
                let [actor_reg, event_id] = self.pair_ints(state)?;
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(wagon) = self.actor_register(actor_reg) {
                        let target = match *self.owner {
                            Some(owner) => SetpieceTarget::ActorPair(wagon, owner),
                            None => SetpieceTarget::Actor(wagon),
                        };
                        self.effect(
                            state,
                            RuntimeEffect::SetpieceOp {
                                op: SetpieceOpKind::WagonSetEvent,
                                target,
                                arg0: event_id,
                                arg1: 0,
                                arg2_bits: 0,
                            },
                        )?;
                    }
                }
            }
            161 => {
                // WAGON_GETLASTNODE (mafia-re game/mission/C_program.cpp:5556-5564):
                // p[0] = wagon actor reg, p[1] = float reg.
                let [actor_reg, float_reg] = self.pair_ints(state)?;
                if actor_reg >= 0
                    && (*self.actor_count as i32) > actor_reg
                    && float_reg >= 0
                    && (*self.float_count as i32) > float_reg
                {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        if let Some(node) = self.backend.script_wagon_last_node(actor)? {
                            let slot = self
                                .floats
                                .as_deref_mut()
                                .and_then(|bank| bank.get_mut(float_reg as usize))
                                .ok_or(RuntimeError::Domain(
                                    "WAGON_GETLASTNODE float bank unavailable",
                                ))?;
                            *slot = node as f32;
                        }
                    }
                }
            }
            341 => {
                // AIRPLANESHOWDAMAGE (mafia-re game/mission/C_program.cpp:7895-7902):
                // p[0] = airplane actor reg, p[1] = show flag.
                let [actor_reg, show] = self.pair_ints(state)?;
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(plane) = self.actor_register(actor_reg) {
                        self.effect(
                            state,
                            RuntimeEffect::SetpieceOp {
                                op: SetpieceOpKind::AirplaneShowDamage,
                                target: SetpieceTarget::Actor(plane),
                                arg0: i32::from(show != 0),
                                arg1: 0,
                                arg2_bits: 0,
                            },
                        )?;
                    }
                }
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        }
        Ok(())
    }

    fn dispatch_door_and_actor_lifecycle_ops(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
    ) -> Result<(), RuntimeError> {
        match opcode {
            39 => {
                // DOOR_LOCK (mafia-re C_program.cpp:3618-3625):
                // mutates `DoorState::locked` on target `ACTOR_DOOR`.
                let [actor_reg, locked] = self.pair_ints(state)?;
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        self.backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .set_door_locked(actor, locked != 0)
                            .map_err(RuntimeError::Lookup)?;
                    }
                }
            }
            360 => {
                // DOOR_GETSTATE (mafia-re 2a0d9f5 game/mission/C_program.cpp:8137-8146).
                let [actor_reg, float_reg] = self.pair_ints(state)?;
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        if let Some(door_state) = self.backend.script_door_state(actor)? {
                            if float_reg >= 0 && (*self.float_count as i32) > float_reg {
                                let slot = self
                                    .floats
                                    .as_deref_mut()
                                    .and_then(|bank| bank.get_mut(float_reg as usize))
                                    .ok_or(RuntimeError::Domain(
                                        "door state float register unavailable",
                                    ))?;
                                *slot = door_state as f32;
                                crate::native_precision::record_binary32_store(
                                    door_state as f64,
                                    *slot,
                                );
                            }
                        }
                    }
                }
            }
            204 => {
                let register = self.value_at(state)?;
                if let Some(actor) = self.actor_register(register) {
                    self.backend
                        .lookup_world()
                        .map_err(RuntimeError::Lookup)?
                        .force_human_fall(actor)
                        .map_err(RuntimeError::Lookup)?;
                }
            }
            219 => {
                // ACTOR_DUPLICATE (mafia-re game/mission/C_program.cpp:6246-6300):
                // p[0] = src actor reg, p[1] = dst actor reg, p[2] = plain_actor flag.
                let words = self.current_remaining_words(state)?;
                let [Some(src_reg), Some(dst_reg), Some(plain_flag)] = words[..] else {
                    return Err(RuntimeError::Domain(
                        "ACTOR_DUPLICATE requires three parameters",
                    ));
                };
                let act_count = *self.actor_count as i32;
                if src_reg >= 0 && src_reg < act_count && dst_reg >= 0 && dst_reg < act_count {
                    if let Some(source) = self.actor_register(src_reg) {
                        // Clear destination to NULL first, matching `actor_regs[p[1]] = NULL`.
                        {
                            let slot = self
                                .actors
                                .as_deref_mut()
                                .and_then(|bank| bank.get_mut(dst_reg as usize))
                                .ok_or(RuntimeError::Domain(
                                    "ACTOR_DUPLICATE destination actor bank unavailable",
                                ))?;
                            *slot = RuntimeReferenceSlot::Empty;
                        }
                        let duplicated = self
                            .backend
                            .script_actor_duplicate(source, plain_flag != 0)?;
                        if let Some(new_actor) = duplicated {
                            let slot = self
                                .actors
                                .as_deref_mut()
                                .and_then(|bank| bank.get_mut(dst_reg as usize))
                                .ok_or(RuntimeError::Domain(
                                    "ACTOR_DUPLICATE destination actor bank unavailable",
                                ))?;
                            *slot = RuntimeReferenceSlot::Reference(new_actor);
                        }
                    }
                }
            }
            220 => {
                // ACTOR_DELETE (mafia-re game/mission/C_program.cpp:6301-6308):
                // scalar actor reg -> RemoveTemporaryActor(actor).
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.actor_count as i32) > reg {
                    if let Some(actor) = self.actor_register(reg) {
                        self.effect(
                            state,
                            RuntimeEffect::SetpieceOp {
                                op: SetpieceOpKind::ActorDelete,
                                target: SetpieceTarget::Actor(actor),
                                arg0: 0,
                                arg1: 0,
                                arg2_bits: 0,
                            },
                        )?;
                    }
                }
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        }
        Ok(())
    }

    fn dispatch_actor_queries_and_misc(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
    ) -> Result<(), RuntimeError> {
        match opcode {
            296 | 306 => {
                let register = self.value_at(state)?;
                if register >= 0 && register < *self.float_count as i32 {
                    let query = if opcode == 296 {
                        PlayerPoliceQuery::RecentlySeen
                    } else {
                        PlayerPoliceQuery::PoliceItch
                    };
                    let result = self.backend.player_police_query(query)?;
                    let slot = self
                        .floats
                        .as_mut()
                        .and_then(|bank| bank.get_mut(register as usize))
                        .ok_or(RuntimeError::Domain("police query float slot unavailable"))?;
                    *slot = if result { 1.0 } else { 0.0 };
                }
            }
            323 => {
                // ISPOINTINAREA (mafia-re game/mission/C_program.cpp:7637-7655):
                // p[0] = point float reg (3 floats), p[1] = area frame reg, p[2] = result float reg.
                let words = self.current_remaining_words(state)?;
                let [Some(point_reg), Some(frame_reg), Some(result_reg)] = words[..] else {
                    return Err(RuntimeError::Domain(
                        "ISPOINTINAREA requires three registers",
                    ));
                };
                let flt_count = *self.float_count as i32;
                if point_reg >= 0
                    && point_reg
                        .checked_add(2)
                        .is_some_and(|last| last < flt_count)
                    && result_reg >= 0
                    && result_reg < flt_count
                {
                    if let Some(frame) = self.frame_operand("ISPOINTINAREA", frame_reg)? {
                        let idx = point_reg as usize;
                        let point = {
                            let bank = self.floats.as_deref().ok_or(RuntimeError::Domain(
                                "ISPOINTINAREA float bank unavailable",
                            ))?;
                            [bank[idx], bank[idx + 1], bank[idx + 2]]
                        };
                        if let Some(inside) = self.backend.script_is_point_in_area(frame, point)? {
                            let slot = self
                                .floats
                                .as_deref_mut()
                                .and_then(|bank| bank.get_mut(result_reg as usize))
                                .ok_or(RuntimeError::Domain(
                                    "ISPOINTINAREA result register unavailable",
                                ))?;
                            *slot = if inside { 1.0 } else { 0.0 };
                        }
                    }
                }
            }
            385 => {
                // GROUP_DISBAND (mafia-re game/mission/C_program.cpp:8430-8503):
                // p[0] = float reg holding AI group ID (unsigned bounds check).
                let words = self.current_remaining_words(state)?;
                let Some(reg) = words.first().copied().flatten() else {
                    return Err(RuntimeError::Domain(
                        "GROUP_DISBAND group register unavailable",
                    ));
                };
                if (reg as u32) < *self.float_count {
                    let raw = self
                        .floats
                        .as_deref()
                        .and_then(|bank| bank.get(reg as usize).copied())
                        .unwrap_or(0.0);
                    let group_id = if raw.is_finite() && raw >= 0.0 {
                        raw as u32
                    } else {
                        0
                    };
                    self.effect(state, RuntimeEffect::GroupDisband { group_id })?;
                }
            }
            297 | 298 => {
                // CTRL_READ (297) / CTRL_READEX (298, CONTROLS_PRESSED)
                // (mafia-re game/mission/C_program.cpp:1232-1250, 7379-7406).
                let words = self.current_remaining_words(state)?;
                let [Some(float_reg), Some(ctrl_id)] = words[..] else {
                    return Err(RuntimeError::Domain("CTRL_READ requires two parameters"));
                };
                if float_reg >= 0 && (*self.float_count as i32) > float_reg && ctrl_id >= 0 {
                    let val = self.backend.script_ctrl_read(ctrl_id, opcode == 298)?;
                    let slot = self
                        .floats
                        .as_deref_mut()
                        .and_then(|bank| bank.get_mut(float_reg as usize))
                        .ok_or(RuntimeError::Domain("CTRL_READ float bank unavailable"))?;
                    *slot = val;
                }
            }
            302 => {
                // SETPLAYERWFALLEVENT (mafia-re game/mission/C_program.cpp:4993-5006):
                // p[0] = actor reg, p[1] = event id; null/OOB clears with (NULL, 0).
                let [actor_reg, event_id] = self.pair_ints(state)?;
                let (target, arg0) = if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    match self.actor_register(actor_reg) {
                        Some(actor) => (SetpieceTarget::Actor(actor), event_id),
                        None => (SetpieceTarget::None, 0),
                    }
                } else {
                    (SetpieceTarget::None, 0)
                };
                self.effect(
                    state,
                    RuntimeEffect::SetpieceOp {
                        op: SetpieceOpKind::SetPlayerWFallEvent,
                        target,
                        arg0,
                        arg1: 0,
                        arg2_bits: 0,
                    },
                )?;
            }
            314 => {
                // FRAMEISTELEPHONE (mafia-re game/mission/C_program.cpp:7556-7563):
                // p[0] = frame reg, p[1] = float reg (null frame writes 0.0).
                let [frame_reg, float_reg] = self.pair_ints(state)?;
                if frame_reg >= 0
                    && (*self.frame_count as i32) > frame_reg
                    && float_reg >= 0
                    && (*self.float_count as i32) > float_reg
                {
                    let is_phone = match self.frame_operand("FRAMEISTELEPHONE", frame_reg)? {
                        Some(frame) => self.backend.script_frame_is_telephone(frame)?,
                        None => false,
                    };
                    let slot = self
                        .floats
                        .as_deref_mut()
                        .and_then(|bank| bank.get_mut(float_reg as usize))
                        .ok_or(RuntimeError::Domain(
                            "FRAMEISTELEPHONE float bank unavailable",
                        ))?;
                    *slot = if is_phone { 1.0 } else { 0.0 };
                }
            }
            368 => {
                // TAXIDRIVER_ENABLE (mafia-re game/mission/C_program.cpp:8228-8234).
                let on = self.value_at(state)?;
                self.effect(
                    state,
                    RuntimeEffect::SetpieceOp {
                        op: SetpieceOpKind::TaxiDriverEnable,
                        target: SetpieceTarget::None,
                        arg0: i32::from(on != 0),
                        arg1: 0,
                        arg2_bits: 0,
                    },
                )?;
            }
            384 => {
                // PUMPER_CANWORK (mafia-re game/mission/C_program.cpp:8504-8511,
                // C_pumper::ScriptCanPump GAME 0x481840): p[0] = pumper id, p[1] = float reg.
                let [pumper_id, float_reg] = self.pair_ints(state)?;
                if float_reg >= 0 && (*self.float_count as i32) > float_reg {
                    let status = self.backend.script_pumper_can_work(pumper_id as u32)?;
                    let slot = self
                        .floats
                        .as_deref_mut()
                        .and_then(|bank| bank.get_mut(float_reg as usize))
                        .ok_or(RuntimeError::Domain(
                            "PUMPER_CANWORK float bank unavailable",
                        ))?;
                    *slot = status as f32;
                }
            }
            393 => {
                // M7_ZASTAVZKURVENEPOLISE (mafia-re game/mission/C_program.cpp:8642-8645):
                // AIManager.police.ZastavMotorizovaneJednotky().
                self.effect(
                    state,
                    RuntimeEffect::SetpieceOp {
                        op: SetpieceOpKind::M7StopMotorizedPolice,
                        target: SetpieceTarget::None,
                        arg0: 0,
                        arg1: 0,
                        arg2_bits: 0,
                    },
                )?;
            }
            394 => {
                // ISVALIDTAXIPASSENGER (mafia-re game/mission/C_program.cpp:8646-8653):
                // scalar float reg <- IsValidTaxiPassenger() ? 1.0f : 0.0f.
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.float_count as i32) > reg {
                    let valid = self.backend.script_is_valid_taxi_passenger()?;
                    let slot = self
                        .floats
                        .as_deref_mut()
                        .and_then(|bank| bank.get_mut(reg as usize))
                        .ok_or(RuntimeError::Domain(
                            "ISVALIDTAXIPASSENGER float bank unavailable",
                        ))?;
                    *slot = if valid { 1.0 } else { 0.0 };
                }
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        }
        Ok(())
    }
}
