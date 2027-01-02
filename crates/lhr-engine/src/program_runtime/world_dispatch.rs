//! Camera, HUD/console/subtitles, sound/music/film, police, and mission/world opcodes.
#![forbid(unsafe_code)]

use super::*;

impl<B: RuntimeBackend> Process<'_, B> {
    /// Dispatch camera, HUD/console/subtitles, sound/music, mission/setpiece,
    /// weather, police manager, and city opcodes.
    pub(super) fn dispatch_world(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
        advance: &mut Advance,
    ) -> Result<ExecuteControl, RuntimeError> {
        match opcode {
            78
            | 79
            | 80
            | 181
            | 184..=186
            | 187
            | 188
            | 189
            | 190
            | 335
            | 336
            | 351
            | 318
            | 319
            | 36
            | 42
            | 43
            | 357
            | 44
            | 45
            | 46
            | 47
            | 183
            | 324
            | 53 => self.dispatch_world_audio_and_film(state, opcode, advance),
            30
            | 217
            | 234
            | 122
            | 136
            | 137
            | 138
            | 377
            | 378
            | 175
            | 176..=178
            | 179
            | 121
            | 313
            | 332
            | 333
            | 334
            | 364
            | 365
            | 367
            | 366
            | 370
            | 371
            | 135
            | 51
            | 164
            | 165
            | 166
            | 239
            | 240
            | 50
            | 123 => {
                self.dispatch_world_police_and_hud(state, opcode)?;
                Ok(ExecuteControl::Continue)
            }
            85 | 317 | 389 | 37 | 52 | 207 | 208 | 350 | 388 | 129 | 130 | 84 | 69 | 68 | 49
            | 81 | 180 | 168 | 167 | 95 | 213 | 307 | 31 | 104 | 316 | 328 => {
                self.dispatch_world_mission_and_env(state, opcode, advance)
            }
            _ => Err(RuntimeError::UnsupportedCommand(opcode)),
        }
    }

    fn dispatch_world_audio_and_film(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
        advance: &mut Advance,
    ) -> Result<ExecuteControl, RuntimeError> {
        match opcode {
            78 => {
                // DIALOG_BEGIN (78): begin dialogue camera between two actor registers.
                if !self.backend.supports_cutscene_and_dialog_effects() {
                    return Err(RuntimeError::UnsupportedCommand(opcode));
                }
                let [p0, p1] = self.pair_ints(state)?;
                let left_actor = if p0 >= 0 && (*self.actor_count as i32) > p0 {
                    self.actor_register(p0)
                } else {
                    None
                };
                let right_actor = if p1 >= 0 && (*self.actor_count as i32) > p1 {
                    self.actor_register(p1)
                } else {
                    None
                };
                self.effect(
                    state,
                    RuntimeEffect::DialogBegin {
                        left_actor,
                        right_actor,
                        raw: [p0, p1],
                    },
                )?;
            }
            79 => {
                // DIALOG_END (79): end active dialogue camera.
                if !self.backend.supports_cutscene_and_dialog_effects() {
                    return Err(RuntimeError::UnsupportedCommand(opcode));
                }
                self.effect(state, RuntimeEffect::DialogEnd)?;
            }
            80 => {
                // DIALOG_CAMSWITCH (80): switch dialogue camera focus/mode.
                if !self.backend.supports_cutscene_and_dialog_effects() {
                    return Err(RuntimeError::UnsupportedCommand(opcode));
                }
                let [actor_reg, mode] = self.pair_ints(state)?;
                let actor = if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    self.actor_register(actor_reg)
                } else {
                    None
                };
                self.effect(state, RuntimeEffect::DialogCamSwitch { actor, mode })?;
            }
            181 => {
                // STREAM_CREATE (mafia-re fe7e746
                // game/mission/C_program.cpp:5475-5485):
                // if (reg >= 0 && reg < num_float_regs) {
                //   show = CreateIShow(0); float_regs[reg] = (float)show;
                //   OpenIShow(name, show);
                // }
                let Some(&ExtendedParameter::StreamCreate {
                    register,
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
                        "current stream_create parameter unavailable",
                    ));
                };
                if register >= 0 && (*self.float_count as i32) > register {
                    self.effect(
                        state,
                        RuntimeEffect::CreateStream {
                            register: register as usize,
                            name,
                            name_len,
                        },
                    )?;
                }
            }
            184..=186 => {
                // STREAM_PAUSE (184) / STREAM_STOP (185) / STREAM_DESTROY (186)
                // (mafia-re fe7e746 game/mission/C_program.cpp:5502-5533).
                let register = self.value_at(state)?;
                if register >= 0 && (*self.float_count as i32) > register {
                    let handle = self
                        .floats
                        .as_deref()
                        .and_then(|bank| bank.get(register as usize).copied())
                        .unwrap_or(0.0) as i32;
                    let effect = match opcode {
                        184 => RuntimeEffect::PauseStream(handle),
                        185 => RuntimeEffect::StopStream(handle),
                        _ => RuntimeEffect::DestroyStream(handle),
                    };
                    self.effect(state, effect)?;
                }
            }
            187 => {
                // STREAM_FADEVOL (mafia-re fe7e746
                // game/mission/C_program.cpp:5560-5566):
                // if (num_float_regs > f->value1 && f->value1 >= 0)
                //   IShowFade((int)float_regs[f->value1], f->value3, f->value4, f->value2);
                let Some(&ExtendedParameter::Fade {
                    value1,
                    value2,
                    value3,
                    value4,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current stream_fadevol parameter unavailable",
                    ));
                };
                if value1 >= 0 && (*self.float_count as i32) > value1 {
                    let handle = self
                        .floats
                        .as_deref()
                        .and_then(|bank| bank.get(value1 as usize).copied())
                        .unwrap_or(0.0) as i32;
                    self.effect(
                        state,
                        RuntimeEffect::FadeStream {
                            handle,
                            from_bits: value3.to_bits(),
                            to_bits: value4.to_bits(),
                            time_ms: value2,
                        },
                    )?;
                }
            }
            188 => {
                // STREAM_SETLOOP (mafia-re fe7e746
                // game/mission/C_program.cpp:5567-5573):
                // if (num_float_regs > p[0] && p[0] >= 0)
                //   IShowLoop((int)float_regs[p[0]], p[1] != 0);
                let [register, looping] = self.pair_ints(state)?;
                if register >= 0 && (*self.float_count as i32) > register {
                    let handle = self
                        .floats
                        .as_deref()
                        .and_then(|bank| bank.get(register as usize).copied())
                        .unwrap_or(0.0) as i32;
                    self.effect(
                        state,
                        RuntimeEffect::LoopStream {
                            handle,
                            looping: looping != 0,
                        },
                    )?;
                }
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:7916-7942.
            189 | 190 => {
                let [stream, position] = self.pair_ints(state)?;
                let valid = 0..*self.float_count as i32;
                if valid.contains(&stream) && valid.contains(&position) {
                    let bank = self.floats.as_deref().ok_or(RuntimeError::Domain(
                        "stream position float bank unavailable",
                    ))?;
                    let read = |reg: i32| {
                        bank.get(reg as usize)
                            .copied()
                            .map(ftol_low_word)
                            .ok_or(RuntimeError::Domain("stream position register unavailable"))
                    };
                    let handle = read(stream)?;
                    let command = if opcode == 189 {
                        ScriptFilmCommand::SetPosition {
                            handle,
                            position_ms: read(position)? as u32,
                        }
                    } else {
                        ScriptFilmCommand::GetPosition {
                            handle,
                            register: position as usize,
                        }
                    };
                    self.effect(state, RuntimeEffect::Film(command))?;
                }
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:7749-7764.
            335 => {
                let register = self.value_at(state)?;
                if (0..*self.float_count as i32).contains(&register) {
                    let handle = self
                        .floats
                        .as_deref()
                        .and_then(|bank| bank.get(register as usize))
                        .copied()
                        .ok_or(RuntimeError::Domain("SETFILMMUSIC register unavailable"))?;
                    let command = ScriptFilmCommand::SetMusic(ftol_low_word(handle));
                    self.effect(state, RuntimeEffect::Film(command))?;
                }
            }
            336 => {
                let [register, index] = self.pair_ints(state)?;
                if (0..*self.float_count as i32).contains(&register) {
                    let command = ScriptFilmCommand::GetMusic {
                        register: register as usize,
                        index,
                    };
                    self.effect(state, RuntimeEffect::Film(command))?;
                }
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:8045-8048.
            351 => self.effect(state, RuntimeEffect::Film(ScriptFilmCommand::Credits))?,
            318 | 319 => {
                // CITYMUSIC_OFF (318) / CITYMUSIC_ON (319) (mafia-re fe7e746
                // game/mission/C_program.cpp:7046-7051):
                // act_mission->GetGame()->CityMusicPaused(opcode == 318).
                self.effect(state, RuntimeEffect::CityMusicPaused(opcode == 318))?;
            }
            36 => {
                if !self.dispatch_sound_fade(state)? {
                    return Ok(ExecuteControl::Return(None));
                }
            }
            42 => {
                // RECCLEAR (42): clear queued cutscene actor bindings.
                if !self.backend.supports_cutscene_and_dialog_effects() {
                    return Err(RuntimeError::UnsupportedCommand(opcode));
                }
                self.effect(state, RuntimeEffect::RecClear)?;
            }
            43 => {
                // RECADDACTOR (43): queue actor register + record name for RECLOAD.
                if !self.backend.supports_cutscene_and_dialog_effects() {
                    return Err(RuntimeError::UnsupportedCommand(opcode));
                }
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::name_parameter)
                    .ok_or(RuntimeError::Domain(
                        "current recaddactor parameter unavailable",
                    ))?;
                let register = param.register().ok_or(RuntimeError::Domain(
                    "current recaddactor register unavailable",
                ))?;
                let raw_name = param.name().unwrap_or(b"");
                let mut name = [0u8; 48];
                let copy_len = raw_name.len().min(48);
                name[..copy_len].copy_from_slice(&raw_name[..copy_len]);
                if register >= 0 && (*self.actor_count as i32) > register {
                    if let Some(actor) = self.actor_register(register) {
                        self.effect(
                            state,
                            RuntimeEffect::RecAddActor {
                                actor,
                                name,
                                name_len: copy_len as u8,
                            },
                        )?;
                    }
                }
            }
            357 if self.backend.supports_recording_session() => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:8112-8115.
                self.effect(state, RuntimeEffect::PlayAviIntro)?;
            }
            44 | 45 => {
                // RECLOAD (44) / RECLOADFULL (45): load a cutscene recording file.
                if !self.backend.supports_cutscene_and_dialog_effects() {
                    return Err(RuntimeError::UnsupportedCommand(opcode));
                }
                let FlowParameter::QuotedName(Some(raw_name)) = self.flow_payload(state)? else {
                    return Err(RuntimeError::Domain("current recload filename unavailable"));
                };
                let mut name = [0u8; 48];
                let copy_len = raw_name.len().min(48);
                name[..copy_len].copy_from_slice(&raw_name[..copy_len]);
                let effect = if opcode == 44 {
                    RuntimeEffect::RecLoad {
                        name,
                        name_len: copy_len as u8,
                    }
                } else {
                    RuntimeEffect::RecLoadFull {
                        name,
                        name_len: copy_len as u8,
                    }
                };
                self.effect(state, effect)?;
            }
            46 => {
                // RECWAITFOREND (46): yield current tick while cutscene playback is active.
                if !self.backend.supports_cutscene_and_dialog_effects() {
                    return Err(RuntimeError::UnsupportedCommand(opcode));
                }
                if self.backend.cutscene_is_playing() {
                    state.continuation = 0;
                    *advance = Advance::Stay;
                }
            }
            47 => {
                // RECUNLOAD (47): stop and unload the active cutscene recording.
                if !self.backend.supports_cutscene_and_dialog_effects() {
                    return Err(RuntimeError::UnsupportedCommand(opcode));
                }
                self.effect(state, RuntimeEffect::RecUnload)?;
            }
            183 => {
                // Original CMD_STREAM_PLAY (mafia-re fe7e746
                // game/mission/C_program.cpp:5301-5314, dispatching
                // C_program::Process GAME 0x46d3b0): `int i =
                // *(int *)params; if (0 <= i < num_float_regs) { show =
                // GetIShow((int)float_regs[i]); if (show) { Play, SetVolume,
                // IShowStoreVolume, CityMusicOff } }`. The bounds check
                // runs before the bank read (native short-circuit); a bad
                // register or a missing float bank advances silently like
                // the empty-bank 0.0 reads elsewhere. The backend resolves
                // the show handle against the live registry.
                let register = self.value_at(state)?;
                if register >= 0 && (*self.float_count as i32) > register {
                    let handle = self
                        .floats
                        .as_deref()
                        .and_then(|bank| bank.get(register as usize).copied())
                        .unwrap_or(0.0) as i32;
                    self.effect(state, RuntimeEffect::PlayStream(handle))?;
                }
            }
            324 => {
                // GETACTIVECAMERA (mafia-re game/mission/C_program.cpp:7598-7605):
                // scalar frame reg <- act_mission->GetScene()->GetActiveCamera().
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.frame_count as i32) > reg {
                    let camera = self.backend.script_active_camera()?;
                    let slot = self
                        .frames
                        .as_deref_mut()
                        .and_then(|bank| bank.get_mut(reg as usize))
                        .ok_or(RuntimeError::Domain(
                            "GETACTIVECAMERA frame bank unavailable",
                        ))?;
                    *slot =
                        camera.map_or(RuntimeReferenceSlot::Empty, RuntimeReferenceSlot::Reference);
                }
            }
            53 => {
                // CAMERA_SETSWING (mafia-re game/mission/C_program.cpp:1452-1462, 3848-3859):
                // on != 0 requires frame_reg in bounds; on == 0 needs no frame.
                let Some(&ExtendedParameter::CameraSetSwing {
                    on,
                    swing,
                    frame_reg,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current camera_setswing parameter unavailable",
                    ));
                };
                let frame_in_range = frame_reg >= 0 && (*self.frame_count as i32) > frame_reg;
                if frame_in_range || on == 0 {
                    let target = if frame_in_range {
                        self.frame_register(frame_reg)
                            .map_or(SetpieceTarget::None, SetpieceTarget::Frame)
                    } else {
                        SetpieceTarget::None
                    };
                    self.effect(
                        state,
                        RuntimeEffect::SetpieceOp {
                            op: SetpieceOpKind::CameraSetSwing,
                            target,
                            arg0: i32::from(on != 0),
                            arg1: 0,
                            arg2_bits: (swing * 0.01f32).to_bits(),
                        },
                    )?;
                }
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        }
        Ok(ExecuteControl::Continue)
    }

    fn dispatch_world_police_and_hud(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
    ) -> Result<(), RuntimeError> {
        match opcode {
            30 => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:3582-3599.
                // Only an invalid index skips CompassSetDestination.
                let reg = self.value_at(state)?;
                let enabled = (0..*self.frame_count as i32).contains(&reg);
                let target = self.frame_operand("SETCOMPASS", reg)?;
                self.effect(state, RuntimeEffect::SetCompass { enabled, target })?;
            }
            217 => {
                // CONSOLE_ADDTEXT (mafia-re C_program.cpp:6173):
                // records HUD console text ID and advances cleanly.
                let text_id = self.value_at(state)?;
                self.effect(state, RuntimeEffect::ConsoleAddText(text_id as u32))?;
            }
            234 => {
                // ZATMYSE (mafia-re c894500 game/mission/C_program.cpp
                // :6177-6185): the screen fades to dark (nonzero first word)
                // or back over the second word's milliseconds (500 when
                // omitted), in colour 0.
                let values = self.current_remaining_words(state)?;
                let (on, time) = (
                    values
                        .first()
                        .copied()
                        .flatten()
                        .ok_or(RuntimeError::Domain("current zatmyse switch unavailable"))?,
                    values
                        .get(1)
                        .copied()
                        .flatten()
                        .ok_or(RuntimeError::Domain("current zatmyse time unavailable"))?,
                );
                self.effect(state, RuntimeEffect::HudFadeInOut(on != 0, time as u32))?;
            }
            122 => {
                // WINGMAN_SETINDICATOR (mafia-re c894500
                // game/mission/C_program.cpp:4827-4857): for a PLAYER/ENTITY
                // in the register and a slot below MAX_WINGMEN, the human
                // becomes that HUD wingman with the name word, and the HUD
                // shows its name, lives and slot flag. Otherwise nothing.
                // A missing HUD stops after SetWingman; a retry stores the
                // same slot and name again.
                let values = self.current_remaining_words(state)?;
                let (register, name, slot) = (
                    values
                        .first()
                        .copied()
                        .flatten()
                        .ok_or(RuntimeError::Domain("current wingman register unavailable"))?,
                    values
                        .get(1)
                        .copied()
                        .flatten()
                        .ok_or(RuntimeError::Domain("current wingman name unavailable"))?,
                    values
                        .get(2)
                        .copied()
                        .flatten()
                        .ok_or(RuntimeError::Domain("current wingman slot unavailable"))?,
                );
                let target = if (0..crate::indicators::MAX_WINGMEN as i32).contains(&slot) {
                    self.human_property_target(register, crate::human_actor::HUMAN_PROPERTY_ENERGY)?
                        .and_then(|_| self.actor_register(register))
                } else {
                    None
                };
                if let Some(target) = target {
                    self.backend
                        .lookup_world()
                        .map_err(RuntimeError::Lookup)?
                        .set_human_wingman(target, slot, name as u32)
                        .map_err(RuntimeError::Lookup)?;
                    self.effect(
                        state,
                        RuntimeEffect::HudWingmanName(slot as u32, name as u32),
                    )?;
                    let lives = self.hud_lives(target)?;
                    self.effect(state, RuntimeEffect::HudWingmanLives(slot as u32, lives))?;
                    self.effect(
                        state,
                        RuntimeEffect::HudAddFlags(crate::indicators::INDF_WINGMAN1 << slot),
                    )?;
                }
            }
            136 => {
                // POLICEMANAGER_ADD (mafia-re c894500
                // game/mission/C_program.cpp:5060-5078): find the mission
                // human by frame name (back to front), then C_shvestky::AddPerson
                // (GAME 0x49c7e0) with its ACTOR_CAR if driving one.
                let FlowParameter::QuotedName(Some(name)) = self.flow_payload(state)? else {
                    return Err(RuntimeError::Domain(
                        "current policemanager_add name unavailable",
                    ));
                };
                if let Some((actor, car)) = self.find_named_human_in_primary(&name)? {
                    self.effect(
                        state,
                        RuntimeEffect::PoliceManagerAdd {
                            human: actor.identity(),
                            car: car.map(ActorReferenceId::identity),
                        },
                    )?;
                }
            }
            137 => {
                // POLICEMANAGER_DEL (mafia-re c894500
                // game/mission/C_program.cpp:5079-5094): find the mission
                // human by frame name (back to front), then C_shvestky::DelPerson
                // (GAME 0x49ca50).
                let FlowParameter::QuotedName(Some(name)) = self.flow_payload(state)? else {
                    return Err(RuntimeError::Domain(
                        "current policemanager_del name unavailable",
                    ));
                };
                if let Some((actor, _)) = self.find_named_human_in_primary(&name)? {
                    self.effect(state, RuntimeEffect::PoliceManagerDel(actor.identity()))?;
                }
            }
            138 => {
                // POLICEMANAGER_SETSPEED (mafia-re c894500
                // game/mission/C_program.cpp:5817-5823): converts km/h limits
                // to m/s and calls C_shvestky::SetSpeed (GAME 0x47b4f0).
                let Some(&ExtendedParameter::FloatPair(limit_kmh, arrest_kmh)) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current policemanager_setspeed parameter unavailable",
                    ));
                };
                self.effect(
                    state,
                    RuntimeEffect::PoliceManagerSetSpeed {
                        limit_bits: (limit_kmh / 3.6).to_bits(),
                        arrest_bits: (arrest_kmh / 3.6).to_bits(),
                    },
                )?;
            }
            378 => {
                // CMD_CARTRIDGE_INVALIDATE (mafia-re 2a0d9f5 game/mission/C_program.cpp:8374-8377):
                // Clears active ground shell cartridges before cutscenes (e.g. dif04e.chg "No bullets").
            }
            377 => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:8350-8366.
                // Beyond the upper bound the factor stays zero. A negative
                // register other than the literal sentinel must not index
                // before the float bank.
                let Some(&ExtendedParameter::Operand(operand)) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain("police speed operand unavailable"));
                };
                let factor =
                    if operand.register == -1 || operand.register < *self.float_count as i32 {
                        self.resolve_float(operand.register, operand.value)?
                    } else {
                        0.0
                    };
                self.backend
                    .ai_police_mut()
                    .ok_or(RuntimeError::Domain("AI police owner unavailable"))?
                    .set_speed_factor(factor);
            }
            175 => {
                // GET_PM_STATE (mafia-re c894500
                // game/mission/C_program.cpp:5447-5459): tests bit `mask` in
                // C_shvestky::GetHumanStatus (GAME 0x49d340).
                let Some(&ExtendedParameter::GetPmState {
                    actor_reg,
                    float_reg,
                    mask,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current get_pm_state parameter unavailable",
                    ));
                };
                if actor_reg >= 0
                    && (*self.actor_count as i32) > actor_reg
                    && float_reg >= 0
                    && (*self.float_count as i32) > float_reg
                {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        if let Some(bank) = self.floats.as_mut() {
                            if let Some(slot) = bank.get_mut(float_reg as usize) {
                                *slot = 0.0;
                            }
                        }
                        if self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .human_car(actor)
                            .map_err(RuntimeError::Lookup)?
                            .is_some()
                        {
                            self.effect(
                                state,
                                RuntimeEffect::GetPoliceHumanStatusBit {
                                    human: actor.identity(),
                                    float_register: float_reg as usize,
                                    mask,
                                },
                            )?;
                        }
                    }
                }
            }
            176..=178 => {
                // GET_PM_CRASHTIME (176, C_program.cpp:5460-5471, GAME 0x49d3e0),
                // GET_PM_FIRETIME (177, C_program.cpp:5887-5899, GAME 0x49d420), and
                // GET_PM_NUMPREDATORS (178, C_program.cpp:6212-6227, PocetNasranych).
                let [actor_reg, float_reg] = self.pair_ints(state)?;
                if actor_reg >= 0
                    && (*self.actor_count as i32) > actor_reg
                    && float_reg >= 0
                    && (*self.float_count as i32) > float_reg
                {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        if let Some(bank) = self.floats.as_mut() {
                            if let Some(slot) = bank.get_mut(float_reg as usize) {
                                *slot = 0.0;
                            }
                        }
                        if self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .human_car(actor)
                            .map_err(RuntimeError::Lookup)?
                            .is_some()
                        {
                            let effect = match opcode {
                                176 => RuntimeEffect::GetPoliceCrashTime {
                                    human: actor.identity(),
                                    float_register: float_reg as usize,
                                },
                                177 => RuntimeEffect::GetPoliceFireTime {
                                    human: actor.identity(),
                                    float_register: float_reg as usize,
                                },
                                _ => RuntimeEffect::GetPoliceNumPredators {
                                    human: actor.identity(),
                                    float_register: float_reg as usize,
                                },
                            };
                            self.effect(state, effect)?;
                        }
                    }
                }
            }
            179 => {
                // GET_PM_HUMANSTATE (179, C_program.cpp:7965-7977,
                // C_shvestky::JakPicusNaTomJest GAME 0x49d390).
                let [actor_reg, float_reg] = self.pair_ints(state)?;
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        if self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .human_car(actor)
                            .map_err(RuntimeError::Lookup)?
                            .is_some()
                            && float_reg >= 0
                            && (*self.float_count as i32) > float_reg
                        {
                            self.effect(
                                state,
                                RuntimeEffect::GetPoliceHumanState {
                                    human: actor.identity(),
                                    float_register: float_reg as usize,
                                },
                            )?;
                        }
                    }
                }
            }
            121 => {
                // SETMISSIONNAMEID (C_program.cpp:4823-4825):
                // mafiaLoadSave.SetMissionNameID(p[0]).
                let id = self.value_at(state)?;
                self.effect(state, RuntimeEffect::SetMissionNameId(id as u32))?;
            }
            313 => {
                // ENABLEMAP (C_program.cpp:7010-7012):
                // mafiaIndicators.MapEnable(p[0] != 0).
                let value = self.value_at(state)?;
                self.effect(state, RuntimeEffect::HudEnableMap(value != 0))?;
            }
            332 => {
                // PM_SHOWSYMBOL (C_program.cpp:7214-7255).
                let value = self.value_at(state)?;
                self.effect(state, RuntimeEffect::PmShowSymbol(value))?;
            }
            333 => {
                // PM_SHOWPROGRESS (C_program.cpp:7256-7263).
                let value = self.value_at(state)?;
                self.effect(state, RuntimeEffect::PmShowProgress(value != 0))?;
            }
            334 => {
                // PM_SETPROGRESS (C_program.cpp:7264-7278).
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.float_count as i32) > reg {
                    let raw = self
                        .floats
                        .as_deref()
                        .and_then(|bank| bank.get(reg as usize).copied())
                        .unwrap_or(0.0);
                    let progress = if raw.is_finite() {
                        raw.clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    self.effect(state, RuntimeEffect::PmSetProgress(progress.to_bits()))?;
                }
            }
            364 => {
                // FREERIDE_SCOREON (C_program.cpp:7578-7580):
                // act_mission->GetGame()->ScoreSetOn(p[0] != 0).
                let value = self.value_at(state)?;
                self.effect(state, RuntimeEffect::FreerideScoreOn(value != 0))?;
            }
            365 | 367 => {
                // FREERIDE_SCORESET (365, C_program.cpp:7589-7600) and
                // FREERIDE_SCOREADD (367, C_program.cpp:7601-7611).
                let Some(&ExtendedParameter::Operand(operand)) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current freeride score operand unavailable",
                    ));
                };
                let score = if operand.register == -1 {
                    operand.value
                } else if operand.register >= 0 && (*self.float_count as i32) > operand.register {
                    self.resolve_float(operand.register, operand.value)?
                } else {
                    0.0
                };
                let rounded = if score.is_finite() {
                    score.round() as i32
                } else {
                    0
                };
                let effect = if opcode == 365 {
                    RuntimeEffect::FreerideScoreSet(rounded)
                } else {
                    RuntimeEffect::FreerideScoreAdd(rounded)
                };
                self.effect(state, effect)?;
            }
            366 => {
                // FREERIDE_SCOREGET (C_program.cpp:7581-7588):
                // float_regs[reg] = (float)act_mission->GetGame()->GetScore().
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.float_count as i32) > reg {
                    self.effect(state, RuntimeEffect::FreerideScoreGet(reg as usize))?;
                }
            }
            370 => {
                // TIMER_GETINTERVAL (C_program.cpp:7636-7651):
                // writes TimerGetInterval when INDF_TIMER is shown, else 0.0.
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.float_count as i32) > reg {
                    self.effect(state, RuntimeEffect::TimerGetInterval(reg as usize))?;
                }
            }
            371 => {
                // TIMER_SETINTERVAL (C_program.cpp:7652-7661):
                // sets TimerSetInterval((int)float_regs[reg]) when INDF_TIMER is shown.
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.float_count as i32) > reg {
                    let raw = self
                        .floats
                        .as_deref()
                        .and_then(|bank| bank.get(reg as usize).copied())
                        .unwrap_or(0.0);
                    let interval = if raw.is_finite() {
                        raw.max(0.0) as u32
                    } else {
                        0
                    };
                    self.effect(state, RuntimeEffect::TimerSetInterval(interval))?;
                }
            }
            135 => {
                // POLICEMANAGER_ON (mafia-re fe7e746
                // game/mission/C_program.cpp:5053-5058):
                // act_mission->GetGame()->GetShvestky()->SetActive(true, p[0], p[1] != 0).
                let Some(&ExtendedParameter::PoliceManagerOn {
                    arrest_text,
                    unknown2,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current policemanager_on parameter unavailable",
                    ));
                };
                self.effect(
                    state,
                    RuntimeEffect::PoliceManagerOn {
                        arrest_text: arrest_text as u32,
                        unknown2: unknown2 != 0,
                    },
                )?;
            }
            51 => {
                // TIMEROFF (mafia-re fe7e746 game/mission/C_program.cpp:3729-3731):
                // mafiaIndicators.RemoveFlags(INDF_TIMER).
                self.effect(state, RuntimeEffect::TimerOff)?;
            }
            164 => {
                // MISSION_OBJECTIVES: ObjectivesAdd(*(int *)params)
                let id = self.value_at(state)?;
                self.effect(state, RuntimeEffect::MissionObjectivesAdd(id))?;
            }
            165 => {
                // MISSION_OBJECTIVESREMOVE: ObjectivesRemove(*(int *)params)
                let id = self.value_at(state)?;
                self.effect(state, RuntimeEffect::MissionObjectivesRemove(id))?;
            }
            166 => {
                // MISSION_OBJECTIVESCLEAR: ObjectivesClear(), no operands
                self.effect(state, RuntimeEffect::MissionObjectivesClear)?;
            }
            239 => {
                // INTRO_SUBTITLE_ADD: IntroSubtitlesAdd(p[0], p[1])
                let [a, b] = self.pair_ints(state)?;
                self.effect(state, RuntimeEffect::IntroSubtitleAdd(a as u32, b as u32))?;
            }
            240 => {
                // SUBTITLE_ADD: IntroSubtitlesAddSimple(*(int *)params)
                let id = self.value_at(state)?;
                self.effect(state, RuntimeEffect::SubtitleAdd(id as u32))?;
            }
            50 => {
                // Original CMD_TIMERON (mafia-re fe7e746
                // game/mission/C_program.cpp:3547-3555, dispatching
                // C_program::Process GAME 0x46d3b0): `TimerSetTime(p[0..2])`,
                // `TimerSetInterval(p[3])`, `AddFlags(INDF_TIMER)` and
                // `C_traffic_generator::ZrusVsechnyMavajici()`. The four
                // words ride the quad payload; the backend stages the
                // timer and cancels waving over its live pedestrians.
                let [hour, minute, second, interval] = self.quad_payload(state)?;
                self.effect(
                    state,
                    RuntimeEffect::TimerOn(
                        hour as u32,
                        minute as u32,
                        second as u32,
                        interval as u32,
                    ),
                )?;
            }
            123 => {
                // WINGMAN_DELINDICATOR (mafia-re game/mission/C_program.cpp:5072-5097):
                // p[0] = actor reg (human), p[1] = HUD wingman slot (0..=3).
                let [actor_reg, slot] = self.pair_ints(state)?;
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        self.effect(state, RuntimeEffect::WingmanDelIndicator { actor, slot })?;
                    }
                }
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        }
        Ok(())
    }

    fn dispatch_world_mission_and_env(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
        advance: &mut Advance,
    ) -> Result<ExecuteControl, RuntimeError> {
        match opcode {
            85 => {
                // SETMISSIONNUMBER (mafia-re C_program.cpp:4293-4303):
                // evaluates S_operand (literal or float register), rounds
                // `(val + 0.5) as i32`, and stores pending mission number.
                let Some(&ExtendedParameter::Operand(operand)) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current setmissionnumber parameter unavailable",
                    ));
                };
                let value = if operand.register == -1 {
                    operand.value
                } else if operand.register >= 0 && (*self.float_count as i32) > operand.register {
                    self.resolve_float(operand.register, operand.value)?
                } else {
                    0.0
                };
                let number = if value.is_finite() {
                    value.round() as i32
                } else {
                    0
                };
                self.effect(state, RuntimeEffect::SetMissionNumber(number))?;
            }
            317 => {
                let Some(FlowParameter::TrafficSectorSound(Some(name))) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::flow_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current traffic sector name unavailable",
                    ));
                };
                self.backend.set_traffic_sector_sound(name)?;
            }
            389 => self.backend.freeride_traffic_setup()?,
            37 => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:4927-4973.
                // The fade belongs to the HUD, so two scripts cannot start
                // two effects or wind the same fade back on every frame.
                let live_hud = self.backend.script_indicators_mut();
                let interactive = live_hud.is_some();
                if let Some(hud) = live_hud {
                    if !hud.fade_in_out_get_state() {
                        state.continuation = 0;
                        return Ok(ExecuteControl::Return(None));
                    }
                    if !hud.fade_in_out_is_dark() {
                        hud.fade_in_out(true, 1000, 0);
                        state.continuation = 0;
                        self.effect(
                            state,
                            RuntimeEffect::Presentation(ScriptPresentationCommand::MissionEndSound),
                        )?;
                        return Ok(ExecuteControl::Return(None));
                    }
                }
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::end_of_mission_parameter)
                    .ok_or(RuntimeError::Domain(
                        "current endofmission parameter unavailable",
                    ))?;
                let status = param.value1().unwrap_or(0);
                let text_id = param.value2().unwrap_or(0);
                let raw_name = param.name().unwrap_or(b"");
                let mut sound_name = [0u8; 64];
                let copy_len = raw_name.len().min(64);
                sound_name[..copy_len].copy_from_slice(&raw_name[..copy_len]);
                self.effect(
                    state,
                    RuntimeEffect::EndOfMission {
                        status,
                        text_id,
                        sound_name,
                        sound_name_len: copy_len as u8,
                    },
                )?;
                if status == 0 && interactive {
                    // The native call blocks inside the menu. Both host
                    // choices tear down the program without another command.
                    state.continuation = 0;
                    *advance = Advance::Stay;
                } else if let Some(hud) = self.backend.script_indicators_mut() {
                    hud.fade_in_out(false, 0, 0);
                }
            }
            52 if self.backend.mission_change_blocked() => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:3795
                state.continuation = 0;
                *advance = Advance::Stay;
            }
            52 => {
                self.effect(state, RuntimeEffect::ChangeMission { owner: *self.owner })?;
            }
            207 => {
                // WEATHER_RESET (mafia-re 2a0d9f5 game/mission/C_program.cpp:6064).
                self.effect(state, RuntimeEffect::WeatherReset)?;
            }
            208 => {
                // WEATHER_SETPARAM (mafia-re 2a0d9f5 game/mission/C_program.cpp:6068-6097).
                let Some(&ExtendedParameter::WeatherSetParam {
                    param,
                    is_float,
                    value_reg,
                    int_value,
                    float_value,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current weather parameter unavailable",
                    ));
                };
                let value_bits = if value_reg == -1 {
                    Some(if is_float {
                        float_value.to_bits()
                    } else {
                        int_value as u32
                    })
                } else if value_reg >= 0 && (*self.float_count as i32) > value_reg {
                    let f = self.resolve_float(value_reg, 0.0)?;
                    Some(if is_float {
                        f.to_bits()
                    } else if f.is_finite() {
                        (f as i32) as u32
                    } else {
                        0
                    })
                } else {
                    None
                };
                if let Some(value_bits) = value_bits {
                    self.effect(state, RuntimeEffect::WeatherSetParam { param, value_bits })?;
                }
            }
            350 => {
                // WEATHER_PREPAREBUFFER (C_program.cpp:7442-7444).
                let value = self.value_at(state)?;
                self.effect(state, RuntimeEffect::WeatherPrepareBuffer(value))?;
            }
            388 => {
                // GETLASTSAVENUM (C_program.cpp:7887-7894):
                // float_regs[reg] = (float)mafiaLoadSave.SaveGameGetSelectedNumber().
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.float_count as i32) > reg {
                    self.effect(state, RuntimeEffect::GetLastSaveNum(reg as usize))?;
                }
            }
            129 | 130 => {
                // AUTOSAVEGAME (129) / AUTOSAVEGAMEFULL (130) (mafia-re
                // fe7e746 game/mission/C_program.cpp:4953-4964):
                // mafiaLoadSave.SaveGameFromScript(p[0], opcode == 130, p[1] != 0).
                let values = self.current_remaining_words(state)?;
                let (slot, message) = (
                    values
                        .first()
                        .copied()
                        .flatten()
                        .ok_or(RuntimeError::Domain(
                            "current autosavegame slot unavailable",
                        ))?,
                    values
                        .get(1)
                        .copied()
                        .flatten()
                        .ok_or(RuntimeError::Domain(
                            "current autosavegame message unavailable",
                        ))?,
                );
                self.effect(
                    state,
                    RuntimeEffect::AutoSaveGame {
                        slot: slot as u32,
                        full: opcode == 130,
                        message: message != 0,
                    },
                )?;
            }
            84 => {
                // GETMISSIONNUMBER (84, mafia-re C_program.cpp:4153-4160):
                // `float_regs[reg] = (float)act_mission->GetMissionNumber()`.
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.float_count as i32) > reg {
                    self.effect(state, RuntimeEffect::GetMissionNumber(reg as usize))?;
                }
            }
            69 => {
                // CLEARDIFFERENCES (mafia-re fe7e746
                // game/mission/C_program.cpp:3967-3969):
                // act_mission->GetGame()->SetClearDiffData().
                self.effect(state, RuntimeEffect::ClearDifferences)?;
            }
            68 => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:4059.
                // LoadDiffData needs the world, caches and actor factory
                // together, before this instruction's NextCommand.
                if self.vtable == ProgramVtable::Detector
                    && self.backend.supports_difference_loading()
                {
                    let issuer = self
                        .owner
                        .ok_or(RuntimeError::Domain("LOADDIFFERENCES missing detector"))?;
                    return Err(RuntimeError::LoadDifferencesRequiresSession(
                        ScriptLoadDifferences {
                            issuer,
                            pc: state.program_counter,
                        },
                    ));
                }
                let FlowParameter::QuotedName(Some(raw_path)) = self.flow_payload(state)? else {
                    return Err(RuntimeError::Domain(
                        "current loaddifferences path unavailable",
                    ));
                };
                let mut path = [0u8; 64];
                let path_len = raw_path.len();
                if path_len > path.len() {
                    return Err(RuntimeError::Domain(
                        "LOADDIFFERENCES path exceeds effect capacity",
                    ));
                }
                path[..path_len].copy_from_slice(&raw_path);
                self.effect(
                    state,
                    RuntimeEffect::LoadDifferences {
                        path,
                        path_len: path_len as u8,
                    },
                )?;
            }
            49 => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:3767-3775.
                // The session reads this actor's world position before the
                // common NextCommand tail. No actor register is involved.
                let source = self
                    .owner
                    .ok_or(RuntimeError::Domain("EXPLOSION requires a program actor"))?;
                let Some(&ExtendedParameter::FloatPair(range, power)) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain("EXPLOSION parameters unavailable"));
                };
                return Err(RuntimeError::ExplosionRequiresSession(ScriptExplosion {
                    source,
                    pc: state.program_counter,
                    range_bits: range.to_bits(),
                    power_bits: power.to_bits(),
                }));
            }
            81 => {
                // GAME_NIGHTMISSION: SetNightMission(int_param != 0)
                let value = self.value_at(state)?;
                self.effect(state, RuntimeEffect::SetNightMission(value != 0))?;
            }
            180 => {
                // USE_LIGHTCACHE: C_game::UseLightCacheSystem(), no operands
                self.effect(state, RuntimeEffect::UseLightCache)?;
            }
            168 => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:5625-5638.
                // An invalid destination still starts the race, with no writeback.
                let index = self.value_at(state)? as u32;
                let output = (index < *self.float_count).then_some(index);
                match self
                    .backend
                    .poll_mission_race(*self.owner, state.program_counter, output)?
                {
                    MissionRacePoll::Waiting => {
                        state.continuation = 0;
                        *advance = Advance::Stay;
                    }
                    MissionRacePoll::Finished => {}
                    MissionRacePoll::Write { register, result } => {
                        let value = self
                            .floats
                            .as_deref_mut()
                            .and_then(|bank| bank.get_mut(register as usize))
                            .ok_or(RuntimeError::Domain("race result bank was released"))?;
                        *value = result as f32;
                    }
                }
            }
            167 => {
                // Original CMD_RACING_MISSION6_INIT (mafia-re
                // game/mission/C_program.cpp:5618-5624, dispatching
                // C_program::Process GAME 0x46d3b0): calls
                // `RacingMisse06(p[0], p[1], p[2], p[3])` and advances.
                let [laps, opponents, circuit, car_id] = self.quad_payload(state)?;
                self.effect(
                    state,
                    RuntimeEffect::RacingMission6Init {
                        laps: laps as u32,
                        opponents: opponents as u32,
                        circuit: circuit as u32,
                        car_id: car_id as u32,
                    },
                )?;
            }
            95 => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:4518-4525.
                let value = self.value_at(state)?;
                self.backend.script_player_controls(value != 0)?;
            }
            213 => {
                // Original CMD_SETCITYTRAFFICVISIBLE (mafia-re 113b5b6
                // game/mission/C_program.cpp:5677-5682, dispatching
                // C_program::Process GAME 0x46d3b0; C_game::SetTrafficVisible
                // GAME 0x5a8470 STUB): stores `p[0] != 0`. A backend without
                // game ownership records it without applying; the
                // traffic_generator visible flag is the future owner.
                let value = self.value_at(state)?;
                self.effect(state, RuntimeEffect::SetCityTrafficVisible(value != 0))?;
            }
            307 => {
                // Original CMD_NOANIMPRELOAD (mafia-re 113b5b6
                // game/mission/C_program.cpp:6766, dispatching
                // C_program::Process GAME 0x46d3b0; C_game::SetAnimPreload
                // GAME 0x47b690): stores false with no operands. A backend
                // without game ownership records it without applying; the
                // animation_catalog preload flag is the future owner.
                self.effect(state, RuntimeEffect::DisableAnimPreload)?;
            }
            31 => {
                // SETLMLEVEL (mafia-re game/mission/C_program.cpp:3600-3617):
                // p[0] = frame_reg (visual lit object or sector), p[1] = lightmap level.
                let [frame_reg, level] = self.pair_ints(state)?;
                if let Some(frame) = self.frame_operand("SETLMLEVEL", frame_reg)? {
                    self.effect(state, RuntimeEffect::SetLmLevel { frame, level })?;
                }
            }
            104 => {
                // DISABLECOLLS (mafia-re game/mission/C_program.cpp:4675-4687):
                // scalar frame register whose collision headers get COLLHF_DISABLED.
                let reg = self.value_at(state)?;
                if let Some(frame) = self.frame_operand("DISABLECOLLS", reg)? {
                    self.effect(state, RuntimeEffect::DisableColls { frame })?;
                }
            }
            316 => {
                // BRIDGE_SHUTDOWN (mafia-re game/mission/C_program.cpp:7573-7580):
                // p[0] = bridge actor reg, p[1] = shut_down flag.
                let [actor_reg, shut_down] = self.pair_ints(state)?;
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(bridge) = self.actor_register(actor_reg) {
                        self.effect(
                            state,
                            RuntimeEffect::SetpieceOp {
                                op: SetpieceOpKind::BridgeShutdown,
                                target: SetpieceTarget::Actor(bridge),
                                arg0: i32::from(shut_down != 0),
                                arg1: 0,
                                arg2_bits: 0,
                            },
                        )?;
                    }
                }
            }
            328 => {
                // CITYCACHING_TICK (mafia-re game/mission/C_program.cpp:7711-7718).
                self.effect(
                    state,
                    RuntimeEffect::SetpieceOp {
                        op: SetpieceOpKind::CityCachingTick,
                        target: SetpieceTarget::None,
                        arg0: 0,
                        arg1: 0,
                        arg2_bits: 0,
                    },
                )?;
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        }
        Ok(ExecuteControl::Continue)
    }
}
