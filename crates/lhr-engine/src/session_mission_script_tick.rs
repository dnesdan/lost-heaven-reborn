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

use super::game_tick::script_actions::{borrow_actions, ActionOwners, ControlUpdate};
use super::{
    DetectorScheduleFrontier, MissionDiscardPhase, MissionLoadPhase, MissionLoadSession,
    GAME_INIT_DISPATCH_BUDGET, GAME_INIT_PROGRAM_LOCALES,
};
use crate::actor_world::{ActorPhase, ActorProgramKind, ActorVtable, ActorWorld, ACTSTATE_NONE};
use crate::game_actor_lists::ActorStateBackend;
use crate::game_housekeeping::GameInlineState;
use crate::mission_content_loading::{MissionProgramDiagnostic, MissionProgramWorldContext};
use crate::model_loading::ModelArena;
use crate::native_precision::{self, Pc24PrecisionState};
use crate::original_program::{
    CProgram, RuntimeBackend, RuntimeEffect, RuntimeError, RuntimeStage, RuntimeView,
    ScriptLookTarget, ScriptMenuTicket, SessionCommand,
};
use crate::program_parameters::ScalarParameter;
use crate::script_lookup::LookupError;
use crate::script_scheduler::{ActorReferenceId, DispatchBudget, FrameReferenceId};

#[path = "session_mission_script_tick/differences.rs"]
pub(super) mod differences;
#[path = "session_mission_script_tick/m59_effects.rs"]
pub(crate) mod m59_effects;
#[path = "session_mission_script_tick/m62_setpieces.rs"]
pub(crate) mod m62_setpieces;
#[path = "session_mission_script_tick/presentation.rs"]
pub(crate) mod presentation;

pub use m59_effects::{ScriptCarEscapeOrder, ScriptWeatherOverride, TacticalMoveOrder};
pub use m62_setpieces::{
    CameraSwingState, M62SetpieceState, NpcKillEventListener, ScriptAirplaneState, ScriptWagonState,
};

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

impl DetectorWaitForUseEntry {
    pub(super) fn arm(
        self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        objects: &mut crate::using_object::UsingObjects,
        waiting: &mut Vec<Self>,
    ) -> Result<(), String> {
        waiting.retain(|entry| entry.actor != self.actor);
        world.arm_detector_use(arena, objects, self.actor, self.action, self.in_sector)?;
        waiting.push(self);
        Ok(())
    }
}

pub use crate::original_program::ScriptSoundFade as SoundFadeRecord;

/// Persistent host tracking for live in-gameplay mission script execution.
#[derive(Clone, Debug, Default, PartialEq)]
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
    /// One diagnostic per completed `SOUNDFADE` (`36`), independent of tick count.
    pub sound_fades: Vec<SoundFadeRecord>,
    /// Whether `ENDOFMISSION` (`37`) fired during live gameplay.
    pub mission_ended: bool,
    /// `(status, text_id)` recorded by `ENDOFMISSION` (`37`).
    pub mission_end_status: Option<(i32, i32)>,
    /// Successfully applied difference files (`LOADDIFFERENCES`, opcode 68).
    pub requested_diff_paths: Vec<String>,
    /// Speech lines `(actor, speech_id)` from HUMAN_TALK and entity TALK.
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
    /// Successful entity animation requests `(actor, anim_name, simple)` from `ENEMY_PLAYANIM` (`0x1001`).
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
    /// Active only while a synchronous command owns the session. A victim's
    /// handler can kill an issuer further up the same call stack.
    session_calls: Vec<ActiveSessionCall>,
    /// ExecuteMenu suspends the current AI call and the rest of the active list.
    suspended_pass: Option<SuspendedActorPass>,
    /// Missing presentation effects of a scripted death, once per effect.
    pub scripted_death_limits: Vec<&'static str>,
    /// Completed EMITPARTICLE calls (effect index, target frame, output
    /// register). This trace includes native -1 outcomes, never skipped calls.
    pub emitted_particles: Vec<(i32, Option<FrameReferenceId>, i32)>,
    /// Unavailable sub-effects encountered by live EXPLOSION commands.
    /// Keep a bounded, per-session list rather than reporting them as played.
    pub explosion_limits: Vec<&'static str>,
    /// Recorded forced car seatings `(human, car, seat)` from `HUMAN_FORCE_SETTOCAR` (`106`).
    pub forced_car_seats: Vec<(ActorReferenceId, Option<ActorReferenceId>, i32)>,
    /// Queued cutscene and dialogue script commands awaiting consumption by the host.
    pub pending_cutscene_commands: std::collections::VecDeque<CutsceneScriptCommand>,
    /// Video name or path requested by `PLAY_AVI_INTRO` (`357`) for the live host
    /// to present inside the active window (e.g. `"intro"`).
    pub pending_play_video: Option<String>,
    /// Disk autosave checkpoint tag staged by `AUTOSAVEGAME` (`129`) or
    /// `AUTOSAVEGAMEFULL` (`130`) for the live gameplay host to persist to
    /// `save_profile::AUTOSAVE_SLOT_INDEX` (`0`).
    pub pending_disk_autosave: Option<String>,
    /// Opt in only when the caller consumes recording commands and owns
    /// playback itself. The session normally executes them synchronously.
    pub external_recorder: bool,
    /// Host-maintained flag polled by `RECWAITFOREND` (`46`) while a cutscene is playing.
    pub cutscene_playing_flag: bool,
    /// Per-frame lightmap levels set by `SETLMLEVEL` (`31`), keyed by frame identity.
    pub frame_lm_levels: std::collections::BTreeMap<u32, i32>,
    /// Frames whose static/dynamic collisions were disabled via `DISABLECOLLS` (`104`).
    pub disabled_coll_frames: std::collections::BTreeSet<u32>,
    /// Model filename overrides recorded by `HUMAN_CHANGEMODEL` (`128`), keyed by actor identity.
    pub human_model_overrides: std::collections::BTreeMap<u32, String>,
    /// Actors killed directly by `HUMAN_DEATH` (`131`).
    pub script_killed_actors: Vec<ActorReferenceId>,
    /// Linear car velocities (m/s) set by `CAR_SETSPEED` (`148`), keyed by car identity.
    pub script_car_speeds: std::collections::BTreeMap<u32, f32>,
    /// Shootable fuel-tank hit counts `(hits_left, initial_count)` from `SETTANKHITCOUNT` (`191`).
    pub car_tank_hit_counts: std::collections::BTreeMap<u32, (i32, i32)>,
    /// Frames hidden/retired by `DESTROY_PHYSICALOBJECT` (`206`).
    pub destroyed_physical_frames: std::collections::BTreeSet<u32>,
    /// Car-damage HUD visibility latch controlled by `CARDAMAGEVISIBLE` (`235`).
    pub car_damage_visible: bool,
    /// Live AI squad coordinator backed by [`crate::ai_groups_follow::AiGroups`].
    pub ai_groups_state: crate::ai_groups_follow::AiGroups,
    /// Active fleeing-car escape orders registered by `ENEMY_CAR_ESCAPE` (`0x100d`).
    pub active_car_escapes: Vec<ScriptCarEscapeOrder>,
    /// Recorded AI state transitions `(state, substate, time_bits)` from `ENTITY_SETSTATE` (`0x1025`).
    pub entity_ai_states: std::collections::BTreeMap<u32, (u32, u32, u32)>,
    /// Web-path checkpoint node IDs blocked by `ENTITY_BLOCK_CHECKPOINT` (`0x1030`).
    pub blocked_web_nodes: std::collections::BTreeSet<u16>,
    /// Live weather override state driven by `WEATHER_RESET` (`207`) and `WEATHER_SETPARAM` (`208`).
    pub script_weather: ScriptWeatherOverride,
    /// Cars currently marked invulnerable via `CAR_UNBREAKABLE` (`348`), keyed by car identity.
    pub unbreakable_cars: std::collections::BTreeSet<u32>,
    /// Active tactical entity movement orders (`ENEMY_ENTER_DOOR`, `ENEMY_MOVE_TO_FRAME`,
    /// `ENEMY_ACTION_RUNCLOSERTO`, `ENEMY_ACTION_STEPAWAY`, `ENEMY_ACTION_STRAFE`, `ENEMY_ACTION_JUMP`).
    pub tactical_orders: Vec<(ActorReferenceId, TacticalMoveOrder)>,
    /// Resolved localized Czech/UTF-8 console toast strings staged by `CONSOLE_ADDTEXT` (`217`).
    pub pending_console_toasts: std::collections::VecDeque<String>,
    /// Pending `CONSOLE_ADDTEXT` (`217`) IDs for deferred `text_db` lookup.
    pub pending_console_toast_ids: std::collections::VecDeque<u32>,
    /// Currently displayed pre-resolved console toast `(optional_id, text, remaining_ms)`.
    pub active_console_toast: Option<(Option<u32>, String, u32)>,
    /// Currently displayed `CONSOLE_ADDTEXT` ID timer `(text_id, remaining_ms)`.
    pub active_console_toast_id: Option<(u32, u32)>,
    /// Deferred world/arena mutations queued during VM dispatch and drained immediately after.
    pub(crate) pending_m59: m59_effects::PendingM59WorldEffects,
    /// Persistent M62-D setpiece, chapter, and mode runtime state.
    pub m62: m62_setpieces::M62SetpieceState,
    /// Deferred M62-D world/arena mutations queued during VM dispatch and drained immediately after.
    pub(crate) pending_m62: m62_setpieces::PendingM62WorldEffects,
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
        if self.is_waiting_for_use(actor) && !self.pending_detector_uses.contains(&actor) {
            self.pending_detector_uses.push(actor);
        }
    }

    /// Consume any pending video playback request staged by `PLAY_AVI_INTRO` (`357`).
    pub fn take_pending_play_video(&mut self) -> Option<String> {
        self.pending_play_video.take()
    }

    /// Consume any pending disk autosave trigger staged by `AUTOSAVEGAME` (`129`)
    /// or `AUTOSAVEGAMEFULL` (`130`).
    pub fn take_pending_disk_autosave(&mut self) -> Option<String> {
        self.pending_disk_autosave.take()
    }

    /// Merge M59 state produced while `GameInitStart` executed against
    /// `session.gameplay_tick.mission_scripts` into the live tick `state`.
    pub(super) fn absorb_global_init_m59(&mut self, source: &mut Self) {
        self.frame_lm_levels
            .extend(std::mem::take(&mut source.frame_lm_levels));
        self.disabled_coll_frames
            .extend(std::mem::take(&mut source.disabled_coll_frames));
        self.human_model_overrides
            .extend(std::mem::take(&mut source.human_model_overrides));
        for actor in std::mem::take(&mut source.script_killed_actors) {
            if !self.script_killed_actors.contains(&actor) {
                push_capped(&mut self.script_killed_actors, actor);
            }
        }
        self.script_car_speeds
            .extend(std::mem::take(&mut source.script_car_speeds));
        self.car_tank_hit_counts
            .extend(std::mem::take(&mut source.car_tank_hit_counts));
        self.destroyed_physical_frames
            .extend(std::mem::take(&mut source.destroyed_physical_frames));
        if source.car_damage_visible {
            self.car_damage_visible = true;
            source.car_damage_visible = false;
        }
        if !source.ai_groups_state.groups.is_empty() {
            for group in std::mem::take(&mut source.ai_groups_state.groups) {
                if self.ai_groups_state.get_group(group.id as u32).is_none() {
                    self.ai_groups_state.groups.push(group);
                }
            }
            self.ai_groups_state.last_id = self
                .ai_groups_state
                .last_id
                .max(source.ai_groups_state.last_id);
            self.next_ai_group_id = self.next_ai_group_id.max(source.next_ai_group_id);
        }
        for pair in std::mem::take(&mut source.ai_groups) {
            if !self.ai_groups.contains(&pair) {
                push_capped(&mut self.ai_groups, pair);
            }
        }
        for escape in std::mem::take(&mut source.active_car_escapes) {
            push_capped(&mut self.active_car_escapes, escape);
        }
        self.entity_ai_states
            .extend(std::mem::take(&mut source.entity_ai_states));
        self.blocked_web_nodes
            .extend(std::mem::take(&mut source.blocked_web_nodes));
        if source.script_weather.active {
            self.script_weather = source.script_weather;
            source.script_weather = ScriptWeatherOverride::default();
        }
        self.unbreakable_cars
            .extend(std::mem::take(&mut source.unbreakable_cars));
        for order in std::mem::take(&mut source.tactical_orders) {
            push_capped(&mut self.tactical_orders, order);
        }
        for id in std::mem::take(&mut source.console_text_ids) {
            push_capped(&mut self.console_text_ids, id);
        }
        while let Some(toast) = source.pending_console_toasts.pop_front() {
            self.pending_console_toasts.push_back(toast);
        }
        while let Some(id) = source.pending_console_toast_ids.pop_front() {
            self.pending_console_toast_ids.push_back(id);
        }
        if let Some(active) = source.active_console_toast.take() {
            self.active_console_toast = Some(active);
        }
        if let Some(active) = source.active_console_toast_id.take() {
            self.active_console_toast_id = Some(active);
        }
        if let Some(tag) = source.pending_disk_autosave.take() {
            self.pending_disk_autosave = Some(tag);
        }
    }

    /// Record a frontier once per `(actor, kind)` pair. Returns `true` when
    /// newly recorded.
    pub(super) fn record_frontier(&mut self, frontier: ScriptActorFrontier) -> bool {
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
pub(super) struct LiveMissionScriptDiagnostic {
    pub(super) beeps: usize,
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

/// Adapter forwarding `C_game::ScoreSet`/`ScoreSetOn` updates to the live HUD.
pub(super) struct IndicatorsBonusSink<'a>(pub(super) &'a mut crate::indicators::IndicatorsState);
impl crate::game_housekeeping::HudBonusBackend for IndicatorsBonusSink<'_> {
    fn bonus_set_count(&mut self, count: i32) {
        self.0.bonus_set_count(count);
    }
}

/// Scratch bundle borrowing live script effect outputs from
/// [`MissionScriptTickState`] during one actor-script pass.
#[derive(Default)]
struct ScriptEffectCollectors {
    session_calls: Vec<ActiveSessionCall>,
    waiting_for_use: Vec<DetectorWaitForUseEntry>,
    awakened_detectors: Vec<ActorReferenceId>,
    human_8slot_overrides: Vec<(u32, bool)>,
    sound_fades: Vec<SoundFadeRecord>,
    mission_ended: bool,
    mission_end_status: Option<(i32, i32)>,
    staged_speech_ids: Vec<(Option<ActorReferenceId>, u32)>,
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
    pending_look_orientations: Vec<(ActorReferenceId, ActorReferenceId)>,
    entity_car_moves: Vec<(ActorReferenceId, Option<ActorReferenceId>, i32, bool)>,
    human_can_die: Vec<(Option<ActorReferenceId>, bool)>,
    emitted_particles: Vec<(i32, Option<FrameReferenceId>, i32)>,
    forced_car_seats: Vec<(ActorReferenceId, Option<ActorReferenceId>, i32)>,
    pending_cutscene_commands: std::collections::VecDeque<CutsceneScriptCommand>,
    pending_play_video: Option<String>,
    pending_disk_autosave: Option<String>,
    external_recorder: bool,
    cutscene_playing_flag: bool,
    frame_lm_levels: std::collections::BTreeMap<u32, i32>,
    disabled_coll_frames: std::collections::BTreeSet<u32>,
    human_model_overrides: std::collections::BTreeMap<u32, String>,
    script_killed_actors: Vec<ActorReferenceId>,
    script_car_speeds: std::collections::BTreeMap<u32, f32>,
    car_tank_hit_counts: std::collections::BTreeMap<u32, (i32, i32)>,
    destroyed_physical_frames: std::collections::BTreeSet<u32>,
    car_damage_visible: bool,
    ai_groups_state: crate::ai_groups_follow::AiGroups,
    active_car_escapes: Vec<ScriptCarEscapeOrder>,
    entity_ai_states: std::collections::BTreeMap<u32, (u32, u32, u32)>,
    blocked_web_nodes: std::collections::BTreeSet<u16>,
    script_weather: ScriptWeatherOverride,
    unbreakable_cars: std::collections::BTreeSet<u32>,
    tactical_orders: Vec<(ActorReferenceId, TacticalMoveOrder)>,
    pending_console_toast_ids: std::collections::VecDeque<u32>,
    active_console_toast_id: Option<(u32, u32)>,
    pending_m59: m59_effects::PendingM59WorldEffects,
    m62: m62_setpieces::M62SetpieceState,
    pending_m62: m62_setpieces::PendingM62WorldEffects,
}

impl ScriptEffectCollectors {
    fn m59_refs(&mut self) -> m59_effects::M59StateRefs<'_> {
        m59_effects::M59StateRefs {
            frame_lm_levels: &mut self.frame_lm_levels,
            disabled_coll_frames: &mut self.disabled_coll_frames,
            human_model_overrides: &mut self.human_model_overrides,
            script_killed_actors: &mut self.script_killed_actors,
            script_car_speeds: &mut self.script_car_speeds,
            car_tank_hit_counts: &mut self.car_tank_hit_counts,
            destroyed_physical_frames: &mut self.destroyed_physical_frames,
            car_damage_visible: &mut self.car_damage_visible,
            next_ai_group_id: &mut self.next_ai_group_id,
            ai_groups: &mut self.ai_groups,
            ai_groups_state: &mut self.ai_groups_state,
            active_car_escapes: &mut self.active_car_escapes,
            entity_ai_states: &mut self.entity_ai_states,
            blocked_web_nodes: &mut self.blocked_web_nodes,
            script_weather: &mut self.script_weather,
            unbreakable_cars: &mut self.unbreakable_cars,
            tactical_orders: &mut self.tactical_orders,
            staged_speech_ids: &mut self.staged_speech_ids,
            console_text_ids: &mut self.console_text_ids,
            pending_console_toast_ids: &mut self.pending_console_toast_ids,
            active_console_toast_id: &mut self.active_console_toast_id,
            pending: &mut self.pending_m59,
        }
    }

    fn take_from(state: &mut MissionScriptTickState) -> Self {
        Self {
            session_calls: std::mem::take(&mut state.session_calls),
            waiting_for_use: std::mem::take(&mut state.waiting_for_use),
            awakened_detectors: Vec::new(),
            human_8slot_overrides: std::mem::take(&mut state.human_8slot_overrides),
            sound_fades: std::mem::take(&mut state.sound_fades),
            mission_ended: state.mission_ended,
            mission_end_status: state.mission_end_status,
            staged_speech_ids: std::mem::take(&mut state.staged_speech_ids),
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
            pending_play_video: state.pending_play_video.take(),
            pending_disk_autosave: state.pending_disk_autosave.take(),
            external_recorder: state.external_recorder,
            cutscene_playing_flag: state.cutscene_playing_flag,
            frame_lm_levels: std::mem::take(&mut state.frame_lm_levels),
            disabled_coll_frames: std::mem::take(&mut state.disabled_coll_frames),
            human_model_overrides: std::mem::take(&mut state.human_model_overrides),
            script_killed_actors: std::mem::take(&mut state.script_killed_actors),
            script_car_speeds: std::mem::take(&mut state.script_car_speeds),
            car_tank_hit_counts: std::mem::take(&mut state.car_tank_hit_counts),
            destroyed_physical_frames: std::mem::take(&mut state.destroyed_physical_frames),
            car_damage_visible: state.car_damage_visible,
            ai_groups_state: std::mem::take(&mut state.ai_groups_state),
            active_car_escapes: std::mem::take(&mut state.active_car_escapes),
            entity_ai_states: std::mem::take(&mut state.entity_ai_states),
            blocked_web_nodes: std::mem::take(&mut state.blocked_web_nodes),
            script_weather: state.script_weather,
            unbreakable_cars: std::mem::take(&mut state.unbreakable_cars),
            tactical_orders: std::mem::take(&mut state.tactical_orders),
            pending_console_toast_ids: std::mem::take(&mut state.pending_console_toast_ids),
            active_console_toast_id: state.active_console_toast_id,
            pending_m59: std::mem::take(&mut state.pending_m59),
            m62: std::mem::take(&mut state.m62),
            pending_m62: std::mem::take(&mut state.pending_m62),
        }
    }

    fn restore_into(self, state: &mut MissionScriptTickState) {
        state.session_calls = self.session_calls;
        state.waiting_for_use = self.waiting_for_use;
        state.human_8slot_overrides = self.human_8slot_overrides;
        state.sound_fades = self.sound_fades;
        state.mission_ended = self.mission_ended;
        state.mission_end_status = self.mission_end_status;
        state.staged_speech_ids = self.staged_speech_ids;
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
        state.pending_play_video = self.pending_play_video;
        state.pending_disk_autosave = self.pending_disk_autosave;
        state.cutscene_playing_flag = self.cutscene_playing_flag;
        state.frame_lm_levels = self.frame_lm_levels;
        state.disabled_coll_frames = self.disabled_coll_frames;
        state.human_model_overrides = self.human_model_overrides;
        state.script_killed_actors = self.script_killed_actors;
        state.script_car_speeds = self.script_car_speeds;
        state.car_tank_hit_counts = self.car_tank_hit_counts;
        state.destroyed_physical_frames = self.destroyed_physical_frames;
        state.car_damage_visible = self.car_damage_visible;
        state.ai_groups_state = self.ai_groups_state;
        state.active_car_escapes = self.active_car_escapes;
        state.entity_ai_states = self.entity_ai_states;
        state.blocked_web_nodes = self.blocked_web_nodes;
        state.script_weather = self.script_weather;
        state.unbreakable_cars = self.unbreakable_cars;
        state.tactical_orders = self.tactical_orders;
        state.pending_console_toast_ids = self.pending_console_toast_ids;
        state.active_console_toast_id = self.active_console_toast_id;
        state.pending_m59 = self.pending_m59;
        state.m62 = self.m62;
        state.pending_m62 = self.pending_m62;
    }
}

/// Live [`RuntimeBackend`] over `MissionLoadSession`'s actual owners, matching
/// [`super::SessionProgramEffects`] exhaustively so every gameplay effect
/// reaches its authoritative session owner.
struct LiveScriptProgramEffects<'a> {
    objects: super::script_objects::ObjectOwners<'a>,
    presentation: presentation::PresentationOwners<'a>,
    vehicles: super::game_tick::script_vehicle::ScriptVehicleOwners<'a>,
    game: &'a mut GameInlineState,
    police: &'a mut crate::police_state::PoliceGameInitState,
    ai_police: &'a mut crate::ai_manager::AiPoliceNastenka,
    actions: ActionOwners<'a>,
    indicators: Option<&'a mut crate::indicators::IndicatorsState>,
    mission_counters: &'a mut crate::mission_actor_lists::MissionCounterState,
    collectors: &'a mut ScriptEffectCollectors,
    m62_bridge: Option<m62_setpieces::SharedM62LookupBridge>,
}

/// Exhaustive storage-only [`RuntimeEffect`] variants matching
/// `SessionProgramEffects` that require no live gameplay side effects.
macro_rules! storage_only_effects {
    () => {
        RuntimeEffect::AllocateWorkingSource(_)
            | RuntimeEffect::ReleaseWorkingSource
            | RuntimeEffect::AllocateScalar
            | RuntimeEffect::ConvertScalar
            | RuntimeEffect::AllocateName
            | RuntimeEffect::ConvertNameRegister
            | RuntimeEffect::ReleaseName(_)
            | RuntimeEffect::AllocatePair
            | RuntimeEffect::ConvertPair(_)
            | RuntimeEffect::ReleasePair(_)
            | RuntimeEffect::AllocateQuad
            | RuntimeEffect::ConvertQuad(_)
            | RuntimeEffect::ReleaseQuad(_)
            | RuntimeEffect::AllocateActState
            | RuntimeEffect::ConvertActStateActor
            | RuntimeEffect::ConvertActState
            | RuntimeEffect::ReleaseActState(_)
            | RuntimeEffect::AllocateBlock
            | RuntimeEffect::ReleaseBlock(_)
            | RuntimeEffect::AllocateIfFlt
            | RuntimeEffect::ConvertIfFlt(_)
            | RuntimeEffect::ReleaseIfFlt(_)
            | RuntimeEffect::AllocateEvent
            | RuntimeEffect::ConvertEventId
            | RuntimeEffect::ConvertEventExtra
            | RuntimeEffect::ReleaseEvent(_)
            | RuntimeEffect::AllocateSetEvent
            | RuntimeEffect::ConvertSetEventRegister
            | RuntimeEffect::ConvertSetEventId
            | RuntimeEffect::ReleaseSetEvent(_)
            | RuntimeEffect::AllocateDetectorSignal
            | RuntimeEffect::ConvertDetectorSignalRegister
            | RuntimeEffect::ReleaseDetectorSignal(_)
            | RuntimeEffect::AllocateGetActorsDist
            | RuntimeEffect::ConvertGetActorsDist(_)
            | RuntimeEffect::AllocateHumanProperty
            | RuntimeEffect::ConvertHumanProperty(_)
            | RuntimeEffect::ReleaseHumanProperty(_)
            | RuntimeEffect::ReleaseGetActorsDist(_)
            | RuntimeEffect::AllocateHumanTalk
            | RuntimeEffect::ConvertHumanTalk(_)
            | RuntimeEffect::ReleaseHumanTalk(_)
            | RuntimeEffect::AllocateEndOfMission
            | RuntimeEffect::ConvertEndOfMission(_)
            | RuntimeEffect::ReleaseEndOfMission(_)
            | RuntimeEffect::AllocateChangeMission
            | RuntimeEffect::ReleaseChangeMission(_)
            | RuntimeEffect::AllocateRemaining(_)
            | RuntimeEffect::ConvertRemaining(_)
            | RuntimeEffect::ReleaseRemaining(_)
            | RuntimeEffect::AllocateFlow
            | RuntimeEffect::ConvertFlowOperand(_)
            | RuntimeEffect::ReleaseFlow(_)
            | RuntimeEffect::AllocateRecords(_)
            | RuntimeEffect::ReleaseOldRecordBacking
            | RuntimeEffect::ReleaseScalar(_)
            | RuntimeEffect::ReleaseActors
            | RuntimeEffect::ReleaseFrames
            | RuntimeEffect::AllocateActors(_)
            | RuntimeEffect::AllocateFrames(_)
            | RuntimeEffect::AllocateFloats(_)
            | RuntimeEffect::ReleaseFloats
    };
}

impl LiveScriptProgramEffects<'_> {
    fn hud(&mut self) -> Result<&mut crate::indicators::IndicatorsState, String> {
        self.indicators
            .as_deref_mut()
            .ok_or_else(|| "session mafiaIndicators unavailable".to_string())
    }

    fn write_float_register(fields: &mut RuntimeView<'_>, register: usize, value: f32) {
        if let Some(bank) = fields.floats.as_mut() {
            if let Some(slot) = bank.get_mut(register) {
                *slot = value;
            }
        }
    }

    fn decode_bounded_lossy(bytes: &[u8], len: usize) -> String {
        let n = len.min(bytes.len());
        String::from_utf8_lossy(&bytes[..n]).into_owned()
    }

    fn upsert_entity_look_target(
        &mut self,
        actor: ActorReferenceId,
        target: Option<ScriptLookTarget>,
    ) {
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
    }

    fn reject_world_required_effect(effect: RuntimeEffect) -> Result<(), String> {
        use RuntimeEffect::*;
        match effect {
            EntityAction { .. } => Err("entity action requires the mission world".into()),
            MissionStack(_) => Err("script stack requires the mission world".into()),
            SceneObject(_) => Err("script object requires the mission world".into()),
            Presentation(_) => Err("script presentation requires the mission world".into()),
            UseLightCache => Err("light cache requires the mission world".into()),
            SetCityTrafficVisible(_) => {
                Err("traffic visibility requires the mission world".into())
            }
            DetectorWaitForUse { .. } => Err("detector use requires the mission world".into()),
            FrameSetPos { .. } => Err("FRM_SETPOS requires the mission world".into()),
            ChangeMission { .. } => Err("mission transition requires the mission world".into()),
            LoadDifferences { path, path_len } => Err(format!(
                "LOADDIFFERENCES {:?} requires a live detector session",
                String::from_utf8_lossy(&path[..usize::from(path_len).min(path.len())])
            )),
            Vehicle(_) => Err("script vehicle requires the mission world".into()),
            _ => Err("unexpected effect routed to world-required handler".into()),
        }
    }

    fn handle_stream_effect(
        &mut self,
        fields: &mut RuntimeView<'_>,
        effect: RuntimeEffect,
    ) -> Result<(), String> {
        use RuntimeEffect::*;
        match effect {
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
                Self::write_float_register(fields, register, show_id as f32);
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
            _ => return Err("unexpected effect routed to stream handler".into()),
        }
        Ok(())
    }

    fn handle_hud_and_timer_effect(
        &mut self,
        fields: &mut RuntimeView<'_>,
        effect: RuntimeEffect,
    ) -> Result<(), String> {
        use RuntimeEffect::*;
        match effect {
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
            TimerOff => {
                self.game.timer_off();
                self.hud()?.remove_flags(crate::indicators::INDF_TIMER);
            }
            TimerGetInterval(register) => {
                let hud = self.hud()?;
                let value = if hud.is_shown(crate::indicators::INDF_TIMER) {
                    hud.timer_get_interval() as f32
                } else {
                    0.0
                };
                Self::write_float_register(fields, register, value);
            }
            TimerSetInterval(interval) => {
                let hud = self.hud()?;
                if hud.is_shown(crate::indicators::INDF_TIMER) {
                    hud.timer_set_interval(interval);
                }
            }
            HudFadeInOut(on, time) => self.hud()?.fade_in_out(on, time, 0),
            HudPlayerLives(lives) => self.hud()?.player_set_lives(lives),
            HudWingmanName(slot, name) => self.hud()?.player_set_wingman_name(slot, name),
            HudWingmanLives(slot, lives) => self.hud()?.player_set_wingman_lives(slot, lives),
            HudAddFlags(flags) => self.hud()?.add_flags(flags),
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
            SetCompass { enabled, target } => {
                self.presentation
                    .set_compass(self.indicators.as_deref_mut(), enabled, target)?;
            }
            _ => return Err("unexpected effect routed to HUD/timer handler".into()),
        }
        Ok(())
    }

    fn handle_freeride_score_effect(
        &mut self,
        fields: &mut RuntimeView<'_>,
        effect: RuntimeEffect,
    ) -> Result<(), String> {
        use RuntimeEffect::*;
        match effect {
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
                Self::write_float_register(fields, register, score);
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
            _ => return Err("unexpected effect routed to freeride score handler".into()),
        }
        Ok(())
    }

    fn handle_police_effect(
        &mut self,
        fields: &mut RuntimeView<'_>,
        effect: RuntimeEffect,
    ) -> Result<(), String> {
        use RuntimeEffect::*;
        match effect {
            PoliceManagerOn {
                arrest_text,
                unknown2,
            } => {
                self.police.apply_set_active(true, arrest_text, unknown2);
            }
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
                    Self::write_float_register(fields, float_register, 1.0);
                }
            }
            GetPoliceCrashTime {
                human,
                float_register,
            } => {
                let time = self.police.crash_time_for_human(human) as f32;
                Self::write_float_register(fields, float_register, time);
            }
            GetPoliceFireTime {
                human,
                float_register,
            } => {
                let time = self.police.fire_time_for_human(human) as f32;
                Self::write_float_register(fields, float_register, time);
            }
            GetPoliceHumanState {
                human,
                float_register,
            } => {
                let state = self.police.status_for_human(human) as f32;
                Self::write_float_register(fields, float_register, state);
            }
            _ => return Err("unexpected effect routed to police handler".into()),
        }
        Ok(())
    }

    fn handle_mission_and_game_effect(
        &mut self,
        fields: &mut RuntimeView<'_>,
        effect: RuntimeEffect,
    ) -> Result<(), String> {
        use RuntimeEffect::*;
        match effect {
            SetNightMission(value) => self.game.set_night_mission(value),
            DisableAnimPreload => self.game.set_anim_preload(false),
            RegisterEvent(kind, actor, event) => {
                self.game.register_script_event(kind, actor, event)
            }
            AutoSaveGame {
                slot,
                full,
                message,
            } => {
                if self.game.save_game_from_script(slot, full, message) {
                    let kind = if full {
                        "autosavegamefull"
                    } else {
                        "autosavegame"
                    };
                    self.collectors.pending_disk_autosave = Some(format!("{kind}:{slot}"));
                }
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
            WeatherPrepareBuffer(value) => {
                self.game.set_weather_buffer(value);
            }
            GetLastSaveNum(register) => {
                let num = self.game.autosave_state.savegame.number as f32;
                Self::write_float_register(fields, register, num);
            }
            InventoryWritten(actor) => {
                if self.game.get_player() == Some(actor) {
                    self.vehicles.gameplay.bind_player_inventory(actor);
                }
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
            GetMissionNumber(register) => {
                let number = self.mission_counters.get_mission_number() as f32;
                Self::write_float_register(fields, register, number);
            }
            SetMissionNumber(number) => {
                self.mission_counters.set_mission_number(number);
            }
            EndOfMission {
                status, text_id, ..
            } => {
                self.collectors.mission_ended = true;
                self.collectors.mission_end_status = Some((status, text_id));
                self.vehicles
                    .gameplay
                    .finish_script_mission(self.game, status != 0);
            }
            DebugText { text, len, .. } => {
                push_capped(
                    &mut self.collectors.debug_messages,
                    Self::decode_bounded_lossy(&text, len as usize),
                );
            }
            ModelStopAnim(frame) => {
                self.presentation.remove_animation_model(frame)?;
                push_capped(&mut self.collectors.stopped_model_anims, frame);
            }
            _ => return Err("unexpected effect routed to mission/game handler".into()),
        }
        Ok(())
    }

    fn handle_entity_and_human_effect(&mut self, effect: RuntimeEffect) -> Result<(), String> {
        use RuntimeEffect::*;
        match effect {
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
            }
            HumanTalk {
                actor, speech_id, ..
            } => {
                push_capped(&mut self.collectors.staged_speech_ids, (actor, speech_id));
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
            EntityLookTo { actor, target } => {
                self.upsert_entity_look_target(actor, target);
                if target.is_none() {
                    return Err("unresolved LOOKTO target".into());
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
                self.upsert_entity_look_target(actor, look_target);
                if let Some(t) = target {
                    self.collectors.pending_look_orientations.push((actor, t));
                }
            }
            _ => return Err("unexpected effect routed to entity/human handler".into()),
        }
        Ok(())
    }

    fn handle_cutscene_and_dialog_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
    ) -> Result<(), String> {
        use RuntimeEffect::*;
        match effect {
            Film(command) => self.vehicles.gameplay.cutscene_host.execute_film(
                command,
                fields,
                self.game,
                self.objects.game_lists,
                self.vehicles.installation,
            )?,
            PlayAviIntro => {
                self.collectors.pending_play_video = Some("intro".to_string());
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
                let name = Self::decode_bounded_lossy(&name, name_len as usize);
                push_cutscene_command(
                    &mut self.collectors.pending_cutscene_commands,
                    CutsceneScriptCommand::AddActor { actor, name },
                );
            }
            RecLoad { name, name_len } => {
                let name = Self::decode_bounded_lossy(&name, name_len as usize);
                push_cutscene_command(
                    &mut self.collectors.pending_cutscene_commands,
                    CutsceneScriptCommand::Load { name },
                );
                self.collectors.cutscene_playing_flag = true;
            }
            RecLoadFull { name, name_len } => {
                let name = Self::decode_bounded_lossy(&name, name_len as usize);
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
            _ => return Err("unexpected effect routed to cutscene/dialog handler".into()),
        }
        Ok(())
    }

    fn handle_m59_effect(
        &mut self,
        fields: &mut RuntimeView<'_>,
        effect: RuntimeEffect,
    ) -> Result<(), String> {
        let mut m59 = self.collectors.m59_refs();
        m59_effects::handle_m59_effect(
            fields,
            effect,
            &mut m59,
            &mut self.presentation,
            &mut self.vehicles,
            self.game,
            self.police,
            self.ai_police,
            &mut self.actions,
            self.indicators.as_deref_mut(),
        )?;
        Ok(())
    }

    fn handle_m62_effect(&mut self, effect: RuntimeEffect) -> Result<(), String> {
        m62_setpieces::handle_m62_effect(
            effect,
            &mut self.collectors.m62,
            &mut self.collectors.pending_m62,
            self.m62_bridge.as_ref(),
            &mut self.vehicles,
            self.game,
            self.ai_police,
            self.indicators.as_deref_mut(),
        )?;
        Ok(())
    }
}

impl RuntimeBackend for LiveScriptProgramEffects<'_> {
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

    fn supports_scripted_death(&self) -> bool {
        true
    }

    fn supports_difference_loading(&self) -> bool {
        true
    }

    fn supports_recording_session(&self) -> bool {
        !self.collectors.external_recorder
    }

    fn supports_car_explosion_session(&self) -> bool {
        true
    }

    fn suspended_session_command(&self, actor: ActorReferenceId) -> Option<SessionCommand> {
        self.collectors
            .session_calls
            .iter()
            .rev()
            .find(|call| call.command.issuer() == actor)
            .filter(|call| !call.entered_death)
            .map(|call| call.command)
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
        match self.actions.apply_control(
            world,
            arena,
            &mut self.vehicles,
            self.game.act_state_changed_mut(),
            command,
        )? {
            Some(ControlUpdate::DetectorUsed(actor)) => {
                self.collectors
                    .waiting_for_use
                    .retain(|entry| entry.actor != actor);
                self.collectors.awakened_detectors.push(actor);
            }
            Some(ControlUpdate::LocksCleared(actor)) => {
                // Earlier LOCKSTATE commands must not restore the old lock at
                // the end of the pass. Later commands can still install one.
                self.collectors
                    .pending_entity_locks
                    .retain(|entry| entry.0 != actor);
            }
            None => {}
        }
        Ok(())
    }

    fn execute_script_drive(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        owner: ActorReferenceId,
        car: ActorReferenceId,
        order: crate::original_program::ScriptDriveOrder,
    ) -> Result<crate::original_program::ScriptDriveStatus, String> {
        self.actions.drive(
            world,
            arena,
            &mut self.vehicles,
            self.indicators.as_deref_mut(),
            owner,
            car,
            order,
        )
    }

    fn check_script_car_use(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        actor: ActorReferenceId,
        pc: u32,
        request: crate::original_program::ScriptCarUse,
    ) -> Result<crate::original_program::ScriptCarStep, String> {
        self.actions
            .check_car_use(world, arena, self.vehicles.gameplay, actor, pc, request)
    }

    fn execute_entity_action(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        actor: ActorReferenceId,
        pc: u32,
        action: crate::original_program::ScriptEntityAction,
    ) -> Result<(), String> {
        super::game_tick::script_actions::install(
            world,
            arena,
            &mut self.actions,
            self.vehicles.collision,
            actor,
            pc,
            action,
        )?;
        if let crate::original_program::ScriptEntityAction::Talk {
            speaker, speech_id, ..
        } = action
        {
            push_capped(
                &mut self.collectors.staged_speech_ids,
                (Some(speaker), speech_id),
            );
        }
        Ok(())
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

    fn execute_recording(
        &mut self,
        world: crate::original_program::ScriptObjectWorld<'_>,
        fields: RuntimeView<'_>,
        command: RuntimeEffect,
    ) -> Result<(), String> {
        let autosaves_before = self.game.autosave_log().saves.len();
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
        if let Some(video) = self
            .vehicles
            .gameplay
            .mission_scripts
            .take_pending_play_video()
        {
            self.collectors.pending_play_video = Some(video);
        }
        if let Some(tag) = self
            .vehicles
            .gameplay
            .mission_scripts
            .take_pending_disk_autosave()
        {
            self.collectors.pending_disk_autosave = Some(tag);
        } else if self.game.autosave_log().saves.len() > autosaves_before {
            if let Some(last) = self.game.autosave_log().saves.last() {
                let kind = if last.full {
                    "autosavegamefull"
                } else {
                    "autosavegame"
                };
                self.collectors.pending_disk_autosave =
                    Some(format!("{kind}:{}", last.head.number));
            }
        }
        self.collectors.cutscene_playing_flag = self.vehicles.gameplay.cutscene_host.is_playing();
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
        let completed_fade = match command {
            crate::original_program::ScriptPresentationCommand::SoundFade(fade)
                if fade.finished(*fields.command_time) =>
            {
                Some(fade)
            }
            _ => None,
        };
        let animation =
            if let crate::original_program::ScriptPresentationCommand::EntityPlayAnim(actor) =
                command
            {
                let (name, _, simple) = fields.entity_animation()?;
                Some((actor, name, simple))
            } else {
                None
            };
        self.presentation.execute(
            world,
            self.game,
            self.vehicles.camera,
            self.indicators.as_deref_mut(),
            fields,
            command,
            || {
                if self.collectors.external_recorder {
                    self.collectors.cutscene_playing_flag
                } else {
                    self.vehicles.gameplay.cutscene_host.is_playing()
                }
            },
        )?;
        if let crate::original_program::ScriptPresentationCommand::EmitParticle {
            parent,
            effect_index,
            result_reg,
        } = command
        {
            push_capped(
                &mut self.collectors.emitted_particles,
                (effect_index, Some(parent), result_reg),
            );
        }
        if let Some(fade) = completed_fade {
            push_capped(&mut self.collectors.sound_fades, fade);
        }
        if let Some((actor, name, simple)) = animation {
            push_capped(
                &mut self.collectors.entity_anims,
                (actor, String::from_utf8_lossy(name).into_owned(), simple),
            );
        }
        Ok(())
    }

    fn execute_vehicle(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut crate::model_loading::ModelArena,
        command: crate::original_program::ScriptVehicleCommand,
    ) -> Result<(), String> {
        // Retain the request diagnostic separately from actual occupancy.
        if let crate::original_program::ScriptVehicleCommand::ForceSeat {
            human: Some(human),
            car,
            seat,
        } = command
        {
            let requests = &mut self.collectors.forced_car_seats;
            if let Some(entry) = requests.iter_mut().find(|(h, _, _)| *h == human) {
                *entry = (human, car, seat);
            } else {
                push_capped(requests, (human, car, seat));
            }
        }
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
            &mut self.collectors.waiting_for_use,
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

    fn supports_cutscene_and_dialog_effects(&self) -> bool {
        true
    }

    fn particles_option(&self) -> Option<i32> {
        Some(self.objects.options.get_particles())
    }

    fn cutscene_is_playing(&self) -> bool {
        if self.collectors.external_recorder {
            self.collectors.cutscene_playing_flag
        } else {
            self.vehicles.gameplay.cutscene_host.is_playing()
        }
    }

    fn effect(
        &mut self,
        mut fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&ScalarParameter>,
    ) -> Result<(), String> {
        use RuntimeEffect::*;
        match effect {
            effect @ (EntityAction { .. }
            | MissionStack(_)
            | SceneObject(_)
            | Presentation(_)
            | UseLightCache
            | SetCityTrafficVisible(_)
            | DetectorWaitForUse { .. }
            | FrameSetPos { .. }
            | ChangeMission { .. }
            | LoadDifferences { .. }
            | Vehicle(_)) => Self::reject_world_required_effect(effect),
            effect @ (PlayStream(_)
            | CreateStream { .. }
            | PauseStream(_)
            | StopStream(_)
            | DestroyStream(_)
            | FadeStream { .. }
            | LoopStream { .. }) => self.handle_stream_effect(&mut fields, effect),
            effect @ (TimerOn(..)
            | TimerOff
            | TimerGetInterval(_)
            | TimerSetInterval(_)
            | HudFadeInOut(..)
            | HudPlayerLives(_)
            | HudWingmanName(..)
            | HudWingmanLives(..)
            | HudAddFlags(_)
            | HudEnableMap(_)
            | PmShowSymbol(_)
            | PmShowProgress(_)
            | PmSetProgress(_)
            | SetCompass { .. }) => self.handle_hud_and_timer_effect(&mut fields, effect),
            effect @ (FreerideScoreOn(_)
            | FreerideScoreSet(_)
            | FreerideScoreGet(_)
            | FreerideScoreAdd(_)) => self.handle_freeride_score_effect(&mut fields, effect),
            effect @ (PoliceManagerOn { .. }
            | PoliceManagerAdd { .. }
            | PoliceManagerDel(_)
            | PoliceManagerSetSpeed { .. }
            | GetPoliceHumanStatusBit { .. }
            | GetPoliceCrashTime { .. }
            | GetPoliceFireTime { .. }
            | GetPoliceHumanState { .. }) => self.handle_police_effect(&mut fields, effect),
            effect @ (SetNightMission(_)
            | DisableAnimPreload
            | RegisterEvent(..)
            | AutoSaveGame { .. }
            | ClearDifferences
            | CityMusicPaused(_)
            | MissionObjectivesAdd(_)
            | MissionObjectivesRemove(_)
            | MissionObjectivesClear
            | IntroSubtitleAdd(..)
            | SubtitleAdd(_)
            | SetMissionNameId(_)
            | GetActivePlayer(_)
            | WeatherPrepareBuffer(_)
            | GetLastSaveNum(_)
            | InventoryWritten(_)
            | RacingMission6Init { .. }
            | GetMissionNumber(_)
            | SetMissionNumber(_)
            | EndOfMission { .. }
            | DebugText { .. }
            | ModelStopAnim(_)) => self.handle_mission_and_game_effect(&mut fields, effect),
            effect @ (HumanSet8Slot { .. }
            | HumanTalk { .. }
            | EntityMove { .. }
            | EntityLockState { .. }
            | EntityLookTo { .. }
            | EntityMoveToCar { .. }
            | HumanCanDie { .. }
            | HumanLookToActor { .. }) => self.handle_entity_and_human_effect(effect),
            effect @ (Film(_)
            | PlayAviIntro
            | RecClear
            | RecAddActor { .. }
            | RecLoad { .. }
            | RecLoadFull { .. }
            | RecUnload
            | DialogBegin { .. }
            | DialogEnd
            | DialogCamSwitch { .. }) => self.handle_cutscene_and_dialog_effect(fields, effect),
            effect @ (WeatherReset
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
            | EntityGroupNew { .. }
            | EntityGroupAdd { .. }
            | EntityGroupAddCar { .. }
            | EntityGroupChcipniHajzle { .. }
            | ConsoleAddText(_)) => self.handle_m59_effect(&mut fields, effect),
            effect @ (SetpieceOp { .. }
            | SetNpcKillEvent { .. }
            | RemoteRegisterWrite { .. }
            | PhObjImpuls { .. }) => self.handle_m62_effect(effect),
            storage_only_effects!() => Ok(()),
        }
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

/// Scripts stored without a name are identifiable by their live owner.
pub(super) fn program_frame_name<'a>(
    world: &ActorWorld,
    arena: &'a ModelArena,
    actor: ActorReferenceId,
) -> Option<&'a [u8]> {
    let frame = world.state(actor).ok()?.frame_id()?;
    let key = crate::frame_transform::FrameKey(frame.identity());
    if arena.lookup_reference(key) != frame {
        return None;
    }
    let bytes = arena.frame_name_or_empty(key).ok()?;
    bytes
        .split(|&b| b == 0)
        .next()
        .filter(|name| !name.is_empty())
}

/// Borrow an actor's embedded program for read-only inspection.
pub(super) fn actor_embedded_program(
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
    let (report, elapsed) = tick_mission_script_actors(session, state, dt_ms, None)?;
    session.drain_pending_city_caching_ticks(state);
    if let Some(elapsed) = elapsed {
        finish_script_tick(session, elapsed)?;
    }
    Ok(report)
}

/// The live host must return the script owners and resolve TickShoot before
/// the HUD can dispatch a timeout. Standalone script ticks have no round.
pub(super) fn tick_mission_script_actors(
    session: &mut MissionLoadSession,
    state: &mut MissionScriptTickState,
    dt_ms: u32,
    player: Option<PlayerActionEvents>,
) -> Result<(MissionScriptTickReport, Option<u32>), String> {
    session.open_terminal_guard()?;
    session.gameplay_tick.cutscene_host.check_recording()?;

    if session.phase != MissionLoadPhase::PrefixComplete
        || session.loader.is_none()
        || session.scene.is_none()
    {
        return Ok((MissionScriptTickReport::default(), None));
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
            let autosaves_before = session.game_inline.autosave_log().saves.len();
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
            let saves = &session.game_inline.autosave_log().saves;
            if saves.len() > autosaves_before {
                if let Some(last) = saves.last() {
                    let kind = if last.full {
                        "autosavegamefull"
                    } else {
                        "autosavegame"
                    };
                    state.pending_disk_autosave = Some(format!("{kind}:{}", last.head.number));
                }
            }
        }
    }

    // A failed recording during GameInitStart must stop this frame before
    // an independent actor program can advance the mission.
    session.gameplay_tick.cutscene_host.check_recording()?;
    // GameInitStart may have run while the tick state was borrowed out.
    state.compass_target = session.player_statics.navi_frame();
    if let Some(video) = session
        .gameplay_tick
        .mission_scripts
        .take_pending_play_video()
    {
        state.pending_play_video = Some(video);
    }
    state.absorb_global_init_m59(&mut session.gameplay_tick.mission_scripts);
    state.absorb_global_init_m62(&mut session.gameplay_tick.mission_scripts);
    if session.script_menu.is_open() {
        report.total_isolated_actors = state.frontiers.len();
        report.game_time_ms = session.game_inline.get_game_time();
        return Ok((report, None));
    }
    let frame = state.suspended_pass.as_ref().map_or(
        ScriptFrame {
            dt_ms: dt_ms.clamp(SCRIPT_TICK_MIN_MS, SCRIPT_TICK_MAX_MS),
            player,
        },
        |paused| paused.frame,
    );
    if native_precision::current_precision().is_some() {
        tick_actor_scripts_inner(session, state, &mut report, &mut diagnostic, frame)?;
    } else {
        Pc24PrecisionState::run_owner(
            session,
            |s| &mut s.precision,
            |s| tick_actor_scripts_inner(s, state, &mut report, &mut diagnostic, frame),
        )?;
    }

    let elapsed = (!session.script_menu.is_open()).then_some(frame.dt_ms);
    Ok((report, elapsed))
}

fn begin_actor_pass(
    session: &mut MissionLoadSession,
    state: &mut MissionScriptTickState,
    report: &mut MissionScriptTickReport,
    dt_ms: u32,
) -> Result<(), String> {
    // Step 1: On the first gameplay tick, compile any fresh entity/detector
    // embedded programs that have not already been initialized by
    // `ActorsGameInit`, isolating any compile frontier per actor.
    if !state.bootstrapped {
        let allow_fresh_detectors = !session.actors_game_init_entered;
        bootstrap_actor_programs(session, state, report, allow_fresh_detectors)?;
        if session.actor_lists.needs_mission_init() {
            session.rebuild_actor_lists_from_mission()?;
        }
        state.bootstrapped = true;
    }

    // Step 2: Advance the live session game clock once per gameplay tick
    // (`C_game::Tick` `0x5a51c0`: `game_time += time; game_frames++; init_frames++;`).
    session.tick_script_models(dt_ms)?;
    session.game_inline.advance_tick_counters(dt_ms);
    state.tick_count = state.tick_count.saturating_add(1);
    // Tick previously active objects once. An OPEN in this pass publishes
    // its motion immediately and the first angle change is on the next pass.
    session.tick_mission_objects(dt_ms)?;
    session.refresh_script_patrol();

    // Step 3: Execute one bounded pass in C_game's active list order.
    report.budget_remaining = PER_TICK_SCRIPT_DISPATCH_BUDGET;
    let loader = session
        .loader
        .as_mut()
        .ok_or_else(|| "mission script tick: mission loader unavailable".to_string())?;
    let world = &mut loader.content.actors.world;

    // UseDetector advances the parked command before this pass. Keep the
    // awakened actors out of dispatch until ChangeActState has run below.
    for actor in std::mem::take(&mut state.pending_detector_uses) {
        if !state.is_waiting_for_use(actor)
            || state.is_actor_paused(actor, ActorProgramKind::Detector)
        {
            continue;
        }
        session.gameplay_tick.retire_detector_prompt(actor);
        match world.use_waiting_detector(
            actor,
            &mut session.using_object,
            session.game_inline.act_state_changed_mut(),
        ) {
            Ok(true) => {
                state.waiting_for_use.retain(|entry| entry.actor != actor);
                state.pending_detector_uses.push(actor);
            }
            Ok(false) => {}
            Err(reason) => {
                let (stage, program_counter, opcode) = inspect_program_frontier(
                    actor_embedded_program(world, actor, ActorProgramKind::Detector),
                    RuntimeStage::ProcessInterrupted,
                );
                if state.record_frontier(ScriptActorFrontier {
                    actor,
                    kind: ActorProgramKind::Detector,
                    stage,
                    program_counter,
                    opcode,
                    reason,
                }) {
                    report.newly_isolated_actors += 1;
                }
            }
        }
    }

    Ok(())
}

fn tick_actor_scripts_inner(
    session: &mut MissionLoadSession,
    state: &mut MissionScriptTickState,
    report: &mut MissionScriptTickReport,
    diagnostic: &mut LiveMissionScriptDiagnostic,
    frame: ScriptFrame,
) -> Result<(), String> {
    if let Some(paused) = &state.suspended_pass {
        report.budget_remaining = paused.remaining;
    } else {
        begin_actor_pass(session, state, report, frame.dt_ms)?;
    }
    dispatch_actor_programs(session, state, report, diagnostic, ScriptPass::Tick(frame))?;
    if state.suspended_pass.is_none() {
        finish_actor_pass(session, state, report, frame.dt_ms)?;
    }

    state.diagnostic_beeps = state.diagnostic_beeps.saturating_add(diagnostic.beeps);
    report.total_isolated_actors = state.frontiers.len();
    report.game_time_ms = session.game_inline.get_game_time();
    report.staged_objectives = session.game_inline.objectives().len();
    report.staged_subtitles = session.game_inline.subtitles().len();
    report.staged_autosaves = session.game_inline.autosave_log().saves.len();
    report.diagnostic_beeps = report.diagnostic_beeps.saturating_add(diagnostic.beeps);
    Ok(())
}

fn finish_actor_pass(
    session: &mut MissionLoadSession,
    state: &mut MissionScriptTickState,
    report: &mut MissionScriptTickReport,
    dt_ms: u32,
) -> Result<(), String> {
    // mafia-re 2a0d9f5 game/mission/game.cpp:1987-1998.
    if session.game_inline.take_clear_diff_data() {
        session.clear_script_differences()?;
    }
    state.pending_detector_uses.clear();
    session.script_menu.finish_actor_pass()?;
    session.tick_script_actions(state, report, dt_ms);

    // Step 4: Synchronize `C_game::ChangeActState` if any script toggled an
    // actor's `ACTSTATE_*` word during this tick.
    synchronize_actor_lists(session);
    session.retire_public_physics()?;
    // The executing pass can own the wait list outside gameplay_tick.
    // A former detector on a box must leave that list as well as the grid.
    if !session.game_lists.removed_box_actors.is_empty() {
        state
            .waiting_for_use
            .retain(|entry| !session.game_lists.removed_box_actors.contains(&entry.actor));
    }
    session.retire_box_actors()?;
    session.tick_script_police(dt_ms);

    // One session pass for all reached presentation commands, regardless
    // of the number of programs that ran or hit frontiers this frame.
    session.tick_script_presentation(dt_ms)
}

pub(super) fn finish_script_tick(
    session: &mut MissionLoadSession,
    dt_ms: u32,
) -> Result<(), String> {
    // GameLoopSingle returns on an exit before the HUD tick.
    // A timeout can only wake a sleeping actor at the next list update.
    // mafia-re 2a0d9f5 game/Main.cpp:558-601, game/mission/Mission.cpp:574-575.
    if session.game_inline.mission_end() != 1 && !session.script_menu.is_open() {
        session.tick_script_indicators(dt_ms)?;
    }
    // Let all scripts in the pass publish their garage commands and final
    // mission status before the host reads the destination or presents a diff.
    session.update_mission_garage()?;

    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PlayerActionEvents {
    pub actor: ActorReferenceId,
    pub fired: bool,
    pub horn: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ScriptFrame {
    dt_ms: u32,
    player: Option<PlayerActionEvents>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SuspendedActorPass {
    frame: ScriptFrame,
    next: usize,
    remaining: usize,
    actor: ActorReferenceId,
    kind: ActorProgramKind,
    budget: DispatchBudget,
    ticket: ScriptMenuTicket,
}

#[derive(Clone, Copy)]
enum ScriptPass {
    Tick(ScriptFrame),
    Death {
        actor: ActorReferenceId,
        allowance: usize,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ActiveSessionCall {
    command: SessionCommand,
    allowance: usize,
    entered_death: bool,
}

struct SessionCaller {
    actor: ActorReferenceId,
    kind: ActorProgramKind,
    budget: DispatchBudget,
    command: SessionCommand,
    /// Death's initial Process suspended before the mandatory CallProcess.
    death_process_pending: bool,
}

/// Keep the original iteration order when Hit re-enters the VM. Never
/// restart a completed actor, or recheck activation halfway through AI.
#[derive(Default)]
struct ScriptPassCursor {
    next: usize,
    menu_return: Option<SuspendedActorPass>,
    player: Option<PlayerActionEvents>,
    returning: Option<(SessionCaller, Result<(), String>)>,
}

/// A dying entity cannot wait for the next ordinary actor pass. Borrow the
/// same VM, effects, and dispatch budget without ticking the game clock, other
/// actors, pending detector uses or active orders again.
pub(super) fn dispatch_death_event(
    session: &mut MissionLoadSession,
    state: &mut MissionScriptTickState,
    report: &mut MissionScriptTickReport,
    actor: ActorReferenceId,
) -> Result<(), String> {
    let kind = ActorProgramKind::Entity;
    let world = &mut session
        .loader
        .as_mut()
        .ok_or("missing death event world")?
        .content
        .actors
        .world;
    let Some(runtime) = actor_embedded_program(world, actor, kind).and_then(CProgram::runtime)
    else {
        return Ok(());
    };
    if state.is_actor_paused(actor, kind)
        || !crate::original_program::program_is_event_id(
            &runtime.instructions,
            crate::program_cutscene_effects::EVENT_DEATH,
        )
        .0
    {
        return Ok(());
    }
    let mut allowance = PER_ACTOR_SCRIPT_DISPATCH_BUDGET;
    if let Some(call) = state
        .session_calls
        .iter_mut()
        .rev()
        .find(|call| call.command.issuer() == actor)
        .filter(|call| !call.entered_death)
    {
        // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:7957-7964,
        // game/mission/C_program.cpp:2798-2825,3767-3775.
        // The live hit owner settles a lethal reaction immediately. For a
        // dying issuer, make the completed command's successor the return
        // address before SetEvent. Otherwise a RETURN (or Busy) could issue
        // the destructive command again.
        // A callback on this same actor inherits its already charged cap.
        // A rejected dispatch must retain the interrupted instruction.
        allowance = call.allowance;
        if allowance != 0 && report.budget_remaining != 0 {
            world
                .with_program_dispatch_lease(actor, kind, |_, program| {
                    program.prepare_session_death(call.command)
                })
                .map_err(|error| format!("death caller lease: {error:?}"))?
                .map_err(|error| format!("death caller: {error:?}"))?;
        }
        call.entered_death = true;
    } else if runtime.stage != RuntimeStage::Ready {
        // A genuine interruption has no live session command to resume.
        return Ok(());
    }

    // Busy preserves the current event stack. C_entity::Death still calls
    // Process and CallProcess in this case. Report a refused dispatch before
    // the actor becomes inactive and can no longer be serviced by Tick.
    let failure = if report.budget_remaining == 0 || allowance == 0 {
        Some("death event: script dispatch budget exhausted".to_owned())
    } else {
        world
            .program_set_event(
                actor,
                crate::program_cutscene_effects::EVENT_DEATH,
                Some(session.game_inline.act_state_changed_mut()),
            )
            .err()
            .map(|error| format!("death event: {error:?}"))
    };
    if let Some(reason) = failure {
        let (stage, program_counter, opcode) = inspect_program_frontier(
            actor_embedded_program(world, actor, kind),
            RuntimeStage::ProcessInterrupted,
        );
        if state.record_frontier(ScriptActorFrontier {
            actor,
            kind,
            stage,
            program_counter,
            opcode,
            reason,
        }) {
            report.newly_isolated_actors += 1;
        }
        report.total_isolated_actors = state.frontiers.len();
        return Ok(());
    }
    let mut diagnostic = LiveMissionScriptDiagnostic::default();
    dispatch_actor_programs(
        session,
        state,
        report,
        &mut diagnostic,
        ScriptPass::Death { actor, allowance },
    )?;
    state.diagnostic_beeps = state.diagnostic_beeps.saturating_add(diagnostic.beeps);
    report.diagnostic_beeps = report.diagnostic_beeps.saturating_add(diagnostic.beeps);
    report.total_isolated_actors = state.frontiers.len();
    Ok(())
}

fn dispatch_actor_programs(
    session: &mut MissionLoadSession,
    state: &mut MissionScriptTickState,
    report: &mut MissionScriptTickReport,
    diagnostic: &mut LiveMissionScriptDiagnostic,
    pass: ScriptPass,
) -> Result<(), String> {
    let mut cursor = ScriptPassCursor::default();
    if let ScriptPass::Tick(_) = pass {
        if let Some(paused) = state.suspended_pass.take() {
            cursor.next = paused.next;
            cursor.menu_return = Some(paused);
        }
    }
    loop {
        let Some(caller) =
            dispatch_actor_segment(session, state, report, diagnostic, pass, &mut cursor)?
        else {
            if let Some(input) = cursor.player.take() {
                session.player_action_events(Some(input.actor), input.fired, input.horn)?;
                continue;
            }
            break;
        };
        // All borrowed effects, including HUMAN_CANDIE and any preceding
        // health change, are back on their owners before the first hit.
        state.session_calls.push(ActiveSessionCall {
            command: caller.command,
            allowance: caller.budget.remaining(),
            entered_death: false,
        });
        let result = match caller.command {
            SessionCommand::DriveDeath(command) => {
                session.script_drive_death(state, report, command)
            }
            SessionCommand::Explosion(command) => session.script_explosion(state, report, command),
            SessionCommand::CarExplosion { car, .. } => {
                session.script_car_explosion(state, report, car)
            }
            SessionCommand::Energy(command) => {
                session.script_energy_command(state, report, command)
            }
            SessionCommand::LoadDifferences(command) => {
                session.load_script_differences(state, command)
            }
            SessionCommand::CallSubroutine { name, name_len, .. } => {
                let sub_name = &name[..usize::from(name_len)];
                let mut sub_budget = DispatchBudget::new(PER_TICK_SCRIPT_DISPATCH_BUDGET)
                    .map_err(|error| format!("subroutine budget: {error:?}"))?;
                match session.run_owned_global_program_in_world(
                    sub_name,
                    &mut super::SessionGameDiffPrograms,
                    &mut sub_budget,
                    diagnostic,
                    GAME_INIT_PROGRAM_LOCALES,
                ) {
                    Ok(_) => Ok(()),
                    Err(error) => Err(format!(
                        "CALLSUBROUTINE {:?}: {error:?}",
                        String::from_utf8_lossy(sub_name)
                    )),
                }
            }
        };
        let call = state.session_calls.pop().expect("active session command");
        if (call.entered_death || matches!(call.command, SessionCommand::DriveDeath(_)))
            && result.is_ok()
        {
            // Death already serviced this program through its own
            // CallProcess. Preserve its live PC, wait and event stack.
            if !state.is_actor_paused(caller.actor, caller.kind) {
                report.entity_programs_ticked += 1;
            }
            continue;
        }
        cursor.returning = Some((caller, result));
    }
    session.gameplay_tick.cutscene_host.check_recording()
}

fn dispatch_actor_segment(
    session: &mut MissionLoadSession,
    state: &mut MissionScriptTickState,
    report: &mut MissionScriptTickReport,
    diagnostic: &mut LiveMissionScriptDiagnostic,
    pass: ScriptPass,
    cursor: &mut ScriptPassCursor,
) -> Result<Option<SessionCaller>, String> {
    let player_energy = session.script_player_energy();
    let m62_bridge = m62_setpieces::M62LookupBridge::from_session_and_state(session, &state.m62);
    let scene_ref = session
        .scene
        .as_mut()
        .ok_or("mission script tick: session Scene unavailable")?;
    let loader = session
        .loader
        .as_mut()
        .ok_or("mission script tick: mission loader unavailable")?;
    let (world, factory) = loader.content.script_actor_owners();
    let mut remaining_budget = report.budget_remaining;
    let mut collectors = ScriptEffectCollectors::take_from(state);

    let pending = {
        let mut effects = LiveScriptProgramEffects {
            objects: super::script_objects::borrow_objects!(session),
            presentation: presentation::borrow_presentation!(session)
                .with_animation_models(&mut loader.anim_models),
            vehicles: super::game_tick::script_vehicle::borrow_vehicles!(session),
            game: &mut session.game_inline,
            police: &mut session.police_init,
            ai_police: &mut session.ai_manager.police,
            actions: borrow_actions!(session),
            indicators: session.indicators.as_mut(),
            mission_counters: &mut session.mission_counters,
            collectors: &mut collectors,
            m62_bridge: Some(std::rc::Rc::clone(&m62_bridge)),
        };
        let mut context = MissionProgramWorldContext::new(
            &mut session.arena,
            scene_ref,
            &mut effects,
            diagnostic,
            GAME_INIT_PROGRAM_LOCALES,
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
        );

        let pending = step_actor_pass(
            world,
            &mut context,
            cursor,
            pass,
            &mut remaining_budget,
            state,
            report,
        );
        // mafia-re 2a0d9f5 game/mission/game.cpp:1867-1878,1987-2035.
        // REA ev_4781bf42f2, Game.exe RVAs 0x1a55e5-0x1a560b,
        // 0x1a5729-0x1a5739. A death callback can also use a detector
        // while the outer Tick is suspended in EXPLOSION. Keep it parked
        // until ChangeActState adds it after the active loop.
        state
            .pending_detector_uses
            .append(&mut context.effects_mut().collectors.awakened_detectors);
        pending
    };

    // Apply any `ENEMY_LOCKSTATE` AI state locks onto live entities.
    for (actor, ai_state, substate, unlock) in collectors.pending_entity_locks.drain(..) {
        let _ = world.set_entity_lock_state(actor, ai_state, substate, unlock);
    }

    // HUMAN_LOOKTOACTOR only. LOOKTO owns an asynchronous turn on the entity.
    for (actor, target) in collectors.pending_look_orientations.drain(..) {
        let Some(actor_frame) = world.lookup_actor_frame(actor).ok().flatten() else {
            continue;
        };
        let Some(target_frame) = world.lookup_actor_frame(target).ok().flatten() else {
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
    m62_setpieces::M62LookupBridge::merge_into_state(&m62_bridge, &mut state.m62);
    session.apply_pending_m59_world_effects(state, report);
    session.apply_pending_m62_world_effects(state);
    state.compass_target = session.player_statics.navi_frame();
    session.sync_script_player_energy(player_energy);
    report.budget_remaining = remaining_budget;
    Ok(pending)
}

pub(super) fn synchronize_actor_lists(session: &mut MissionLoadSession) {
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
        objects: super::script_objects::borrow_objects!(session),
        presentation: presentation::borrow_presentation!(session),
        vehicles: super::game_tick::script_vehicle::borrow_vehicles!(session),
        game: &mut session.game_inline,
        police: &mut session.police_init,
        ai_police: &mut session.ai_manager.police,
        actions: borrow_actions!(session),
        indicators: session.indicators.as_mut(),
        mission_counters: &mut session.mission_counters,
        collectors: &mut scratch_collectors,
        m62_bridge: None,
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

/// Step every healthy active actor under a bounded per-tick and
/// per-actor instruction budget, isolating any single actor that hits an
/// unimplemented opcode or runtime error onto `state.frontiers`.
fn step_actor_pass(
    world: &mut ActorWorld,
    context: &mut MissionProgramWorldContext<
        '_,
        LiveScriptProgramEffects<'_>,
        LiveMissionScriptDiagnostic,
    >,
    cursor: &mut ScriptPassCursor,
    pass: ScriptPass,
    remaining_budget: &mut usize,
    state: &mut MissionScriptTickState,
    report: &mut MissionScriptTickReport,
) -> Option<SessionCaller> {
    let (delta_ms, death, allowance) = match pass {
        ScriptPass::Tick(frame) => (frame.dt_ms as i32, false, PER_ACTOR_SCRIPT_DISPATCH_BUDGET),
        ScriptPass::Death { allowance, .. } => (1, true, allowance),
    };
    loop {
        let resume = cursor.returning.take();
        let returning_menu = cursor.menu_return.is_some();
        let (actor, kind, mut actor_budget, returned) = if let Some((mut caller, result)) = resume {
            caller.budget.limit_to(*remaining_budget);
            (
                caller.actor,
                caller.kind,
                caller.budget,
                Some((caller.command, result, caller.death_process_pending)),
            )
        } else if let Some(paused) = cursor.menu_return.take() {
            // Resume the exact AI call, even if the script marked itself
            // inactive. A dead or replaced caller cannot claim its reply.
            let actor = paused.actor;
            let kind = paused.kind;
            if world.phase(actor) != Ok(ActorPhase::Ready)
                || world.state(actor).ok()?.get_dead()
                || state.is_actor_paused(actor, kind)
                || actor_embedded_program(world, actor, kind)?.script_menu_ticket()
                    != Some(&paused.ticket)
            {
                return None;
            }
            // The scheduler re-enters the menu opcode to consume its ticket.
            // It already charged that instruction when the menu opened.
            let budget = DispatchBudget::new(paused.budget.remaining() + 1).ok()?;
            (actor, kind, budget, None)
        } else {
            // mafia-re 2a0d9f5 game/mission/game.cpp:1987-1988,2034-2035.
            // REA ev_4781bf42f2, RVAs 0x1a55e5-0x1a560b, 0x1a5729-0x1a5739.
            // SetEvent changes the PC immediately. An inactive recipient
            // only joins this list at ChangeActState after the loop.
            let actor = match pass {
                ScriptPass::Tick(_) => context.active_script_actor(cursor.next)?,
                ScriptPass::Death { actor, .. } if cursor.next == 0 => actor,
                ScriptPass::Death { .. } => return None,
            };
            cursor.next += 1;
            if let ScriptPass::Tick(frame) = pass {
                if let Some(input) = frame.player.filter(|input| input.actor == actor) {
                    // C_player::AI runs in this list, after the clock update.
                    // Return the live effects before looking up its recipients.
                    cursor.player = Some(input);
                    return None;
                }
            }
            let Ok(budget) = DispatchBudget::new((*remaining_budget).min(allowance)) else {
                continue;
            };
            let Some(kind) = actor_ready_for_pass(world, context, actor, death, state, report)
            else {
                continue;
            };
            (actor, kind, budget, None)
        };
        let actor_cap = actor_budget.remaining() - usize::from(returning_menu);
        let entering_death = death && returned.is_none();
        let step_result = world.with_program_dispatch_lease(actor, kind, |world, program| {
            if let Some((command, result, death_process_pending)) = returned {
                result.map_err(|detail| program.interrupt_session_command(detail))?;
                if !program.complete_session_command(command)? && !death_process_pending {
                    return match kind {
                        ActorProgramKind::Entity => Ok(()),
                        ActorProgramKind::Detector => {
                            context.finish_detector_update(actor, program, world)
                        }
                    };
                }
                if kind == ActorProgramKind::Detector {
                    // This is still the same AI call. Only a fresh entry
                    // can observe an exhausted PC and run ClearAfterEnd.
                    context.call_process(program, world, delta_ms, &mut actor_budget)?;
                    return context.finish_detector_update(actor, program, world);
                }
            }
            match kind {
                ActorProgramKind::Detector => {
                    context.tick_detector_actor(actor, program, world, delta_ms, &mut actor_budget)
                }
                ActorProgramKind::Entity => {
                    // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:7957-7967,
                    // game/mission/C_program.cpp:2768-2778,2798-2825.
                    // Death always calls Process(1) then CallProcess(1).
                    // Busy can put a real command in place of EVENT. If the
                    // scheduler ran past that first instruction it has already
                    // serviced both calls, even if continuation changed.
                    context.call_process(program, world, delta_ms, &mut actor_budget)?;
                    if entering_death
                        && actor_cap - actor_budget.remaining() == 1
                        && program.script_menu_ticket().is_none()
                    {
                        context.call_process(program, world, 1, &mut actor_budget)?;
                    }
                    Ok(())
                }
            }
        });
        let spent = actor_cap.saturating_sub(actor_budget.remaining());
        *remaining_budget = remaining_budget.saturating_sub(spent);
        let death_process_pending = entering_death && spent == 1;

        match step_result {
            Ok(Ok(())) => {
                match kind {
                    ActorProgramKind::Entity => report.entity_programs_ticked += 1,
                    ActorProgramKind::Detector => report.detector_programs_ticked += 1,
                }
                if let ScriptPass::Tick(frame) = pass {
                    if let Some(ticket) = actor_embedded_program(world, actor, kind)
                        .and_then(CProgram::script_menu_ticket)
                    {
                        state.suspended_pass = Some(SuspendedActorPass {
                            frame,
                            next: cursor.next,
                            remaining: *remaining_budget,
                            actor,
                            kind,
                            budget: actor_budget,
                            ticket: ticket.clone(),
                        });
                        return None;
                    }
                }
            }
            Ok(Err(RuntimeError::DriveDeathRequiresSession(command)))
                if kind == ActorProgramKind::Entity && command.issuer == actor =>
            {
                return Some(SessionCaller {
                    actor,
                    kind,
                    command: SessionCommand::DriveDeath(command),
                    budget: actor_budget,
                    death_process_pending,
                });
            }
            Ok(Err(RuntimeError::ExplosionRequiresSession(command))) if command.source == actor => {
                return Some(SessionCaller {
                    actor,
                    kind,
                    command: SessionCommand::Explosion(command),
                    budget: actor_budget,
                    death_process_pending,
                });
            }
            Ok(Err(RuntimeError::CarExplosionRequiresSession {
                issuer: Some(issuer),
                pc,
                car,
            })) if issuer == actor => {
                return Some(SessionCaller {
                    actor,
                    kind,
                    command: SessionCommand::CarExplosion { issuer, pc, car },
                    budget: actor_budget,
                    death_process_pending,
                });
            }
            Ok(Err(RuntimeError::EnergyRequiresSession(command))) if command.issuer == actor => {
                return Some(SessionCaller {
                    actor,
                    kind,
                    command: SessionCommand::Energy(command),
                    budget: actor_budget,
                    death_process_pending,
                });
            }
            Ok(Err(RuntimeError::LoadDifferencesRequiresSession(command)))
                if kind == ActorProgramKind::Detector && command.issuer == actor =>
            {
                return Some(SessionCaller {
                    actor,
                    kind,
                    command: SessionCommand::LoadDifferences(command),
                    budget: actor_budget,
                    death_process_pending: false,
                });
            }
            Ok(Err(RuntimeError::GlobalProgramOwnerUnavailable(name))) => {
                let (_, pc, _) = inspect_program_frontier(
                    actor_embedded_program(world, actor, kind),
                    RuntimeStage::ProcessInterrupted,
                );
                if let Some(command) = SessionCommand::call_subroutine(actor, pc, name.as_bytes()) {
                    return Some(SessionCaller {
                        actor,
                        kind,
                        command,
                        budget: actor_budget,
                        death_process_pending,
                    });
                }
                if state.record_frontier(ScriptActorFrontier {
                    actor,
                    kind,
                    stage: RuntimeStage::ProcessInterrupted,
                    program_counter: pc,
                    opcode: Some(35),
                    reason: format!("GlobalProgramOwnerUnavailable({name:?})"),
                }) {
                    report.newly_isolated_actors += 1;
                }
            }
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
                if context
                    .effects_mut()
                    .vehicles
                    .gameplay
                    .cutscene_host
                    .recording_error
                    .is_some()
                {
                    return None;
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

fn actor_ready_for_pass(
    world: &ActorWorld,
    context: &mut MissionProgramWorldContext<
        '_,
        LiveScriptProgramEffects<'_>,
        LiveMissionScriptDiagnostic,
    >,
    actor: ActorReferenceId,
    death: bool,
    state: &mut MissionScriptTickState,
    report: &mut MissionScriptTickReport,
) -> Option<ActorProgramKind> {
    if !death && context.script_menu_blocks_actor(actor) {
        return None;
    }
    // C_actor::Tick does not recheck act_state between list updates
    // (mafia-re 2a0d9f5 game/actors/C_actor.cpp:1093-1108).
    let base = world.state(actor).ok()?;
    let kind = match base.vtable {
        ActorVtable::Entity if death || !base.get_dead() => ActorProgramKind::Entity,
        ActorVtable::Detector if !death => ActorProgramKind::Detector,
        _ => return None,
    };
    if world.phase(actor) != Ok(ActorPhase::Ready)
        || state.is_actor_paused(actor, kind)
        || (kind == ActorProgramKind::Detector && state.pending_detector_uses.contains(&actor))
    {
        return None;
    }
    if !death && kind == ActorProgramKind::Entity {
        let entity = world.entity(actor).ok()?;
        if entity.is_ai_blocked() || entity.game_init_state().police_owns_tick() {
            return None;
        }
    }

    // Only step programs currently in `RuntimeStage::Ready`. Uncompiled
    // programs are skipped; already-interrupted programs are isolated.
    match actor_embedded_program(world, actor, kind) {
        Some(program) => match program.runtime() {
            Some(runtime) if runtime.stage == RuntimeStage::Ready => Some(kind),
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
                None
            }
            None => None,
        },
        None => None,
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
    session.game_inline.retire_script_recipients();
    // Drop suspended calls without treating teardown as a menu return.
    session.script_menu = Default::default();
    // Terminal disposal may already have retired the VM runtimes. Prompts
    // are separate mission-owned registrations, still live at that point.
    if matches!(
        session.discard.phase,
        MissionDiscardPhase::NotStarted | MissionDiscardPhase::GameplayTickRelease
    ) {
        session.restore_m62_setpiece_frames(&mut state.m62);
        session.release_script_actions();
        for entry in &state.waiting_for_use {
            session.gameplay_tick.retire_detector_prompt(entry.actor);
            let _ = session
                .using_object
                .del_object(crate::using_object::UsingObjectId::Detector(entry.actor));
        }
    }
    if session.discard.phase == MissionDiscardPhase::NotStarted {
        // This legacy cleanup API has no error channel. Interrupted releases
        // stay attached to the session for release_gameplay_tick_host to
        // retry and report before terminal disposal.
        let _ = session.release_script_presentation();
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
    use crate::actor_world::ACTSTATE_ACTIVE;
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

    mod mission_result_tests {
        include!("session_mission_script_tick/mission_result_tests.rs");
    }

    mod difference_tests {
        include!("session_mission_script_tick/difference_tests.rs");
    }

    mod recording_tests {
        include!("session_mission_script_tick/recording_tests.rs");

        mod particle_tests {
            include!("session_mission_script_tick/particle_tests.rs");
        }
        mod traffic_tests {
            include!("session_mission_script_tick/traffic_tests.rs");
        }
    }

    mod stack_tests {
        include!("session_mission_script_tick/stack_tests.rs");
    }

    mod timer_tests {
        include!("session_mission_script_tick/timer_tests.rs");
    }

    mod presentation_tests {
        include!("session_mission_script_tick/presentation_tests.rs");
    }

    mod action_tests {
        include!("session_mission_script_tick/action_tests.rs");

        mod officer_arrest {
            include!("session_mission_script_tick/officer_arrest_tests.rs");
        }

        mod player_controls {
            include!("session_mission_script_tick/player_controls_tests.rs");
        }

        mod remote_registers {
            include!("program_runtime/remote_registers/live_tests.rs");
        }

        mod entity_block_tests {
            include!("session_mission_script_tick/entity_block_tests.rs");
        }

        mod placement_tests {
            include!("session_mission_script_tick/placement_tests.rs");
        }
    }

    mod inventory_tests {
        include!("session_mission_script_tick/inventory_tests.rs");
    }

    mod player_inventory {
        include!("session_mission_script_tick/player_inventory_tests.rs");
    }

    mod garage_tests {
        include!("session_mission_script_tick/garage_tests.rs");

        #[forbid(unsafe_code)]
        mod game_init {
            include!("session_mission_script_tick/garage_game_init_tests.rs");
        }

        #[forbid(unsafe_code)]
        mod game_done {
            include!("session_mission_script_tick/garage_game_done_tests.rs");
        }

        #[forbid(unsafe_code)]
        mod garage_live {
            include!("session_mission_script_tick/garage_live_tests.rs");
        }
    }

    mod gun_shop_tests {
        include!("session_mission_script_tick/gun_shop_tests.rs");
    }

    mod detector_tests {
        include!("session_mission_script_tick/detector_tests.rs");

        mod frame_effects {
            include!("session_mission_script_tick/frame_effect_tests.rs");
        }

        mod force_arrest {
            include!("session_mission_script_tick/force_arrest_tests.rs");
        }

        mod script_explosion {
            include!("session_mission_script_tick/script_explosion_tests.rs");
        }

        mod hits {
            include!("session_mission_script_tick/detector_hit_tests.rs");
        }

        mod m59_tests {
            include!("session_mission_script_tick/m59_tests.rs");
        }

        mod m62_tests {
            include!("session_mission_script_tick/m62_tests.rs");
        }
    }

    mod object_tests {
        include!("session_mission_script_tick/object_tests.rs");

        mod box_tests {
            include!("session_mission_script_tick/box_tests.rs");
        }

        mod world_item_tests {
            include!("session_mission_script_tick/world_item_tests.rs");
        }
    }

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
        // Detector 1 arms a moving collision before reaching the unsupported
        // FRM_SETON1. Keep the reached registration for teardown, but do
        // not let this interrupted program consume hits or stop its sibling.
        body.extend(detector_actor_chunk(
            b"det_frontier",
            b"det_frontier_prog",
            b"commandblock 1\ndetector_createdyncoll\nfrm_seton1 2,0",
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
        session.collision.install_dynamic_grid_for_test(
            crate::game_collision::DynamicCollisionGrid {
                min_x: -10.,
                min_z: -10.,
                cell_size_x: 5.,
                cell_size_z: 5.,
                width: 4,
                height: 4,
            },
        );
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
        assert_eq!(script_state.frontiers[0].opcode, Some(15));
        let interrupted = script_state.frontiers[0].actor;
        let world = &session.loader().unwrap().content.actors.world;
        assert_eq!(world.detector(interrupted).unwrap().collision_count(), 1);
        assert_eq!(session.collision.dynamic_entry_count(), 1);
        assert!(world
            .detector_hit_target(crate::game_collision::DynamicCollisionKey::Actor {
                actor: interrupted,
                slot: 0,
            })
            .is_none());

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
        assert_eq!(session.collision.dynamic_entry_count(), 1);

        // Release script tick state (retiring retained runtimes), then dispose
        // terminally and verify 0 leaks across all 44 `MissionOwnedCounts`.
        release_mission_script_tick_state(&mut session, &mut script_state);
        assert_eq!(script_state, MissionScriptTickState::default());
        assert_eq!(session.collision.dynamic_entry_count(), 0);
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn two_consecutive_mission_sessions_dispose_with_zero_leaks() {
        let fixture = ScriptTestFixture::new("repeatable-lifecycle");

        // Mission A runs global init, an entity, an intro and a parked detector.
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
        assert_eq!(last_report_a.total_isolated_actors, 0);
        let world = &session_a.loader().unwrap().content.actors.world;
        let parked = world
            .owned_actor_references()
            .find(|&actor| {
                world
                    .detector(actor)
                    .is_ok_and(|detector| detector.wait_for_hit)
            })
            .unwrap();
        assert_eq!(world.detector(parked).unwrap().collision_count(), 1);
        assert_eq!(
            world.state(parked).unwrap().act_state(),
            crate::actor_world::ACTSTATE_INACTIVE
        );

        session_a.release_gameplay_tick_host().unwrap();
        let world = &session_a.loader().unwrap().content.actors.world;
        assert_eq!(world.detector(parked).unwrap().collision_count(), 0);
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
    fn live_force_settocar_updates_the_player_and_camera_on_the_dispatch_tick() {
        let fixture = ScriptTestFixture::new("live-force-seat");
        let body = entity_actor_chunks(
            b"dispatcher",
            b"seat",
            b"commandblock 1\ndim_act 2\nfindactor 0,\"passenger\"\nfindactor 1,\"sedan\"\n\
              human_force_settocar 0,1,1\ncommandblock 0",
        );
        fixture.write_mission("mise01", &four_ds(&[]), &scene2(&body));
        let (session, scene) = open_test_mission(&fixture, "mise01");
        crate::mission_load_session::game_tick::script_vehicle::tests::exercise_live_seat(
            session, scene,
        );
    }

    #[test]
    fn three_live_cars_report_zero_to_getcardamage_after_independent_player_hits() {
        use crate::mission_load_session::game_tick::script_vehicle::tests::hits;
        let fixture = ScriptTestFixture::new("live-car-energy");
        fixture.write("Models/HitTarget.4ds", &hits::hit_model());
        let mut body = chunk(
            0xae50,
            &program_record(
                b"GameInitEnd",
                b"commandblock 1\ndim_act 3\ndim_flt 3\n\
                  findactor 0,\"alpha\"\nfindactor 1,\"beta\"\nfindactor 2,\"gamma\"\n\
                  showcardamage 0,1\ncar_switchshowenergy 0,2\ncar_switchshowenergy 1,3\n\
                  getcardamage 0,0\ngetcardamage 1,1\ngetcardamage 2,2\ncommandblock 0",
            ),
        );
        body.extend(entity_actor_chunks(
            b"observer",
            b"damage",
            b"commandblock 1\ndim_act 3\ndim_flt 7\n\
              findactor 0,\"alpha\"\nfindactor 1,\"beta\"\nfindactor 2,\"gamma\"\n\
              getcardamage 0,0\ngetcardamage 1,1\ngetcardamage 2,2\ncommandblock 0\n\
              commandblock 1\ngetcardamage 0,3\ngetcardamage 1,4\ngetcardamage 2,5\n\
              car_switchshowenergy 1,2\ngetcardamage 1,6\ncommandblock 0",
        ));
        fixture.write_mission("mise01", &four_ds(&[]), &scene2(&body));
        let (session, scene) = open_test_mission(&fixture, "mise01");
        hits::exercise_three_car_hits(session, scene);
    }

    #[test]
    fn carlight_global_and_entity_commands_drive_the_same_lamps() {
        use crate::mission_load_session::game_tick::script_vehicle::tests::light_tests;
        let fixture = ScriptTestFixture::new("vehicle-light-owners");
        let mut body = chunk(
            0xae50,
            &program_record(
                b"GameInitEnd",
                b"commandblock 1\ndim_act 2\nfindactor 0,\"sedan\"\nfindactor 1,\"driver\"\n\
                carlight_main 0,2\ncarlight_main 0,1\ncarlight_light 0,2\n\
                carlight_indic_l 0,2\ncarlight_main 1,0\ncommandblock 0",
            ),
        );
        body.extend(entity_actor_chunks(
            b"driver",
            b"drive",
            b"commandblock 1\ndim_act 2\nfindactor 0,\"sedan\"\nfindactor 1,\"driver\"\n\
            carlight_main 0,2\ncarlight_light 0,0\ncarlight_indic_off 0,0\n\
            carlight_indic_r 0,2\ncarlight_indic_off 1,0\ncommandblock 0",
        ));
        fixture.write_mission("mise01", &four_ds(&[]), &scene2(&body));
        let (session, scene) = open_test_mission(&fixture, "mise01");
        light_tests::exercise_carlight_programs(session, scene);
    }

    #[test]
    fn game_init_end_and_live_entity_share_car_owners_before_next_command() {
        let fixture = ScriptTestFixture::new("vehicle-owners");
        let mut body = chunk(
            0xae50,
            &program_record(
                b"GameInitEnd",
                b"commandblock 1\n\
            dim_act 4\nfindactor 0,\"passenger\"\nfindactor 1,\"sedan\"\nfindactor 2,\"driver\"\n\
            dim_flt 1\nshowcardamage 1,-9\ncar_switchshowenergy 1,-65534\n\
            showcardamage 3,0\ncar_switchshowenergy -1,2\ngetcardamage 1,0\ncar_muststeal 1,-1\n\
            car_invisible 1,1\ncar_lock 1,1\nhuman_force_settocar 0,1,1\n\
            human_getowner 0,3\ncar_setdestroymotor 3,1\ncommandblock 0",
            ),
        );
        body.extend(entity_actor_chunks(
            b"driver",
            b"drive",
            b"commandblock 1\n\
            dim_act 4\nfindactor 0,\"driver\"\nfindactor 1,\"sedan\"\nfindactor 3,\"wreck\"\n\
            dim_flt 4\nlet flt[1] = 9\nlet flt[2] = 8\nlet flt[3] = 7\n\
            showcardamage 1,0\ncar_switchshowenergy 1,2\nshowcardamage 0,1\n\
            car_switchshowenergy 0,0\ncar_switchshowenergy 2,3\nshowcardamage 4,1\n\
            getcardamage 1,0\ngetcardamage 0,1\ngetcardamage 2,2\ngetcardamage 3,3\n\
            car_muststeal 0,1\ncar_muststeal 1,0\n\
            human_force_settocar 0,1,0\nhuman_getowner 0,2\ncar_enableus 2,1\n\
            car_lock 2,1\ncar_lock_all 2,1\ncar_disable_uo 2,0,0\ncommandblock 0",
        ));
        fixture.write_mission("mise01", &four_ds(&[]), &scene2(&body));
        let (session, scene) = open_test_mission(&fixture, "mise01");
        crate::mission_load_session::game_tick::script_vehicle::tests::exercise_global_and_actor_commands(
            session, scene,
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
            b"commandblock 1\ndim_act 1\ndim_flt 5\nfindactor 0,\"Paulie\"\npolicemanager_add \"Paulie\"\npolicemanager_setspeed 72,108\npolice_speed_factor 0.53\nget_pm_crashtime 0,0\nget_pm_firetime 0,1\nget_pm_state 0,2,0\nget_pm_humanstate 0,3\nfreeride_scoreon 1\nfreeride_scoreset 250\nfreeride_scoreadd 150\nfreeride_scoreget 4\ncommandblock 0",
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
        assert_eq!(session.ai_manager().police.speed_factor(), 0.53);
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
        check_detector_use_gate("waitforuse-cp1250-set8slot", " 4, 0", 4);
    }

    #[test]
    fn bare_detector_waitforuse_holds_the_following_command_until_use() {
        check_detector_use_gate("waitforuse-no-arguments", "", 0);
    }

    fn check_detector_use_gate(tag: &str, arguments: &str, expected_action: i32) {
        let fixture = ScriptTestFixture::new(tag);
        let mut body = Vec::new();
        body.extend(entity_actor_chunks(
            b"TommyNpc",
            b"tommy_npc_prog",
            b"commandblock 1\ndim_act 1\nfindactor 0,\"TommyNpc\"\nhuman_set8slot 0,1\ncommandblock 0",
        ));
        body.extend(detector_actor_chunk(
            b"det_use",
            b"det_use_prog",
            format!("commandblock 1\ndim_frm 1\ndim_flt 4\nfindframe 0,\"target_after_cp1250\"\ngetmissionnumber 1\nlet flt[2] = 5\nlet flt[3] = 6\nfrm_setpos 0,1\ndetector_waitforuse{arguments}\nlet flt[0] = 42\ncommandblock 0").as_bytes(),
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
        assert_eq!(script_state.waiting_for_use[0].action, expected_action);
        assert!(script_state.waiting_for_use[0].in_sector);
        assert!(script_state.is_waiting_for_use(det_actor));
        let assert_gate = |session: &MissionLoadSession, pc: u32, result: f32| {
            let world = &session.loader().unwrap().content.actors.world;
            let fields = &world
                .detector(det_actor)
                .unwrap()
                .program()
                .unwrap()
                .runtime()
                .unwrap()
                .fields;
            assert_eq!(fields.program_counter(), pc);
            assert_eq!(fields.floats.as_deref().unwrap(), &[result, 0.0, 5.0, 6.0]);
        };
        let world = &session.loader().unwrap().content.actors.world;
        assert_eq!(world.state(det_actor).unwrap().act_state(), 1);
        assert_gate(&session, 8, 0.0);

        // Tick 2 without trigger: stays parked cleanly with 0 frontiers.
        let r2 = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
        assert_eq!(r2.total_isolated_actors, 0);
        assert!(script_state.is_waiting_for_use(det_actor));
        assert_gate(&session, 8, 0.0);

        // Trigger player use: Tick 3 wakes detector and advances past
        // `detector_waitforuse`; Tick 4 executes `let flt[0] = 42`.
        script_state.trigger_detector_use(det_actor);
        let r3 = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
        assert_eq!(r3.total_isolated_actors, 0);
        assert!(!script_state.is_waiting_for_use(det_actor));
        assert_gate(&session, 9, 0.0);
        let r4 = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
        assert_eq!(r4.total_isolated_actors, 0);
        assert_gate(&session, 10, 42.0);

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
        // A leading separator lacks the recognizer's preceding byte. Spaces
        // between commands now produce a recoverable compile diagnostic.
        let empty_instr_source = b"\ncommandblock 1\ncommandblock 0";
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
        fixture.write(
            "Anims/GestSklStativ.5ds",
            &crate::mission_load_session::game_tick::tests::synthetic_5ds(b"base"),
        );
        fixture.write(
            "missions/mise06/check.bin",
            &action_tests::script_web(&[(104, [30.0, 4.0, -9.0])], &[]),
        );
        let mut body = Vec::new();

        // Door actor (kind 6). List it before DOOR_ENABLEUS so the removal
        // and preservation of the permanent NO_USE flag are both observable.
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
        fixture.write(
            "diff/mise06.dif",
            &difference_tests::dummy_difference(b"introduced", b"place_target"),
        );
        let det_script = concat!(
            "commandblock 1\n",
            "dim_act 2\n",
            "dim_frm 3\n",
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
            "findframe 2, \"introduced\"\n",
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

        let (mut session, scene) = open_test_mission(&fixture, "mise06");
        let (guard, _) = presentation_tests::attach_entity(&mut session, scene);
        action_tests::make_live(
            &mut session.loader.as_mut().unwrap().content.actors.world,
            guard,
        );
        let door_before = session
            .loader()
            .unwrap()
            .content
            .actors
            .world
            .owned_actor_references()
            .find(|&actor| {
                session
                    .loader()
                    .unwrap()
                    .content
                    .actors
                    .world
                    .door(actor)
                    .is_ok()
            })
            .unwrap();
        session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .door_enable_using(door_before, true, &mut session.using_object)
            .unwrap();
        assert!(session
            .using_object
            .objects()
            .iter()
            .any(|entry| entry.object == crate::using_object::UsingObjectId::Door(door_before)));
        session.definition_tables = inventory_tests::item_table();
        // Exercise the already-dark branch in the same command block.
        // mission_result_tests covers the preceding one-second fade.
        session.indicators.as_mut().unwrap().fade_in_out(true, 0, 0);
        let mut script_state = MissionScriptTickState::new();
        let report = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();

        // Zero frontiers across both entity and detector programs.
        assert_eq!(
            report.total_isolated_actors, 0,
            "{:?}",
            script_state.frontiers
        );
        assert!(
            script_state.frontiers.is_empty(),
            "unexpected frontiers: {:?}",
            script_state.frontiers
        );
        assert_eq!(report.entity_programs_ticked, 1);
        assert_eq!(report.detector_programs_ticked, 1);

        // 1. The generator, car pool and rail owner all received the command.
        assert!(session.city_traffic_visible());
        assert!(session.traffic_generator.tick().all_visible());
        assert!(!session.railway_globals.salina_v_kine);

        // 2. SOUNDFADE, ENDOFMISSION, CHANGE_MISSION, LOADDIFFERENCES, HUMAN_TALK.
        assert_eq!(script_state.sound_fades.len(), 1);
        assert_eq!(script_state.sound_fades[0].duration_ms, 1200);
        assert_eq!(script_state.sound_fades[0].from_vol_bits, 0.25f32.to_bits());
        assert_eq!(script_state.sound_fades[0].to_vol_bits, 0.85f32.to_bits());
        assert!(script_state.mission_ended);
        assert_eq!(script_state.mission_end_status, Some((1, 9900)));
        assert!(session.game_state().mission_passed());
        assert!(session.campaign_finished());
        assert!(session.pending_mission_change().is_none());
        assert_eq!(session.mission_counters.get_mission_number(), 14);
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
            assert_eq!(door_actor, door_before);
            assert_eq!(door.door_flags() & crate::door_actor::DOORF_NO_USE, 0);
            assert_eq!(door.door_flags() & crate::door_actor::DOORF_USING, 0);
            assert!(!door.using_listed);
            assert!(!session
                .using_object
                .objects()
                .iter()
                .any(|entry| entry.object == crate::using_object::UsingObjectId::Door(door_actor)));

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
            assert_eq!(guard_floats, &[400.0, 1.0]);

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
            assert_eq!(session.player_statics().navi_frame(), Some(target_ref));
            let added = *det_frames[2].reference().unwrap().unwrap();
            assert_eq!(session.game_lists.diff_frames, [added]);
            let added = crate::actor_world::live_frame_key(&session.arena, added).unwrap();
            assert_eq!(session.arena.links(added).unwrap().parent, Some(target_key));
            assert_eq!(
                session.arena.frame_local_position(added).unwrap(),
                [4., 5., 6.]
            );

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
        session.definition_tables.unload().unwrap();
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
            "enemy_lookto frm[0]\n",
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
            "emitparticle 1, 77\n",
            "emitparticle 1, 88, 12\n",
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
        {
            let world = &mut session.loader.as_mut().unwrap().content.actors.world;
            let guard = world
                .owned_actor_references()
                .find(|&id| world.entity(id).is_ok())
                .unwrap();
            action_tests::make_live(world, guard);
        }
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

        // 3. The last actor in the mission runs first on the active list.
        assert_eq!(
            script_state.human_can_die,
            vec![(Some(det_actor), true), (Some(guard1), false)]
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
                (guard2, Some(ScriptLookTarget::Actor(guard1))),
                (guard1, Some(ScriptLookTarget::Frame(look_point_ref))),
            ]
        );
        // The explicit frame extension, like numeric LOOKTO, owns a turn
        // over time. Do not require a 90 degree snap in the first 16 ms.
        for _ in 0..40 {
            let step =
                tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
            assert_eq!(
                step.total_isolated_actors, 0,
                "{:?}",
                script_state.frontiers
            );
        }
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

        // 5. EMITPARTICLE recorded both omitted and explicit output registers.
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
        // This fixture drains the external recorder queue and controls its waits.
        script_state.external_recorder = true;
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
    fn play_avi_intro_stages_pending_play_video_without_frontier_isolation() {
        let fixture = ScriptTestFixture::new("m58-play-avi-intro-live");
        let mut body = Vec::new();
        let script = b"commandblock 1\nplay_avi_intro\nsetmissionnumber 19\ncommandblock 0";
        body.extend(detector_actor_chunk(
            b"det_intro",
            b"det_intro_prog",
            script,
        ));
        fixture.write_mission(
            "intro",
            &four_ds(&[dummy_frame(b"det_intro")]),
            &scene2(&body),
        );

        let (mut session, _scene) = open_test_mission(&fixture, "intro");
        let mut script_state = MissionScriptTickState::new();

        let report = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
        assert_eq!(report.total_isolated_actors, 0);
        assert!(
            script_state.frontiers.is_empty(),
            "PLAY_AVI_INTRO must not isolate onto frontiers: {:?}",
            script_state.frontiers
        );
        assert_eq!(
            script_state.pending_play_video.as_deref(),
            Some("intro"),
            "PLAY_AVI_INTRO must stage pending_play_video"
        );
        assert_eq!(
            script_state.take_pending_play_video().as_deref(),
            Some("intro")
        );
        assert_eq!(script_state.take_pending_play_video(), None);
        assert_eq!(
            session.mission_counters.next_mission_number(),
            19,
            "commands following PLAY_AVI_INTRO must continue executing cleanly"
        );

        release_mission_script_tick_state(&mut session, &mut script_state);
        assert_eq!(script_state, MissionScriptTickState::default());
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn m60c_autosavegame_and_autosavegamefull_stage_pending_disk_autosave() {
        let fixture = ScriptTestFixture::new("m60c-autosavegame-disk");
        let mut body = Vec::new();
        let script = b"commandblock 1\nautosavegame 5001,1\ncommandblock 0\ncommandblock 1\nautosavegamefull 5002,0\ncommandblock 0";
        body.extend(detector_actor_chunk(
            b"det_autosave",
            b"det_autosave_prog",
            script,
        ));
        fixture.write_mission(
            "MISE01",
            &four_ds(&[dummy_frame(b"det_autosave")]),
            &scene2(&body),
        );

        let (mut session, _scene) = open_test_mission(&fixture, "MISE01");
        let mut script_state = MissionScriptTickState::new();

        let r1 = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
        assert_eq!(r1.staged_autosaves, 1);
        assert_eq!(
            script_state.pending_disk_autosave.as_deref(),
            Some("autosavegame:5001")
        );
        assert_eq!(
            script_state.take_pending_disk_autosave().as_deref(),
            Some("autosavegame:5001")
        );
        assert_eq!(script_state.take_pending_disk_autosave(), None);

        let r2 = tick_mission_scripts_in_gameplay(&mut session, &mut script_state, 16).unwrap();
        assert_eq!(r2.staged_autosaves, 2);
        assert_eq!(
            script_state.take_pending_disk_autosave().as_deref(),
            Some("autosavegamefull:5002")
        );
        assert_eq!(script_state.take_pending_disk_autosave(), None);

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
