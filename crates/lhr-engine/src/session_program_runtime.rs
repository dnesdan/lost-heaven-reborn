//! Host execution over the session's existing program, actor, frame and game
//! owners. This connects already implemented operations; it does not assign
//! native scheduling order or count a new reconstructed original function.
#![forbid(unsafe_code)]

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
    game: &'a mut GameInlineState,
    lights: crate::mission_effects::SessionLightGraph,
    police: &'a mut crate::police_state::PoliceGameInitState,
    indicators: Option<&'a mut crate::indicators::IndicatorsState>,
    mission_counters: &'a mut crate::mission_actor_lists::MissionCounterState,
    next_ai_group_id: &'a mut u32,
}

impl SessionProgramEffects<'_> {
    fn hud(&mut self) -> Result<&mut crate::indicators::IndicatorsState, String> {
        self.indicators
            .as_deref_mut()
            .ok_or_else(|| "session mafiaIndicators unavailable".to_string())
    }
}

/// Snapshot one scene's light-relevant words for a program-effects owner.
/// Selection failures surface here; a missing scene yields an empty graph
/// whose active scene is unavailable at opcode time.
fn session_light_snapshot<E>(
    session: &MissionLoadSession,
    unavailable: impl FnOnce(String) -> E,
) -> Result<crate::mission_effects::SessionLightGraph, E> {
    let key = session
        .scene()
        .map_err(|error| unavailable(format!("{error:?}")))?;
    Ok(crate::mission_effects::snapshot_session_lights(
        &session.arena,
        key,
    ))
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

/// Empty pedestrian set for the timer wave-cancel: no pedestrian traffic
/// elements exist in the mission world yet (traffic Tick/spawn stay
/// deferred), so the native reverse loop would find nothing waving. The
/// default backend refuses loudly, pinning that assumption for the day
/// pedestrian elements land.
struct NoPedestrians;
impl crate::traffic_generator::TrafficElementBackend for NoPedestrians {}

/// Adapter forwarding `C_game::ScoreSet`/`ScoreSetOn` updates to the live HUD.
struct IndicatorsBonusSink<'a>(&'a mut crate::indicators::IndicatorsState);
impl crate::game_housekeeping::HudBonusBackend for IndicatorsBonusSink<'_> {
    fn bonus_set_count(&mut self, count: i32) {
        self.0.bonus_set_count(count);
    }
}

impl RuntimeBackend for SessionProgramEffects<'_> {
    fn game_act_state_changed(&mut self) -> Option<&mut bool> {
        Some(self.game.act_state_changed_mut())
    }
    fn random_source(&self) -> Option<crate::game_housekeeping::GameRandomSource> {
        Some(self.game.random_source())
    }
    fn game_clock(&self) -> Option<crate::game_housekeeping::GameClockSource> {
        Some(self.game.game_clock())
    }
    fn effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&ScalarParameter>,
    ) -> Result<(), String> {
        use RuntimeEffect::*;
        match effect {
            SetNightMission(value) => self.game.set_night_mission(value),
            DisableAnimPreload => self.game.set_anim_preload(false),
            UseLightCache => {
                let collected = crate::mission_effects::collect_session_lights(&self.lights)?;
                self.game.light_cache = Some(collected);
                self.game.set_light_cache_time(-1);
            }
            SetCityTrafficVisible(_) => {
                return Err("session city-traffic visibility owner unavailable".into());
            }
            TimerOn(hour, minute, second, interval) => {
                self.game.timer_on(hour, minute, second, interval);
                // C_traffic_generator::ZrusVsechnyMavajici over the live
                // pedestrians; the set is empty (see NoPedestrians), so
                // this only runs the native early-out shape.
                if let Err(error) =
                    crate::traffic_generator::zrus_vsechny_mavajici(&[], &mut NoPedestrians)
                {
                    return Err(format!("timer traffic wave-cancel: {error}"));
                }
            }
            PlayStream(handle) => {
                self.game.stream_play(handle, 1.0).map_err(str::to_string)?;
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
            DetectorWaitForUse { .. }
            | HumanSet8Slot { .. }
            | HumanHolster(_)
            | FrameSetPos { .. }
            | ModelPlayAnim { .. }
            | ModelStopAnim(_)
            | RacingMission6Init { .. }
            | SoundFade { .. }
            | EndOfMission { .. }
            | ChangeMission { .. }
            | LoadDifferences { .. }
            | HumanTalk { .. }
            | SetCompass(_)
            | DebugText { .. }
            | ConsoleAddText(_)
            | EntityMove { .. }
            | EntityPlayAnim { .. }
            | EntityLockState { .. }
            | EntityLookTo { .. }
            | EntityGroupAdd { .. }
            | EntityMoveToCar { .. }
            | HumanCanDie { .. }
            | HumanLookToActor { .. }
            | EmitParticle { .. }
            | HumanForceSetToCar { .. }
            | RecClear
            | RecAddActor { .. }
            | RecLoad { .. }
            | RecLoadFull { .. }
            | RecUnload
            | DialogBegin { .. }
            | DialogEnd
            | DialogCamSwitch { .. } => {}
            SetMissionNumber(n) => {
                self.mission_counters.set_mission_number(n);
            }
            EntityGroupNew { float_register, .. } => {
                *self.next_ai_group_id = self.next_ai_group_id.saturating_add(1).max(1);
                let group_id = *self.next_ai_group_id;
                if let Some(bank) = fields.floats.as_mut() {
                    if let Some(slot) = bank.get_mut(float_register) {
                        *slot = group_id as f32;
                    }
                }
            }
            GetMissionNumber(register) => {
                if let Some(bank) = fields.floats.as_mut() {
                    if let Some(slot) = bank.get_mut(register) {
                        *slot = self.mission_counters.get_mission_number() as f32;
                    }
                }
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
                if world.phase(actor) != Ok(ActorPhase::Ready) {
                    continue;
                }
                let Ok(detector) = world.detector(actor) else {
                    continue;
                };
                if detector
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
                        |world, program| context.call_process(program, world, delta, budget),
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
        use crate::frame_transform::FrameKey;
        use crate::mission_effects::{LightFrameId, LightTickBackend};
        struct ArenaLights<'a> {
            arena: &'a mut crate::model_loading::ModelArena,
        }
        impl LightTickBackend for ArenaLights<'_> {
            type Error = String;
            fn light_world_position(&mut self, id: LightFrameId) -> Result<[f32; 3], String> {
                let matrix = self
                    .arena
                    .world_matrix(FrameKey(id.0))
                    .map_err(|error| format!("{error:?}"))?;
                matrix
                    .try_transform_point([0.0; 3])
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
        Pc24PrecisionState::run_owner(
            self,
            |session| &mut session.precision,
            |session| {
                let scene = session
                    .scene()
                    .map_err(|error| format!("{error:?}"))?
                    .ok_or("light tick: scene unavailable")?;
                let camera = session
                    .arena
                    .scene_active_camera(scene)
                    .map_err(|error| format!("{error:?}"))?
                    .ok_or("light tick: no active camera")?;
                let fcp = session
                    .arena
                    .camera_clip_range(camera)
                    .map_err(|error| format!("{error:?}"))?
                    .ok_or("light tick: camera clip range unavailable")?[1];
                let matrix = session
                    .arena
                    .world_matrix(camera.frame())
                    .map_err(|error| format!("{error:?}"))?;
                let cam_pos = matrix
                    .try_transform_point([0.0; 3])
                    .map_err(|error| format!("{error:?}"))?;
                let lights = session
                    .game_inline
                    .light_cache
                    .as_ref()
                    .map(|cache| cache.lights.clone())
                    .unwrap_or_default();
                let mut backend = ArenaLights {
                    arena: &mut session.arena,
                };
                crate::mission_effects::tick_light_cache(
                    &mut session.game_inline.light_cache_time,
                    &lights,
                    dt_ms,
                    cam_pos,
                    fcp,
                    &mut backend,
                )
                .map_err(|error| format!("{error:?}"))
            },
        )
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
        let lights = session_light_snapshot(self, |detail| detail)?;
        let mut effects = SessionProgramEffects {
            game: &mut self.game_inline,
            lights,
            police: &mut self.police_init,
            indicators: self.indicators.as_mut(),
            mission_counters: &mut self.mission_counters,
            next_ai_group_id: &mut self.gameplay_tick.mission_scripts.next_ai_group_id,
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
        let lights = session_light_snapshot(self, |detail| detail)?;
        let mut effects = SessionProgramEffects {
            game: &mut self.game_inline,
            lights,
            police: &mut self.police_init,
            indicators: self.indicators.as_mut(),
            mission_counters: &mut self.mission_counters,
            next_ai_group_id: &mut self.gameplay_tick.mission_scripts.next_ai_group_id,
        };
        self.loader
            .as_mut()
            .ok_or("mission actors unavailable")?
            .content
            .actors
            .world
            .detector_game_done(&mut self.arena, actor, &mut effects)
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
                let lights = session_light_snapshot(session, |detail| {
                    SessionActorProgramError::SourceUnavailable(detail)
                })?;
                let scene = session.scene.as_mut().ok_or_else(|| {
                    SessionActorProgramError::SourceUnavailable("session Scene unavailable".into())
                })?;
                let mut effects = SessionProgramEffects {
                    game: &mut session.game_inline,
                    lights,
                    police: &mut session.police_init,
                    indicators: session.indicators.as_mut(),
                    mission_counters: &mut session.mission_counters,
                    next_ai_group_id: &mut session.gameplay_tick.mission_scripts.next_ai_group_id,
                };
                operation(
                    &mut session.loader.as_mut().unwrap().content.actors.world,
                    &mut MissionProgramWorldContext::new(
                        &mut session.arena,
                        scene,
                        &mut effects,
                        diagnostic,
                        locales,
                    )
                    .with_vehicle_sectors(&mut session.vehicle_sectors)
                    .with_freeride_traffic(
                        session.freeride_profile.as_ref(),
                        &session.freeride,
                        &mut session.load_save_progress.steal_cars,
                        &mut session.traffic_ratios,
                    ),
                )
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
                let lights = session_light_snapshot(session, |detail| {
                    GlobalProgramError::EntryCountUnavailable(
                        MissionGlobalProgramError::SourceUnavailable(detail),
                    )
                })?;
                session
                    .loader
                    .as_mut()
                    .unwrap()
                    .content
                    .global_program_game_init(&mut SessionProgramEffects {
                        game: &mut session.game_inline,
                        lights,
                        police: &mut session.police_init,
                        indicators: session.indicators.as_mut(),
                        mission_counters: &mut session.mission_counters,
                        next_ai_group_id: &mut session
                            .gameplay_tick
                            .mission_scripts
                            .next_ai_group_id,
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
        Pc24PrecisionState::run_owner(
            self,
            |session| &mut session.precision,
            |session| {
                let lights = session_light_snapshot(session, |detail| {
                    NamedGlobalProgramError::SourceUnavailable(detail)
                })?;
                let scene = session.scene.as_mut().ok_or_else(|| {
                    NamedGlobalProgramError::SourceUnavailable("session Scene unavailable".into())
                })?;
                let mut effects = SessionProgramEffects {
                    game: &mut session.game_inline,
                    lights,
                    police: &mut session.police_init,
                    indicators: session.indicators.as_mut(),
                    mission_counters: &mut session.mission_counters,
                    next_ai_group_id: &mut session.gameplay_tick.mission_scripts.next_ai_group_id,
                };
                session
                    .loader
                    .as_mut()
                    .unwrap()
                    .content
                    .global_program_run_in_world(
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
                        .with_freeride_traffic(
                            session.freeride_profile.as_ref(),
                            &session.freeride,
                            &mut session.load_save_progress.steal_cars,
                            &mut session.traffic_ratios,
                        ),
                    )
            },
        )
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
            |session| {
                let lights = session_light_snapshot(session, |detail| {
                    MissionGlobalProgramError::SourceUnavailable(detail)
                })?;
                let scene = session.scene.as_mut().ok_or_else(|| {
                    MissionGlobalProgramError::SourceUnavailable("session Scene unavailable".into())
                })?;
                let mut effects = SessionProgramEffects {
                    game: &mut session.game_inline,
                    lights,
                    police: &mut session.police_init,
                    indicators: session.indicators.as_mut(),
                    mission_counters: &mut session.mission_counters,
                    next_ai_group_id: &mut session.gameplay_tick.mission_scripts.next_ai_group_id,
                };
                session
                    .loader
                    .as_mut()
                    .unwrap()
                    .content
                    .process_program_in_world(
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
                        .with_freeride_traffic(
                            session.freeride_profile.as_ref(),
                            &session.freeride,
                            &mut session.load_save_progress.steal_cars,
                            &mut session.traffic_ratios,
                        ),
                    )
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
/// live `C_game::diff_programs` through the session effects when the
/// native call reads it. A matching diff program would need its
/// `CallSubroutine`, which has no program owner (its only writer
/// `LoadDiffData`, GAME 0x5ae480, is unported), so a match stops the run
/// instead of being reported as handled.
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
        _: &mut crate::mission_content_loading::MissionContentOwner,
        name: &[u8],
        _: &mut DispatchBudget,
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
            (true, index) => Err(format!(
                "C_game::GlobalProgramRun (GAME 0x5afd50) matched diff program {index:?}, whose CallSubroutine has no program owner"
            )),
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
            "MessageBeep({argument}) during Init's GameInitStart has no host owner"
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
    /// The `GlobalProgramRun("GameInitStart")` result, once reached.
    pub game_init_start: Option<Result<NamedGlobalProgramOutcome, String>>,
    /// Dispatches left in the host guard after that run.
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
        self.game_init_programs.game_init_start = Some(result.clone());
        self.game_init_programs.budget_remaining = Some(budget.remaining());
        result
    }

    /// What `Init`'s `GlobalProgramStart` did with the global programs.
    pub fn game_init_programs(&self) -> &GameInitPrograms {
        &self.game_init_programs
    }
}
