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
use crate::original_program::{
    CProgram, RuntimeBackend, RuntimeEffect, RuntimeStage, RuntimeView, ScriptLookTarget,
};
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

/// Maximum retained entries in persistent script telemetry/event collector
/// vectors so long gameplay sessions never grow unboundedly.
const MAX_SCRIPT_LOG_CAP: usize = 128;

/// Maximum queued cutscene/dialogue script commands retained on
/// [`MissionScriptTickState::pending_cutscene_commands`].
const MAX_PENDING_CUTSCENE_COMMANDS: usize = 64;

fn push_capped<T>(vec: &mut Vec<T>, item: T) {
    if vec.len() >= MAX_SCRIPT_LOG_CAP {
        vec.remove(0);
    }
    vec.push(item);
}

fn push_cutscene_command(
    queue: &mut std::collections::VecDeque<CutsceneScriptCommand>,
    cmd: CutsceneScriptCommand,
) {
    if queue.len() >= MAX_PENDING_CUTSCENE_COMMANDS {
        queue.pop_front();
    }
    queue.push_back(cmd);
}

/// Cutscene and dialogue camera commands emitted by live mission scripts for
/// the gameplay tick host to apply onto the session's cutscene/dialogue owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CutsceneScriptCommand {
    Clear,
    AddActor {
        actor: ActorReferenceId,
        name: String,
    },
    Load {
        name: String,
    },
    LoadFull {
        name: String,
    },
    Unload,
    DialogBegin {
        left_actor: Option<ActorReferenceId>,
        right_actor: Option<ActorReferenceId>,
        raw: [i32; 2],
    },
    DialogEnd,
    DialogCamSwitch {
        actor: Option<ActorReferenceId>,
        mode: i32,
    },
}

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

/// One sound volume fade recorded from `SOUNDFADE` (`36`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoundFadeRecord {
    pub frame: Option<FrameReferenceId>,
    pub duration_ms: i32,
    pub from_vol_bits: u32,
    pub to_vol_bits: u32,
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
    /// Latest `SETCITYTRAFFICVISIBLE` (`213`) latch.
    pub city_traffic_visible: bool,
    /// Recorded `SOUNDFADE` (`36`) requests.
    pub sound_fades: Vec<SoundFadeRecord>,
    /// Whether `ENDOFMISSION` (`37`) fired during live gameplay.
    pub mission_ended: bool,
    /// `(status, text_id)` recorded by `ENDOFMISSION` (`37`).
    pub mission_end_status: Option<(i32, i32)>,
    /// Pending mission transition requested by `CHANGE_MISSION` (`52`).
    pub pending_next_mission: Option<String>,
    /// Optional entry frame name requested by `CHANGE_MISSION` (`52`).
    pub pending_next_mission_entry: Option<String>,
    /// Difference file paths staged by `LOADDIFFERENCES` (`68`).
    pub requested_diff_paths: Vec<String>,
    /// Staged speech lines `(actor, speech_id)` emitted by `HUMAN_TALK` (`132`).
    pub staged_speech_ids: Vec<(Option<ActorReferenceId>, u32)>,
    /// Latest HUD compass target frame set by `SETCOMPASS` (`30`).
    pub compass_target: Option<FrameReferenceId>,
    /// Debug strings emitted by `DEBUG_TEXT` (`56`) and `[DEBUG_ME]` (`236`).
    pub debug_messages: Vec<String>,
    /// Console text IDs emitted by `CONSOLE_ADDTEXT` (`217`).
    pub console_text_ids: Vec<u32>,
    /// Model frames stopped via `MODEL_STOPANIM` (`125`).
    pub stopped_model_anims: Vec<FrameReferenceId>,
    /// Staged entity move targets `(actor, node_id, run)` from `ENEMY_MOVE` (`0x1000`).
    pub entity_moves: Vec<(ActorReferenceId, i32, bool)>,
    /// Staged entity animations `(actor, anim_name, simple)` from `ENEMY_PLAYANIM` (`0x1001`).
    pub entity_anims: Vec<(ActorReferenceId, String, bool)>,
    /// Staged entity AI lock states `(actor, state, substate, lock_mode)` from `ENEMY_LOCKSTATE` (`0x1026`).
    pub entity_lock_states: Vec<(ActorReferenceId, u32, u32, u8)>,
    /// Monotonic counter for `ENEMY_GROUP_NEW` (`0x102a`) AI group IDs.
    pub next_ai_group_id: u32,
    /// Allocated AI groups and memberships `(group_id, member_actor)` from `ENEMY_GROUP_NEW` (`0x102a`) and `ENEMY_GROUP_ADD` (`0x102b`).
    pub ai_groups: Vec<(u32, ActorReferenceId)>,
    /// Recorded look targets `(actor, target)` from `ENEMY_LOOKTO` (`0x1003`) and `HUMAN_LOOKTOACTOR` (`82`).
    pub entity_look_targets: Vec<(ActorReferenceId, Option<ScriptLookTarget>)>,
    /// Staged entity car-approach/seat intents `(actor, car, seat, run)` from `ENEMY_MOVE_TO_CAR` (`0x100b`).
    pub entity_car_moves: Vec<(ActorReferenceId, Option<ActorReferenceId>, i32, bool)>,
    /// Latched mortality flags `(actor, can_die)` from `HUMAN_CANDIE` (`352`).
    pub human_can_die: Vec<(Option<ActorReferenceId>, bool)>,
    /// Recorded particle emission requests `(particle_id, target_frame, count)` from `EMITPARTICLE` (`113`).
    pub emitted_particles: Vec<(i32, Option<FrameReferenceId>, i32)>,
    /// Recorded forced car seatings `(human, car, seat)` from `HUMAN_FORCE_SETTOCAR` (`106`).
    pub forced_car_seats: Vec<(ActorReferenceId, Option<ActorReferenceId>, i32)>,
    /// Queued cutscene and dialogue script commands awaiting consumption by the host.
    pub pending_cutscene_commands: std::collections::VecDeque<CutsceneScriptCommand>,
    /// Host-maintained flag polled by `RECWAITFOREND` (`46`) while a cutscene is playing.
    pub cutscene_playing_flag: bool,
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

/// Scratch bundle borrowing live script effect outputs from
/// [`MissionScriptTickState`] during one actor-script pass.
#[derive(Default)]
struct ScriptEffectCollectors {
    waiting_for_use: Vec<DetectorWaitForUseEntry>,
    pending_detector_uses: Vec<ActorReferenceId>,
    human_8slot_overrides: Vec<(u32, bool)>,
    pending_human_8slot_overrides: Vec<(u32, bool)>,
    pending_frame_positions: Vec<(FrameReferenceId, [f32; 3])>,
    city_traffic_visible: bool,
    sound_fades: Vec<SoundFadeRecord>,
    mission_ended: bool,
    mission_end_status: Option<(i32, i32)>,
    pending_next_mission: Option<String>,
    pending_next_mission_entry: Option<String>,
    requested_diff_paths: Vec<String>,
    staged_speech_ids: Vec<(Option<ActorReferenceId>, u32)>,
    compass_target: Option<FrameReferenceId>,
    debug_messages: Vec<String>,
    console_text_ids: Vec<u32>,
    stopped_model_anims: Vec<FrameReferenceId>,
    entity_moves: Vec<(ActorReferenceId, i32, bool)>,
    entity_anims: Vec<(ActorReferenceId, String, bool)>,
    entity_lock_states: Vec<(ActorReferenceId, u32, u32, u8)>,
    pending_entity_locks: Vec<(ActorReferenceId, u32, u32, bool)>,
    next_ai_group_id: u32,
    ai_groups: Vec<(u32, ActorReferenceId)>,
    entity_look_targets: Vec<(ActorReferenceId, Option<ScriptLookTarget>)>,
    pending_look_orientations: Vec<(ActorReferenceId, ScriptLookTarget)>,
    entity_car_moves: Vec<(ActorReferenceId, Option<ActorReferenceId>, i32, bool)>,
    human_can_die: Vec<(Option<ActorReferenceId>, bool)>,
    emitted_particles: Vec<(i32, Option<FrameReferenceId>, i32)>,
    forced_car_seats: Vec<(ActorReferenceId, Option<ActorReferenceId>, i32)>,
    pending_cutscene_commands: std::collections::VecDeque<CutsceneScriptCommand>,
    cutscene_playing_flag: bool,
}

impl ScriptEffectCollectors {
    fn take_from(state: &mut MissionScriptTickState) -> Self {
        Self {
            waiting_for_use: std::mem::take(&mut state.waiting_for_use),
            pending_detector_uses: std::mem::take(&mut state.pending_detector_uses),
            human_8slot_overrides: std::mem::take(&mut state.human_8slot_overrides),
            pending_human_8slot_overrides: Vec::new(),
            pending_frame_positions: Vec::new(),
            city_traffic_visible: state.city_traffic_visible,
            sound_fades: std::mem::take(&mut state.sound_fades),
            mission_ended: state.mission_ended,
            mission_end_status: state.mission_end_status,
            pending_next_mission: state.pending_next_mission.take(),
            pending_next_mission_entry: state.pending_next_mission_entry.take(),
            requested_diff_paths: std::mem::take(&mut state.requested_diff_paths),
            staged_speech_ids: std::mem::take(&mut state.staged_speech_ids),
            compass_target: state.compass_target,
            debug_messages: std::mem::take(&mut state.debug_messages),
            console_text_ids: std::mem::take(&mut state.console_text_ids),
            stopped_model_anims: std::mem::take(&mut state.stopped_model_anims),
            entity_moves: std::mem::take(&mut state.entity_moves),
            entity_anims: std::mem::take(&mut state.entity_anims),
            entity_lock_states: std::mem::take(&mut state.entity_lock_states),
            pending_entity_locks: Vec::new(),
            next_ai_group_id: state.next_ai_group_id,
            ai_groups: std::mem::take(&mut state.ai_groups),
            entity_look_targets: std::mem::take(&mut state.entity_look_targets),
            pending_look_orientations: Vec::new(),
            entity_car_moves: std::mem::take(&mut state.entity_car_moves),
            human_can_die: std::mem::take(&mut state.human_can_die),
            emitted_particles: std::mem::take(&mut state.emitted_particles),
            forced_car_seats: std::mem::take(&mut state.forced_car_seats),
            pending_cutscene_commands: std::mem::take(&mut state.pending_cutscene_commands),
            cutscene_playing_flag: state.cutscene_playing_flag,
        }
    }

    fn restore_into(self, state: &mut MissionScriptTickState) {
        state.waiting_for_use = self.waiting_for_use;
        state.pending_detector_uses = self.pending_detector_uses;
        state.human_8slot_overrides = self.human_8slot_overrides;
        state.city_traffic_visible = self.city_traffic_visible;
        state.sound_fades = self.sound_fades;
        state.mission_ended = self.mission_ended;
        state.mission_end_status = self.mission_end_status;
        state.pending_next_mission = self.pending_next_mission;
        state.pending_next_mission_entry = self.pending_next_mission_entry;
        state.requested_diff_paths = self.requested_diff_paths;
        state.staged_speech_ids = self.staged_speech_ids;
        state.compass_target = self.compass_target;
        state.debug_messages = self.debug_messages;
        state.console_text_ids = self.console_text_ids;
        state.stopped_model_anims = self.stopped_model_anims;
        state.entity_moves = self.entity_moves;
        state.entity_anims = self.entity_anims;
        state.entity_lock_states = self.entity_lock_states;
        state.next_ai_group_id = self.next_ai_group_id;
        state.ai_groups = self.ai_groups;
        state.entity_look_targets = self.entity_look_targets;
        state.entity_car_moves = self.entity_car_moves;
        state.human_can_die = self.human_can_die;
        state.emitted_particles = self.emitted_particles;
        state.forced_car_seats = self.forced_car_seats;
        state.pending_cutscene_commands = self.pending_cutscene_commands;
        state.cutscene_playing_flag = self.cutscene_playing_flag;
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
    mission_counters: &'a mut crate::mission_actor_lists::MissionCounterState,
    collectors: &'a mut ScriptEffectCollectors,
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

    fn supports_cutscene_and_dialog_effects(&self) -> bool {
        true
    }

    fn cutscene_is_playing(&self) -> bool {
        self.collectors.cutscene_playing_flag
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
            SetCityTrafficVisible(visible) => {
                self.collectors.city_traffic_visible = visible;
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
                    .collectors
                    .pending_detector_uses
                    .iter()
                    .position(|&pending| pending == actor)
                {
                    self.collectors.pending_detector_uses.swap_remove(pos);
                    self.collectors
                        .waiting_for_use
                        .retain(|entry| entry.actor != actor);
                    let next_pc = fields.program_counter().wrapping_add(1);
                    fields.set_program_counter(next_pc);
                } else {
                    self.collectors
                        .waiting_for_use
                        .retain(|entry| entry.actor != actor);
                    self.collectors
                        .waiting_for_use
                        .push(DetectorWaitForUseEntry {
                            actor,
                            action,
                            in_sector,
                        });
                }
            }
            HumanSet8Slot { human, enabled } => {
                if let Some(existing) = self
                    .collectors
                    .human_8slot_overrides
                    .iter_mut()
                    .find(|(id, _)| *id == human)
                {
                    existing.1 = enabled;
                } else {
                    push_capped(&mut self.collectors.human_8slot_overrides, (human, enabled));
                }
                if let Some(existing) = self
                    .collectors
                    .pending_human_8slot_overrides
                    .iter_mut()
                    .find(|(id, _)| *id == human)
                {
                    existing.1 = enabled;
                } else {
                    self.collectors
                        .pending_human_8slot_overrides
                        .push((human, enabled));
                }
            }
            HumanHolster(_) | ModelPlayAnim { .. } | RacingMission6Init { .. } => {}
            GetMissionNumber(register) => {
                if let Some(bank) = fields.floats.as_mut() {
                    if let Some(slot) = bank.get_mut(register) {
                        *slot = self.mission_counters.get_mission_number() as f32;
                    }
                }
            }
            SetMissionNumber(number) => {
                self.mission_counters.set_mission_number(number);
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
                self.collectors.pending_frame_positions.push((
                    frame,
                    [
                        sanitize(pos_bits[0]),
                        sanitize(pos_bits[1]),
                        sanitize(pos_bits[2]),
                    ],
                ));
            }
            SoundFade {
                frame,
                duration_ms,
                from_bits,
                to_bits,
            } => {
                push_capped(
                    &mut self.collectors.sound_fades,
                    SoundFadeRecord {
                        frame,
                        duration_ms,
                        from_vol_bits: from_bits,
                        to_vol_bits: to_bits,
                    },
                );
            }
            EndOfMission {
                status, text_id, ..
            } => {
                self.collectors.mission_ended = true;
                self.collectors.mission_end_status = Some((status, text_id));
                if status != 0 {
                    self.game.set_mission_end(1);
                    self.game.set_mission_passed(true);
                } else {
                    self.game.set_mission_end(2);
                }
            }
            ChangeMission {
                names,
                mission_len,
                entry_len,
                ..
            } => {
                let m_len = (mission_len as usize).min(names.len());
                self.collectors.pending_next_mission =
                    Some(String::from_utf8_lossy(&names[..m_len]).into_owned());
                let e_end = (m_len + entry_len as usize).min(names.len());
                self.collectors.pending_next_mission_entry = if e_end > m_len {
                    Some(String::from_utf8_lossy(&names[m_len..e_end]).into_owned())
                } else {
                    None
                };
                self.game.set_mission_passed(true);
                self.mission_counters.keep_mission_number();
            }
            LoadDifferences { path, path_len } => {
                let len = (path_len as usize).min(path.len());
                let diff = String::from_utf8_lossy(&path[..len]).into_owned();
                if !self.collectors.requested_diff_paths.contains(&diff) {
                    push_capped(&mut self.collectors.requested_diff_paths, diff);
                }
            }
            HumanTalk {
                actor, speech_id, ..
            } => {
                push_capped(&mut self.collectors.staged_speech_ids, (actor, speech_id));
            }
            SetCompass(target) => {
                self.collectors.compass_target = target;
                if let Some(hud) = self.indicators.as_deref_mut() {
                    if target.is_some() {
                        hud.set_compass_destination(true);
                        hud.add_flags(crate::indicators::INDF_COMPASS);
                    } else {
                        hud.set_compass_destination(false);
                        hud.remove_flags(crate::indicators::INDF_COMPASS);
                    }
                }
            }
            DebugText { text, len, .. } => {
                let n = (len as usize).min(text.len());
                push_capped(
                    &mut self.collectors.debug_messages,
                    String::from_utf8_lossy(&text[..n]).into_owned(),
                );
            }
            ConsoleAddText(id) => {
                push_capped(&mut self.collectors.console_text_ids, id);
            }
            ModelStopAnim(frame) => {
                push_capped(&mut self.collectors.stopped_model_anims, frame);
            }
            EntityMove {
                actor,
                node_id,
                run,
            } => {
                if let Some(existing) = self
                    .collectors
                    .entity_moves
                    .iter_mut()
                    .find(|(a, _, _)| *a == actor)
                {
                    existing.1 = node_id;
                    existing.2 = run;
                } else {
                    push_capped(&mut self.collectors.entity_moves, (actor, node_id, run));
                }
            }
            EntityPlayAnim {
                actor,
                name,
                name_len,
                simple,
            } => {
                let n = (name_len as usize).min(name.len());
                let anim = String::from_utf8_lossy(&name[..n]).into_owned();
                push_capped(&mut self.collectors.entity_anims, (actor, anim, simple));
            }
            EntityLockState {
                actor,
                state,
                substate,
                lock_mode,
                ..
            } => {
                push_capped(
                    &mut self.collectors.entity_lock_states,
                    (actor, state, substate, lock_mode),
                );
                self.collectors
                    .pending_entity_locks
                    .push((actor, state, substate, lock_mode == 2));
            }
            EntityGroupNew {
                actor,
                float_register,
            } => {
                self.collectors.next_ai_group_id =
                    self.collectors.next_ai_group_id.saturating_add(1).max(1);
                let group_id = self.collectors.next_ai_group_id;
                push_capped(&mut self.collectors.ai_groups, (group_id, actor));
                if let Some(bank) = fields.floats.as_mut() {
                    if let Some(slot) = bank.get_mut(float_register) {
                        *slot = group_id as f32;
                    }
                }
            }
            EntityLookTo { actor, target } => {
                if let Some(existing) = self
                    .collectors
                    .entity_look_targets
                    .iter_mut()
                    .find(|(a, _)| *a == actor)
                {
                    existing.1 = target;
                } else {
                    push_capped(&mut self.collectors.entity_look_targets, (actor, target));
                }
                if let Some(look_target) = target {
                    self.collectors
                        .pending_look_orientations
                        .push((actor, look_target));
                }
            }
            EntityGroupAdd {
                group_id, member, ..
            } => {
                if let Some(member_actor) = member {
                    if !self
                        .collectors
                        .ai_groups
                        .contains(&(group_id, member_actor))
                    {
                        push_capped(&mut self.collectors.ai_groups, (group_id, member_actor));
                    }
                }
            }
            EntityMoveToCar {
                actor,
                car,
                seat,
                run,
            } => {
                if let Some(existing) = self
                    .collectors
                    .entity_car_moves
                    .iter_mut()
                    .find(|(a, _, _, _)| *a == actor)
                {
                    existing.1 = car;
                    existing.2 = seat;
                    existing.3 = run;
                } else {
                    push_capped(
                        &mut self.collectors.entity_car_moves,
                        (actor, car, seat, run),
                    );
                }
            }
            HumanCanDie { actor, can_die } => {
                if let Some(existing) = self
                    .collectors
                    .human_can_die
                    .iter_mut()
                    .find(|(a, _)| *a == actor)
                {
                    existing.1 = can_die;
                } else {
                    push_capped(&mut self.collectors.human_can_die, (actor, can_die));
                }
            }
            HumanLookToActor { actor, target } => {
                let look_target = target.map(ScriptLookTarget::Actor);
                if let Some(existing) = self
                    .collectors
                    .entity_look_targets
                    .iter_mut()
                    .find(|(a, _)| *a == actor)
                {
                    existing.1 = look_target;
                } else {
                    push_capped(
                        &mut self.collectors.entity_look_targets,
                        (actor, look_target),
                    );
                }
                if let Some(t) = look_target {
                    self.collectors.pending_look_orientations.push((actor, t));
                }
            }
            EmitParticle {
                particle_id,
                target_frame,
                count,
            } => {
                push_capped(
                    &mut self.collectors.emitted_particles,
                    (particle_id, target_frame, count),
                );
            }
            HumanForceSetToCar { human, car, seat } => {
                if let Some(human_actor) = human {
                    if let Some(existing) = self
                        .collectors
                        .forced_car_seats
                        .iter_mut()
                        .find(|(h, _, _)| *h == human_actor)
                    {
                        existing.1 = car;
                        existing.2 = seat;
                    } else {
                        push_capped(
                            &mut self.collectors.forced_car_seats,
                            (human_actor, car, seat),
                        );
                    }
                }
            }
            RecClear => {
                push_cutscene_command(
                    &mut self.collectors.pending_cutscene_commands,
                    CutsceneScriptCommand::Clear,
                );
            }
            RecAddActor {
                actor,
                name,
                name_len,
            } => {
                let n = (name_len as usize).min(name.len());
                let name = String::from_utf8_lossy(&name[..n]).into_owned();
                push_cutscene_command(
                    &mut self.collectors.pending_cutscene_commands,
                    CutsceneScriptCommand::AddActor { actor, name },
                );
            }
            RecLoad { name, name_len } => {
                let n = (name_len as usize).min(name.len());
                let name = String::from_utf8_lossy(&name[..n]).into_owned();
                push_cutscene_command(
                    &mut self.collectors.pending_cutscene_commands,
                    CutsceneScriptCommand::Load { name },
                );
                self.collectors.cutscene_playing_flag = true;
            }
            RecLoadFull { name, name_len } => {
                let n = (name_len as usize).min(name.len());
                let name = String::from_utf8_lossy(&name[..n]).into_owned();
                push_cutscene_command(
                    &mut self.collectors.pending_cutscene_commands,
                    CutsceneScriptCommand::LoadFull { name },
                );
                self.collectors.cutscene_playing_flag = true;
            }
            RecUnload => {
                push_cutscene_command(
                    &mut self.collectors.pending_cutscene_commands,
                    CutsceneScriptCommand::Unload,
                );
                self.collectors.cutscene_playing_flag = false;
            }
            DialogBegin {
                left_actor,
                right_actor,
                raw,
            } => {
                push_cutscene_command(
                    &mut self.collectors.pending_cutscene_commands,
                    CutsceneScriptCommand::DialogBegin {
                        left_actor,
                        right_actor,
                        raw,
                    },
                );
            }
            DialogEnd => {
                push_cutscene_command(
                    &mut self.collectors.pending_cutscene_commands,
                    CutsceneScriptCommand::DialogEnd,
                );
            }
            DialogCamSwitch { actor, mode } => {
                push_cutscene_command(
                    &mut self.collectors.pending_cutscene_commands,
                    CutsceneScriptCommand::DialogCamSwitch { actor, mode },
                );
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

    let mut collectors = ScriptEffectCollectors::take_from(state);

    {
        let mut effects = LiveScriptProgramEffects {
            game: &mut session.game_inline,
            lights,
            police: &mut session.police_init,
            indicators: session.indicators.as_mut(),
            mission_counters: &mut session.mission_counters,
            collectors: &mut collectors,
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

    // Apply any newly emitted `HUMAN_SET8SLOT` big-weapon flags onto live humans once.
    for (human_id, enabled) in collectors.pending_human_8slot_overrides.drain(..) {
        let target = world
            .owned_actor_references()
            .find(|actor| actor.identity() == human_id);
        if let Some(actor) = target {
            if let Ok(human) = world.human_mut(actor) {
                human.inventory_mut().set_can_have_big_weapon(enabled);
            }
        }
    }

    // Apply any `ENEMY_LOCKSTATE` AI state locks onto live entities.
    for (actor, ai_state, substate, unlock) in collectors.pending_entity_locks.drain(..) {
        let _ = world.set_entity_lock_state(actor, ai_state, substate, unlock);
    }

    // Apply any `FRM_SETPOS` frame moves against the live arena.
    for (frame_ref, pos) in collectors.pending_frame_positions.drain(..) {
        let key = crate::frame_transform::FrameKey(frame_ref.identity());
        if session.arena.lookup_reference(key) == frame_ref && session.arena.frame(key).is_ok() {
            let _ = session.arena.set_frame_position(key, pos);
            let _ = session.arena.update_frame(key);
        }
    }

    // Apply any `ENEMY_LOOKTO` / `HUMAN_LOOKTOACTOR` frame orientations against
    // the live arena when both world positions are finite and distinct.
    for (actor, target) in collectors.pending_look_orientations.drain(..) {
        let Some(actor_frame) = world.lookup_actor_frame(actor).ok().flatten() else {
            continue;
        };
        let target_frame = match target {
            ScriptLookTarget::Frame(frame) => Some(frame),
            ScriptLookTarget::Actor(target_actor) => {
                world.lookup_actor_frame(target_actor).ok().flatten()
            }
        };
        let Some(target_frame) = target_frame else {
            continue;
        };
        let actor_key = crate::frame_transform::FrameKey(actor_frame.identity());
        let target_key = crate::frame_transform::FrameKey(target_frame.identity());
        if session.arena.lookup_reference(actor_key) != actor_frame
            || session.arena.lookup_reference(target_key) != target_frame
            || session.arena.frame(actor_key).is_err()
            || session.arena.frame(target_key).is_err()
        {
            continue;
        }
        let (Ok(actor_pos), Ok(target_pos)) = (
            session.arena.frame_world_position(actor_key),
            session.arena.frame_world_position(target_key),
        ) else {
            continue;
        };
        if !actor_pos.iter().all(|v| v.is_finite()) || !target_pos.iter().all(|v| v.is_finite()) {
            continue;
        }
        let dx = target_pos[0] - actor_pos[0];
        let dz = target_pos[2] - actor_pos[2];
        let horiz_sq = dx * dx + dz * dz;
        if dx.is_finite() && dz.is_finite() && horiz_sq.is_finite() && horiz_sq > 1e-8 {
            let inv = 1.0 / horiz_sq.sqrt();
            let dir = [dx * inv, 0.0, dz * inv];
            if dir.iter().all(|v| v.is_finite()) {
                let _ = session.arena.set_frame_direction(actor_key, dir, 0.0);
                let _ = session.arena.update_frame(actor_key);
                if let Ok(human) = world.human_mut(actor) {
                    human.set_dir(dir);
                }
            }
        }
    }

    collectors.restore_into(state);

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

    let mut scratch_collectors = ScriptEffectCollectors::default();
    let mut effects = LiveScriptProgramEffects {
        game: &mut session.game_inline,
        lights,
        police: &mut session.police_init,
        indicators: session.indicators.as_mut(),
        mission_counters: &mut session.mission_counters,
        collectors: &mut scratch_collectors,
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

    fn dummy_frame_at(name: &[u8], pos: [f32; 3]) -> Vec<u8> {
        let mut bytes = vec![6u8];
        bytes.extend(0u16.to_le_bytes());
        for value in [pos[0], pos[1], pos[2], 1.0f32, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.push(0); // culling
        bytes.push(u8::try_from(name.len()).unwrap());
        bytes.extend(name);
        bytes.push(0); // properties
        bytes.extend([0u8; 24]);
        bytes
    }

    #[test]
    fn m39_end_to_end_new_base_and_entity_opcodes_mutate_live_world_with_zero_leaks() {
        let fixture = ScriptTestFixture::new("m39-opcodes-e2e");
        let mut body = Vec::new();

        // Door actor (`kind = 6`): initially unlocked and usable (`flags = 0`).
        let mut door_payload = vec![8u8, 0, 0, 0, 0, 1, 0];
        door_payload.extend(1.57f32.to_le_bytes());
        door_payload.extend([0u8, 0u8]); // open=0, locked=0
        door_payload.extend(0.004f32.to_le_bytes());
        door_payload.extend(0.004f32.to_le_bytes());
        door_payload.extend([0u8; 48]);
        door_payload.push(0);
        body.extend(chunk(0xae20, &actor_record(b"door1", 6, &door_payload)));

        // Entity actor (`guard1`) running all 5 newly wired entity opcodes:
        // ENEMY_MOVE (0x1000), ENEMY_PLAYANIM (0x1001), ENEMY_LOCKSTATE (0x1026),
        // ENEMY_GROUP_NEW (0x102a), ENEMY_PODVADIM_JAK (0x1034).
        body.extend(entity_actor_chunks(
            b"guard1",
            b"guard1_prog",
            b"commandblock 1\ndim_flt 2\nenemy_move 104, run\nenemy_playanim \"GestSklStativ.I3D\", 0, SIMPLE\nenemy_lockstate fight_guard, 10.0, NOW\nenemy_group_new 1\nenemy_podvadim_jak tretera\ncommandblock 0",
        ));

        // Detector running all newly wired M39 base opcodes end-to-end.
        let det_script = concat!(
            "commandblock 1\n",
            "dim_act 2\n",
            "dim_frm 2\n",
            "dim_flt 5\n",
            "findactor 0, \"door1\"\n",
            "findactor 1, \"guard1\"\n",
            "findframe 0, \"child_frm\"\n",
            "findframe 1, \"place_target\"\n",
            "setcitytrafficvisible 1\n",
            "soundfade 0, 1200, 0.25, 0.85\n",
            "door_lock 0, 1\n",
            "door_enableus 0, 0\n",
            "debug_text \"M39 checkpoint, ok\"\n",
            "[debug_me]\n",
            "console_addtext 980042\n",
            "human_addweapon 1, 7, 6, 18\n",
            "human_isweapon 1, 0, 7\n",
            "human_isweapon 1, 1, 99\n",
            "human_canaddweapon 1, 8, 2\n",
            "setmissionnumber 14\n",
            "actor_setplacement 1, 1\n",
            "getenemyaistate 1, 3\n",
            "setcompass 1\n",
            "frm_linkto 0, 1\n",
            "model_stopanim 0\n",
            "loaddifferences \"mise06.dif\"\n",
            "human_talk 1, 50123, 2\n",
            "endofmission 1, 9900\n",
            "change_mission \"mise07\", \"entry_a\", 12.5\n",
            "getmissionnumber 4\n",
            "commandblock 0",
        );
        body.extend(detector_actor_chunk(
            b"det_m39",
            b"det_m39_prog",
            det_script.as_bytes(),
        ));

        fixture.write_mission(
            "mise06",
            &four_ds(&[
                dummy_frame(b"door1"),
                dummy_frame(b"det_m39"),
                dummy_frame_at(b"child_frm", [1.0, 2.0, 3.0]),
                dummy_frame_at(b"place_target", [15.0, 4.0, -9.0]),
            ]),
            &scene2(&body),
        );

        let (mut session, _scene) = open_test_mission(&fixture, "mise06");
        let mut script_state = MissionScriptTickState::new();
        let report = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();

        // Zero frontiers across both entity and detector programs.
        assert_eq!(report.total_isolated_actors, 0);
        assert!(
            script_state.frontiers.is_empty(),
            "unexpected frontiers: {:?}",
            script_state.frontiers
        );
        assert_eq!(report.entity_programs_ticked, 1);
        assert_eq!(report.detector_programs_ticked, 1);

        // 1. SetCityTrafficVisible recorded cleanly.
        assert!(script_state.city_traffic_visible);

        // 2. SOUNDFADE, ENDOFMISSION, CHANGE_MISSION, LOADDIFFERENCES, HUMAN_TALK.
        assert_eq!(script_state.sound_fades.len(), 1);
        assert_eq!(script_state.sound_fades[0].duration_ms, 1200);
        assert_eq!(script_state.sound_fades[0].from_vol_bits, 0.25f32.to_bits());
        assert_eq!(script_state.sound_fades[0].to_vol_bits, 0.85f32.to_bits());
        assert!(script_state.mission_ended);
        assert_eq!(script_state.mission_end_status, Some((1, 9900)));
        assert!(session.game_state().mission_passed());
        assert_eq!(script_state.pending_next_mission.as_deref(), Some("mise07"));
        assert_eq!(
            script_state.pending_next_mission_entry.as_deref(),
            Some("entry_a")
        );
        assert_eq!(script_state.requested_diff_paths, vec!["mise06.dif"]);

        // 3. SETCOMPASS + DEBUG_TEXT + [DEBUG_ME] + CONSOLE_ADDTEXT + MODEL_STOPANIM.
        assert!(script_state.compass_target.is_some());
        assert!(session
            .indicators
            .as_ref()
            .unwrap()
            .is_shown(crate::indicators::INDF_COMPASS));
        assert_eq!(script_state.debug_messages, vec!["M39 checkpoint, ok", ""]);
        assert_eq!(script_state.console_text_ids, vec![980_042]);
        assert_eq!(script_state.stopped_model_anims.len(), 1);

        // 4. Inspect real ActorWorld & ModelArena mutations.
        let (door_actor, guard_actor, det_actor) = {
            let world = &session.loader().unwrap().content.actors.world;
            let door = world
                .owned_actor_references()
                .find(|&a| world.door(a).is_ok())
                .unwrap();
            let guard = world
                .owned_actor_references()
                .find(|&a| world.entity(a).is_ok())
                .unwrap();
            let det = world
                .owned_actor_references()
                .find(|&a| world.detector(a).is_ok())
                .unwrap();
            (door, guard, det)
        };

        assert_eq!(
            script_state.staged_speech_ids,
            vec![(Some(guard_actor), 50_123)]
        );

        // DOOR_LOCK & DOOR_ENABLEUS mutated real DoorState in ActorWorld.
        {
            let world = &session.loader().unwrap().content.actors.world;
            let door = world.door(door_actor).unwrap();
            assert!(door.is_locked(), "DOOR_LOCK 0,1 must lock DoorState");
            assert_ne!(
                door.door_flags() & crate::door_actor::DOORF_NO_USE,
                0,
                "DOOR_ENABLEUS 0,0 must set DOORF_NO_USE on DoorState"
            );

            // Entity opcodes mutated EntityState + EntityProcessState.
            let guard = world.entity(guard_actor).unwrap();
            let flags = guard.script_flags();
            assert_ne!(flags & 0x2, 0, "ENEMY_PLAYANIM must set ESCRIPTF_ANIM");
            assert_ne!(flags & 0x4, 0, "ENEMY_MOVE run must set ESCRIPTF_RUN");
            assert_ne!(
                flags & 0x4000,
                0,
                "ENEMY_PODVADIM_JAK tretera must set ESCRIPTF_PODVADIM_JAK"
            );
            assert_ne!(
                flags & 0x100000,
                0,
                "ENEMY_LOCKSTATE fight_guard must set ESCRIPTF_IGNORE_CORPSE"
            );
            assert_eq!(guard.game_init_state().locked_state, 3);
            assert_eq!(guard.game_init_state().locked_substate, 6);

            let guard_floats = guard
                .program()
                .unwrap()
                .runtime()
                .unwrap()
                .fields
                .floats
                .as_deref()
                .unwrap();
            assert_eq!(guard_floats, &[0.0, 1.0]);

            // Detector float results:
            // flt[0] = HUMAN_ISWEAPON(7) = 1.0
            // flt[1] = HUMAN_ISWEAPON(99) = 0.0
            // flt[2] = HUMAN_CANADDWEAPON(8) = 1.0
            // flt[3] = GETENEMYAISTATE(guard) = 0.0
            // flt[4] = GETMISSIONNUMBER after SETMISSIONNUMBER 14 + CHANGE_MISSION = 14.0
            let det_floats = world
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
            assert_eq!(det_floats, &[1.0, 0.0, 1.0, 0.0, 14.0]);

            // FRM_LINKTO reparented `child_frm` under `place_target` in ModelArena.
            let det_frames = world
                .detector(det_actor)
                .unwrap()
                .program()
                .unwrap()
                .runtime()
                .unwrap()
                .fields
                .frames
                .as_deref()
                .unwrap();
            let child_ref = *det_frames[0].reference().unwrap().unwrap();
            let target_ref = *det_frames[1].reference().unwrap().unwrap();
            let child_key = crate::frame_transform::FrameKey(child_ref.identity());
            let target_key = crate::frame_transform::FrameKey(target_ref.identity());
            assert_eq!(
                session.arena.links(child_key).unwrap().parent,
                Some(target_key)
            );
            assert_eq!(script_state.compass_target, Some(target_ref));

            // ACTOR_SETPLACEMENT moved `guard1`'s frame to `place_target` [15, 4, -9].
            let guard_frame = world.lookup_actor_frame(guard_actor).unwrap().unwrap();
            let guard_key = crate::frame_transform::FrameKey(guard_frame.identity());
            let guard_pos = session.arena.frame_local_position(guard_key).unwrap();
            assert_eq!(guard_pos, [15.0, 4.0, -9.0]);
        }

        // Entity telemetry recorded cleanly on MissionScriptTickState.
        assert_eq!(script_state.entity_moves, vec![(guard_actor, 104, true)]);
        assert_eq!(
            script_state.entity_anims,
            vec![(guard_actor, "GestSklStativ.I3D".to_string(), true)]
        );
        assert_eq!(
            script_state.entity_lock_states,
            vec![(guard_actor, 3, 6, 1)]
        );
        assert_eq!(script_state.ai_groups, vec![(1, guard_actor)]);

        // Clean zero-leak teardown across all 44 MissionOwnedCounts fields.
        release_mission_script_tick_state(&mut session, &mut script_state);
        assert_eq!(script_state, MissionScriptTickState::default());
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn m40_end_to_end_remaining_high_leverage_opcodes_with_zero_leaks() {
        assert!(
            std::mem::size_of::<RuntimeEffect>() <= 80,
            "RuntimeEffect must stay compact (<= 80 bytes), got {}",
            std::mem::size_of::<RuntimeEffect>()
        );

        let fixture = ScriptTestFixture::new("m40-opcodes-e2e");
        let mut body = Vec::new();

        // Entity 1 (`guard1`): runs ENEMY_LOOKTO (0x1003), ENEMY_GROUP_NEW (0x102a),
        // ENEMY_GROUP_ADD (0x102b), ENEMY_MOVE_TO_CAR (0x100b), and HUMAN_CANDIE (352).
        let guard1_script = concat!(
            "commandblock 1\n",
            "dim_act 2\n",
            "dim_frm 1\n",
            "dim_flt 2\n",
            "findframe 0, \"look_point\"\n",
            "findactor 0, \"guard2\"\n",
            "findactor 1, \"car_target\"\n",
            "enemy_lookto 0\n",
            "enemy_group_new 1\n",
            "enemy_group_add 1, 0, 2\n",
            "enemy_move_to_car 1, 1, run\n",
            "human_candie 0\n",
            "commandblock 0",
        );
        body.extend(entity_actor_chunks(
            b"guard1",
            b"guard1_prog",
            guard1_script.as_bytes(),
        ));

        // Entity 2 (`guard2`): inert sibling placed at a distinct position so
        // HUMAN_LOOKTOACTOR can orient `guard2` toward `guard1`.
        body.extend(entity_actor_chunks(
            b"guard2",
            b"guard2_prog",
            b"commandblock 1\ncommandblock 0",
        ));

        // Door actor (`car_target`): stand-in actor target for car register slots.
        let mut car_standin_payload = vec![8u8, 0, 0, 0, 0, 1, 0];
        car_standin_payload.extend(1.57f32.to_le_bytes());
        car_standin_payload.extend([0u8, 0u8]);
        car_standin_payload.extend(0.004f32.to_le_bytes());
        car_standin_payload.extend(0.004f32.to_le_bytes());
        car_standin_payload.extend([0u8; 48]);
        car_standin_payload.push(0);
        body.extend(chunk(
            0xae20,
            &actor_record(b"car_target", 6, &car_standin_payload),
        ));

        // Detector running base opcodes:
        // HUMAN_LOOKTOACTOR (82), EMITPARTICLE (113, 2-arg and 3-arg),
        // HUMAN_FORCE_SETTOCAR (106), and HUMAN_CANDIE (352).
        let det_script = concat!(
            "commandblock 1\n",
            "dim_act 3\n",
            "dim_frm 3\n",
            "findactor 0, \"guard2\"\n",
            "findactor 1, \"guard1\"\n",
            "findactor 2, \"car_target\"\n",
            "findframe 0, \"guard2_pos\"\n",
            "findframe 1, \"particle_frm\"\n",
            "findframe 2, \"guard1_pos\"\n",
            "actor_setplacement 1, 2\n",
            "actor_setplacement 0, 0\n",
            "human_looktoactor 0, 1, 0\n",
            "emitparticle 77, 1\n",
            "emitparticle 88, 1, 12\n",
            "human_force_settocar 0, 2, 0\n",
            "human_candie 1\n",
            "commandblock 0",
        );
        body.extend(detector_actor_chunk(
            b"det_m40",
            b"det_m40_prog",
            det_script.as_bytes(),
        ));

        fixture.write_mission(
            "mise07",
            &four_ds(&[
                dummy_frame(b"car_target"),
                dummy_frame(b"det_m40"),
                dummy_frame_at(b"look_point", [10.0, 0.0, 0.0]),
                dummy_frame_at(b"guard1_pos", [0.0, 0.0, 0.0]),
                dummy_frame_at(b"guard2_pos", [0.0, 0.0, -10.0]),
                dummy_frame_at(b"particle_frm", [3.0, 1.5, -4.0]),
            ]),
            &scene2(&body),
        );

        let (mut session, _scene) = open_test_mission(&fixture, "mise07");
        let mut script_state = MissionScriptTickState::new();
        let report = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();

        // Zero frontiers across all actors.
        assert_eq!(report.total_isolated_actors, 0);
        assert!(
            script_state.frontiers.is_empty(),
            "unexpected frontiers: {:?}",
            script_state.frontiers
        );
        assert_eq!(report.entity_programs_ticked, 2);
        assert_eq!(report.detector_programs_ticked, 1);

        let (guard1, guard2, car_actor, det_actor) = {
            let world = &session.loader().unwrap().content.actors.world;
            let mut entities = world
                .owned_actor_references()
                .filter(|&a| world.entity(a).is_ok());
            let g1 = entities.next().unwrap();
            let g2 = entities.next().unwrap();
            let car = world
                .owned_actor_references()
                .find(|&a| world.door(a).is_ok())
                .unwrap();
            let det = world
                .owned_actor_references()
                .find(|&a| world.detector(a).is_ok())
                .unwrap();
            (g1, g2, car, det)
        };

        // 1. ENEMY_GROUP_NEW + ENEMY_GROUP_ADD recorded both group creator and added member.
        assert_eq!(script_state.ai_groups, vec![(1, guard1), (1, guard2)]);

        // 2. ENEMY_MOVE_TO_CAR recorded car approach, seat, and run flag (+ ESCRIPTF_RUN).
        assert_eq!(
            script_state.entity_car_moves,
            vec![(guard1, Some(car_actor), 1, true)]
        );
        {
            let world = &session.loader().unwrap().content.actors.world;
            assert_ne!(
                world.entity(guard1).unwrap().script_flags() & 0x4,
                0,
                "ENEMY_MOVE_TO_CAR with run must set ESCRIPTF_RUN"
            );
        }

        // 3. HUMAN_CANDIE latched per owner actor.
        assert_eq!(
            script_state.human_can_die,
            vec![(Some(guard1), false), (Some(det_actor), true)]
        );

        // 4. ENEMY_LOOKTO + HUMAN_LOOKTOACTOR recorded look targets and oriented frames in ModelArena.
        let (look_point_ref, particle_frm_ref) = {
            let world = &session.loader().unwrap().content.actors.world;
            let g1_frames = world
                .entity(guard1)
                .unwrap()
                .program()
                .unwrap()
                .runtime()
                .unwrap()
                .fields
                .frames
                .as_deref()
                .unwrap();
            let det_frames = world
                .detector(det_actor)
                .unwrap()
                .program()
                .unwrap()
                .runtime()
                .unwrap()
                .fields
                .frames
                .as_deref()
                .unwrap();
            (
                *g1_frames[0].reference().unwrap().unwrap(),
                *det_frames[1].reference().unwrap().unwrap(),
            )
        };
        assert_eq!(
            script_state.entity_look_targets,
            vec![
                (guard1, Some(ScriptLookTarget::Frame(look_point_ref))),
                (guard2, Some(ScriptLookTarget::Actor(guard1))),
            ]
        );
        {
            let world = &session.loader().unwrap().content.actors.world;
            let g1_frame = world.lookup_actor_frame(guard1).unwrap().unwrap();
            let g2_frame = world.lookup_actor_frame(guard2).unwrap().unwrap();
            let g1_key = crate::frame_transform::FrameKey(g1_frame.identity());
            let g2_key = crate::frame_transform::FrameKey(g2_frame.identity());
            let g1_dir = session.arena.frame_world_direction(g1_key).unwrap();
            let g2_dir = session.arena.frame_world_direction(g2_key).unwrap();
            assert!(g1_dir.iter().all(|v| v.is_finite()));
            assert!(g2_dir.iter().all(|v| v.is_finite()));
            // guard1 at (0,0,0) looks toward look_point at (+10,0,0) -> +X.
            assert!(
                g1_dir[0] > 0.9 && g1_dir[2].abs() < 0.1,
                "guard1 expected +X facing toward look_point, got {g1_dir:?}"
            );
            // guard2 at (0,0,-10) looks toward guard1 at (0,0,0) -> +Z.
            assert!(
                g2_dir[2] > 0.9 && g2_dir[0].abs() < 0.1,
                "guard2 expected +Z facing toward guard1, got {g2_dir:?}"
            );
        }

        // 5. EMITPARTICLE recorded both 2-arg (default count -1) and 3-arg forms.
        assert_eq!(
            script_state.emitted_particles,
            vec![
                (77, Some(particle_frm_ref), -1),
                (88, Some(particle_frm_ref), 12),
            ]
        );

        // 6. HUMAN_FORCE_SETTOCAR recorded forced car seating.
        assert_eq!(
            script_state.forced_car_seats,
            vec![(guard2, Some(car_actor), 0)]
        );

        // 7. Zero-leak teardown across all 44 MissionOwnedCounts fields.
        release_mission_script_tick_state(&mut session, &mut script_state);
        assert_eq!(script_state, MissionScriptTickState::default());
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn m41_cutscene_and_dialog_script_commands_wait_and_teardown_clean() {
        assert!(
            std::mem::size_of::<RuntimeEffect>() <= 80,
            "RuntimeEffect exceeded 80 bytes: {}",
            std::mem::size_of::<RuntimeEffect>()
        );

        let fixture = ScriptTestFixture::new("m41-cutscene-dialog");
        let mut body = Vec::new();

        body.extend(entity_actor_chunks(
            b"tommy",
            b"tommy_prog",
            b"commandblock 1\ncommandblock 0",
        ));
        body.extend(entity_actor_chunks(
            b"paulie",
            b"paulie_prog",
            b"commandblock 1\ncommandblock 0",
        ));

        let cut_script = concat!(
            "commandblock 1\n",
            "dim_act 2\n",
            "findactor 0, \"tommy\"\n",
            "findactor 1, \"paulie\"\n",
            "recclear\n",
            "recaddactor 0, \"hum0\"\n",
            "recloadfull \"intro.rep\"\n",
            "recwaitforend\n",
            "commandblock 1\n",
            "recunload\n",
            "recload \"partial.rep\"\n",
            "recwaitforend\n",
            "commandblock 1\n",
            "recunload\n",
            "dialog_begin 0, 1\n",
            "dialog_camswitch 1, 2\n",
            "dialog_end\n",
            "end",
        );
        body.extend(detector_actor_chunk(
            b"det_cutscene",
            b"det_cutscene_prog",
            cut_script.as_bytes(),
        ));

        fixture.write_mission(
            "mise01",
            &four_ds(&[
                dummy_frame(b"det_cutscene"),
                dummy_frame_at(b"tommy_pos", [0.0, 0.0, 0.0]),
                dummy_frame_at(b"paulie_pos", [2.0, 0.0, 0.0]),
            ]),
            &scene2(&body),
        );

        let (mut session, _scene) = open_test_mission(&fixture, "mise01");
        let (tommy, paulie, det_actor) = {
            let world = &session.loader().unwrap().content.actors.world;
            let mut entities = world
                .owned_actor_references()
                .filter(|&a| world.entity(a).is_ok());
            let t = entities.next().unwrap();
            let p = entities.next().unwrap();
            let d = world
                .owned_actor_references()
                .find(|&a| world.detector(a).is_ok())
                .unwrap();
            (t, p, d)
        };

        let mut script_state = MissionScriptTickState::new();
        assert!(
            !script_state.cutscene_playing_flag,
            "cutscene_playing_flag must start false to prove same-tick RECLOADFULL -> RECWAITFOREND park"
        );

        // Tick 1: executes RECCLEAR -> RECADDACTOR -> RECLOADFULL (which sets
        // cutscene_playing_flag = true on the same tick), then blocks on RECWAITFOREND.
        let r1 = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
        assert_eq!(r1.total_isolated_actors, 0);
        assert!(
            script_state.frontiers.is_empty(),
            "unexpected frontiers: {:?}",
            script_state.frontiers
        );
        assert!(script_state.cutscene_playing_flag);

        let queued_1: Vec<CutsceneScriptCommand> =
            script_state.pending_cutscene_commands.drain(..).collect();
        assert_eq!(
            queued_1,
            vec![
                CutsceneScriptCommand::Clear,
                CutsceneScriptCommand::AddActor {
                    actor: tommy,
                    name: "hum0".to_string(),
                },
                CutsceneScriptCommand::LoadFull {
                    name: "intro.rep".to_string(),
                },
            ]
        );
        let pc_while_waiting = {
            let world = &session.loader().unwrap().content.actors.world;
            world
                .detector(det_actor)
                .unwrap()
                .program()
                .unwrap()
                .runtime()
                .unwrap()
                .fields
                .program_counter()
        };

        // Tick 2: still blocked while cutscene_playing_flag == true.
        let r2 = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
        assert_eq!(r2.total_isolated_actors, 0);
        assert!(script_state.pending_cutscene_commands.is_empty());
        let pc_still_waiting = {
            let world = &session.loader().unwrap().content.actors.world;
            world
                .detector(det_actor)
                .unwrap()
                .program()
                .unwrap()
                .runtime()
                .unwrap()
                .fields
                .program_counter()
        };
        assert_eq!(
            pc_still_waiting, pc_while_waiting,
            "RECWAITFOREND must stay parked while cutscene_playing_flag == true"
        );

        // Clear cutscene_playing_flag: Tick 3 unblocks RECWAITFOREND (ending its
        // wait tick with continuation == 0), then Tick 4 enters `commandblock 1`,
        // runs RECUNLOAD -> RECLOAD (which sets cutscene_playing_flag = true on
        // the same tick) and parks immediately on the second RECWAITFOREND.
        script_state.cutscene_playing_flag = false;
        let r3 = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
        assert_eq!(r3.total_isolated_actors, 0);
        assert!(script_state.frontiers.is_empty());
        assert!(!script_state.cutscene_playing_flag);
        assert!(script_state.pending_cutscene_commands.is_empty());

        let r3b = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
        assert_eq!(r3b.total_isolated_actors, 0);
        assert!(script_state.frontiers.is_empty());
        assert!(
            script_state.cutscene_playing_flag,
            "RECLOAD must set cutscene_playing_flag = true immediately on the same tick"
        );
        let queued_2: Vec<CutsceneScriptCommand> =
            script_state.pending_cutscene_commands.drain(..).collect();
        assert_eq!(
            queued_2,
            vec![
                CutsceneScriptCommand::Unload,
                CutsceneScriptCommand::Load {
                    name: "partial.rep".to_string(),
                },
            ]
        );
        let pc_waiting_partial = {
            let world = &session.loader().unwrap().content.actors.world;
            world
                .detector(det_actor)
                .unwrap()
                .program()
                .unwrap()
                .runtime()
                .unwrap()
                .fields
                .program_counter()
        };

        // Tick 4: still blocked on RECLOAD's RECWAITFOREND while cutscene_playing_flag == true.
        let r4 = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
        assert_eq!(r4.total_isolated_actors, 0);
        assert!(script_state.pending_cutscene_commands.is_empty());
        let pc_still_waiting_partial = {
            let world = &session.loader().unwrap().content.actors.world;
            world
                .detector(det_actor)
                .unwrap()
                .program()
                .unwrap()
                .runtime()
                .unwrap()
                .fields
                .program_counter()
        };
        assert_eq!(
            pc_still_waiting_partial, pc_waiting_partial,
            "RECWAITFOREND after RECLOAD must stay parked while cutscene_playing_flag == true"
        );

        // Clear cutscene_playing_flag: subsequent ticks advance past RECWAITFOREND through
        // RECUNLOAD (clears flag), DIALOG_BEGIN, DIALOG_CAMSWITCH, DIALOG_END, and END.
        script_state.cutscene_playing_flag = false;
        for _ in 0..8 {
            let r = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
            assert_eq!(r.total_isolated_actors, 0);
            assert!(script_state.frontiers.is_empty());
        }
        assert!(!script_state.cutscene_playing_flag);

        let queued_3: Vec<CutsceneScriptCommand> =
            script_state.pending_cutscene_commands.drain(..).collect();
        assert_eq!(
            queued_3,
            vec![
                CutsceneScriptCommand::Unload,
                CutsceneScriptCommand::DialogBegin {
                    left_actor: Some(tommy),
                    right_actor: Some(paulie),
                    raw: [0, 1],
                },
                CutsceneScriptCommand::DialogCamSwitch {
                    actor: Some(paulie),
                    mode: 2,
                },
                CutsceneScriptCommand::DialogEnd,
            ]
        );

        // Verify pending_cutscene_commands cap (64 entries).
        for i in 0..80 {
            push_cutscene_command(
                &mut script_state.pending_cutscene_commands,
                CutsceneScriptCommand::Load {
                    name: format!("c{i}.rep"),
                },
            );
        }
        assert_eq!(script_state.pending_cutscene_commands.len(), 64);
        assert_eq!(
            script_state.pending_cutscene_commands.front(),
            Some(&CutsceneScriptCommand::Load {
                name: "c16.rep".to_string()
            })
        );

        // Zero-leak teardown across all 61 MissionOwnedCounts fields.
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
    fn real_m39_frontier_audit_across_8_missions() {
        use crate::game_init_order::{InitStep, PresentedFrame};
        use crate::game_loadsave_controls::profile_bindings_after_load_save_init;
        use crate::game_loadsave_lifecycle::ProfileFileIntake;
        use crate::host_message_pump::HostMessagePumpMode;
        use crate::mission_new_game_order::{
            NewMissionAttempt, NewMissionRequest, NewMissionResult,
        };
        use crate::scene_render::SceneSnapshotSequence;
        use crate::session_input::KeyboardMouseInput;
        use std::collections::BTreeMap;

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

        let missions = [
            "MISE01",
            "TUTORIAL",
            "mise02a-taxi",
            "mise03-morello",
            "mise06-autodrom",
            "mise14-parnik",
            "MISE20-GALERY",
        ];
        for mission in missions {
            let installation = lhr_assets::Installation::open(&root).unwrap();
            let mut session =
                MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
            session.set_permissive_original_data(true);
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
                mission,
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
            assert_eq!(res, NewMissionResult::InitReturned, "{mission}");
            assert_eq!(attempt.init().last(), Some(InitStep::MarkInitialized));

            let mut script_state = MissionScriptTickState::new();
            let mut last_report = MissionScriptTickReport::default();
            for _ in 0..30 {
                last_report =
                    tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
            }
            let mut opcode_counts: BTreeMap<Option<u32>, usize> = BTreeMap::new();
            for f in &script_state.frontiers {
                *opcode_counts.entry(f.opcode).or_default() += 1;
            }
            eprintln!(
                "M39_AUDIT {mission}: frontiers={} ticked_ent={} ticked_det={} global_init={:?} opcodes={opcode_counts:?}",
                script_state.frontiers.len(),
                last_report.entity_programs_ticked,
                last_report.detector_programs_ticked,
                script_state.global_init_frontier,
            );
            let m39_opcodes: &[u32] = &[
                17, 30, 36, 37, 39, 41, 52, 56, 60, 62, 68, 85, 110, 125, 132, 174, 213, 217, 236,
                0x1000, 0x1001, 0x1026, 0x102a, 0x1034,
            ];
            for f in &script_state.frontiers {
                if let Some(op) = f.opcode {
                    assert!(
                        !m39_opcodes.contains(&op),
                        "{mission} still hit M39 opcode {op} ({f:?})"
                    );
                }
            }
            if mission == "MISE01" {
                assert!(
                    script_state.frontiers.is_empty(),
                    "{mission} expected 0 frontiers, got: {:?}",
                    script_state.frontiers
                );
            }
            release_mission_script_tick_state(&mut session, &mut script_state);
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default(),
                "{mission} leaked"
            );
        }
    }
}
