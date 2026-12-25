//! Live in-gameplay mission script execution (`C_game::Tick` `0x5a51c0`
//! entity & detector script pass + first-tick `GameInitStart` bootstrap) and
//! leak-free host teardown over [`MissionLoadSession`].
//!
//! Verified against pinned PC `Game.exe`
//! (`08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`, base
//! `0x400000`) and `mafia-re` (`c894500`):
//! - `C_mission::GlobalProgramGameInit` (`GAME 0x540520`, `Mission.cpp:485`)
//! - `C_mission::GlobalProgramRun` (`GAME 0x540580`, `Mission.cpp:500`)
//! - `C_mission::Close` (`GAME 0x5405e0`, `Mission.cpp:518`)
//! - `C_game::Tick` (`GAME 0x5a51c0`, `game.cpp:1965-2035`): game-clock
//!   advance, active actor script ticks, and `C_game::ChangeActState`
//!   (`GAME 0x5a5070`) synchronization.
//!
//! Execution reuses the session's live [`MissionProgramWorldContext`],
//! [`GameInlineState`], [`crate::police_state::PoliceGameInitState`],
//! [`crate::indicators::IndicatorsState`], and [`ModelArena`] owners so real
//! mission scripts (such as MISE01's `autosave`, `detector_music`, `Podzim
//! 1930` subtitle `7200`, and objective `1960001`) execute during live
//! gameplay while gracefully isolating any individual actor script that
//! reaches an unimplemented VM opcode onto [`MissionScriptTickState::frontiers`].
//!
//! Host ownership invariant: [`release_mission_script_tick_state`] retires all
//! retained actor and global program runtimes before terminal disposal so
//! `MissionLoadSession::discard_terminal` completes with zero leaks across all
//! 44 [`super::MissionOwnedCounts`] fields.

#![forbid(unsafe_code)]

use super::{
    DetectorScheduleFrontier, MissionDiscardPhase, MissionLoadPhase, MissionLoadSession,
    GAME_INIT_DISPATCH_BUDGET, GAME_INIT_PROGRAM_LOCALES,
};
use crate::actor_world::{
    ActorPhase, ActorProgramKind, ActorWorld, ACTSTATE_ACTIVE, ACTSTATE_NONE,
};
use crate::game_actor_lists::ActorStateBackend;
use crate::game_housekeeping::GameInlineState;
use crate::mission_content_loading::{MissionProgramDiagnostic, MissionProgramWorldContext};
use crate::model_loading::ModelArena;
use crate::native_precision::{self, Pc24PrecisionState};
use crate::original_program::{CProgram, RuntimeBackend, RuntimeEffect, RuntimeStage, RuntimeView};
use crate::program_parameters::ScalarParameter;
use crate::script_lookup::LookupError;
use crate::script_scheduler::{ActorReferenceId, DispatchBudget, FrameReferenceId};

/// Native Mafia frame-step clamp matching `C_game::Tick` (`1..=83` ms).
const SCRIPT_TICK_MIN_MS: u32 = 1;
const SCRIPT_TICK_MAX_MS: u32 = 83;

/// Maximum total VM instruction dispatches across all active actor scripts in
/// one gameplay frame.
pub const PER_TICK_SCRIPT_DISPATCH_BUDGET: usize = 65_536;

/// Per-actor VM instruction cap in a single gameplay frame so one runaway
/// script cannot starve healthy sibling scripts.
pub const PER_ACTOR_SCRIPT_DISPATCH_BUDGET: usize = 4_096;

/// One actor's embedded script that reached an unimplemented VM opcode or
/// execution frontier during live gameplay and was isolated so healthy sibling
/// scripts continue ticking.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptActorFrontier {
    pub actor: ActorReferenceId,
    pub kind: ActorProgramKind,
    pub stage: RuntimeStage,
    pub program_counter: u32,
    pub opcode: Option<u32>,
    pub reason: String,
}

impl ScriptActorFrontier {
    /// Project a detector frontier into the session's read-only
    /// [`DetectorScheduleFrontier`] diagnostic record.
    pub fn as_detector_frontier(&self) -> Option<DetectorScheduleFrontier> {
        if self.kind == ActorProgramKind::Detector {
            Some(DetectorScheduleFrontier {
                identity: self.actor.identity(),
                stage: self.stage,
                program_counter: self.program_counter,
                opcode: self.opcode,
            })
        } else {
            None
        }
    }
}

/// One detector parked on `DETECTOR_WAITFORUSE` (`C_detector::CreateUO`
/// `0x433b80`) awaiting player interaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DetectorWaitForUseEntry {
    pub actor: ActorReferenceId,
    pub action: i32,
    pub in_sector: bool,
}

/// Persistent host tracking for live in-gameplay mission script execution.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MissionScriptTickState {
    /// Whether the first-tick bootstrap pass has completed for this session.
    pub bootstrapped: bool,
    /// Number of live gameplay script ticks executed.
    pub tick_count: u64,
    /// Cumulative `MessageBeep` diagnostics observed during live script ticks.
    pub diagnostic_beeps: usize,
    /// Actors whose embedded entity or detector script encountered a compile
    /// or execution frontier and are paused for the rest of the mission.
    pub frontiers: Vec<ScriptActorFrontier>,
    /// Optional non-fatal frontier recorded if `GameInitStart` stopped on an
    /// unimplemented opcode during first-tick bootstrap.
    pub global_init_frontier: Option<String>,
    /// Whether this live gameplay host freshly compiled any program runtimes.
    pub initialized_runtimes_in_gameplay: bool,
    /// Active detectors parked on `DETECTOR_WAITFORUSE` waiting for player use.
    pub waiting_for_use: Vec<DetectorWaitForUseEntry>,
    /// Queued player-use triggers consumed by parked detectors on the next tick.
    pub pending_detector_uses: Vec<ActorReferenceId>,
    /// Recorded `HUMAN_SET8SLOT` big-weapon overrides `(actor_identity, enabled)`.
    pub human_8slot_overrides: Vec<(u32, bool)>,
}

impl MissionScriptTickState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns `true` if `(actor, kind)` is paused on the scheduling frontier.
    pub fn is_actor_paused(&self, actor: ActorReferenceId, kind: ActorProgramKind) -> bool {
        self.frontiers
            .iter()
            .any(|entry| entry.actor == actor && entry.kind == kind)
    }

    /// Returns `true` if `actor` is currently parked waiting for player use.
    pub fn is_waiting_for_use(&self, actor: ActorReferenceId) -> bool {
        self.waiting_for_use
            .iter()
            .any(|entry| entry.actor == actor)
    }

    /// Queue a player-use trigger (`C_detector::UseDetector` `0x433c60`) for
    /// `actor` so it wakes and advances past `DETECTOR_WAITFORUSE` on the next
    /// script tick.
    pub fn trigger_detector_use(&mut self, actor: ActorReferenceId) {
        if !self.pending_detector_uses.contains(&actor) {
            self.pending_detector_uses.push(actor);
        }
    }

    /// Record a frontier once per `(actor, kind)` pair. Returns `true` when
    /// newly recorded.
    fn record_frontier(&mut self, frontier: ScriptActorFrontier) -> bool {
        if self.is_actor_paused(frontier.actor, frontier.kind) {
            false
        } else {
            self.frontiers.push(frontier);
            true
        }
    }
}

/// Observable per-frame summary returned by [`tick_mission_scripts_in_gameplay`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MissionScriptTickReport {
    pub bootstrapped_this_tick: bool,
    pub global_init_ran: bool,
    pub entity_programs_initialized: usize,
    pub detector_programs_initialized: usize,
    pub entity_programs_ticked: usize,
    pub detector_programs_ticked: usize,
    pub newly_isolated_actors: usize,
    pub total_isolated_actors: usize,
    pub game_time_ms: i32,
    pub staged_objectives: usize,
    pub staged_subtitles: usize,
    pub staged_autosaves: usize,
    pub diagnostic_beeps: usize,
    pub budget_remaining: usize,
}

/// Live gameplay diagnostic boundary: counts `MessageBeep` callbacks from
/// `FINDACTOR` misses without crashing the live mission script pass.
#[derive(Default)]
struct LiveMissionScriptDiagnostic {
    beeps: usize,
}

impl MissionProgramDiagnostic for LiveMissionScriptDiagnostic {
    fn message_beep(
        &mut self,
        _: &mut ActorWorld,
        _: &mut ModelArena,
        _: RuntimeView<'_>,
        _: &mut Option<ActorReferenceId>,
        _: &mut FrameReferenceId,
        _: i32,
    ) -> Result<(), LookupError> {
        self.beeps = self.beeps.saturating_add(1);
        Ok(())
    }
}

/// Empty pedestrian set for the timer wave-cancel (`ZrusVsechnyMavajici`),
/// matching `session_program_runtime::NoPedestrians`.
struct NoPedestrians;
impl crate::traffic_generator::TrafficElementBackend for NoPedestrians {}

/// Adapter forwarding `C_game::ScoreSet`/`ScoreSetOn` updates to the live HUD.
struct IndicatorsBonusSink<'a>(&'a mut crate::indicators::IndicatorsState);
impl crate::game_housekeeping::HudBonusBackend for IndicatorsBonusSink<'_> {
    fn bonus_set_count(&mut self, count: i32) {
        self.0.bonus_set_count(count);
    }
}

/// Live [`RuntimeBackend`] over `MissionLoadSession`'s actual owners, matching
/// [`super::SessionProgramEffects`] exhaustively so every gameplay effect
/// reaches its authoritative session owner.
struct LiveScriptProgramEffects<'a> {
    game: &'a mut GameInlineState,
    lights: crate::mission_effects::SessionLightGraph,
    police: &'a mut crate::police_state::PoliceGameInitState,
    indicators: Option<&'a mut crate::indicators::IndicatorsState>,
    mission_number: i32,
    waiting_for_use: &'a mut Vec<DetectorWaitForUseEntry>,
    pending_detector_uses: &'a mut Vec<ActorReferenceId>,
    human_8slot_overrides: &'a mut Vec<(u32, bool)>,
    pending_frame_positions: &'a mut Vec<(FrameReferenceId, [f32; 3])>,
}

impl LiveScriptProgramEffects<'_> {
    fn hud(&mut self) -> Result<&mut crate::indicators::IndicatorsState, String> {
        self.indicators
            .as_deref_mut()
            .ok_or_else(|| "session mafiaIndicators unavailable".to_string())
    }
}

impl RuntimeBackend for LiveScriptProgramEffects<'_> {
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
        mut fields: RuntimeView<'_>,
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
            DetectorWaitForUse {
                actor,
                action,
                in_sector,
            } => {
                if let Some(pos) = self
                    .pending_detector_uses
                    .iter()
                    .position(|&pending| pending == actor)
                {
                    self.pending_detector_uses.swap_remove(pos);
                    self.waiting_for_use.retain(|entry| entry.actor != actor);
                    let next_pc = fields.program_counter().wrapping_add(1);
                    fields.set_program_counter(next_pc);
                } else {
                    self.waiting_for_use.retain(|entry| entry.actor != actor);
                    self.waiting_for_use.push(DetectorWaitForUseEntry {
                        actor,
                        action,
                        in_sector,
                    });
                }
            }
            HumanSet8Slot { human, enabled } => {
                if let Some(existing) = self
                    .human_8slot_overrides
                    .iter_mut()
                    .find(|(id, _)| *id == human)
                {
                    existing.1 = enabled;
                } else {
                    self.human_8slot_overrides.push((human, enabled));
                }
            }
            HumanHolster(_) | ModelPlayAnim { .. } | RacingMission6Init { .. } => {}
            GetMissionNumber(register) => {
                if let Some(bank) = fields.floats.as_mut() {
                    if let Some(slot) = bank.get_mut(register) {
                        *slot = self.mission_number as f32;
                    }
                }
            }
            FrameSetPos { frame, pos_bits } => {
                let sanitize = |bits: u32| -> f32 {
                    let v = f32::from_bits(bits);
                    if !v.is_finite() || v.abs() < 1e-12 {
                        0.0
                    } else {
                        v
                    }
                };
                self.pending_frame_positions.push((
                    frame,
                    [
                        sanitize(pos_bits[0]),
                        sanitize(pos_bits[1]),
                        sanitize(pos_bits[2]),
                    ],
                ));
            }
            // Exhaustive storage-only list matching `SessionProgramEffects`.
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

/// Read-only `C_actor::GetActState` adapter for `C_game::ChangeActState`.
struct WorldActStateBackend<'a> {
    world: &'a ActorWorld,
}

impl ActorStateBackend for WorldActStateBackend<'_> {
    fn act_state(&self, actor: ActorReferenceId) -> u32 {
        self.world
            .state(actor)
            .map(|state| state.act_state())
            .unwrap_or(ACTSTATE_NONE)
    }

    fn change_state(&mut self, _actor: ActorReferenceId) {}
}

/// Snapshot the active scene's lights for the script effects owner.
fn session_light_snapshot(
    session: &MissionLoadSession,
) -> Result<crate::mission_effects::SessionLightGraph, String> {
    let key = session
        .scene()
        .map_err(|error| format!("mission script tick scene: {error:?}"))?;
    Ok(crate::mission_effects::snapshot_session_lights(
        &session.arena,
        key,
    ))
}

/// Extract `(stage, program_counter, opcode)` from an embedded actor program.
fn inspect_program_frontier(
    program: Option<&CProgram>,
    default_stage: RuntimeStage,
) -> (RuntimeStage, u32, Option<u32>) {
    if let Some(program) = program {
        if let Some(runtime) = program.runtime() {
            let pc = runtime.fields.program_counter();
            let opcode = runtime
                .instructions
                .active()
                .get(pc as usize)
                .map(|instruction| instruction.opcode);
            return (runtime.stage, pc, opcode);
        }
    }
    (default_stage, 0, None)
}

/// Borrow an actor's embedded program for read-only inspection.
fn actor_embedded_program(
    world: &ActorWorld,
    actor: ActorReferenceId,
    kind: ActorProgramKind,
) -> Option<&CProgram> {
    match kind {
        ActorProgramKind::Entity => world.entity(actor).ok().and_then(|e| e.program()),
        ActorProgramKind::Detector => world.detector(actor).ok().and_then(|d| d.program()),
    }
}

/// Execute one live in-gameplay mission script tick over `session`.
///
/// - On the first gameplay tick (`!state.bootstrapped`), safely bootstraps
///   `MissionLoadSession`'s mission-global `GameInitStart` program (if not
///   already run by `C_game::Init`) and compiles any fresh entity/detector
///   embedded programs without re-initializing programs already compiled by
///   `ActorsGameInit`.
/// - Advances the session game clock (`game_inline.advance_tick_counters`) by
///   the clamped `dt_ms` (`1..=83` ms), matching `C_game::Tick` (`0x5a51c0`).
/// - Steps every healthy active entity and detector program under a bounded
///   per-tick and per-actor instruction budget.
/// - **Graceful frontier isolation**: if an individual entity or detector
///   script encounters an unimplemented VM opcode or execution frontier, it is
///   recorded in [`MissionScriptTickState::frontiers`] and paused while all
///   remaining healthy sibling scripts continue ticking.
///
/// Manages its own [`Pc24PrecisionState`] scope; invoke alongside
/// `city_tick::tick_city_actors` outside `tick_gameplay_core`.
pub fn tick_mission_scripts_in_gameplay(
    session: &mut MissionLoadSession,
    state: &mut MissionScriptTickState,
    dt_ms: u32,
) -> Result<MissionScriptTickReport, String> {
    session.open_terminal_guard()?;
    let clamped_ms = dt_ms.clamp(SCRIPT_TICK_MIN_MS, SCRIPT_TICK_MAX_MS);

    if session.phase != MissionLoadPhase::PrefixComplete
        || session.loader.is_none()
        || session.scene.is_none()
    {
        return Ok(MissionScriptTickReport::default());
    }

    let mut report = MissionScriptTickReport::default();
    let mut diagnostic = LiveMissionScriptDiagnostic::default();

    // First-tick global program bootstrap (`GlobalProgramGameInit` +
    // `GlobalProgramRun("GameInitStart")`). Runs outside any inner PC24 scope
    // because `run_global_program_start` enters `session.precision` itself.
    if !state.bootstrapped {
        report.bootstrapped_this_tick = true;
        if !session.game_init_programs.entered && !session.game_init_programs.initialized {
            let has_global_programs = session
                .loader
                .as_ref()
                .is_some_and(|loader| !loader.content.programs().is_empty());
            if let Ok(mut init_budget) = DispatchBudget::new(GAME_INIT_DISPATCH_BUDGET) {
                match session.run_global_program_start(&mut init_budget, &mut diagnostic) {
                    Ok(_) => {
                        report.global_init_ran = true;
                        if has_global_programs {
                            state.initialized_runtimes_in_gameplay = true;
                        }
                    }
                    Err(error) => {
                        state.global_init_frontier = Some(error);
                        if has_global_programs {
                            state.initialized_runtimes_in_gameplay = true;
                        }
                    }
                }
            }
        }
    }

    if native_precision::current_precision().is_some() {
        tick_actor_scripts_inner(session, state, &mut report, &mut diagnostic, clamped_ms)?;
    } else {
        Pc24PrecisionState::run_owner(
            session,
            |s| &mut s.precision,
            |s| tick_actor_scripts_inner(s, state, &mut report, &mut diagnostic, clamped_ms),
        )?;
    }

    Ok(report)
}

fn tick_actor_scripts_inner(
    session: &mut MissionLoadSession,
    state: &mut MissionScriptTickState,
    report: &mut MissionScriptTickReport,
    diagnostic: &mut LiveMissionScriptDiagnostic,
    dt_ms: u32,
) -> Result<(), String> {
    let lights = session_light_snapshot(session)?;

    // Step 1: On the first gameplay tick, compile any fresh entity/detector
    // embedded programs that have not already been initialized by
    // `ActorsGameInit`, isolating any compile frontier per actor.
    if !state.bootstrapped {
        let allow_fresh_detectors = !session.actors_game_init_entered;
        bootstrap_actor_programs(
            session,
            state,
            report,
            lights.clone(),
            allow_fresh_detectors,
        )?;
        state.bootstrapped = true;
    }

    // Step 2: Advance the live session game clock once per gameplay tick
    // (`C_game::Tick` `0x5a51c0`: `game_time += time; game_frames++; init_frames++;`).
    let game_time_ms = session.game_inline.advance_tick_counters(dt_ms);
    state.tick_count = state.tick_count.saturating_add(1);

    // Step 3: Execute one bounded pass over active entity scripts, then active
    // detector scripts, isolating any actor that reaches an unsupported opcode.
    let mut remaining_budget = PER_TICK_SCRIPT_DISPATCH_BUDGET;
    let scene_ref = session
        .scene
        .as_mut()
        .ok_or_else(|| "mission script tick: session Scene unavailable".to_string())?;
    let loader = session
        .loader
        .as_mut()
        .ok_or_else(|| "mission script tick: mission loader unavailable".to_string())?;
    let world = &mut loader.content.actors.world;

    // Wake any parked `DETECTOR_WAITFORUSE` detectors whose use trigger fired.
    for &triggered in &state.pending_detector_uses {
        if state.is_waiting_for_use(triggered) && world.detector(triggered).is_ok() {
            let _ = world.set_actor_act_state(
                triggered,
                ACTSTATE_ACTIVE,
                Some(session.game_inline.act_state_changed_mut()),
            );
        }
    }

    let mut waiting_for_use = std::mem::take(&mut state.waiting_for_use);
    let mut pending_detector_uses = std::mem::take(&mut state.pending_detector_uses);
    let mut human_8slot_overrides = std::mem::take(&mut state.human_8slot_overrides);
    let mut pending_frame_positions = Vec::new();
    let mission_number = session.mission_counters.get_mission_number();

    {
        let mut effects = LiveScriptProgramEffects {
            game: &mut session.game_inline,
            lights,
            police: &mut session.police_init,
            indicators: session.indicators.as_mut(),
            mission_number,
            waiting_for_use: &mut waiting_for_use,
            pending_detector_uses: &mut pending_detector_uses,
            human_8slot_overrides: &mut human_8slot_overrides,
            pending_frame_positions: &mut pending_frame_positions,
        };
        let mut context = MissionProgramWorldContext::new(
            &mut session.arena,
            scene_ref,
            &mut effects,
            diagnostic,
            GAME_INIT_PROGRAM_LOCALES,
        )
        .with_vehicle_sectors(&mut session.vehicle_sectors)
        .with_freeride_traffic(
            session.freeride_profile.as_ref(),
            &session.freeride,
            &mut session.load_save_progress.steal_cars,
            &mut session.traffic_ratios,
        );

        let actors: Vec<ActorReferenceId> = world.owned_actor_references().collect();
        step_actor_kind_pass(
            world,
            &mut context,
            &actors,
            ActorProgramKind::Entity,
            dt_ms as i32,
            &mut remaining_budget,
            state,
            report,
        );
        step_actor_kind_pass(
            world,
            &mut context,
            &actors,
            ActorProgramKind::Detector,
            dt_ms as i32,
            &mut remaining_budget,
            state,
            report,
        );
    }

    // Apply any `HUMAN_SET8SLOT` big-weapon flags onto live humans.
    for &(human_id, enabled) in &human_8slot_overrides {
        let target = world
            .owned_actor_references()
            .find(|actor| actor.identity() == human_id);
        if let Some(actor) = target {
            if let Ok(human) = world.human_mut(actor) {
                human.inventory_mut().set_can_have_big_weapon(enabled);
            }
        }
    }

    // Apply any `FRM_SETPOS` frame moves against the live arena.
    for (frame_ref, pos) in pending_frame_positions {
        let key = crate::frame_transform::FrameKey(frame_ref.identity());
        if session.arena.lookup_reference(key) == frame_ref && session.arena.frame(key).is_ok() {
            let _ = session.arena.set_frame_position(key, pos);
            let _ = session.arena.update_frame(key);
        }
    }

    state.waiting_for_use = waiting_for_use;
    state.pending_detector_uses = pending_detector_uses;
    state.human_8slot_overrides = human_8slot_overrides;

    // Step 4: Synchronize `C_game::ChangeActState` if any script toggled an
    // actor's `ACTSTATE_*` word during this tick.
    if session.game_inline.act_state_changed() {
        if !session.actor_lists.active_actors.is_empty()
            || !session.actor_lists.inactive_actors.is_empty()
        {
            if let Some(loader) = session.loader.as_ref() {
                let mut act_backend = WorldActStateBackend {
                    world: &loader.content.actors.world,
                };
                session.actor_lists.change_act_state(&mut act_backend);
            }
        }
        session.game_inline.set_act_state_changed(false);
    }

    // Step 5: Snapshot observable telemetry into the report.
    state.diagnostic_beeps = state.diagnostic_beeps.saturating_add(diagnostic.beeps);
    report.total_isolated_actors = state.frontiers.len();
    report.game_time_ms = game_time_ms;
    report.staged_objectives = session.game_inline.objectives().len();
    report.staged_subtitles = session.game_inline.subtitles().len();
    report.staged_autosaves = session.game_inline.autosave_log().saves.len();
    report.diagnostic_beeps = diagnostic.beeps;
    report.budget_remaining = remaining_budget;

    Ok(())
}

/// First-tick bootstrap of embedded entity and detector programs.
///
/// Programs already compiled into [`RuntimeStage::Ready`] (e.g., by
/// `ActorsGameInit`'s `C_detector::GameInit` / `C_entity::GameInit`) are kept
/// untouched; previously interrupted programs are recorded on the frontier;
/// fresh source programs are compiled individually so one compile failure
/// never aborts healthy siblings.
fn bootstrap_actor_programs(
    session: &mut MissionLoadSession,
    state: &mut MissionScriptTickState,
    report: &mut MissionScriptTickReport,
    lights: crate::mission_effects::SessionLightGraph,
    allow_fresh_detectors: bool,
) -> Result<(), String> {
    let loader = session
        .loader
        .as_mut()
        .ok_or_else(|| "mission script bootstrap: mission loader unavailable".to_string())?;
    let world = &mut loader.content.actors.world;
    let actors: Vec<ActorReferenceId> = world.owned_actor_references().collect();

    let mut scratch_waiting = Vec::new();
    let mut scratch_pending = Vec::new();
    let mut scratch_8slot = Vec::new();
    let mut scratch_frame_pos = Vec::new();
    let mission_number = session.mission_counters.get_mission_number();
    let mut effects = LiveScriptProgramEffects {
        game: &mut session.game_inline,
        lights,
        police: &mut session.police_init,
        indicators: session.indicators.as_mut(),
        mission_number,
        waiting_for_use: &mut scratch_waiting,
        pending_detector_uses: &mut scratch_pending,
        human_8slot_overrides: &mut scratch_8slot,
        pending_frame_positions: &mut scratch_frame_pos,
    };

    for kind in [ActorProgramKind::Entity, ActorProgramKind::Detector] {
        let allow_fresh = match kind {
            ActorProgramKind::Entity => true,
            ActorProgramKind::Detector => allow_fresh_detectors,
        };
        for &actor in &actors {
            if world.phase(actor) != Ok(ActorPhase::Ready) {
                continue;
            }
            let has_kind = match kind {
                ActorProgramKind::Entity => world.entity(actor).is_ok(),
                ActorProgramKind::Detector => world.detector(actor).is_ok(),
            };
            if !has_kind {
                continue;
            }

            let action = match actor_embedded_program(world, actor, kind) {
                None => BootstrapAction::Skip,
                Some(program) => match program.runtime() {
                    Some(runtime) if runtime.stage == RuntimeStage::Ready => BootstrapAction::Skip,
                    Some(_) => BootstrapAction::RecordExistingInterrupted,
                    None if allow_fresh && program.fresh_init_admitted() => {
                        BootstrapAction::CompileFresh
                    }
                    None => BootstrapAction::Skip,
                },
            };

            match action {
                BootstrapAction::Skip => {}
                BootstrapAction::RecordExistingInterrupted => {
                    let (stage, pc, opcode) = inspect_program_frontier(
                        actor_embedded_program(world, actor, kind),
                        RuntimeStage::CompileInterrupted,
                    );
                    if state.record_frontier(ScriptActorFrontier {
                        actor,
                        kind,
                        stage,
                        program_counter: pc,
                        opcode,
                        reason: "program runtime entered gameplay in non-Ready stage".into(),
                    }) {
                        report.newly_isolated_actors += 1;
                    }
                }
                BootstrapAction::CompileFresh => {
                    let lease_res = world.with_program_dispatch_lease(actor, kind, |_, program| {
                        program.init_fresh_runtime(&mut effects)
                    });
                    match lease_res {
                        Ok(Ok(_)) => {
                            state.initialized_runtimes_in_gameplay = true;
                            match kind {
                                ActorProgramKind::Entity => {
                                    report.entity_programs_initialized += 1;
                                }
                                ActorProgramKind::Detector => {
                                    report.detector_programs_initialized += 1;
                                }
                            }
                        }
                        Ok(Err(runtime_err)) => {
                            state.initialized_runtimes_in_gameplay = true;
                            let (stage, pc, opcode) = inspect_program_frontier(
                                actor_embedded_program(world, actor, kind),
                                RuntimeStage::CompileInterrupted,
                            );
                            if state.record_frontier(ScriptActorFrontier {
                                actor,
                                kind,
                                stage,
                                program_counter: pc,
                                opcode,
                                reason: format!("compile frontier: {runtime_err:?}"),
                            }) {
                                report.newly_isolated_actors += 1;
                            }
                        }
                        Err(world_err) => {
                            if state.record_frontier(ScriptActorFrontier {
                                actor,
                                kind,
                                stage: RuntimeStage::CompileInterrupted,
                                program_counter: 0,
                                opcode: None,
                                reason: format!("compile lease frontier: {world_err:?}"),
                            }) {
                                report.newly_isolated_actors += 1;
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(())
}

enum BootstrapAction {
    Skip,
    RecordExistingInterrupted,
    CompileFresh,
}

/// Step every healthy active actor of `kind` under a bounded per-tick and
/// per-actor instruction budget, isolating any single actor that hits an
/// unimplemented opcode or runtime error onto `state.frontiers`.
fn step_actor_kind_pass(
    world: &mut ActorWorld,
    context: &mut MissionProgramWorldContext<
        '_,
        LiveScriptProgramEffects<'_>,
        LiveMissionScriptDiagnostic,
    >,
    actors: &[ActorReferenceId],
    kind: ActorProgramKind,
    delta_ms: i32,
    remaining_budget: &mut usize,
    state: &mut MissionScriptTickState,
    report: &mut MissionScriptTickReport,
) {
    for &actor in actors {
        if *remaining_budget == 0 {
            break;
        }
        if state.is_actor_paused(actor, kind) {
            continue;
        }
        if world.phase(actor) != Ok(ActorPhase::Ready) {
            continue;
        }
        let is_active = world
            .state(actor)
            .is_ok_and(|base| base.act_state() == ACTSTATE_ACTIVE);
        if !is_active {
            continue;
        }
        let has_kind = match kind {
            ActorProgramKind::Entity => world.entity(actor).is_ok(),
            ActorProgramKind::Detector => world.detector(actor).is_ok(),
        };
        if !has_kind {
            continue;
        }

        // Only step programs currently in `RuntimeStage::Ready`. Uncompiled
        // programs are skipped; already-interrupted programs are isolated.
        let ready_to_step = match actor_embedded_program(world, actor, kind) {
            Some(program) => match program.runtime() {
                Some(runtime) if runtime.stage == RuntimeStage::Ready => true,
                Some(_) => {
                    let (stage, pc, opcode) =
                        inspect_program_frontier(Some(program), RuntimeStage::ProcessInterrupted);
                    if state.record_frontier(ScriptActorFrontier {
                        actor,
                        kind,
                        stage,
                        program_counter: pc,
                        opcode,
                        reason: "program runtime not in Ready stage".into(),
                    }) {
                        report.newly_isolated_actors += 1;
                    }
                    false
                }
                None => false,
            },
            None => false,
        };
        if !ready_to_step {
            continue;
        }

        let actor_cap = (*remaining_budget).min(PER_ACTOR_SCRIPT_DISPATCH_BUDGET);
        let Ok(mut actor_budget) = DispatchBudget::new(actor_cap) else {
            break;
        };

        let step_result = world.with_program_dispatch_lease(actor, kind, |world, program| {
            context.call_process(program, world, delta_ms, &mut actor_budget)
        });
        let spent = actor_cap.saturating_sub(actor_budget.remaining());
        *remaining_budget = remaining_budget.saturating_sub(spent);

        match step_result {
            Ok(Ok(())) => match kind {
                ActorProgramKind::Entity => {
                    report.entity_programs_ticked += 1;
                }
                ActorProgramKind::Detector => {
                    report.detector_programs_ticked += 1;
                }
            },
            Ok(Err(runtime_err)) => {
                let (stage, pc, opcode) = inspect_program_frontier(
                    actor_embedded_program(world, actor, kind),
                    RuntimeStage::ProcessInterrupted,
                );
                if state.record_frontier(ScriptActorFrontier {
                    actor,
                    kind,
                    stage,
                    program_counter: pc,
                    opcode,
                    reason: format!("{runtime_err:?}"),
                }) {
                    report.newly_isolated_actors += 1;
                }
            }
            Err(world_err) => {
                if state.record_frontier(ScriptActorFrontier {
                    actor,
                    kind,
                    stage: RuntimeStage::ProcessInterrupted,
                    program_counter: 0,
                    opcode: None,
                    reason: format!("dispatch lease error: {world_err:?}"),
                }) {
                    report.newly_isolated_actors += 1;
                }
            }
        }
    }
}

/// Cleanly release all host-side mission script tick tracking and retire any
/// retained actor/global program runtimes on `session` so
/// [`MissionLoadSession::discard_terminal`] completes with zero leaks across
/// all 44 [`super::MissionOwnedCounts`] fields.
///
/// Idempotent and safe whether invoked directly before `discard_terminal`,
/// inside `release_gameplay_tick_host`, or after
/// `discard_terminal_after_interrupted_init_host`.
pub fn release_mission_script_tick_state(
    session: &mut MissionLoadSession,
    state: &mut MissionScriptTickState,
) {
    if session.discard.phase == MissionDiscardPhase::NotStarted {
        let has_retained = session
            .loader
            .as_ref()
            .is_some_and(|loader| loader.content.has_retained_program_runtime());
        if has_retained {
            let _ = session.discard_actor_program_runtimes_host();
            let _ = session.discard_global_program_runtimes_host();
        }
    }
    *state = MissionScriptTickState::default();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_camera_projection::GameCameraProjection;
    use crate::game_housekeeping::StagedSubtitle;
    use crate::host_scene_adapters::InspectionScreen;
    use crate::indicators::{IndicatorsState, TimerClock};
    use crate::load_scene_callback::{LoadingScreenDevice, LoadingScreenFrame};
    use crate::mission_load_session::{GameplayInputState, MissionOwnedCounts};
    use crate::mission_open_order::{OpenAttempt, OpenResult};
    use crate::model_loading::{ModelArena, ModelError};
    use crate::scene_ownership::SceneKey;
    use crate::scene_projection::SceneRenderBackend;

    struct ScriptTestFixture(std::path::PathBuf);

    impl ScriptTestFixture {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "lhr-mission-script-tick-{tag}-{}-{}",
                std::process::id(),
                crate::frame_lookup::incarnation()
            ));
            std::fs::create_dir_all(path.join("Models")).unwrap();
            std::fs::create_dir_all(path.join("tables")).unwrap();
            let fixture = Self(path);
            fixture.write("tables/version.txt", b"en");
            let mut language = vec![0u8; 56 + 256 * 2];
            language[..4].copy_from_slice(b"Lang");
            language[4..6].copy_from_slice(b"en");
            fixture.write("tables/lang_en.def", &language);
            fixture
        }

        fn write(&self, rel: &str, bytes: &[u8]) {
            let full = self.0.join(rel);
            if let Some(parent) = full.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(full, bytes).unwrap();
        }

        fn write_mission(&self, mission: &str, world_4ds: &[u8], scene2_bin: &[u8]) {
            self.write(&format!("missions/{mission}/scene.4ds"), world_4ds);
            self.write(&format!("missions/{mission}/scene2.bin"), scene2_bin);
        }
    }

    impl Drop for ScriptTestFixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct DummyDevice;

    impl SceneRenderBackend for DummyDevice {
        fn render_scene(
            &mut self,
            _arena: &ModelArena,
            _scene: SceneKey,
        ) -> Result<u32, ModelError> {
            Ok(0)
        }
    }

    impl LoadingScreenDevice for DummyDevice {
        fn set_alpha_blend_state(&mut self) -> Result<(), String> {
            Ok(())
        }

        fn present_loading_screen(&mut self, _frame: LoadingScreenFrame<'_>) -> Result<(), String> {
            Ok(())
        }
    }

    fn frame_prefix(kind: u8, parent: u16, name: &[u8]) -> Vec<u8> {
        let mut bytes = vec![kind];
        bytes.extend(parent.to_le_bytes());
        for value in [0.0f32, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.push(0); // culling
        bytes.push(u8::try_from(name.len()).unwrap());
        bytes.extend(name);
        bytes.push(0); // properties
        bytes
    }

    fn dummy_frame(name: &[u8]) -> Vec<u8> {
        let mut bytes = frame_prefix(6, 0, name);
        bytes.extend([0u8; 24]);
        bytes
    }

    fn four_ds(frames: &[Vec<u8>]) -> Vec<u8> {
        let mut bytes = b"4DS\0".to_vec();
        bytes.extend(29u16.to_le_bytes());
        bytes.extend([0u8; 8]);
        bytes.extend(0u16.to_le_bytes()); // materials
        bytes.extend(u16::try_from(frames.len()).unwrap().to_le_bytes());
        for frame in frames {
            bytes.extend(frame);
        }
        bytes.push(0); // LoadAnimCount
        bytes
    }

    fn chunk(kind: u16, payload: &[u8]) -> Vec<u8> {
        [
            kind.to_le_bytes().as_slice(),
            &u32::try_from(payload.len() + 6).unwrap().to_le_bytes(),
            payload,
        ]
        .concat()
    }

    fn scene2(body: &[u8]) -> Vec<u8> {
        chunk(0x4c53, &[chunk(1, &[5, 0, 1, 0]), body.to_vec()].concat())
    }

    fn object_chunk(kind: u32, name: &[u8], fields: &[u8]) -> Vec<u8> {
        let mut zname = name.to_vec();
        zname.push(0);
        chunk(
            0x4010,
            &[
                chunk(0x4011, &kind.to_le_bytes()),
                chunk(0x10, &zname),
                fields.to_vec(),
            ]
            .concat(),
        )
    }

    fn program_record(name: &[u8], source: &[u8]) -> Vec<u8> {
        chunk(
            0xae51,
            &[
                vec![0u8],
                (name.len() as u32).to_le_bytes().to_vec(),
                name.to_vec(),
                (source.len() as u32).to_le_bytes().to_vec(),
                source.to_vec(),
            ]
            .concat(),
        )
    }

    fn actor_record(name: &[u8], kind: u32, data: &[u8]) -> Vec<u8> {
        let mut zname = name.to_vec();
        zname.push(0);
        chunk(
            0xae21,
            &[
                chunk(0xae23, &zname),
                chunk(0xae22, &kind.to_le_bytes()),
                chunk(0xae24, data),
            ]
            .concat(),
        )
    }

    fn entity_actor_chunks(frame_name: &[u8], program_name: &[u8], source: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend(chunk(0x4000, &object_chunk(9, frame_name, &[])));
        let prog = program_record(program_name, source);
        let data = [
            vec![6u8],
            1u32.to_le_bytes().to_vec(),
            0u32.to_le_bytes().to_vec(),
            vec![0u8; 64],
            vec![0u8],
            prog[6..].to_vec(),
        ]
        .concat();
        out.extend(chunk(0xae20, &actor_record(frame_name, 27, &data)));
        out
    }

    fn detector_actor_chunk(frame_name: &[u8], program_name: &[u8], source: &[u8]) -> Vec<u8> {
        let prog = program_record(program_name, source);
        let data = [vec![0u8], 9u32.to_le_bytes().to_vec(), prog[6..].to_vec()].concat();
        chunk(0xae20, &actor_record(frame_name, 5, &data))
    }

    fn open_test_mission(
        fixture: &ScriptTestFixture,
        mission: &str,
    ) -> (MissionLoadSession, SceneKey) {
        let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
        let mut session =
            MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
        session
            .install_indicators(IndicatorsState::constructed(TimerClock {
                hour: 9,
                minute: 0,
                second: 0,
            }))
            .unwrap();
        session.select_loading_menu_startup_language().unwrap();
        session.create_loading_indicator_assets().unwrap();
        let mut screen = InspectionScreen {
            size: [800, 600],
            viewport: [0, 0, 800, 600],
        };
        assert_eq!(
            session.open_source_in_order(
                &mut OpenAttempt::default(),
                mission,
                false,
                &[b"Models"],
                GameCameraProjection {
                    global_mode: 0,
                    screen_flag_46f4: false,
                },
                &mut screen,
                &mut DummyDevice,
            ),
            Ok(OpenResult::Opened)
        );
        let scene = session.scene().unwrap().unwrap();
        let cam = session
            .driver
            .create_camera_frame(&mut session.arena, &session.resources, scene, &mut screen)
            .unwrap();
        session
            .arena
            .scene_set_active_camera(scene, Some(cam))
            .unwrap();
        session.arena.release(cam.frame()).unwrap();
        (session, scene)
    }

    #[test]
    fn synthetic_mission_script_tick_stages_effects_isolates_frontier_and_disposes_cleanly() {
        let fixture = ScriptTestFixture::new("script-tick-isolation");
        let mut body = Vec::new();
        // Global `GameInitStart` runs once on first-tick bootstrap.
        body.extend(chunk(
            0xae50,
            &program_record(
                b"GameInitStart",
                b"commandblock 1\ngame_nightmission 1\ncommandblock 0",
            ),
        ));
        // Healthy entity program reads the advancing game clock across two ticks.
        body.extend(entity_actor_chunks(
            b"entity_a",
            b"entity_a_prog",
            b"commandblock 1\ndim_flt 2\ngetgametime 0\ncommandblock 0\ncommandblock 1\ngetgametime 1\ncommandblock 0",
        ));
        // Detector 1 (placed FIRST) reaches an unavailable dynamic-collision frontier
        // (`detector_waitforhit`) during live gameplay and MUST be isolated
        // without aborting healthy sibling detectors.
        body.extend(detector_actor_chunk(
            b"det_frontier",
            b"det_frontier_prog",
            b"detector_waitforhit",
        ));
        // Detector 2 (placed AFTER the failing detector) stages MISE01-style
        // autosave, music stream, subtitle 7200, objective 1960001, and reads
        // the advancing clock on ticks 1 and 2.
        body.extend(detector_actor_chunk(
            b"det_healthy",
            b"det_healthy_prog",
            b"commandblock 1\ndim_flt 3\nstream_create 0,\"music\\theme.ogg\"\nstream_play 0\nautosavegame 5001,1\nsubtitle_add 7200\nmission_objectives 1960001\ngetgametime 1\ncommandblock 0\ncommandblock 1\ngetgametime 2\ncommandblock 0",
        ));

        fixture.write_mission(
            "mise01",
            &four_ds(&[dummy_frame(b"det_frontier"), dummy_frame(b"det_healthy")]),
            &scene2(&body),
        );

        let (mut session, _scene) = open_test_mission(&fixture, "mise01");
        let mut script_state = MissionScriptTickState::new();

        // Tick 1: bootstraps GameInitStart + entity + 2 detectors, advances
        // clock to 16ms, isolates `det_frontier`, and executes healthy entity
        // and `det_healthy` cleanly in the same tick.
        let r1 = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
        assert!(r1.bootstrapped_this_tick);
        assert!(r1.global_init_ran);
        assert_eq!(r1.entity_programs_initialized, 1);
        assert_eq!(r1.detector_programs_initialized, 2);
        assert_eq!(r1.entity_programs_ticked, 1);
        assert_eq!(r1.detector_programs_ticked, 1);
        assert_eq!(r1.newly_isolated_actors, 1);
        assert_eq!(r1.total_isolated_actors, 1);
        assert_eq!(r1.game_time_ms, 16);
        assert_eq!(r1.staged_objectives, 1);
        assert_eq!(r1.staged_subtitles, 1);
        assert_eq!(r1.staged_autosaves, 1);

        assert!(session.game_state().night_mission());
        assert_eq!(session.game_state().objectives(), &[1_960_001]);
        assert_eq!(
            session.game_state().subtitles(),
            &[StagedSubtitle::Simple(7200)]
        );
        assert_eq!(session.game_state().autosave_log().saves.len(), 1);
        assert_eq!(session.game_state().stream_shows().shows.len(), 1);
        assert!(session.game_state().stream_shows().shows[0].playing);

        assert_eq!(script_state.frontiers.len(), 1);
        assert_eq!(script_state.frontiers[0].kind, ActorProgramKind::Detector);
        assert_eq!(
            script_state.frontiers[0].stage,
            RuntimeStage::ProcessInterrupted
        );
        assert!(script_state.frontiers[0].as_detector_frontier().is_some());

        // Tick 2: does not re-bootstrap, keeps `det_frontier` paused, advances
        // clock to 32ms, and steps both healthy scripts to their second block.
        let r2 = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
        assert!(!r2.bootstrapped_this_tick);
        assert!(!r2.global_init_ran);
        assert_eq!(r2.entity_programs_initialized, 0);
        assert_eq!(r2.detector_programs_initialized, 0);
        assert_eq!(r2.entity_programs_ticked, 1);
        assert_eq!(r2.detector_programs_ticked, 1);
        assert_eq!(r2.newly_isolated_actors, 0);
        assert_eq!(r2.total_isolated_actors, 1);
        assert_eq!(r2.game_time_ms, 32);

        // Verify both healthy scripts observed real 16ms -> 32ms game clock.
        let world = &session.loader().unwrap().content.actors.world;
        let entity_actor = world
            .owned_actor_references()
            .find(|&a| world.entity(a).is_ok())
            .unwrap();
        let entity_floats = world
            .entity(entity_actor)
            .unwrap()
            .program()
            .unwrap()
            .runtime()
            .unwrap()
            .fields
            .floats
            .as_deref()
            .unwrap();
        assert_eq!(entity_floats, &[16.0, 32.0]);

        let healthy_detector = world
            .owned_actor_references()
            .find(|&a| {
                world.detector(a).is_ok()
                    && !script_state.is_actor_paused(a, ActorProgramKind::Detector)
            })
            .unwrap();
        let det_floats = world
            .detector(healthy_detector)
            .unwrap()
            .program()
            .unwrap()
            .runtime()
            .unwrap()
            .fields
            .floats
            .as_deref()
            .unwrap();
        assert_eq!(det_floats, &[0.0, 16.0, 32.0]);

        // Release script tick state (retiring retained runtimes), then dispose
        // terminally and verify 0 leaks across all 44 `MissionOwnedCounts`.
        release_mission_script_tick_state(&mut session, &mut script_state);
        assert_eq!(script_state, MissionScriptTickState::default());
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn two_consecutive_mission_sessions_dispose_with_zero_leaks() {
        let fixture = ScriptTestFixture::new("repeatable-lifecycle");

        // Mission A (`mise01`): global init + entity + healthy detector + frontier detector.
        let mut body_a = Vec::new();
        body_a.extend(chunk(
            0xae50,
            &program_record(
                b"GameInitStart",
                b"commandblock 1\ngame_nightmission 1\ncommandblock 0",
            ),
        ));
        body_a.extend(entity_actor_chunks(
            b"entity_a",
            b"entity_a_prog",
            b"commandblock 1\ndim_flt 1\ngetgametime 0\ncommandblock 0",
        ));
        body_a.extend(detector_actor_chunk(
            b"det_a_frontier",
            b"det_a_frontier_prog",
            b"detector_waitforhit",
        ));
        body_a.extend(detector_actor_chunk(
            b"det_a_intro",
            b"det_a_intro_prog",
            b"commandblock 1\nautosavegame 5001,1\nsubtitle_add 7200\nmission_objectives 1960001\ncommandblock 0",
        ));
        fixture.write_mission(
            "mise01",
            &four_ds(&[dummy_frame(b"det_a_frontier"), dummy_frame(b"det_a_intro")]),
            &scene2(&body_a),
        );

        // Mission B (`mise02`): distinct objective & subtitle on the same Installation.
        let mut body_b = Vec::new();
        body_b.extend(chunk(
            0xae50,
            &program_record(
                b"GameInitStart",
                b"commandblock 1\nnoanimpreload\ncommandblock 0",
            ),
        ));
        body_b.extend(detector_actor_chunk(
            b"det_b_intro",
            b"det_b_intro_prog",
            b"commandblock 1\nsubtitle_add 7201\nmission_objectives 1960002\ncommandblock 0",
        ));
        fixture.write_mission(
            "mise02",
            &four_ds(&[dummy_frame(b"det_b_intro")]),
            &scene2(&body_b),
        );

        // --- Mission A lifecycle ---
        let (mut session_a, _scene_a) = open_test_mission(&fixture, "mise01");
        let mut last_report_a = MissionScriptTickReport::default();
        for _ in 0..2 {
            let tick = session_a
                .tick_gameplay(16, &GameplayInputState::default())
                .unwrap();
            last_report_a = tick.mission_scripts;
        }
        assert!(session_a.game_state().night_mission());
        assert_eq!(session_a.game_state().objectives(), &[1_960_001]);
        assert!(session_a
            .game_state()
            .subtitles()
            .contains(&StagedSubtitle::Simple(7200)));
        assert_eq!(session_a.game_state().get_game_time(), 32);
        assert_eq!(
            session_a.gameplay_tick_state().mission_scripts.tick_count,
            2
        );
        assert_eq!(last_report_a.total_isolated_actors, 1);

        session_a.release_gameplay_tick_host().unwrap();
        // Second release call on a fresh state is strictly idempotent.
        let mut empty_state = MissionScriptTickState::new();
        release_mission_script_tick_state(&mut session_a, &mut empty_state);
        session_a.discard_terminal().unwrap();
        assert_eq!(
            session_a.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
        // Terminal guard refuses further script ticks after disposal.
        assert!(tick_mission_scripts_in_gameplay(&mut session_a, &mut empty_state, 16).is_err());
        drop(session_a);

        // --- Mission B lifecycle immediately on the same Installation ---
        let (mut session_b, _scene_b) = open_test_mission(&fixture, "mise02");
        session_b.game_inline.set_anim_preload(true);
        let mut last_report_b = MissionScriptTickReport::default();
        for _ in 0..2 {
            let tick = session_b
                .tick_gameplay(16, &GameplayInputState::default())
                .unwrap();
            last_report_b = tick.mission_scripts;
        }
        assert!(!session_b.game_state().night_mission());
        assert!(!session_b.game_state().anim_preload());
        assert_eq!(session_b.game_state().objectives(), &[1_960_002]);
        assert!(session_b
            .game_state()
            .subtitles()
            .contains(&StagedSubtitle::Simple(7201)));
        assert!(!session_b.game_state().objectives().contains(&1_960_001));
        assert_eq!(session_b.game_state().get_game_time(), 32);
        assert_eq!(
            session_b.gameplay_tick_state().mission_scripts.tick_count,
            2
        );
        assert_eq!(last_report_b.total_isolated_actors, 0);

        session_b.release_gameplay_tick_host().unwrap();
        session_b.discard_terminal().unwrap();
        assert_eq!(
            session_b.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn live_script_tick_executes_supervisor_police_loop_and_freeride_score_with_zero_leaks() {
        let fixture = ScriptTestFixture::new("supervisor-police-loop");
        let mut body = Vec::new();
        body.extend(chunk(
            0xae50,
            &program_record(
                b"GameInitStart",
                b"commandblock 1\npolicemanager_on 980000,0\ncommandblock 0",
            ),
        ));
        body.extend(entity_actor_chunks(
            b"Paulie",
            b"paulie_prog",
            b"commandblock 1\nact_setstate -1,inactive\ncommandblock 0",
        ));
        body.extend(detector_actor_chunk(
            b"supervisor",
            b"supervisor_prog",
            b"commandblock 1\ndim_act 1\ndim_flt 5\nfindactor 0,\"Paulie\"\npolicemanager_add \"Paulie\"\npolicemanager_setspeed 72,108\nget_pm_crashtime 0,0\nget_pm_firetime 0,1\nget_pm_state 0,2,0\nget_pm_humanstate 0,3\nfreeride_scoreon 1\nfreeride_scoreset 250\nfreeride_scoreadd 150\nfreeride_scoreget 4\ncommandblock 0",
        ));
        fixture.write_mission(
            "mise01",
            &four_ds(&[dummy_frame(b"supervisor")]),
            &scene2(&body),
        );

        let (mut session, _scene) = open_test_mission(&fixture, "mise01");
        let mut script_state = MissionScriptTickState::new();
        let report = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
        assert_eq!(report.total_isolated_actors, 0);
        assert!(script_state.frontiers.is_empty());
        assert!(session.police_init().active());
        assert_eq!(session.police_init().record_count(), 1);
        assert_eq!(session.game_state().score().get_score(), 400);
        assert!(session.game_state().score().is_score_on());
        assert_eq!(session.indicators.as_ref().unwrap().bonus_count(), 400);

        let world = &session.loader().unwrap().content.actors.world;
        let det = world
            .owned_actor_references()
            .find(|&a| world.detector(a).is_ok())
            .unwrap();
        let floats = world
            .detector(det)
            .unwrap()
            .program()
            .unwrap()
            .runtime()
            .unwrap()
            .fields
            .floats
            .as_deref()
            .unwrap();
        assert_eq!(floats, &[0.0, 0.0, 0.0, 0.0, 400.0]);

        release_mission_script_tick_state(&mut session, &mut script_state);
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    #[ignore]
    fn real_mise01_120_ticks_has_zero_frontiers_and_zero_leaks() {
        use crate::game_init_order::{InitStep, PresentedFrame};
        use crate::game_loadsave_controls::profile_bindings_after_load_save_init;
        use crate::game_loadsave_lifecycle::ProfileFileIntake;
        use crate::host_message_pump::HostMessagePumpMode;
        use crate::mission_new_game_order::{
            NewMissionAttempt, NewMissionRequest, NewMissionResult,
        };
        use crate::scene_render::SceneSnapshotSequence;
        use crate::session_input::KeyboardMouseInput;

        struct RealOpenDevice;
        impl LoadingScreenDevice for RealOpenDevice {
            fn set_alpha_blend_state(&mut self) -> Result<(), String> {
                Ok(())
            }
            fn present_loading_screen(&mut self, _: LoadingScreenFrame<'_>) -> Result<(), String> {
                Ok(())
            }
        }
        impl SceneRenderBackend for RealOpenDevice {
            fn render_scene(
                &mut self,
                arena: &ModelArena,
                scene: SceneKey,
            ) -> Result<u32, ModelError> {
                match arena.scene_active_camera(scene)? {
                    None => Ok(0x8000_0005),
                    Some(_) => Err(ModelError::Asset("unexpected camera".into())),
                }
            }
        }

        let Some(root_os) = std::env::var_os("LHR_GAME_ROOT") else {
            return;
        };
        let root = std::path::PathBuf::from(root_os);
        if !root.exists() {
            return;
        }

        let installation = lhr_assets::Installation::open(&root).unwrap();
        let mut session =
            MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
        session
            .select_host_message_pump(HostMessagePumpMode::NoWindow)
            .unwrap();
        session
            .install_indicators(IndicatorsState::constructed(TimerClock {
                hour: 12,
                minute: 0,
                second: 0,
            }))
            .unwrap();
        session.run_startup_prefix().unwrap();
        session
            .adopt_load_save_profile(ProfileFileIntake::NoProfileFile)
            .unwrap();
        let bindings =
            profile_bindings_after_load_save_init(ProfileFileIntake::NoProfileFile).unwrap();
        let input = KeyboardMouseInput::from_profile(bindings).unwrap();
        session.adopt_keyboard_mouse_input(input).unwrap();

        let mut screen = InspectionScreen {
            size: [800, 600],
            viewport: [0, 0, 800, 600],
        };
        let mut open_device = RealOpenDevice;
        let mut seq = SceneSnapshotSequence::default();
        let dirs: &[&[u8]] = &[b"Models"];
        let proj = GameCameraProjection {
            global_mode: 0,
            screen_flag_46f4: false,
        };
        let mut attempt = NewMissionAttempt::default();
        let req = NewMissionRequest {
            mission: "MISE01",
            model_directories: dirs,
            projection: proj,
        };
        let res = session
            .start_new_game_mission_presented(
                &mut attempt,
                req,
                &mut screen,
                &mut open_device,
                [800, 600],
                &mut seq,
                |_: PresentedFrame<'_>| Ok(()),
            )
            .unwrap();
        assert_eq!(res, NewMissionResult::InitReturned);
        assert_eq!(attempt.init().last(), Some(InitStep::MarkInitialized));

        let mut script_state = MissionScriptTickState::new();
        for _ in 0..120 {
            tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
        }
        assert_eq!(script_state.global_init_frontier, None);
        assert!(
            script_state.frontiers.is_empty(),
            "unexpected MISE01 frontiers: {:?}",
            script_state.frontiers
        );
        assert!(session.police_init().active());
        assert_eq!(session.police_init().record_count(), 5);

        release_mission_script_tick_state(&mut session, &mut script_state);
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn detector_waitforuse_parks_wakes_on_trigger_and_cp1250_human_set8slot_succeed() {
        let fixture = ScriptTestFixture::new("waitforuse-cp1250-set8slot");
        let mut body = Vec::new();
        body.extend(entity_actor_chunks(
            b"TommyNpc",
            b"tommy_npc_prog",
            b"commandblock 1\ndim_act 1\nfindactor 0,\"TommyNpc\"\nhuman_set8slot 0,1\ncommandblock 0",
        ));
        body.extend(detector_actor_chunk(
            b"det_use",
            b"det_use_prog",
            b"commandblock 1\ndim_frm 1\ndim_flt 4\nfindframe 0,\"target_after_cp1250\"\ngetmissionnumber 1\nlet flt[2] = 5\nlet flt[3] = 6\nfrm_setpos 0,1\ndetector_waitforuse 4, 0\nlet flt[0] = 42\ncommandblock 0",
        ));
        fixture.write_mission(
            "mise01",
            &four_ds(&[
                dummy_frame(b"M\xecsto_1"),
                dummy_frame(b"det_use"),
                dummy_frame(b"target_after_cp1250"),
            ]),
            &scene2(&body),
        );

        let (mut session, _scene) = open_test_mission(&fixture, "mise01");
        let mut script_state = MissionScriptTickState::new();

        // Tick 1: CP1250 findframe succeeds, human_set8slot records override,
        // and detector_waitforuse parks cleanly with 0 frontiers.
        let r1 = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
        assert_eq!(r1.total_isolated_actors, 0);
        assert!(script_state.frontiers.is_empty());
        assert_eq!(script_state.waiting_for_use.len(), 1);
        assert_eq!(script_state.human_8slot_overrides.len(), 1);
        assert!(script_state.human_8slot_overrides[0].1);

        let det_actor = script_state.waiting_for_use[0].actor;
        assert_eq!(script_state.waiting_for_use[0].action, 4);
        assert!(script_state.waiting_for_use[0].in_sector);
        assert!(script_state.is_waiting_for_use(det_actor));
        {
            let world = &session.loader().unwrap().content.actors.world;
            assert_eq!(world.state(det_actor).unwrap().act_state(), 1);
            let floats = world
                .detector(det_actor)
                .unwrap()
                .program()
                .unwrap()
                .runtime()
                .unwrap()
                .fields
                .floats
                .as_deref()
                .unwrap();
            assert_eq!(floats, &[0.0, 0.0, 5.0, 6.0]);
        }

        // Tick 2 without trigger: stays parked cleanly with 0 frontiers.
        let r2 = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
        assert_eq!(r2.total_isolated_actors, 0);
        assert!(script_state.is_waiting_for_use(det_actor));

        // Trigger player use: Tick 3 wakes detector and advances past
        // `detector_waitforuse`; Tick 4 executes `let flt[0] = 42`.
        script_state.trigger_detector_use(det_actor);
        let r3 = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
        assert_eq!(r3.total_isolated_actors, 0);
        assert!(!script_state.is_waiting_for_use(det_actor));
        let r4 = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
        assert_eq!(r4.total_isolated_actors, 0);
        {
            let world = &session.loader().unwrap().content.actors.world;
            let floats = world
                .detector(det_actor)
                .unwrap()
                .program()
                .unwrap()
                .runtime()
                .unwrap()
                .fields
                .floats
                .as_deref()
                .unwrap();
            assert_eq!(floats, &[42.0, 0.0, 5.0, 6.0]);
        }

        release_mission_script_tick_state(&mut session, &mut script_state);
        assert_eq!(script_state, MissionScriptTickState::default());
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    #[ignore]
    fn real_freeride_120_ticks_has_zero_frontiers_and_zero_leaks() {
        use crate::game_init_order::{InitStep, PresentedFrame};
        use crate::game_loadsave_controls::profile_bindings_after_load_save_init;
        use crate::game_loadsave_lifecycle::ProfileFileIntake;
        use crate::host_message_pump::HostMessagePumpMode;
        use crate::mission_load_session::{
            FreerideAttempt, FreeridePresentation, FreerideRequest, FreerideResult,
            FreerideRunError, FreerideStep,
        };
        use crate::scene_render::SceneSnapshotSequence;
        use crate::session_input::KeyboardMouseInput;

        struct RealOpenDevice;
        impl LoadingScreenDevice for RealOpenDevice {
            fn set_alpha_blend_state(&mut self) -> Result<(), String> {
                Ok(())
            }
            fn present_loading_screen(&mut self, _: LoadingScreenFrame<'_>) -> Result<(), String> {
                Ok(())
            }
        }
        impl SceneRenderBackend for RealOpenDevice {
            fn render_scene(
                &mut self,
                arena: &ModelArena,
                scene: SceneKey,
            ) -> Result<u32, ModelError> {
                match arena.scene_active_camera(scene)? {
                    None => Ok(0x8000_0005),
                    Some(_) => Err(ModelError::Asset("unexpected camera".into())),
                }
            }
        }

        let Some(root_os) = std::env::var_os("LHR_GAME_ROOT") else {
            return;
        };
        let root = std::path::PathBuf::from(root_os);
        if !root.exists() {
            return;
        }

        let installation = lhr_assets::Installation::open(&root).unwrap();
        let mut session =
            MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
        session
            .select_host_message_pump(HostMessagePumpMode::NoWindow)
            .unwrap();
        session.read_car_database_for_startup().unwrap();
        session
            .adopt_freeride_selection_host(1, 0, 1, 1.0, 1.0, 1.0)
            .unwrap();
        session
            .install_indicators(IndicatorsState::constructed(TimerClock {
                hour: 12,
                minute: 0,
                second: 0,
            }))
            .unwrap();
        session.run_startup_prefix().unwrap();
        session
            .adopt_load_save_profile(ProfileFileIntake::NoProfileFile)
            .unwrap();
        let bindings =
            profile_bindings_after_load_save_init(ProfileFileIntake::NoProfileFile).unwrap();
        let input = KeyboardMouseInput::from_profile(bindings).unwrap();
        session.adopt_keyboard_mouse_input(input).unwrap();

        let mut screen = InspectionScreen {
            size: [800, 600],
            viewport: [0, 0, 800, 600],
        };
        let mut open_device = RealOpenDevice;
        let mut seq = SceneSnapshotSequence::default();
        let dirs: &[&[u8]] = &[b"Models"];
        let proj = GameCameraProjection {
            global_mode: 0,
            screen_flag_46f4: false,
        };
        let mut attempt = FreerideAttempt::default();
        let req = FreerideRequest {
            model_directories: dirs,
            projection: proj,
        };
        let mut present = |_frame: PresentedFrame<'_>| Ok(());
        let res = session.start_freeride_presented(
            &mut attempt,
            req,
            &mut screen,
            &mut open_device,
            FreeridePresentation {
                target: [800, 600],
                sequence: &mut seq,
                present: &mut present,
            },
        );
        assert_eq!(attempt.init().last(), Some(InitStep::MarkInitialized));
        match res {
            Ok(FreerideResult::Returned) => {}
            Err(FreerideRunError::Callback(failure))
                if failure.step == FreerideStep::GameLoopSingle => {}
            other => panic!("unexpected Freeride startup result: {other:?}"),
        }

        let mut script_state = MissionScriptTickState::new();
        for _ in 0..120 {
            tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
        }
        eprintln!(
            "FREERIDE 120 ticks: global_init_frontier={:?} frontiers={} waiting_for_use={} human_8slot={:?}",
            script_state.global_init_frontier,
            script_state.frontiers.len(),
            script_state.waiting_for_use.len(),
            script_state.human_8slot_overrides,
        );
        for f in &script_state.frontiers {
            eprintln!("  frontier: {f:?}");
        }
        assert_eq!(script_state.global_init_frontier, None);
        assert!(
            script_state.frontiers.is_empty(),
            "unexpected Freeride frontiers ({}): {:?}",
            script_state.frontiers.len(),
            script_state.frontiers
        );

        release_mission_script_tick_state(&mut session, &mut script_state);
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn detector_game_init_strict_rejects_and_permissive_isolates_empty_instruction_with_zero_leaks()
    {
        let empty_instr_source = b"commandblock 1\n   \ncommandblock 0";
        let healthy_source =
            b"commandblock 1\ndim_flt 1\ngetgametime 0\nsubtitle_add 7205\nmission_objectives 1960005\ncommandblock 0";

        // 1. Strict mode (`permissive_original_data == false`):
        //    `detector_game_init` with `EmptyInstruction` MUST still return `Err(...)`.
        {
            let fixture = ScriptTestFixture::new("detector-empty-instr-strict");
            let mut body = Vec::new();
            body.extend(detector_actor_chunk(
                b"det_broken",
                b"det_broken_prog",
                empty_instr_source,
            ));
            fixture.write_mission(
                "mise05",
                &four_ds(&[dummy_frame(b"det_broken")]),
                &scene2(&body),
            );

            let (mut session, scene) = open_test_mission(&fixture, "mise05");
            assert!(!session.permissive_original_data());
            let det_broken = {
                let world = &session.loader().unwrap().content.actors.world;
                assert!(!world.permissive_original_data());
                world
                    .owned_actor_references()
                    .find(|&a| world.detector(a).is_ok())
                    .unwrap()
            };

            let err = session
                .detector_game_init_in_session(scene, det_broken)
                .expect_err("strict mode must reject EmptyInstruction in C_detector::GameInit");
            assert!(
                err.contains("EmptyInstruction"),
                "expected EmptyInstruction compile error, got: {err}"
            );
            {
                let world = &session.loader().unwrap().content.actors.world;
                let runtime = world
                    .detector(det_broken)
                    .unwrap()
                    .program()
                    .unwrap()
                    .runtime()
                    .expect("failed compile leaves CompileInterrupted runtime");
                assert_eq!(runtime.stage, RuntimeStage::CompileInterrupted);
            }

            // `detector_game_done_in_session` must skip `done_fresh_runtime` and
            // call `discard_runtime_host()` cleanly with zero leaks.
            session.detector_game_done_in_session(det_broken).unwrap();
            {
                let world = &session.loader().unwrap().content.actors.world;
                assert!(world
                    .detector(det_broken)
                    .unwrap()
                    .program()
                    .unwrap()
                    .runtime()
                    .is_none());
                assert!(!world.program_disposal_pending());
            }
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }

        // 2. Permissive mode (`permissive_original_data == true`):
        //    `detector_game_init` tolerates `EmptyInstruction`, leaves the broken
        //    detector in `CompileInterrupted` (`not_saved == true`), live script
        //    ticking and `tick_owned_detector_programs` skip it while healthy
        //    sibling detectors run cleanly, and teardown disposes all resources
        //    with zero leaks (verified for both `detector_game_done_in_session`
        //    and `release_mission_script_tick_state` teardown paths).
        for use_explicit_done in [true, false] {
            let tag = if use_explicit_done {
                "detector-empty-instr-perm-done"
            } else {
                "detector-empty-instr-perm-release"
            };
            let fixture = ScriptTestFixture::new(tag);
            let mut body = Vec::new();
            body.extend(detector_actor_chunk(
                b"det_broken",
                b"det_broken_prog",
                empty_instr_source,
            ));
            body.extend(detector_actor_chunk(
                b"det_healthy",
                b"det_healthy_prog",
                healthy_source,
            ));
            fixture.write_mission(
                "mise05",
                &four_ds(&[dummy_frame(b"det_broken"), dummy_frame(b"det_healthy")]),
                &scene2(&body),
            );

            let (mut session, scene) = open_test_mission(&fixture, "mise05");
            session.set_permissive_original_data(true);
            assert!(session.permissive_original_data());

            let detectors: Vec<ActorReferenceId> = {
                let world = &session.loader().unwrap().content.actors.world;
                assert!(world.permissive_original_data());
                world
                    .owned_actor_references()
                    .filter(|&a| world.detector(a).is_ok())
                    .collect()
            };
            assert_eq!(detectors.len(), 2);
            let (det_broken, det_healthy) = (detectors[0], detectors[1]);

            session
                .detector_game_init_in_session(scene, det_broken)
                .expect("permissive C_detector::GameInit must tolerate EmptyInstruction");
            session
                .detector_game_init_in_session(scene, det_healthy)
                .expect("healthy sibling C_detector::GameInit must succeed");
            session.actors_game_init_entered = true;

            {
                let world = &session.loader().unwrap().content.actors.world;
                assert_eq!(
                    world.state(det_broken).unwrap().bytes_64_65[1],
                    1,
                    "CompileInterrupted detector has 0 active instructions so not_saved (+0x65) must be 1"
                );
                let broken_rt = world
                    .detector(det_broken)
                    .unwrap()
                    .program()
                    .unwrap()
                    .runtime()
                    .expect("permissive compile typo leaves CompileInterrupted runtime");
                assert_eq!(broken_rt.stage, RuntimeStage::CompileInterrupted);
                let healthy_rt = world
                    .detector(det_healthy)
                    .unwrap()
                    .program()
                    .unwrap()
                    .runtime()
                    .expect("healthy detector runtime must be Ready");
                assert_eq!(healthy_rt.stage, RuntimeStage::Ready);
            }

            // Read-only frontier diagnostic reports the `CompileInterrupted` detector.
            let frontier = session.detector_schedule_frontier();
            assert_eq!(frontier.len(), 1);
            assert_eq!(frontier[0].identity, det_broken.identity());
            assert_eq!(frontier[0].stage, RuntimeStage::CompileInterrupted);

            // Live mission script ticks isolate `det_broken` and run `det_healthy`.
            let mut script_state = MissionScriptTickState::new();
            let r1 = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
            assert_eq!(r1.detector_programs_ticked, 1);
            assert_eq!(r1.newly_isolated_actors, 1);
            assert_eq!(r1.total_isolated_actors, 1);
            assert!(script_state.is_actor_paused(det_broken, ActorProgramKind::Detector));
            assert!(!script_state.is_actor_paused(det_healthy, ActorProgramKind::Detector));
            assert_eq!(
                script_state.frontiers[0].stage,
                RuntimeStage::CompileInterrupted
            );
            assert_eq!(session.game_state().objectives(), &[1_960_005]);
            assert_eq!(
                session.game_state().subtitles(),
                &[StagedSubtitle::Simple(7205)]
            );

            // Second live tick continues skipping `det_broken` without errors.
            let r2 = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
            assert_eq!(r2.detector_programs_ticked, 1);
            assert_eq!(r2.newly_isolated_actors, 0);
            assert_eq!(r2.total_isolated_actors, 1);

            // Direct host detector pass (`tick_owned_detector_programs`) also skips
            // `CompileInterrupted` in permissive mode without error.
            let mut budget = DispatchBudget::new(1024).unwrap();
            let mut diag = LiveMissionScriptDiagnostic::default();
            let stepped = session
                .tick_owned_detector_programs(16, &mut budget, &mut diag, GAME_INIT_PROGRAM_LOCALES)
                .unwrap();
            assert_eq!(stepped, 1);

            if use_explicit_done {
                session.detector_game_done_in_session(det_broken).unwrap();
                session.detector_game_done_in_session(det_healthy).unwrap();
            }
            release_mission_script_tick_state(&mut session, &mut script_state);
            assert_eq!(script_state, MissionScriptTickState::default());
            {
                let world = &session.loader().unwrap().content.actors.world;
                assert!(!world.program_disposal_pending());
            }
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }
    }
}
