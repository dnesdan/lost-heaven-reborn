//! Host execution over the session's existing program, actor, frame and game
//! owners. This connects already implemented operations; it does not assign
//! native scheduling order or count a new reconstructed original function.
#![forbid(unsafe_code)]

use super::game_tick::script_actions::{borrow_actions, ActionOwners};
use super::game_tick::script_vehicle::ScriptVehicleOwners;
use super::mission_script_tick::{presentation, DetectorWaitForUseEntry};
use super::*;
use crate::actor_world::{ActorPhase, ActorProgramKind, ActorWorld};
use crate::game_housekeeping::GameInlineState;
use crate::mission_content_loading::{DetectorTickError, EntityTickError, GlobalProgramError};
use crate::original_program::{
    RuntimeBackend, RuntimeEffect, RuntimeError, RuntimeStage, RuntimeView,
};
use crate::program_parameters::ScalarParameter;
use crate::script_scheduler::ActorReferenceId;

/// CProgram performs and owns the Rust allocations after each successful
/// storage notification. Gameplay requests must reach an actual game owner;
/// an unavailable owner is never acknowledged as a counting-only effect.
pub struct SessionProgramEffects<'a> {
    objects: super::script_objects::ObjectOwners<'a>,
    presentation: presentation::PresentationOwners<'a>,
    game: &'a mut GameInlineState,
    police: &'a mut crate::police_state::PoliceGameInitState,
    police_arrival: Option<&'a super::game_tick::transition::Arrival>,
    ai_police: &'a mut crate::ai_manager::AiPoliceNastenka,
    indicators: Option<&'a mut crate::indicators::IndicatorsState>,
    mission_counters: &'a mut crate::mission_actor_lists::MissionCounterState,
    vehicles: ScriptVehicleOwners<'a>,
    actions: ActionOwners<'a>,
    m62_bridge: Option<super::mission_script_tick::m62_setpieces::SharedM62LookupBridge>,
}

impl SessionProgramEffects<'_> {
    fn hud(&mut self) -> Result<&mut crate::indicators::IndicatorsState, String> {
        self.indicators
            .as_deref_mut()
            .ok_or_else(|| "session mafiaIndicators unavailable".to_string())
    }
}

/// Admission or execution failure of an explicit host actor-program pass.
/// The retained actors and programs keep every reached change on failure.
#[derive(Debug, PartialEq, Eq)]
pub enum SessionActorProgramError {
    SourceUnavailable(String),
    Entity(EntityTickError),
    Detector(DetectorTickError),
    /// `Init`'s `ActorsGameInit` was entered: `C_detector::GameInit` owns
    /// the detector programs' `C_program::Init`.
    OwnedByActorsGameInit,
}

/// Adapter forwarding `C_game::ScoreSet`/`ScoreSetOn` updates to the live HUD.
struct IndicatorsBonusSink<'a>(&'a mut crate::indicators::IndicatorsState);
impl crate::game_housekeeping::HudBonusBackend for IndicatorsBonusSink<'_> {
    fn bonus_set_count(&mut self, count: i32) {
        self.0.bonus_set_count(count);
    }
}

impl RuntimeBackend for SessionProgramEffects<'_> {
    fn script_player(&self) -> Result<Option<ActorReferenceId>, RuntimeError> {
        Ok(self.game.get_player())
    }

    fn execute_frame_set_on(
        &mut self,
        world: &mut dyn crate::original_program::RuntimeLookupWorld,
        frame: crate::script_scheduler::FrameReferenceId,
        on: bool,
    ) -> Result<(), RuntimeError> {
        self.objects
            .switch_frame(
                world,
                frame,
                on,
                self.game,
                self.vehicles.camera,
                &mut self.presentation,
            )
            .map_err(|why| RuntimeError::Effect(format!("FRM_SETON: {why}")))
    }

    fn script_indicators_mut(&mut self) -> Option<&mut crate::indicators::IndicatorsState> {
        self.indicators.as_deref_mut()
    }

    fn interrupt_player_theft(
        &mut self,
        player: ActorReferenceId,
        human: &mut crate::human_actor::HumanState,
        arena: &mut ModelArena,
    ) -> Result<(), String> {
        self.vehicles
            .interrupt_player_theft(player, human, arena, self.police)
    }

    fn poll_mission_race(
        &mut self,
        owner: Option<ActorReferenceId>,
        pc: u32,
        result: Option<u32>,
    ) -> Result<crate::original_program::MissionRacePoll, RuntimeError> {
        self.vehicles
            .gameplay
            .script_race
            .poll(self.game, owner, pc, result)
    }

    fn mission_change_blocked(&self) -> bool {
        self.game.get_player().is_some()
            && (self.ai_police.player_caught_time() == 0
                || self.vehicles.gameplay.police.is_busted())
    }

    fn execute_mission_stack(
        &mut self,
        world: &mut ActorWorld,
        fields: RuntimeView<'_>,
        command: crate::original_program::ScriptStackCommand,
    ) -> Result<(), String> {
        self.vehicles.gameplay.execute_mission_stack(
            world,
            self.game,
            self.indicators.as_deref_mut(),
            self.objects.definitions,
            fields,
            command,
        )
    }

    fn execute_mission_change(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        owner: Option<ActorReferenceId>,
        mission: &[u8],
        entry: &[u8],
        speed: f32,
    ) -> Result<(), String> {
        let request = super::game_tick::transition::Request::new(mission, entry, speed)?;
        self.vehicles.gameplay.request_mission_change(
            world,
            arena,
            self.game,
            self.mission_counters,
            owner,
            request,
        )
    }

    fn execute_box_command(
        &mut self,
        world: crate::original_program::ScriptObjectWorld<'_>,
        command: crate::original_program::ScriptBoxCommand<'_>,
    ) -> Result<(), String> {
        self.objects
            .execute_box_command(world, self.game, &mut self.vehicles, command)
    }

    fn execute_scene_object(
        &mut self,
        world: crate::original_program::ScriptObjectWorld<'_>,
        command: crate::original_program::ScriptObjectCommand,
        registers: Option<crate::original_program::ProgramActorRegisters<'_>>,
    ) -> Result<(), String> {
        self.objects.execute(
            world,
            self.game,
            &mut self.vehicles,
            &mut self.actions,
            &mut self.presentation,
            self.indicators.as_deref_mut(),
            self.police,
            command,
            registers,
        )
    }

    fn supports_recording_session(&self) -> bool {
        true
    }

    fn supports_cutscene_and_dialog_effects(&self) -> bool {
        true
    }

    fn cutscene_is_playing(&self) -> bool {
        self.vehicles.gameplay.cutscene_host.is_playing()
    }

    fn particles_option(&self) -> Option<i32> {
        Some(self.objects.options.get_particles())
    }

    fn execute_recording(
        &mut self,
        world: crate::original_program::ScriptObjectWorld<'_>,
        fields: RuntimeView<'_>,
        command: RuntimeEffect,
    ) -> Result<(), String> {
        self.presentation.execute_recording(
            world,
            fields,
            command,
            self.game,
            &mut self.vehicles,
            &mut self.objects,
            self.indicators.as_deref_mut(),
            self.mission_counters,
        )?;
        self.vehicles.gameplay.mission_scripts.cutscene_playing_flag =
            self.vehicles.gameplay.cutscene_host.is_playing();
        Ok(())
    }

    fn execute_traffic_visibility(
        &mut self,
        world: &mut dyn crate::original_program::RuntimeLookupWorld,
        visible: bool,
        _fields: RuntimeView<'_>,
        _published: Option<&ScalarParameter>,
    ) -> Result<(), String> {
        let (actors, arena) = world.mission_actor_owners()?;
        self.vehicles
            .set_traffic_visible(actors, arena, self.game, visible)
    }

    fn execute_light_cache(
        &mut self,
        world: &mut dyn crate::original_program::RuntimeLookupWorld,
        _fields: RuntimeView<'_>,
        _published: Option<&ScalarParameter>,
    ) -> Result<(), String> {
        presentation::use_light_cache(world.presentation_owners()?, self.game)
    }

    fn execute_presentation(
        &mut self,
        world: crate::original_program::ScriptPresentationWorld<'_>,
        fields: RuntimeView<'_>,
        command: crate::original_program::ScriptPresentationCommand,
    ) -> Result<(), String> {
        self.presentation.execute(
            world,
            self.game,
            self.vehicles.camera,
            self.indicators.as_deref_mut(),
            fields,
            command,
            || self.vehicles.gameplay.cutscene_host.is_playing(),
        )
    }

    fn supports_car_explosion_session(&self) -> bool {
        true
    }

    fn execute_vehicle(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        command: crate::original_program::ScriptVehicleCommand,
    ) -> Result<(), String> {
        self.vehicles.execute_with_police(
            world,
            arena,
            self.game,
            self.indicators.as_deref_mut(),
            self.police,
            &mut self.actions,
            command,
        )
    }

    fn ai_police_mut(&mut self) -> Option<&mut crate::ai_manager::AiPoliceNastenka> {
        Some(self.ai_police)
    }
    fn police_manager(&self) -> Option<&crate::police_state::PoliceGameInitState> {
        Some(self.police)
    }
    fn police_manager_mut(&mut self) -> Option<&mut crate::police_state::PoliceGameInitState> {
        Some(self.police)
    }
    fn incoming_police_player(&self) -> Option<ActorReferenceId> {
        self.police_arrival
            .and_then(|arrival| arrival.police_player())
    }
    fn execute_officer_arrest(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        officer: ActorReferenceId,
        active: crate::original_program::ScriptEventProgram<'_>,
    ) -> Result<(), String> {
        self.actions.arrest_player(
            world,
            arena,
            &mut self.vehicles,
            self.game,
            self.ai_police,
            self.indicators.as_deref_mut(),
            officer,
            active,
        )
    }

    fn execute_script_control(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        command: crate::original_program::ScriptControl<'_>,
    ) -> Result<(), String> {
        self.actions.control(
            world,
            arena,
            &mut self.vehicles,
            self.game.act_state_changed_mut(),
            command,
        )
    }

    fn execute_human_action(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        actor: ActorReferenceId,
        action: crate::original_program::ScriptHumanAction<'_>,
    ) -> Result<(), String> {
        super::game_tick::script_actions::apply_human_action(
            world,
            arena,
            &mut self.vehicles,
            self.game.get_game_time() as u32,
            actor,
            action,
        )
    }

    fn arm_detector_use(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        actor: ActorReferenceId,
        action: i32,
        in_sector: bool,
    ) -> Result<(), String> {
        DetectorWaitForUseEntry {
            actor,
            action,
            in_sector,
        }
        .arm(
            world,
            arena,
            self.vehicles.using_objects,
            &mut self.vehicles.gameplay.mission_scripts.waiting_for_use,
        )
    }
    fn game_act_state_changed(&mut self) -> Option<&mut bool> {
        Some(self.game.act_state_changed_mut())
    }
    fn game_collision(&mut self) -> Option<&mut crate::game_collision::GameCollision> {
        Some(self.vehicles.collision)
    }
    fn random_source(&self) -> Option<crate::game_housekeeping::GameRandomSource> {
        Some(self.game.random_source())
    }
    fn game_clock(&self) -> Option<crate::game_housekeeping::GameClockSource> {
        Some(self.game.game_clock())
    }
    fn effect(
        &mut self,
        mut fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&ScalarParameter>,
    ) -> Result<(), String> {
        use RuntimeEffect::*;
        match effect {
            EntityAction { .. } => return Err("entity action requires the gameplay tick".into()),
            MissionStack(_) => return Err("script stack requires the mission world".into()),
            SceneObject(_) => return Err("script object requires the mission world".into()),
            Presentation(_) => return Err("script presentation requires the mission world".into()),
            SetNightMission(value) => self.game.set_night_mission(value),
            DisableAnimPreload => self.game.set_anim_preload(false),
            UseLightCache => return Err("light cache requires the mission world".into()),
            SetCityTrafficVisible(_) => {
                return Err("traffic visibility requires the mission world".into())
            }
            TimerOn(hour, minute, second, interval) => {
                super::script_timer::start(
                    self.game,
                    self.indicators.as_deref_mut(),
                    hour,
                    minute,
                    second,
                    interval,
                )?;
            }
            RegisterEvent(kind, actor, event) => {
                self.game.register_script_event(kind, actor, event)
            }
            PlayStream(handle) => {
                self.game
                    .play_script_stream(handle, fields.command_location(None))?;
            }
            CreateStream {
                register,
                name,
                name_len,
            } => {
                let show_id = self.game.create_ishow(0, false, 1.0);
                if let Some(bank) = fields.floats.as_mut() {
                    if let Some(slot) = bank.get_mut(register) {
                        *slot = show_id as f32;
                    }
                }
                let len = (name_len as usize).min(name.len());
                self.game.open_ishow(&name[..len], show_id);
            }
            PauseStream(handle) => {
                self.game.stream_pause(handle);
            }
            StopStream(handle) => {
                self.game.stream_stop(handle);
            }
            DestroyStream(handle) => {
                self.game.destroy_ishow(handle);
            }
            FadeStream {
                handle,
                from_bits,
                to_bits,
                time_ms,
            } => {
                self.game.ishow_fade(
                    handle,
                    f32::from_bits(from_bits),
                    f32::from_bits(to_bits),
                    time_ms,
                    1.0,
                );
            }
            LoopStream { handle, looping } => {
                self.game.ishow_loop(handle, looping);
            }
            Film(command) => self.vehicles.gameplay.cutscene_host.execute_film(
                command,
                fields,
                self.game,
                self.objects.game_lists,
                self.vehicles.installation,
            )?,
            AutoSaveGame {
                slot,
                full,
                message,
            } => {
                self.game.save_game_from_script(slot, full, message);
            }
            PoliceManagerOn {
                arrest_text,
                unknown2,
            } => {
                self.police.apply_set_active(true, arrest_text, unknown2);
            }
            TimerOff => {
                self.game.timer_off();
                self.hud()?.remove_flags(crate::indicators::INDF_TIMER);
            }
            ClearDifferences => {
                self.game.set_clear_diff_data();
            }
            CityMusicPaused(paused) => {
                self.game.set_city_music_paused(paused);
            }
            MissionObjectivesAdd(id) => self.game.mission_objectives_add(id as u32),
            MissionObjectivesRemove(id) => self.game.mission_objectives_remove(id as u32),
            MissionObjectivesClear => self.game.mission_objectives_clear(),
            IntroSubtitleAdd(first, second) => self.game.mission_intro_subtitle_add(first, second),
            SubtitleAdd(id) => self.game.mission_subtitle_add(id),
            HudFadeInOut(on, time) => self.hud()?.fade_in_out(on, time, 0),
            HudPlayerLives(lives) => self.hud()?.player_set_lives(lives),
            HudWingmanName(slot, name) => self.hud()?.player_set_wingman_name(slot, name),
            HudWingmanLives(slot, lives) => self.hud()?.player_set_wingman_lives(slot, lives),
            HudAddFlags(flags) => self.hud()?.add_flags(flags),
            PoliceManagerAdd { human, car } => {
                self.police.add_person(human, car);
                if let Some(car_id) = car {
                    self.police.drive_car(human, car_id);
                }
            }
            PoliceManagerDel(human) => {
                self.police.del_person(human);
            }
            PoliceManagerSetSpeed {
                limit_bits,
                arrest_bits,
            } => {
                self.police
                    .apply_set_speed(f32::from_bits(limit_bits), f32::from_bits(arrest_bits));
            }
            GetPoliceHumanStatusBit {
                human,
                float_register,
                mask,
            } => {
                if self.police.human_status_for_human(human) & mask != 0 {
                    if let Some(bank) = fields.floats.as_mut() {
                        if let Some(slot) = bank.get_mut(float_register) {
                            *slot = 1.0;
                        }
                    }
                }
            }
            GetPoliceCrashTime {
                human,
                float_register,
            } => {
                let time = self.police.crash_time_for_human(human) as f32;
                if let Some(bank) = fields.floats.as_mut() {
                    if let Some(slot) = bank.get_mut(float_register) {
                        *slot = time;
                    }
                }
            }
            GetPoliceFireTime {
                human,
                float_register,
            } => {
                let time = self.police.fire_time_for_human(human) as f32;
                if let Some(bank) = fields.floats.as_mut() {
                    if let Some(slot) = bank.get_mut(float_register) {
                        *slot = time;
                    }
                }
            }
            GetPoliceHumanState {
                human,
                float_register,
            } => {
                let state = self.police.status_for_human(human) as f32;
                if let Some(bank) = fields.floats.as_mut() {
                    if let Some(slot) = bank.get_mut(float_register) {
                        *slot = state;
                    }
                }
            }
            SetMissionNameId(id) => {
                self.game.autosave_state.mission_name_id = id;
            }
            GetActivePlayer(register) => {
                let player = self.game.get_player();
                if let Some(bank) = fields.actors.as_mut() {
                    if let Some(slot) = bank.get_mut(register) {
                        *slot = player.map_or(
                            crate::original_program::RuntimeReferenceSlot::Empty,
                            crate::original_program::RuntimeReferenceSlot::Reference,
                        );
                    }
                }
            }
            HudEnableMap(on) => {
                self.hud()?.map_enable(on);
            }
            PmShowSymbol(symbol) => {
                if !self.police.active() {
                    let hud = self.hud()?;
                    match symbol {
                        1..=4 => {
                            hud.add_flags(crate::indicators::INDF_SYMBOL);
                            hud.set_symbol(symbol as u32, 1.0);
                        }
                        5..=8 => {
                            hud.add_flags(crate::indicators::INDF_SYMBOL);
                            hud.set_symbol((symbol - 4) as u32, 0.4);
                        }
                        _ => {
                            hud.remove_flags(crate::indicators::INDF_SYMBOL);
                        }
                    }
                }
            }
            PmShowProgress(on) => {
                if !self.police.active() {
                    let hud = self.hud()?;
                    if on {
                        hud.add_flags(crate::indicators::INDF_PROGRESS);
                    } else {
                        hud.remove_flags(crate::indicators::INDF_PROGRESS);
                    }
                }
            }
            PmSetProgress(progress_bits) => {
                if !self.police.active() {
                    self.hud()?.set_progress(f32::from_bits(progress_bits));
                }
            }
            WeatherPrepareBuffer(value) => {
                self.game.set_weather_buffer(value);
            }
            FreerideScoreOn(on) => {
                let hud = self
                    .indicators
                    .as_deref_mut()
                    .ok_or_else(|| "session mafiaIndicators unavailable".to_string())?;
                crate::game_housekeeping::score_set_on(
                    self.game.score_mut(),
                    on,
                    &mut IndicatorsBonusSink(hud),
                );
            }
            FreerideScoreSet(value) => {
                let hud = self
                    .indicators
                    .as_deref_mut()
                    .ok_or_else(|| "session mafiaIndicators unavailable".to_string())?;
                crate::game_housekeeping::score_set(
                    self.game.score_mut(),
                    value,
                    &mut IndicatorsBonusSink(hud),
                );
            }
            FreerideScoreGet(register) => {
                let score = self.game.score().get_score() as f32;
                if let Some(bank) = fields.floats.as_mut() {
                    if let Some(slot) = bank.get_mut(register) {
                        *slot = score;
                    }
                }
            }
            FreerideScoreAdd(delta) => {
                let hud = self
                    .indicators
                    .as_deref_mut()
                    .ok_or_else(|| "session mafiaIndicators unavailable".to_string())?;
                let next = self.game.score().get_score().wrapping_add(delta);
                crate::game_housekeeping::score_set(
                    self.game.score_mut(),
                    next,
                    &mut IndicatorsBonusSink(hud),
                );
            }
            TimerGetInterval(register) => {
                let hud = self.hud()?;
                let value = if hud.is_shown(crate::indicators::INDF_TIMER) {
                    hud.timer_get_interval() as f32
                } else {
                    0.0
                };
                if let Some(bank) = fields.floats.as_mut() {
                    if let Some(slot) = bank.get_mut(register) {
                        *slot = value;
                    }
                }
            }
            TimerSetInterval(interval) => {
                let hud = self.hud()?;
                if hud.is_shown(crate::indicators::INDF_TIMER) {
                    hud.timer_set_interval(interval);
                }
            }
            GetLastSaveNum(register) => {
                let num = self.game.autosave_state.savegame.number as f32;
                if let Some(bank) = fields.floats.as_mut() {
                    if let Some(slot) = bank.get_mut(register) {
                        *slot = num;
                    }
                }
            }
            EndOfMission {
                status, text_id, ..
            } => {
                let scripts = &mut self.vehicles.gameplay.mission_scripts;
                scripts.mission_ended = true;
                scripts.mission_end_status = Some((status, text_id));
                self.vehicles
                    .gameplay
                    .finish_script_mission(self.game, status != 0);
            }
            RacingMission6Init {
                laps,
                opponents,
                circuit,
                car_id,
            } => {
                self.vehicles
                    .gameplay
                    .script_race
                    .configure(laps, opponents, circuit, car_id)?;
            }
            DetectorWaitForUse { .. } => {
                return Err("detector use requires the mission world".into())
            }
            InventoryWritten(actor) => {
                if self.game.get_player() == Some(actor) {
                    self.vehicles.gameplay.bind_player_inventory(actor);
                }
            }
            FrameSetPos { .. } => return Err("FRM_SETPOS requires the mission world".into()),
            LoadDifferences { path, path_len } => {
                return Err(format!(
                    "LOADDIFFERENCES {:?} requires a live detector session",
                    String::from_utf8_lossy(&path[..usize::from(path_len).min(path.len())])
                ))
            }
            SetCompass { enabled, target } => {
                self.presentation
                    .set_compass(self.indicators.as_deref_mut(), enabled, target)?;
                self.vehicles.gameplay.mission_scripts.compass_target = target;
            }
            ModelStopAnim(frame) => self.presentation.remove_animation_model(frame)?,
            effect @ (ConsoleAddText(_)
            | EntityGroupNew { .. }
            | EntityGroupAdd { .. }
            | WeatherReset
            | WeatherSetParam { .. }
            | CarUnbreakable { .. }
            | CarRepair { .. }
            | EntityEnterDoor { .. }
            | EntityMoveToFrame { .. }
            | EntityRunCloserTo { .. }
            | EntityStepAway { .. }
            | EntityStrafe { .. }
            | EntityJump { .. }
            | SetLmLevel { .. }
            | DisableColls { .. }
            | WingmanDelIndicator { .. }
            | HumanChangeModel { .. }
            | HumanDeath { .. }
            | CarSetSpeed { .. }
            | HumanFromCar { .. }
            | GetPoliceNumPredators { .. }
            | SetTankHitCount { .. }
            | DestroyPhysicalObject { .. }
            | HumanStopTalk { .. }
            | CarDamageVisible(_)
            | GroupDisband { .. }
            | EntityCarEscape { .. }
            | EntitySetState { .. }
            | EntityBlockCheckpoint { .. }
            | EntityGroupAddCar { .. }
            | EntityGroupChcipniHajzle { .. }) => {
                let mut scripts = std::mem::take(&mut self.vehicles.gameplay.mission_scripts);
                let result = {
                    let mut m59 = scripts.m59_refs();
                    super::mission_script_tick::m59_effects::handle_m59_effect(
                        &mut fields,
                        effect,
                        &mut m59,
                        &mut self.presentation,
                        &mut self.vehicles,
                        self.game,
                        self.police,
                        self.ai_police,
                        &mut self.actions,
                        self.indicators.as_deref_mut(),
                    )
                };
                self.vehicles.gameplay.mission_scripts = scripts;
                result?;
            }
            HumanSet8Slot { .. }
            | ChangeMission { .. }
            | HumanTalk { .. }
            | DebugText { .. }
            | EntityMove { .. }
            | EntityLockState { .. }
            | EntityLookTo { .. }
            | EntityMoveToCar { .. }
            | HumanCanDie { .. }
            | HumanLookToActor { .. } => {}
            RecClear
            | RecAddActor { .. }
            | RecLoad { .. }
            | RecLoadFull { .. }
            | RecUnload
            | PlayAviIntro
            | DialogBegin { .. }
            | DialogEnd
            | DialogCamSwitch { .. } => return Err("recording requires the mission world".into()),
            Vehicle(_) => return Err("script vehicle requires the mission world".into()),
            SetMissionNumber(n) => {
                self.mission_counters.set_mission_number(n);
            }
            GetMissionNumber(register) => {
                if let Some(bank) = fields.floats.as_mut() {
                    if let Some(slot) = bank.get_mut(register) {
                        *slot = self.mission_counters.get_mission_number() as f32;
                    }
                }
            }
            effect @ (SetpieceOp { .. }
            | SetNpcKillEvent { .. }
            | RemoteRegisterWrite { .. }
            | PhObjImpuls { .. }) => {
                let mut scripts = std::mem::take(&mut self.vehicles.gameplay.mission_scripts);
                let result = super::mission_script_tick::m62_setpieces::handle_m62_effect(
                    effect,
                    &mut scripts.m62,
                    &mut scripts.pending_m62,
                    self.m62_bridge.as_ref(),
                    &mut self.vehicles,
                    self.game,
                    self.ai_police,
                    self.indicators.as_deref_mut(),
                );
                self.vehicles.gameplay.mission_scripts = scripts;
                result?;
            }
            // Exhaustive storage-only list: adding another gameplay effect
            // requires an explicit owner decision here at compile time.
            AllocateWorkingSource(_)
            | ReleaseWorkingSource
            | AllocateScalar
            | ConvertScalar
            | AllocateName
            | ConvertNameRegister
            | ReleaseName(_)
            | AllocatePair
            | ConvertPair(_)
            | ReleasePair(_)
            | AllocateQuad
            | ConvertQuad(_)
            | ReleaseQuad(_)
            | AllocateActState
            | ConvertActStateActor
            | ConvertActState
            | ReleaseActState(_)
            | AllocateBlock
            | ReleaseBlock(_)
            | AllocateIfFlt
            | ConvertIfFlt(_)
            | ReleaseIfFlt(_)
            | AllocateEvent
            | ConvertEventId
            | ConvertEventExtra
            | ReleaseEvent(_)
            | AllocateSetEvent
            | ConvertSetEventRegister
            | ConvertSetEventId
            | ReleaseSetEvent(_)
            | AllocateDetectorSignal
            | ConvertDetectorSignalRegister
            | ReleaseDetectorSignal(_)
            | AllocateGetActorsDist
            | ConvertGetActorsDist(_)
            | AllocateHumanProperty
            | ConvertHumanProperty(_)
            | ReleaseHumanProperty(_)
            | ReleaseGetActorsDist(_)
            | AllocateHumanTalk
            | ConvertHumanTalk(_)
            | ReleaseHumanTalk(_)
            | AllocateEndOfMission
            | ConvertEndOfMission(_)
            | ReleaseEndOfMission(_)
            | AllocateChangeMission
            | ReleaseChangeMission(_)
            | AllocateRemaining(_)
            | ConvertRemaining(_)
            | ReleaseRemaining(_)
            | AllocateFlow
            | ConvertFlowOperand(_)
            | ReleaseFlow(_)
            | AllocateRecords(_)
            | ReleaseOldRecordBacking
            | ReleaseScalar(_)
            | ReleaseActors
            | ReleaseFrames
            | AllocateActors(_)
            | AllocateFrames(_)
            | AllocateFloats(_)
            | ReleaseFloats => {}
        }
        Ok(())
    }
}

/// One interrupted detector program on the scheduling frontier: the actor
/// identity plus the program counter and opcode it stopped at. Read-only
/// post-mortem evidence; resolving identities to scene names stays with
/// the metadata probe (identities allocate in scene order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DetectorScheduleFrontier {
    pub identity: u32,
    pub stage: RuntimeStage,
    pub program_counter: u32,
    pub opcode: Option<u32>,
}

impl MissionLoadSession {
    /// Explicit host seed boundary. Not automatic native GameInit scheduling.
    /// The recorded seed ([`Self::init_random_seed`]) follows the reseed.
    pub fn seed_owned_game_random(&mut self, seed: u32) -> Result<(), SessionActorProgramError> {
        self.global_program_source_admission()
            .map_err(SessionActorProgramError::SourceUnavailable)?;
        self.game_inline.seed_random(seed);
        self.init_random_seed = Some(seed);
        Ok(())
    }

    /// Explicit host clock step, once per caller-selected game tick, never per
    /// program or actor pass. Both frame counters advance even at zero delta;
    /// randomness is neither drawn nor reseeded. Native Tick's weather, failure
    /// and actor-lookup prefix must precede this boundary. This explicit host
    /// API is not a substitute for that still-unconnected scheduling.
    pub fn advance_owned_game_time(&mut self, delta: u32) -> Result<i32, SessionActorProgramError> {
        self.global_program_source_admission()
            .map_err(SessionActorProgramError::SourceUnavailable)?;
        Ok(self.game_inline.advance_tick_counters(delta))
    }

    /// Read the authoritative represented game fields. This is a borrow, not
    /// an inspector copy used as a replacement gameplay owner.
    pub fn game_state(&self) -> &GameInlineState {
        &self.game_inline
    }

    /// Read the same selected C_player that PLAYER_LOCKCONTROLS updates.
    pub fn player_controls_locked(&self) -> Result<bool, String> {
        self.open_terminal_guard()?;
        let Some(player) = self.game_inline.get_player() else {
            return Ok(false);
        };
        let loader = self
            .loader
            .as_ref()
            .ok_or("player controls world unavailable")?;
        let player = loader
            .content
            .actors
            .world
            .player(player)
            .map_err(|error| format!("player controls owner: {error:?}"))?;
        Ok(player.controls_locked())
    }

    /// Post-mortem scheduling frontier: every detector actor whose embedded
    /// program sits in an interrupted stage, with its program counter and
    /// current opcode. Read-only: programs stay attached, stages untouched.
    /// Lets headless diagnostics name the exact refusing arm (WAITFORUSE /
    /// WAITFORHIT / CREATEDYNCOLL / ERASEDYNCOLL) instead of guessing from
    /// the first error string.
    pub fn detector_schedule_frontier(&self) -> Vec<DetectorScheduleFrontier> {
        let Some(loader) = self.loader.as_ref() else {
            return Vec::new();
        };
        let world = &loader.content.actors.world;
        let mut frontier = Vec::new();
        for actor in world.owned_actor_references() {
            let Ok(detector) = world.detector(actor) else {
                continue;
            };
            let Some(program) = detector.program() else {
                continue;
            };
            let Some(runtime) = program.runtime() else {
                continue;
            };
            if !matches!(
                runtime.stage,
                RuntimeStage::CompileInterrupted
                    | RuntimeStage::ProcessInterrupted
                    | RuntimeStage::DisposalInterrupted
            ) {
                continue;
            }
            let program_counter = runtime.fields.program_counter();
            let opcode = runtime
                .instructions
                .active()
                .get(program_counter as usize)
                .map(|instruction| instruction.opcode);
            frontier.push(DetectorScheduleFrontier {
                identity: actor.identity(),
                stage: runtime.stage,
                program_counter,
                opcode,
            });
        }
        frontier
    }

    /// Compile fresh embedded entity programs with this session's actual
    /// effects owner and precision scope. Ready programs are left alone;
    /// interrupted or terminal owners refuse. This is an explicit host pass,
    /// not actor GameInit or admission of a native scheduling order.
    pub fn initialize_owned_entity_programs<D: MissionProgramDiagnostic>(
        &mut self,
        diagnostic: &mut D,
        locales: ProgramWorldLocales,
    ) -> Result<usize, SessionActorProgramError> {
        self.with_owned_actor_programs(diagnostic, locales, |world, context| {
            context
                .init_entity_programs(world)
                .map_err(SessionActorProgramError::Entity)
        })
    }

    /// Compile fresh embedded detector programs with the same owner and
    /// admission contract as [`Self::initialize_owned_entity_programs`].
    /// A host diagnostic for a session whose `Init` stopped before
    /// `ActorsGameInit`: once that step was entered, `C_detector::GameInit`
    /// (GAME 0x432a00) owns each detector's `C_program::Init` and this pass
    /// refuses with no effect, so it never compiles a program twice or, out
    /// of native order, one a stopped loop did not reach.
    pub fn initialize_owned_detector_programs<D: MissionProgramDiagnostic>(
        &mut self,
        diagnostic: &mut D,
        locales: ProgramWorldLocales,
    ) -> Result<usize, SessionActorProgramError> {
        if self.actors_game_init_entered {
            return Err(SessionActorProgramError::OwnedByActorsGameInit);
        }
        self.with_owned_actor_programs(diagnostic, locales, |world, context| {
            if !world.permissive_original_data() {
                return context
                    .init_detector_programs(world)
                    .map_err(SessionActorProgramError::Detector);
            }
            let actors: Vec<ActorReferenceId> = world.owned_actor_references().collect();
            let mut initialized = 0usize;
            for actor in actors {
                if world.phase(actor) != Ok(ActorPhase::Ready) {
                    continue;
                }
                if world.detector(actor).is_err() {
                    continue;
                }
                let fresh = world
                    .with_program_dispatch_lease(actor, ActorProgramKind::Detector, |_, program| {
                        match program.runtime() {
                            Some(runtime)
                                if matches!(
                                    runtime.stage,
                                    RuntimeStage::Ready | RuntimeStage::CompileInterrupted
                                ) =>
                            {
                                Ok(false)
                            }
                            Some(_) => Err(RuntimeError::Domain("runtime not ready")),
                            None => match program.init_fresh_runtime(context.effects_mut()) {
                                Ok(_) => Ok(true),
                                Err(RuntimeError::Compile(_)) => Ok(false),
                                Err(error) => Err(error),
                            },
                        }
                    })
                    .map_err(|_| {
                        SessionActorProgramError::Detector(DetectorTickError::Actor(actor))
                    })?
                    .map_err(|error| {
                        SessionActorProgramError::Detector(DetectorTickError::Runtime(error))
                    })?;
                initialized += usize::from(fresh);
            }
            Ok(initialized)
        })
    }

    /// Execute one explicit entity-program pass against this session's live
    /// actors, scene and represented game fields. The caller retains the same
    /// budget across passes; this call never replenishes it. Programs return
    /// to their actor on failure/unwind with interrupted state intact, subject
    /// to the diagnostic's borrowed-owner contract. This is not a Game tick.
    pub fn tick_owned_entity_programs<D: MissionProgramDiagnostic>(
        &mut self,
        delta: i32,
        budget: &mut DispatchBudget,
        diagnostic: &mut D,
        locales: ProgramWorldLocales,
    ) -> Result<usize, SessionActorProgramError> {
        self.with_owned_actor_programs(diagnostic, locales, |world, context| {
            context
                .tick_entity_programs(world, delta, budget)
                .map_err(SessionActorProgramError::Entity)
        })
    }

    /// Execute one explicit detector-program pass with the same owner and
    /// budget contract as [`Self::tick_owned_entity_programs`]. The caller
    /// selects when each kind runs; no native cross-kind order is inferred.
    pub fn tick_owned_detector_programs<D: MissionProgramDiagnostic>(
        &mut self,
        delta: i32,
        budget: &mut DispatchBudget,
        diagnostic: &mut D,
        locales: ProgramWorldLocales,
    ) -> Result<usize, SessionActorProgramError> {
        self.with_owned_actor_programs(diagnostic, locales, |world, context| {
            if !world.permissive_original_data() {
                return context
                    .tick_detector_programs(world, delta, budget)
                    .map_err(SessionActorProgramError::Detector);
            }
            let actors: Vec<ActorReferenceId> = world.owned_actor_references().collect();
            let mut stepped = 0usize;
            for actor in actors {
                if context.script_menu_blocks_actor(actor) {
                    continue;
                }
                if world.phase(actor) != Ok(ActorPhase::Ready) {
                    continue;
                }
                let Ok(detector) = world.detector(actor) else {
                    continue;
                };
                if world.detector_hit_parked(actor)
                    || detector
                        .program()
                        .and_then(|program| program.runtime())
                        .is_some_and(|runtime| runtime.stage == RuntimeStage::CompileInterrupted)
                {
                    continue;
                }
                world
                    .with_program_dispatch_lease(
                        actor,
                        ActorProgramKind::Detector,
                        |world, program| {
                            context.tick_detector_actor(actor, program, world, delta, budget)
                        },
                    )
                    .map_err(|_| {
                        SessionActorProgramError::Detector(DetectorTickError::Actor(actor))
                    })?
                    .map_err(|error| {
                        SessionActorProgramError::Detector(DetectorTickError::Runtime(error))
                    })?;
                stepped += 1;
            }
            Ok(stepped)
        })
    }

    /// Advance the session-owned light-cache countdown once and, on expiry,
    /// cull the collected lights by camera distance through the evidenced
    /// SetOn owner (native `C_game::Tick` calls `LightCacheTick(time)`,
    /// mafia-re game/mission/game.cpp:2083, over the `UseLightCacheSystem`
    /// collection). Empty caches evaluate nothing without touching time;
    /// missing scenes, cameras or clip ranges report loudly instead of
    /// inventing poses. This is an explicit host scheduling choice, not a
    /// native order claim.
    pub fn tick_owned_light_cache(
        &mut self,
        dt_ms: u32,
    ) -> Result<crate::mission_effects::LightTickOutcome, String> {
        Pc24PrecisionState::run_owner(
            self,
            |session| &mut session.precision,
            |session| {
                let scene = session
                    .scene()
                    .map_err(|error| format!("{error:?}"))?
                    .ok_or("light tick: scene unavailable")?;
                Self::evaluate_light_cache(
                    &mut session.arena,
                    &mut session.game_inline,
                    scene,
                    dt_ms,
                )
            },
        )
    }

    pub(super) fn evaluate_light_cache(
        arena: &mut ModelArena,
        game: &mut GameInlineState,
        scene: SceneKey,
        dt_ms: u32,
    ) -> Result<crate::mission_effects::LightTickOutcome, String> {
        use crate::frame_transform::FrameKey;
        use crate::mission_effects::{LightFrameId, LightTickBackend};
        struct ArenaLights<'a> {
            arena: &'a mut crate::model_loading::ModelArena,
        }
        impl LightTickBackend for ArenaLights<'_> {
            type Error = String;
            fn light_world_position(&mut self, id: LightFrameId) -> Result<[f32; 3], String> {
                self.arena
                    .presentation_world_position(FrameKey(id.0))
                    .map_err(|error| format!("{error:?}"))
            }
            fn light_far_range(&mut self, id: LightFrameId) -> Result<f32, String> {
                self.arena
                    .light_range_of(FrameKey(id.0))
                    .map(|range| range[1])
                    .map_err(|error| format!("{error:?}"))
            }
            fn set_light_on(&mut self, id: LightFrameId, on: bool) -> Result<(), String> {
                self.arena
                    .set_light_on(FrameKey(id.0), on)
                    .map_err(|error| format!("{error:?}"))
            }
        }
        let Some(cache) = game
            .light_cache
            .as_ref()
            .filter(|cache| !cache.lights.is_empty())
        else {
            return Ok(Default::default());
        };
        let camera = arena
            .scene_active_camera(scene)
            .map_err(|error| format!("{error:?}"))?
            .ok_or("light tick: no active camera")?;
        let fcp = arena
            .camera_clip_range(camera)
            .map_err(|error| format!("{error:?}"))?
            .ok_or("light tick: camera clip range unavailable")?[1];
        let cam_pos = arena
            .presentation_world_position(camera.frame())
            .map_err(|error| format!("{error:?}"))?;
        crate::mission_effects::tick_light_cache(
            &mut game.light_cache_time,
            &cache.lights,
            dt_ms,
            cam_pos,
            fcp,
            &mut ArenaLights { arena },
        )
        .map_err(|error| format!("{error:?}"))
    }

    pub(super) fn difference_programs(
        &mut self,
        chunk: Option<&mut crate::game_housekeeping::DiffChunkReader<'_>>,
    ) -> Result<(), String> {
        let content = &mut self
            .loader
            .as_mut()
            .ok_or("missing difference program owner")?
            .content;
        let mut effects = SessionProgramEffects {
            objects: super::script_objects::borrow_objects!(self),
            presentation: presentation::borrow_presentation!(self),
            game: &mut self.game_inline,
            police: &mut self.police_init,
            police_arrival: self.incoming_change.as_deref(),
            ai_police: &mut self.ai_manager.police,
            indicators: self.indicators.as_mut(),
            mission_counters: &mut self.mission_counters,
            vehicles: super::game_tick::script_vehicle::borrow_vehicles!(self),
            actions: borrow_actions!(self),
            m62_bridge: None,
        };
        if let Some(chunk) = chunk {
            while chunk.size() != 0 {
                let names = effects.game.diff_programs_mut();
                names
                    .try_reserve(1)
                    .map_err(|_| "difference name allocation")?;
                let index = names.len();
                let entry = content.load_diff_program(
                    chunk,
                    &self.arena,
                    self.startup_patches.table(),
                    &mut effects,
                    index,
                )?;
                effects.game.diff_programs_mut().push(entry);
            }
        } else {
            while let Some(remaining) = content.retire_diff_program(&mut effects)? {
                effects.game.diff_programs_mut().truncate(remaining);
            }
        }
        Ok(())
    }

    /// `C_detector::GameInit` (GAME 0x432a00) over this session's actors,
    /// arena and program effects owner (its `C_program::Init` compiles
    /// through them). The caller runs it in `Init` order under the session's
    /// precision scope.
    pub(super) fn detector_game_init_in_session(
        &mut self,
        scene: crate::scene_ownership::SceneKey,
        actor: crate::script_scheduler::ActorReferenceId,
    ) -> Result<(), String> {
        let mut effects = SessionProgramEffects {
            objects: super::script_objects::borrow_objects!(self),
            presentation: presentation::borrow_presentation!(self),
            game: &mut self.game_inline,
            police: &mut self.police_init,
            police_arrival: self.incoming_change.as_deref(),
            ai_police: &mut self.ai_manager.police,
            indicators: self.indicators.as_mut(),
            mission_counters: &mut self.mission_counters,
            vehicles: super::game_tick::script_vehicle::borrow_vehicles!(self),
            actions: borrow_actions!(self),
            m62_bridge: None,
        };
        self.loader
            .as_mut()
            .ok_or("mission actors unavailable")?
            .content
            .actors
            .world
            .detector_game_init(&mut self.arena, scene, actor, &mut effects)
    }

    /// Teardown counterpart for [`Self::detector_game_init_in_session`]:
    /// restores saved base frame placement, runs `C_program::Done` only when
    /// the detector program runtime is `Ready` or `ProcessInterrupted`
    /// (skipping `done_fresh_runtime` for `CompileInterrupted`), and always
    /// calls `discard_runtime_host()` so terminal disposal sees zero leaks.
    pub fn detector_game_done_in_session(
        &mut self,
        actor: crate::script_scheduler::ActorReferenceId,
    ) -> Result<(), String> {
        // mafia-re 2a0d9f5 game/actors/C_detector.cpp:76-82. Retire the
        // action before either the base actor or its embedded program.
        self.using_object
            .del_object(crate::using_object::UsingObjectId::Detector(actor))?;
        let scripts = &mut self.gameplay_tick.mission_scripts;
        scripts.waiting_for_use.retain(|entry| entry.actor != actor);
        scripts.pending_detector_uses.retain(|&id| id != actor);
        self.gameplay_tick.retire_detector_prompt(actor);
        self.game_inline.retire_script_recipient(actor);
        let mut effects = SessionProgramEffects {
            objects: super::script_objects::borrow_objects!(self),
            presentation: presentation::borrow_presentation!(self),
            game: &mut self.game_inline,
            police: &mut self.police_init,
            police_arrival: self.incoming_change.as_deref(),
            ai_police: &mut self.ai_manager.police,
            indicators: self.indicators.as_mut(),
            mission_counters: &mut self.mission_counters,
            vehicles: super::game_tick::script_vehicle::borrow_vehicles!(self),
            actions: borrow_actions!(self),
            m62_bridge: None,
        };
        self.loader
            .as_mut()
            .ok_or("mission actors unavailable")?
            .content
            .actors
            .world
            .detector_game_done(&mut self.arena, actor, &mut effects)
    }

    fn flush_pending_session_m59_effects(&mut self) {
        if self.gameplay_tick.mission_scripts.pending_m59.is_empty()
            && self.gameplay_tick.mission_scripts.pending_m62.is_empty()
        {
            return;
        }
        let mut scripts = std::mem::take(&mut self.gameplay_tick.mission_scripts);
        let mut report = super::MissionScriptTickReport::default();
        self.apply_pending_m59_world_effects(&mut scripts, &mut report);
        self.apply_pending_m62_world_effects(&mut scripts);
        self.gameplay_tick.mission_scripts = scripts;
    }

    fn with_owned_actor_programs<D: MissionProgramDiagnostic, R>(
        &mut self,
        diagnostic: &mut D,
        locales: ProgramWorldLocales,
        operation: impl FnOnce(
            &mut ActorWorld,
            &mut MissionProgramWorldContext<'_, SessionProgramEffects<'_>, D>,
        ) -> Result<R, SessionActorProgramError>,
    ) -> Result<R, SessionActorProgramError> {
        self.global_program_source_admission()
            .map_err(SessionActorProgramError::SourceUnavailable)?;
        Pc24PrecisionState::run_owner(
            self,
            |session| &mut session.precision,
            |session| {
                let m62_snapshot = session.gameplay_tick.mission_scripts.m62.clone();
                let m62_bridge =
                    super::mission_script_tick::m62_setpieces::M62LookupBridge::from_session_and_state(
                        session,
                        &m62_snapshot,
                    );
                let out = {
                    let scene = session.scene.as_mut().ok_or_else(|| {
                        SessionActorProgramError::SourceUnavailable(
                            "session Scene unavailable".into(),
                        )
                    })?;
                    let loader = session.loader.as_mut().unwrap();
                    let mut effects = SessionProgramEffects {
                        objects: super::script_objects::borrow_objects!(session),
                        presentation: presentation::borrow_presentation!(session)
                            .with_animation_models(&mut loader.anim_models),
                        game: &mut session.game_inline,
                        police: &mut session.police_init,
                        police_arrival: session.incoming_change.as_deref(),
                        ai_police: &mut session.ai_manager.police,
                        indicators: session.indicators.as_mut(),
                        mission_counters: &mut session.mission_counters,
                        vehicles: super::game_tick::script_vehicle::borrow_vehicles!(session),
                        actions: borrow_actions!(session),
                        m62_bridge: Some(std::rc::Rc::clone(&m62_bridge)),
                    };
                    let (world, factory) = loader.content.script_actor_owners();
                    operation(
                        world,
                        &mut MissionProgramWorldContext::new(
                            &mut session.arena,
                            scene,
                            &mut effects,
                            diagnostic,
                            locales,
                        )
                        .with_vehicle_sectors(&mut session.vehicle_sectors)
                        .with_actor_factory(factory)
                        .with_inventory_definitions(&session.definition_tables)
                        .with_car_database(&session.car_database)
                        .with_m62_bridge(std::rc::Rc::clone(&m62_bridge))
                        .with_session_progress(
                            super::garage::borrow_garage!(session),
                            &session.freeride,
                            &mut session.traffic_ratios,
                        ),
                    )
                };
                super::mission_script_tick::m62_setpieces::M62LookupBridge::merge_into_state(
                    &m62_bridge,
                    &mut session.gameplay_tick.mission_scripts.m62,
                );
                session.flush_pending_session_m59_effects();
                out
            },
        )
    }

    /// Compile the retained mission-global source owners with Rust-owned
    /// allocations. This explicit dependency call does not run C_game::Init,
    /// GameInitStart or any actor; it must be scheduled by its actual caller.
    pub fn initialize_owned_global_programs(
        &mut self,
    ) -> Result<(), GlobalProgramError<MissionGlobalProgramError>> {
        self.global_program_admission()
            .map_err(GlobalProgramError::EntryCountUnavailable)?;
        Pc24PrecisionState::run_owner(
            self,
            |session| &mut session.precision,
            |session| {
                session
                    .loader
                    .as_mut()
                    .unwrap()
                    .content
                    .global_program_game_init(&mut SessionProgramEffects {
                        objects: super::script_objects::borrow_objects!(session),
                        presentation: presentation::borrow_presentation!(session),
                        game: &mut session.game_inline,
                        police: &mut session.police_init,
                        police_arrival: session.incoming_change.as_deref(),
                        ai_police: &mut session.ai_manager.police,
                        indicators: session.indicators.as_mut(),
                        mission_counters: &mut session.mission_counters,
                        vehicles: super::game_tick::script_vehicle::borrow_vehicles!(session),
                        actions: borrow_actions!(session),
                        m62_bridge: None,
                    })
            },
        )
    }

    /// Named program dispatch with the required Game-global owner first and
    /// the current mission collection as fallback. Both receive the same
    /// session-bound effect backend; an unavailable Game owner must return an
    /// error rather than claiming that its collection is empty.
    pub fn run_owned_global_program_in_world<D, G>(
        &mut self,
        name: &[u8],
        game: &mut G,
        budget: &mut DispatchBudget,
        diagnostic: &mut D,
        locales: ProgramWorldLocales,
    ) -> Result<NamedGlobalProgramOutcome, NamedGlobalProgramError>
    where
        D: MissionProgramDiagnostic,
        G: for<'a> GameGlobalProgramWorldRunner<SessionProgramEffects<'a>, D>,
    {
        self.global_program_source_admission()
            .map_err(NamedGlobalProgramError::SourceUnavailable)?;
        // A recorder event inside tick_gameplay_core already owns this
        // session's PC24 scope. Re-entering would reload a stale status word.
        let mut dispatch = |session: &mut Self| {
            let m62_snapshot = session.gameplay_tick.mission_scripts.m62.clone();
            let m62_bridge =
                super::mission_script_tick::m62_setpieces::M62LookupBridge::from_session_and_state(
                    session,
                    &m62_snapshot,
                );
            let out = {
                let scene = session.scene.as_mut().ok_or_else(|| {
                    NamedGlobalProgramError::SourceUnavailable("session Scene unavailable".into())
                })?;
                let loader = session.loader.as_mut().unwrap();
                let mut effects = SessionProgramEffects {
                    objects: super::script_objects::borrow_objects!(session),
                    presentation: presentation::borrow_presentation!(session)
                        .with_animation_models(&mut loader.anim_models),
                    game: &mut session.game_inline,
                    police: &mut session.police_init,
                    police_arrival: session.incoming_change.as_deref(),
                    ai_police: &mut session.ai_manager.police,
                    indicators: session.indicators.as_mut(),
                    mission_counters: &mut session.mission_counters,
                    vehicles: super::game_tick::script_vehicle::borrow_vehicles!(session),
                    actions: borrow_actions!(session),
                    m62_bridge: Some(std::rc::Rc::clone(&m62_bridge)),
                };
                loader.content.global_program_run_in_world(
                    name,
                    game,
                    budget,
                    &mut MissionProgramWorldContext::new(
                        &mut session.arena,
                        scene,
                        &mut effects,
                        diagnostic,
                        locales,
                    )
                    .with_vehicle_sectors(&mut session.vehicle_sectors)
                    .with_inventory_definitions(&session.definition_tables)
                    .with_car_database(&session.car_database)
                    .with_m62_bridge(std::rc::Rc::clone(&m62_bridge))
                    .with_session_progress(
                        super::garage::borrow_garage!(session),
                        &session.freeride,
                        &mut session.traffic_ratios,
                    ),
                )
            };
            super::mission_script_tick::m62_setpieces::M62LookupBridge::merge_into_state(
                &m62_bridge,
                &mut session.gameplay_tick.mission_scripts.m62,
            );
            session.flush_pending_session_m59_effects();
            out
        };
        if crate::native_precision::current_precision().is_some() {
            dispatch(self)
        } else {
            Pc24PrecisionState::run_owner(self, |session| &mut session.precision, dispatch)
        }
    }

    /// Execute a retained program against this session's actual actors,
    /// frames and represented game fields. The caller supplies the real
    /// diagnostic boundary, elapsed time and shared dispatch budget. No
    /// independent world or accept-all gameplay backend is installed.
    ///
    /// Game/actor scheduling, player/taxi control and unsupported command
    /// owners remain separate dependencies; a successful call is not a tick
    /// of the full game. Failed dispatch retains the actual program prefix.
    pub fn process_owned_program_in_world<D: MissionProgramDiagnostic>(
        &mut self,
        index: usize,
        delta: i32,
        budget: &mut DispatchBudget,
        diagnostic: &mut D,
        locales: ProgramWorldLocales,
    ) -> Result<(), MissionGlobalProgramError> {
        self.global_program_admission()?;
        Pc24PrecisionState::run_owner(
            self,
            |session| &mut session.precision,
            |session| loop {
                let m62_snapshot = session.gameplay_tick.mission_scripts.m62.clone();
                let m62_bridge =
                    super::mission_script_tick::m62_setpieces::M62LookupBridge::from_session_and_state(
                        session,
                        &m62_snapshot,
                    );
                let result = {
                    let scene = session.scene.as_mut().ok_or_else(|| {
                        MissionGlobalProgramError::SourceUnavailable(
                            "session Scene unavailable".into(),
                        )
                    })?;
                    let loader = session.loader.as_mut().unwrap();
                    let mut effects = SessionProgramEffects {
                        objects: super::script_objects::borrow_objects!(session),
                        presentation: presentation::borrow_presentation!(session)
                            .with_animation_models(&mut loader.anim_models),
                        game: &mut session.game_inline,
                        police: &mut session.police_init,
                        police_arrival: session.incoming_change.as_deref(),
                        ai_police: &mut session.ai_manager.police,
                        indicators: session.indicators.as_mut(),
                        mission_counters: &mut session.mission_counters,
                        vehicles: super::game_tick::script_vehicle::borrow_vehicles!(session),
                        actions: borrow_actions!(session),
                        m62_bridge: Some(std::rc::Rc::clone(&m62_bridge)),
                    };
                    loader.content.process_program_in_world(
                        index,
                        delta,
                        budget,
                        &mut MissionProgramWorldContext::new(
                            &mut session.arena,
                            scene,
                            &mut effects,
                            diagnostic,
                            locales,
                        )
                        .with_vehicle_sectors(&mut session.vehicle_sectors)
                        .with_inventory_definitions(&session.definition_tables)
                        .with_car_database(&session.car_database)
                        .with_m62_bridge(std::rc::Rc::clone(&m62_bridge))
                        .with_session_progress(
                            super::garage::borrow_garage!(session),
                            &session.freeride,
                            &mut session.traffic_ratios,
                        ),
                    )
                };
                super::mission_script_tick::m62_setpieces::M62LookupBridge::merge_into_state(
                    &m62_bridge,
                    &mut session.gameplay_tick.mission_scripts.m62,
                );
                match result {
                    Err(MissionGlobalProgramError::Runtime(
                        crate::original_program::RuntimeError::CarExplosionRequiresSession {
                            issuer,
                            pc,
                            car,
                        },
                    )) => {
                        let mut script_state =
                            std::mem::take(&mut session.gameplay_tick.mission_scripts);
                        let mut report = super::MissionScriptTickReport::default();
                        let blast =
                            session.script_car_explosion(&mut script_state, &mut report, car);
                        session.gameplay_tick.mission_scripts = script_state;
                        let program = session
                            .loader
                            .as_mut()
                            .unwrap()
                            .content
                            .program_mut(index)
                            .ok_or(MissionGlobalProgramError::MissingCurrentProgram(index))?;
                        if let Err(detail) = blast {
                            return Err(MissionGlobalProgramError::Runtime(
                                program.interrupt_session_command(detail),
                            ));
                        }
                        let keep_going = match issuer {
                            Some(issuer) => {
                                let cmd = crate::original_program::SessionCommand::CarExplosion {
                                    issuer,
                                    pc,
                                    car,
                                };
                                program.complete_session_command(cmd)
                            }
                            None => program.complete_global_car_explosion(pc),
                        }
                        .map_err(MissionGlobalProgramError::Runtime)?;
                        if !keep_going {
                            return Ok(());
                        }
                    }
                    other => {
                        session.flush_pending_session_m59_effects();
                        return other;
                    }
                }
            },
        )
    }
}

/// Host dispatch guard for `Init`'s `GlobalProgramRun("GameInitStart")`.
/// Not native behavior: an exhausted budget stops the run as an error,
/// never as a completed script.
pub const GAME_INIT_DISPATCH_BUDGET: usize = 100_000;

/// The C runtime locale `Init`'s scripts run under: neither Game.exe nor
/// LS3DF.dll changes it from the default `"C"` before `C_game::Init`.
pub const GAME_INIT_PROGRAM_LOCALES: ProgramWorldLocales = ProgramWorldLocales {
    game_default_c_locale: true,
    ls3df_default_c_locale: true,
};

/// `C_game::GlobalProgramRun` (GAME 0x5afd50) as the required Game-global
/// owner of `C_mission::GlobalProgramRun` (GAME 0x540580). It reads the
/// live `C_game::diff_programs` in reverse order, then dispatches the
/// matching source through the same world as the mission programs.
pub struct SessionGameDiffPrograms;

struct MatchedDiffProgram(Option<usize>);

impl crate::game_housekeeping::DiffProgramBackend for MatchedDiffProgram {
    fn call_subroutine(&mut self, index: usize) {
        self.0 = Some(index);
    }
}

impl<'a, D: MissionProgramDiagnostic> GameGlobalProgramWorldRunner<SessionProgramEffects<'a>, D>
    for SessionGameDiffPrograms
{
    fn run_game_global(
        &mut self,
        owner: &mut crate::mission_content_loading::MissionContentOwner,
        name: &[u8],
        budget: &mut DispatchBudget,
        context: &mut MissionProgramWorldContext<'_, SessionProgramEffects<'a>, D>,
    ) -> Result<bool, String> {
        let name = std::str::from_utf8(name)
            .map_err(|_| "C_game::GlobalProgramRun: name outside the ASCII domain".to_string())?;
        let mut matched = MatchedDiffProgram(None);
        let handled = crate::game_housekeeping::global_program_run(
            context.effects_mut().game.diff_programs(),
            name,
            &mut matched,
        );
        match (handled, matched.0) {
            (false, _) => Ok(false),
            (true, Some(index)) => {
                owner.run_diff_program(index, name.as_bytes(), budget, context)?;
                Ok(true)
            }
            (true, None) => Err("C_game::GlobalProgramRun lost its difference program".into()),
        }
    }
}

/// `Init`'s script diagnostic boundary: a `MessageBeep` reached while
/// `GameInitStart` runs has no host owner here, so it stops the run. The
/// only `MessageBeep` a program reaches is the FINDACTOR diagnostic, which
/// needs the program's actor; `C_program::CallSubroutine` (GAME 0x46cbc0,
/// mafia-re `fe7e746` `game/mission/C_program.cpp:2684-2691`) stores `actor
/// = NULL` on entry and no command of the run stores it again, so the
/// `GameInitStart` call never reaches it. The refusal guards that
/// unreachable path instead of inventing a beep.
pub struct GameInitProgramDiagnostic;

impl MissionProgramDiagnostic for GameInitProgramDiagnostic {
    fn message_beep(
        &mut self,
        _: &mut ActorWorld,
        _: &mut ModelArena,
        _: RuntimeView<'_>,
        _: &mut Option<crate::script_scheduler::ActorReferenceId>,
        _: &mut FrameReferenceId,
        argument: i32,
    ) -> Result<(), crate::script_lookup::LookupError> {
        Err(crate::script_lookup::LookupError::Backend(format!(
            "MessageBeep({argument}) during a global script has no host owner"
        )))
    }
}

/// What `Init`'s `GlobalProgramStart` did with the mission-global
/// programs: the single owner of their `GameInit` initialization and of
/// the one `GameInitStart` run. Host diagnostics read it instead of
/// initializing or running the same programs a second time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameInitPrograms {
    /// `C_mission::GlobalProgramGameInit` (GAME 0x540520) was entered. Set
    /// before its first program `Init`, so a failure part-way through (the
    /// programs after the failing one, in its reverse order, initialized)
    /// still refuses a second pass over the same programs.
    pub entered: bool,
    /// `C_mission::GlobalProgramGameInit` (GAME 0x540520) completed.
    pub initialized: bool,
    /// The `GlobalProgramRun("GameInitStart")` result, once the call
    /// returns. It remains pending while a script menu holds the caller.
    pub game_init_start: Option<Result<NamedGlobalProgramOutcome, String>>,
    /// A menu in GameInitStart may keep GameInitEnd pending past boot.
    pub(super) end_requested: bool,
    /// NoMatch is an absent optional entry. An interrupted entry remains
    /// observable even when installation mode isolates the failed program.
    pub game_init_end: Option<Result<NamedGlobalProgramOutcome, String>>,
    /// Dispatches left in the host guard after the last run.
    pub budget_remaining: Option<usize>,
}

impl MissionLoadSession {
    /// `GlobalProgramStart` in `Init` order (GAME 0x5a0c98-0x5a0cae,
    /// `game.cpp:338-340` at pin fe7e746): `C_mission::GlobalProgramGameInit`
    /// (GAME 0x540520) initializes the mission-global programs from the
    /// last, then `C_mission::GlobalProgramRun("GameInitStart")` (GAME
    /// 0x540580, string 0x6376e0) asks the game's own `diff_programs` first
    /// and falls back to the mission's programs. A failed initialization
    /// keeps the programs initialized before it; the run keeps its reached
    /// prefix. The retained runtimes belong to the session until
    /// `discard_global_program_runtimes_host` before terminal disposal.
    pub fn global_program_start_for_init(&mut self) -> Result<(), String> {
        self.game_init_admission()?;
        let mut budget = DispatchBudget::new(GAME_INIT_DISPATCH_BUDGET)
            .map_err(|error| format!("Init GameInitStart dispatch guard: {error:?}"))?;
        self.run_global_program_start(&mut budget, &mut GameInitProgramDiagnostic)
            .map(|_| ())
    }

    /// The `GlobalProgramGameInit` + `GlobalProgramRun("GameInitStart")`
    /// pair over the session's programs, recorded in
    /// [`MissionLoadSession::game_init_programs`]. It is the single owner
    /// of that pair: a second call refuses before touching any program,
    /// whether `Init` or a host diagnostic made the first.
    pub fn run_global_program_start<D>(
        &mut self,
        budget: &mut DispatchBudget,
        diagnostic: &mut D,
    ) -> Result<NamedGlobalProgramOutcome, String>
    where
        D: MissionProgramDiagnostic,
        SessionGameDiffPrograms: for<'a> GameGlobalProgramWorldRunner<SessionProgramEffects<'a>, D>,
    {
        if self.game_init_programs.initialized {
            return Err("GlobalProgramGameInit already ran for these programs".into());
        }
        if self.game_init_programs.entered {
            return Err(
                "GlobalProgramGameInit was interrupted for these programs; its partial initialization is not repeated"
                    .into(),
            );
        }
        self.game_init_programs.entered = true;
        self.initialize_owned_global_programs()
            .map_err(|error| format!("GlobalProgramGameInit (GAME 0x540520): {error:?}"))?;
        self.game_init_programs.initialized = true;
        let result = self
            .run_owned_global_program_in_world(
                b"GameInitStart",
                &mut SessionGameDiffPrograms,
                budget,
                diagnostic,
                GAME_INIT_PROGRAM_LOCALES,
            )
            .map_err(|error| {
                format!("GlobalProgramRun(\"GameInitStart\") (GAME 0x540580): {error:?}")
            });
        if result.is_err() || !self.script_menu.global_suspended() {
            self.game_init_programs.game_init_start = Some(result.clone());
        }
        self.game_init_programs.budget_remaining = Some(budget.remaining());
        result
    }

    pub(super) fn request_game_init_end(&mut self) -> Result<(), String> {
        if self.game_init_programs.end_requested {
            return Err("GameInitEnd was already requested".into());
        }
        self.game_init_programs.end_requested = true;
        if self.script_menu.global_suspended() {
            return Ok(());
        }
        self.run_game_init_end()
    }

    pub(super) fn run_game_init_end(&mut self) -> Result<(), String> {
        let mut budget = DispatchBudget::new(GAME_INIT_DISPATCH_BUDGET)
            .map_err(|error| format!("Init GameInitEnd dispatch guard: {error:?}"))?;
        let result = self
            .run_owned_global_program_in_world(
                b"GameInitEnd",
                &mut SessionGameDiffPrograms,
                &mut budget,
                &mut GameInitProgramDiagnostic,
                GAME_INIT_PROGRAM_LOCALES,
            )
            .map_err(|error| format!("GameInitEnd: {error:?}"));
        self.record_game_init_end(result, budget.remaining())
    }

    pub(super) fn record_game_init_end(
        &mut self,
        result: Result<NamedGlobalProgramOutcome, String>,
        remaining: usize,
    ) -> Result<(), String> {
        self.game_init_programs.budget_remaining = Some(remaining);
        self.sync_script_player_energy(None);
        let suspended = self.script_menu.global_suspended();
        if result.is_err() || !suspended {
            self.game_init_programs.game_init_end = Some(result.clone());
        }
        match result {
            Err(error) if self.permissive_original_data() => {
                self.gameplay_tick.mission_scripts.global_init_frontier = Some(error);
            }
            other => {
                other?;
            }
        }
        if !suspended {
            self.finish_game_init_programs();
        }
        self.update_mission_garage()
    }

    /// What `Init`'s global programs did before and after the actors were created.
    pub fn game_init_programs(&self) -> &GameInitPrograms {
        &self.game_init_programs
    }

    /// The GameDoneStart script boundary only. The caller captures carried
    /// actors and inventory first, while both the scene and programs are live.
    /// GameDoneEnd belongs after ClearDiffData and actor teardown, before
    /// GlobalProgramGameDone. Host disposal of an interrupted Init skips both.
    /// mafia-re 2a0d9f5 game/Main.cpp:258-267,270-305 and
    /// game/mission/game.cpp:1100-1103,1132-1142,1196,1258-1292,1390-1391.
    pub fn run_mission_done_start(&mut self) -> Result<(), String> {
        self.open_terminal_guard()?;
        if !self.game_initialized {
            return Ok(());
        }
        if self.game_inline.mission_end_flags().game_done {
            return self.game_done_start_error.clone().map_or(Ok(()), Err);
        }
        self.global_program_source_admission()?;
        self.scene()
            .map_err(|error| format!("GameDoneStart scene: {error:?}"))?
            .ok_or("GameDoneStart requires a live scene")?;
        // choose_failure_action has already consumed the dialog. Only its
        // closing marker survives until the host leaves the old scene.
        if matches!(
            self.script_menu.state,
            super::script_menu::MenuState::Closing
        ) && matches!(self.game_inline.mission_end(), 1 | 2)
            && !self.script_menu.global_suspended()
        {
            self.script_menu.state = super::script_menu::MenuState::Idle;
        }
        if self.script_menu.blocks_player_input() || self.script_menu.global_suspended() {
            return Err("GameDoneStart is blocked by a script menu".into());
        }
        let mut budget = DispatchBudget::new(GAME_INIT_DISPATCH_BUDGET)
            .map_err(|error| format!("GameDoneStart dispatch guard: {error:?}"))?;
        self.game_inline.begin_game_done();
        self.game_done_start_error = Some("GameDoneStart interrupted".into());
        self.run_owned_global_program_in_world(
            b"GameDoneStart",
            &mut SessionGameDiffPrograms,
            &mut budget,
            &mut GameInitProgramDiagnostic,
            GAME_INIT_PROGRAM_LOCALES,
        )
        .map_err(|error| format!("GameDoneStart: {error:?}"))
        .and_then(|_| {
            if self.script_menu.global_suspended() {
                Err("GameDoneStart suspended by a script menu".to_owned())
            } else {
                Ok(())
            }
        })
        .inspect_err(|error| self.game_done_start_error = Some(error.clone()))?;
        self.game_done_start_error = None;
        Ok(())
    }
}
