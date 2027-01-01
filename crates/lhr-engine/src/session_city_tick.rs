//! Living City AI tick (`C_traffic_car::AI`/`Update`, `C_traffic_generator::AI`/
//! `TickElements`, `C_railway::AI`/`Update`/`Place`, `C_bridge::AI`/`Update`)
//! over [`MissionLoadSession`].
//!
//! Verified against pinned PC `Game.exe`
//! (`08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`, base
//! `0x400000`) and `mafia-re` (`c894500`):
//! - Traffic cars (`game/vehicles/C_trf_c.cpp`):
//!   - `C_traffic_car::ActivateElems` (`GAME 0x4ab910`, RVA `0xab910`)
//!   - `C_traffic_car::AI` (`GAME 0x4afc40`, RVA `0xafc40`)
//!   - `C_traffic_car::Update` (`GAME 0x4b5270`, RVA `0xb5270`)
//! - Pedestrians (`game/ai/C_person_traffic.cpp`):
//!   - `C_traffic_generator::AI` (`GAME 0x44edb0`, RVA `0x4edb0`)
//!   - `C_traffic_generator::TickElements` (`GAME 0x44ef70`, RVA `0x4ef70`)
//!   - `C_traffic_element::Tick` (`GAME 0x453530`, RVA `0x53530`)
//! - Trams & Trains (`game/vehicles/C_railway.cpp`):
//!   - `C_railway::AI` (`GAME 0x488140`, RVA `0x88140`)
//!   - `C_railway::Update` (`GAME 0x4894d0`, RVA `0x894d0`)
//!   - `C_railway::Place` (`GAME 0x48f860`, RVA `0x8f860`)
//!   - `C_railway::SpringProcess` (`GAME 0x487d30`, RVA `0x87d30`)
//!   - `rail_doors::Tick` (`GAME 0x496900`, RVA `0x96900`)
//! - Drawbridges (`game/actors/C_bridge.cpp`):
//!   - `C_bridge::AI` (`GAME 0x567fb0`, RVA `0x167fb0`)
//!   - `C_bridge::Update` (`GAME 0x568540`, RVA `0x168540`)
//!
//! Host ownership invariant: [`tick_city_actors`] and
//! [`tick_cutscene_human_animations`] create zero new arena frames, sounds,
//! poses, dynamic collisions, or using-objects, and lazily load at most the
//! shared animation sets cached on [`CityTickState`] (walk, idle, alt-idle,
//! hit, death, seated passenger, driver and script locomotion), all released by
//! [`release_city_tick_state`]. Every pre-existing frame whose visibility or
//! parent link is modified is recorded in [`CityTickState::saved_frames`], and
//! every masked animation callback flag is recorded in
//! [`CityTickState::saved_ped_callback_flags`]; all are cleanly restored by
//! [`release_city_tick_state`]. Teardown tests compare the complete
//! `MissionOwnedCounts` after terminal disposal.

#![forbid(unsafe_code)]

use std::f32::consts::{PI, TAU};

use crate::actor_world::{ActorSource, ActorVtable};
use crate::animation_blending::{I3DANIMOP_LOOP, I3DANIMOP_ONCE};
use crate::animation_catalog::original_anim_info_name;
use crate::animation_set_store::{open_animation_set_from_installation, AnimationSetKey};
use crate::bridge_actor::{BRIDGE_DOWN, PARNIKS, PARNIK_NODES, PARNIK_ROUTES};
use crate::collision_query::{CollisionLineOutputs, CollisionLineRequest, CollisionTraversalState};
use crate::frame_lookup::MAX_LOOKUP_VISITS;
use crate::frame_transform::{FrameKey, FrameKind};
use crate::game_collision::{GameCollision, NoDynamicCollisionResolver};
use crate::human_actor::ACTOR_PLAYER;
use crate::mesh_bounds::MeshBoundVolume;
use crate::mission_components::WebPathView;
use crate::mission_load_session::MissionLoadSession;
use crate::mission_session_navigation::{WEBF_BLOCKED, WEBF_ONEWAY, WEBF_RAIL};
use crate::model_loading::{ModelArena, ModelKey};
use crate::native_precision::{self, Pc24PrecisionState};
use crate::native_transform::{SMatrix, SQuat};
use crate::railway_actor::game_init::{
    RLWF_STOP_POINT, RLW_DEPART, RLW_DOORS_OPEN, RLW_DRIVE, RLW_STOPPED,
};
use crate::road_network::{
    RoadNetwork, ROAD_INVALID_NODE, ROAD_LANES, ROAD_LINK_SNAP_OFFSET, ROAD_NODE_SNAP_OFFSET,
    ROAD_ZONE_BIT,
};
use crate::script_scheduler::ActorReferenceId;

#[path = "session_city_tick/ambient_traffic.rs"]
mod ambient_traffic;
#[path = "session_city_tick/script_locomotion.rs"]
mod script_locomotion;

use ambient_traffic::{collect_candidate_road_segments, select_traffic_spawn_candidate};

/// Native Mafia frame-step clamp matching `C_game::Tick` (`1..=83` ms).
const CITY_TICK_MIN_MS: u32 = 1;
const CITY_TICK_MAX_MS: u32 = 83;

/// Default non-zero deterministic seed for xorshift32 turn/patrol selection.
const DEFAULT_PRNG_SEED: u32 = 0x1930_cafe;

/// Host ambient traffic speed envelope (m/s, ~29..48 km/h).
const TRAFFIC_SPEED_MIN_MPS: f32 = 8.0;
const TRAFFIC_SPEED_MAX_MPS: f32 = 13.3;
const TRAFFIC_SPEED_DEFAULT_MPS: f32 = 10.5;
const TRAFFIC_ACCEL_MPS2: f32 = 4.5;
const TRAFFIC_BRAKE_DECEL_MPS2: f32 = 24.0;

/// Proximity yield / braking threshold for player or traffic car ahead (meters).
const TRAFFIC_YIELD_DIST_M: f32 = 8.0;
/// Wait duration (milliseconds) behind a blocked lane before an ambient traffic
/// driver impatiently sounds their horn.
pub const TRAFFIC_HORN_PATIENCE_MS: u32 = 1_500;
/// Duration (milliseconds) of each impatient horn pulse while waiting.
const TRAFFIC_HORN_PULSE_MS: u32 = 450;
/// Repeat interval (milliseconds) between impatient horn pulses.
const TRAFFIC_HORN_INTERVAL_MS: u32 = 2_400;
/// Brief driver reaction delay (milliseconds) before accelerating once a long block clears.
const TRAFFIC_RESUME_REACTION_MS: u32 = 100;

/// Right-hand lane lateral offset from road centerline (meters).
const TRAFFIC_LANE_OFFSET_M: f32 = 1.75;
/// Authentic 1930s 28-inch tire radius (meters) for wheel roll integration.
const TRAFFIC_WHEEL_RADIUS_M: f32 = 0.35;
/// Maximum road-link transitions per car per tick (guards degenerate short links).
const TRAFFIC_MAX_SEG_TRANSITIONS: usize = 8;
/// Maximum pooled traffic cars activated simultaneously.
const TRAFFIC_MAX_ACTIVE_CARS: usize = 32;
/// Minimum horizontal clearance between a newly spawned traffic car and the player (meters).
const TRAFFIC_SPAWN_MIN_PLAYER_DIST_M: f32 = 12.0;
/// Minimum horizontal spacing between any two newly spawned/active traffic cars (meters).
const TRAFFIC_SPAWN_MIN_CAR_SPACING_M: f32 = 10.0;

/// Pedestrian walking & patrol constants.
const PED_WALK_SPEED_MIN_MPS: f32 = 1.25;
const PED_WALK_SPEED_MAX_MPS: f32 = 1.75;
const PED_TURN_RATE_RAD_S: f32 = 6.5;
const PED_WAYPOINT_REACH_M: f32 = 0.45;
const PED_YIELD_DIST_M: f32 = 2.5;
const PED_MAX_ACTIVE_PER_GEN: usize = 32;
const PED_SIDEWALK_SEARCH_RADIUS_M: f32 = 120.0;
const PED_MAX_PATH_NODES: usize = 8;

/// Duration (milliseconds) that panicked pedestrians flee away from gunfire/explosions.
pub const PED_PANIC_DURATION_MS: u32 = 6_500;
/// Running speed (m/s) of panicked pedestrians fleeing from danger.
pub const PED_PANIC_RUN_SPEED_MPS: f32 = 4.1;
/// Horizontal stopping radius (meters) ahead of raised drawbridges for ambient traffic.
pub const BRIDGE_TRAFFIC_YIELD_RADIUS_M: f32 = 24.0;

/// `ORIGINAL_ANIMATION_CATALOG` codes for generated pedestrian walk & panic-run loops.
const ANIM_PED_WALK_PRIMARY: u32 = 0x0006; // "walk1.i3d"
const ANIM_PED_WALK_FALLBACK: u32 = 0x0005; // "run1.i3d"
const ANIM_PED_PANIC_RUN_PRIMARY: u32 = 0x0046; // "panika run01a.i3d"
const ANIM_PED_PANIC_RUN_FALLBACK: u32 = 0x0005; // "run1.i3d"

/// `ORIGINAL_ANIMATION_CATALOG` codes for standing human breathing idle loops.
const ANIM_HUMAN_IDLE_PRIMARY: u32 = 0x0001; // "breath01a.i3d" ("anims/breath01a.5ds")
const ANIM_HUMAN_IDLE_ALT: u32 = 0x0002; // "breath01b.i3d" ("anims/breath01b.5ds")

/// `ORIGINAL_ANIMATION_CATALOG` codes for NPC combat hit reactions (`I3DANIMOP_ONCE`).
const ANIM_HUMAN_HIT_PRIMARY: u32 = 0x00ca; // "zasah Sm bricho.i3d"
const ANIM_HUMAN_HIT_FALLBACK: u32 = 0x00c4; // "zasah Sm rameno FR.i3d"

/// `ORIGINAL_ANIMATION_CATALOG` codes for NPC combat death collapse (`I3DANIMOP_ONCE`).
const ANIM_HUMAN_DEATH_PRIMARY: u32 = 0x0086; // "smrt stoj bricho A.i3d"
const ANIM_HUMAN_DEATH_FALLBACK: u32 = 0x006a; // "smrt pad dozadu.I3D"

/// Hit reaction stagger duration (ms) before resuming normal idle/walk playback.
const NPC_HIT_ANIM_DURATION_MS: u32 = 450;

/// Reference walking speed (m/s) for stride-synced pedestrian walk animation playback.
const PED_WALK_STRIDE_REF_MPS: f32 = 1.55;

/// Minimum frame displacement (m) to treat a pedestrian as actively walking.
const PED_MIN_WALK_DISPLACEMENT_M: f32 = 0.002;

/// Unowned note/boundary callback flags (`0x1200 | 0x800`) masked off
/// pedestrian bone child frames while walk playback runs, restored cleanly
/// in [`release_city_tick_state`].
const UNOWNED_ANIM_CALLBACK_FLAGS: u32 = 0x1200 | 0x800;

/// Railway (tram/train) constants.
const RAILWAY_DEFAULT_MAX_SPEED_MPS: f32 = 11.0;
const RAILWAY_DEFAULT_ACCEL_MPS2: f32 = 3.0;
const RAILWAY_BRAKE_DECEL_MPS2: f32 = 6.5;
const RAILWAY_PLAYER_YIELD_DIST_M: f32 = 8.0;
const RAILWAY_STOP_DWELL_MS: u32 = 3_000;
const RAILWAY_MIN_DRIVE_BEFORE_STOP_MS: u32 = 8_000;

/// Ground raycast vertical envelope and maximum accepted height snap delta.
const GROUND_RAY_UP_M: f32 = 1.2;
const GROUND_RAY_SPAN_M: f32 = 4.2;
const GROUND_MAX_SNAP_DELTA_M: f32 = 2.5;

/// Permissive ambient `ActorVtable::Base` actor type codes (`C_actor.h`).
const ACTOR_TYPE_DYN_OBJECT: u32 = 9;
const ACTOR_TYPE_BOTTLE: u32 = 10;
const ACTOR_TYPE_AIRPLANE: u32 = 22;
const ACTOR_TYPE_SEAGULL: u32 = 23;

/// Observable per-frame summary returned by [`tick_city_actors`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CityTickReport {
    pub traffic_cars_active: usize,
    pub traffic_cars_moved: usize,
    pub pedestrians_moved: usize,
    pub pedestrians_animated: usize,
    pub mission_humans_animated: usize,
    pub headlights_lit: usize,
    pub railways_moved: usize,
    pub bridges_updated: usize,
    pub ambient_actors_updated: usize,
}

/// Original frame visibility and parent link recorded before the city ticker
/// enables or links a pooled frame, restored by [`release_city_tick_state`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavedFrameState {
    pub frame: FrameKey,
    pub orig_on: u32,
    pub orig_parent: Option<FrameKey>,
}

/// Runtime road-graph traversal state for one active pooled `C_traffic_car`.
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveTrafficCarState {
    pub pool_index: usize,
    pub frame: FrameKey,
    pub car_actor: Option<ActorReferenceId>,
    pub from_id: u16,
    pub to_id: u16,
    pub seg_progress: f32,
    pub seg_length: f32,
    pub pos: [f32; 3],
    pub dir: [f32; 3],
    pub speed_mps: f32,
    pub target_speed_mps: f32,
    pub lane_offset_m: f32,
    pub wheel_spin_rad: f32,
    pub wheel_frames: Vec<FrameKey>,
}

/// Runtime sidewalk/patrol walk state for one active generated pedestrian.
#[derive(Clone, Debug, PartialEq)]
pub struct ActivePedestrianState {
    pub generator: ActorReferenceId,
    pub element_index: usize,
    pub frame: FrameKey,
    pub origin: [f32; 3],
    pub waypoints: Vec<[f32; 3]>,
    pub waypoint_idx: usize,
    pub pos: [f32; 3],
    pub yaw: f32,
    pub speed_mps: f32,
    /// `true` when currently bound to `walk1`, `false` when bound to `breath01a` idle.
    pub is_walking_anim: bool,
    /// `true` once defeated in combat (stops walking, collapses via death anim).
    pub defeated: bool,
    /// Remaining hit-flinch animation duration (ms) before resuming idle/walk.
    pub hit_anim_ms: u32,
}

/// Active panic/flee state for one panicked pedestrian, keyed by `frame`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PedestrianPanicState {
    pub frame: FrameKey,
    pub panic_remaining_ms: u32,
    pub flee_dir: [f32; 2],
}

/// Active yield-wait patience and horn honk state for one blocked ambient traffic car,
/// keyed by `frame`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrafficYieldPatienceState {
    pub frame: FrameKey,
    /// Accumulated time (ms) this car has been waiting behind a stopped obstacle.
    pub blocked_ms: u32,
    /// `true` while the driver is impatiently sounding their horn after
    /// [`TRAFFIC_HORN_PATIENCE_MS`] of waiting behind a blocked lane.
    pub horn_active: bool,
    /// Total horn pulses emitted during the current blockage.
    pub horn_honk_count: u32,
    /// Remaining post-clearance reaction delay (ms) before resuming acceleration.
    pub resume_delay_ms: u32,
}

/// Presentation state for one mission human, enemy or player. Vehicle seats
/// belong to the live human and car actors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActiveMissionHumanState {
    pub actor: ActorReferenceId,
    pub frame: FrameKey,
    pub is_player: bool,
    pub bound_idle_anim: bool,
    pub defeated: bool,
    pub hit_anim_ms: u32,
}

/// Runtime flight state for one permissive `C_seagull` (actor type 23).
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveSeagullState {
    pub actor: ActorReferenceId,
    pub frame: FrameKey,
    pub center: [f32; 3],
    pub orig_pos: [f32; 3],
    pub orig_dir: [f32; 3],
    pub orig_rot: SQuat,
    pub radius_m: f32,
    pub angle_rad: f32,
    pub angular_speed: f32,
    pub bob_phase: f32,
    pub bob_amp_m: f32,
}

/// Runtime wide-circle flight & propeller spin state for one permissive `C_airplane` (actor type 22).
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveAirplaneState {
    pub actor: ActorReferenceId,
    pub frame: FrameKey,
    pub prop_frame: Option<FrameKey>,
    pub orig_prop_rot: Option<SQuat>,
    pub center: [f32; 3],
    pub orig_pos: [f32; 3],
    pub orig_dir: [f32; 3],
    pub orig_rot: SQuat,
    pub radius_m: f32,
    pub angle_rad: f32,
    pub angular_speed: f32,
    pub prop_spin_rad: f32,
}

/// Runtime shatterable state for one permissive `C_bottle` (actor type 10).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActiveBottleState {
    pub actor: ActorReferenceId,
    pub frame: FrameKey,
    pub orig_pos: [f32; 3],
    pub orig_dir: [f32; 3],
    pub orig_rot: SQuat,
    pub shattered: bool,
}

/// Runtime impact-launch & bounce physics state for one permissive `C_dyn_object` (actor type 9).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActiveDynObjectState {
    pub actor: ActorReferenceId,
    pub frame: FrameKey,
    pub orig_pos: [f32; 3],
    pub orig_dir: [f32; 3],
    pub orig_rot: SQuat,
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub spin_rad: f32,
    pub spin_vel: f32,
    pub ground_y: f32,
    pub active_physics: bool,
}

/// Persistent Living City AI runtime state stored inside `GameplayTickHost`
/// or `MissionLoadSession`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CityTickState {
    pub tick_count: u64,
    pub prng_state: u32,
    pub traffic_cars: Vec<ActiveTrafficCarState>,
    pub pedestrians: Vec<ActivePedestrianState>,
    /// Mission actors using the city's idle, locomotion, combat and seat poses.
    pub mission_humans: Vec<ActiveMissionHumanState>,
    /// Live permissive ambient actors (`C_seagull` 23, `C_airplane` 22,
    /// `C_bottle` 10, `C_dyn_object` 9), all restored on `release_city_tick_state`.
    pub ambient_seagulls: Vec<ActiveSeagullState>,
    pub ambient_airplanes: Vec<ActiveAirplaneState>,
    pub ambient_bottles: Vec<ActiveBottleState>,
    pub ambient_dyn_objects: Vec<ActiveDynObjectState>,
    pub saved_frames: Vec<SavedFrameState>,
    /// Shared looping walk `.5ds` animation set lazily loaded for generated
    /// pedestrians and released cleanly in [`release_city_tick_state`].
    pub pedestrian_walk_anim_set: Option<AnimationSetKey>,
    /// Guards one-shot lazy loading of [`Self::pedestrian_walk_anim_set`].
    pub pedestrian_walk_anim_attempted: bool,
    /// Shared looping panic-run `.5ds` animation set (`panika run01a.i3d` / `run1.i3d`)
    /// lazily loaded when pedestrians flee and released cleanly in [`release_city_tick_state`].
    pub pedestrian_panic_anim_set: Option<AnimationSetKey>,
    /// Guards one-shot lazy loading of [`Self::pedestrian_panic_anim_set`].
    pub pedestrian_panic_anim_attempted: bool,
    /// Active panic/flee timers and escape directions for panicked pedestrians.
    pub pedestrian_panics: Vec<PedestrianPanicState>,
    /// Active yield-patience & horn-honk timers for blocked ambient traffic cars.
    pub traffic_yield_states: Vec<TrafficYieldPatienceState>,
    /// World positions of raised/opening drawbridge zones where ambient traffic must yield.
    pub raised_bridge_zones: Vec<[f32; 3]>,
    /// Script-issued walk, run, crouch and pistol aim loops share the
    /// ordinary animation cache and are released with their city owner.
    pub script_locomotion: crate::human_anim_blender::HumanAnimSetCache,
    /// Shared looping breathing idle `.5ds` animation set (`breath01a.5ds`)
    /// lazily loaded for pedestrians, mission humans, and cutscene characters,
    /// and released cleanly in [`release_city_tick_state`].
    pub human_idle_anim_set: Option<AnimationSetKey>,
    /// Guards one-shot lazy loading of [`Self::human_idle_anim_set`].
    pub human_idle_anim_attempted: bool,
    /// Optional variety breathing idle `.5ds` animation set (`breath01b.5ds`)
    /// lazily loaded for cutscene characters and released cleanly in
    /// [`release_city_tick_state`].
    pub human_idle_alt_anim_set: Option<AnimationSetKey>,
    /// Guards one-shot lazy loading of [`Self::human_idle_alt_anim_set`].
    pub human_idle_alt_anim_attempted: bool,
    /// Shared one-shot combat hit flinch `.5ds` animation set (`zasah Sm bricho`)
    /// lazily loaded for NPCs and released cleanly in [`release_city_tick_state`].
    pub human_hit_anim_set: Option<AnimationSetKey>,
    /// Guards one-shot lazy loading of [`Self::human_hit_anim_set`].
    pub human_hit_anim_attempted: bool,
    /// Shared one-shot combat death collapse `.5ds` animation set (`smrt stoj bricho A`)
    /// lazily loaded for NPCs and released cleanly in [`release_city_tick_state`].
    pub human_death_anim_set: Option<AnimationSetKey>,
    /// Guards one-shot lazy loading of [`Self::human_death_anim_set`].
    pub human_death_anim_attempted: bool,
    /// Shared looping seated car passenger `.5ds` animation set (`AutoSpolStativ`)
    /// lazily loaded for seated companions and released cleanly in
    /// [`release_city_tick_state`].
    pub human_passenger_anim_set: Option<AnimationSetKey>,
    /// Guards one-shot lazy loading of [`Self::human_passenger_anim_set`].
    pub human_passenger_anim_attempted: bool,
    /// Separate seated pose for script actors occupying the driver's seat.
    pub human_driver_anim_set: Option<AnimationSetKey>,
    pub human_driver_anim_attempted: bool,
    /// Original note/boundary callback flags (`0x1200 | 0x800`) masked off
    /// pedestrian/human child frames while animation playback runs, restored
    /// cleanly in [`release_city_tick_state`].
    pub saved_ped_callback_flags: Vec<(FrameKey, u32)>,
    /// Pedestrian models currently bound to city-tick animation sets.
    pub animated_ped_models: Vec<ModelKey>,
    /// Cutscene human models discovered by [`tick_cutscene_human_animations`]
    /// and bound to shared breathing idle loops, unbound in [`release_city_tick_state`].
    pub cutscene_human_models: Vec<ModelKey>,
    /// Cached headlight/taillight frame lists per inspected car root so
    /// nighttime headlight activation avoids walking car hierarchies every tick.
    pub lit_car_headlights: Vec<(FrameKey, Vec<FrameKey>)>,
    /// Traffic pool cars commandeered by the player `(pool_index, car_actor, frame)`
    /// so exiting the vehicle keeps it parked in place instead of letting the
    /// autonomous road-pool respawner teleport it away, and allows re-boarding.
    pub commandeered_traffic_cars: Vec<(usize, ActorReferenceId, FrameKey)>,
    /// Manual lamp setting for the current driver's car only. The scoped
    /// actor reference prevents a reused pool slot inheriting the switch.
    pub(super) headlights_override: Option<(ActorReferenceId, bool)>,
    pub initialized: bool,
}

/// Alias for [`CityTickState`] used by M61 city simulation callers.
pub type CitySimulationState = CityTickState;

impl CityTickState {
    pub fn new() -> Self {
        Self::default()
    }

    pub(super) fn driver_headlights(&self, session: &MissionLoadSession) -> Option<bool> {
        let (car, on) = self.headlights_override?;
        (session.player_driven_car() == Some(car)
            && !session.gameplay_tick.player_vehicle_disabled())
        .then_some(on)
    }

    /// Trigger pedestrian panic/fleeing for every living pedestrian within `radius_m`
    /// of `threat_pos` (e.g. gunfire, explosion, or reckless collision).
    ///
    /// Affected pedestrians enter panic for [`PED_PANIC_DURATION_MS`] (`6500 ms`) with
    /// `flee_dir` pointing away from `threat_pos`, running at [`PED_PANIC_RUN_SPEED_MPS`]
    /// (`4.1 m/s`).
    pub fn trigger_pedestrian_panic(&mut self, threat_pos: [f32; 3], radius_m: f32) {
        if !is_finite_vec3(threat_pos) || !radius_m.is_finite() || radius_m <= 0.0 {
            return;
        }
        let r_sq = radius_m * radius_m;
        for ped in &self.pedestrians {
            if ped.defeated {
                continue;
            }
            let dx = ped.pos[0] - threat_pos[0];
            let dz = ped.pos[2] - threat_pos[2];
            let d_sq = dx * dx + dz * dz;
            if !d_sq.is_finite() || d_sq > r_sq {
                continue;
            }
            let flee_dir = if d_sq > 1e-6 {
                let inv = 1.0 / d_sq.sqrt();
                [flush_pc24(dx * inv), flush_pc24(dz * inv)]
            } else {
                let d = direction_from_yaw(ped.yaw);
                [d[0], d[2]]
            };
            if let Some(existing) = self
                .pedestrian_panics
                .iter_mut()
                .find(|entry| entry.frame == ped.frame)
            {
                existing.panic_remaining_ms = PED_PANIC_DURATION_MS;
                existing.flee_dir = flee_dir;
            } else {
                self.pedestrian_panics.push(PedestrianPanicState {
                    frame: ped.frame,
                    panic_remaining_ms: PED_PANIC_DURATION_MS,
                    flee_dir,
                });
            }
        }
    }

    /// Number of pedestrians currently in active panic/flee state.
    pub fn panicked_pedestrian_count(&self) -> usize {
        self.pedestrian_panics
            .iter()
            .filter(|entry| entry.panic_remaining_ms > 0)
            .count()
    }

    /// Look up the active [`PedestrianPanicState`] for a tracked pedestrian `frame`.
    pub fn pedestrian_panic_state(&self, frame: FrameKey) -> Option<&PedestrianPanicState> {
        self.pedestrian_panics
            .iter()
            .find(|entry| entry.frame == frame && entry.panic_remaining_ms > 0)
    }

    /// Look up the active [`TrafficYieldPatienceState`] for a tracked traffic car `frame`.
    pub fn traffic_yield_state(&self, frame: FrameKey) -> Option<&TrafficYieldPatienceState> {
        self.traffic_yield_states
            .iter()
            .find(|entry| entry.frame == frame)
    }

    /// Only mix the nearest impatient driver. A distant car must not mask a nearby horn.
    pub fn honking_traffic_car_pos(&self, listener: [f32; 3]) -> Option<[f32; 3]> {
        self.traffic_yield_states
            .iter()
            .filter(|e| e.horn_active)
            .filter_map(|e| {
                self.traffic_cars
                    .iter()
                    .find(|c| c.frame == e.frame)
                    .map(|c| c.pos)
            })
            .min_by(|a, b| dist_sq_3d(*a, listener).total_cmp(&dist_sq_3d(*b, listener)))
    }

    /// Configure active raised drawbridge zones where approaching ambient traffic
    /// cars must brake and wait cleanly instead of driving onto open bridge leaves.
    pub fn set_raised_bridge_zones(&mut self, zones: &[[f32; 3]]) {
        self.raised_bridge_zones.clear();
        for &pos in zones {
            if is_finite_vec3(pos) {
                self.raised_bridge_zones.push(flush_vec3(pos));
            }
        }
    }
}

/// Returns `true` if a traffic car at `(car_pos, car_dir)` is approaching any raised
/// drawbridge zone within [`BRIDGE_TRAFFIC_YIELD_RADIUS_M`] and must stop and wait.
pub fn car_should_yield_for_raised_bridge(
    car_pos: [f32; 3],
    car_dir: [f32; 3],
    raised_zones: &[[f32; 3]],
) -> bool {
    if raised_zones.is_empty() || !is_finite_vec3(car_pos) {
        return false;
    }
    let hdir = sanitize_direction([car_dir[0], 0.0, car_dir[2]]);
    let max_r_sq = BRIDGE_TRAFFIC_YIELD_RADIUS_M * BRIDGE_TRAFFIC_YIELD_RADIUS_M;
    for &zone in raised_zones {
        if !is_finite_vec3(zone) {
            continue;
        }
        let dx = zone[0] - car_pos[0];
        let dz = zone[2] - car_pos[2];
        let dist_sq = dx * dx + dz * dz;
        if !dist_sq.is_finite() || dist_sq > max_r_sq {
            continue;
        }
        let ahead = dx * hdir[0] + dz * hdir[2];
        let lateral = (dx * hdir[2] - dz * hdir[0]).abs();
        if ahead > 0.0 && ahead <= BRIDGE_TRAFFIC_YIELD_RADIUS_M && lateral <= 14.0 {
            return true;
        }
    }
    false
}

/// Execute one Living City AI frame over `session`'s traffic cars, generated
/// pedestrians, trams/trains, and drawbridges.
///
/// Wraps execution inside `session.precision` when no PC24 precision scope is
/// currently active so callers may invoke this either standalone or from inside
/// `tick_gameplay_core`.
pub fn tick_city_actors(
    session: &mut MissionLoadSession,
    state: &mut CityTickState,
    dt_ms: u32,
) -> Result<CityTickReport, String> {
    let clamped_ms = dt_ms.clamp(CITY_TICK_MIN_MS, CITY_TICK_MAX_MS);
    if native_precision::current_precision().is_some() {
        tick_city_actors_inner(session, state, clamped_ms)
    } else {
        Pc24PrecisionState::run_owner(
            session,
            |s| &mut s.precision,
            |s| tick_city_actors_inner(s, state, clamped_ms),
        )
    }
}

/// Release all runtime state owned by [`CityTickState`], restoring original
/// visibility and parent links on any frames that are still live in
/// `session.arena` and clearing activation flags.
///
/// Idempotent and safe whether invoked before or after `TrafficGeneratorRelease`,
/// `BridgeRelease`, `TrafficCarRelease`, or `RailwayRelease` during terminal
/// disposal.
pub fn release_city_tick_state(session: &mut MissionLoadSession, state: &mut CityTickState) {
    let owned_anim_sets = [
        state.pedestrian_walk_anim_set,
        state.pedestrian_panic_anim_set,
        state.human_idle_anim_set,
        state.human_idle_alt_anim_set,
        state.human_hit_anim_set,
        state.human_death_anim_set,
        state.human_passenger_anim_set,
        state.human_driver_anim_set,
    ];
    let script_sets = &state.script_locomotion;
    let is_owned_anim_set = |key: AnimationSetKey| {
        owned_anim_sets.contains(&Some(key))
            || script_sets.all_loaded_keys().any(|loaded| loaded == key)
    };

    // Stop and unbind animations on every animated pedestrian model before
    // releasing any shared animation set so refcounts return to zero.
    for model in state.animated_ped_models.drain(..) {
        let root = model.root();
        if session
            .arena
            .state(root)
            .is_ok_and(|st| st.kind == FrameKind::Model)
            && session.arena.model(model).is_ok()
        {
            let _ = session.arena.stop_original_model_animation(model, 0);
            let _ = session
                .arena
                .set_model_animation_set_host(model, None, 0, 0.0, 0);
        }
    }

    // Defensive unbind for any tracked pedestrian whose model still holds one
    // of our owned animation sets.
    for ped in &state.pedestrians {
        let model = ModelKey(ped.frame);
        if session
            .arena
            .state(ped.frame)
            .is_ok_and(|st| st.kind == FrameKind::Model)
            && session.arena.model(model).is_ok()
        {
            let still_ours = session
                .arena
                .original_model_driver_animation_set(model, 0)
                .ok()
                .flatten()
                .is_some_and(is_owned_anim_set);
            if still_ours {
                let _ = session.arena.stop_original_model_animation(model, 0);
                let _ = session
                    .arena
                    .set_model_animation_set_host(model, None, 0, 0.0, 0);
            }
        }
    }

    // Unbind all city-owned poses, including live script locomotion and
    // driver or passenger loops, before releasing the shared clips.
    for human in state.mission_humans.drain(..) {
        let model = ModelKey(human.frame);
        if session
            .arena
            .state(human.frame)
            .is_ok_and(|st| st.kind == FrameKind::Model)
            && session.arena.model(model).is_ok()
        {
            let still_ours = session
                .arena
                .original_model_driver_animation_set(model, 0)
                .ok()
                .flatten()
                .is_some_and(is_owned_anim_set);
            if still_ours {
                let _ = session.arena.stop_original_model_animation(model, 0);
                let _ = session
                    .arena
                    .set_model_animation_set_host(model, None, 0, 0.0, 0);
            }
        }
    }

    // Stop and unbind breathing idle animations on discovered cutscene human
    // models before releasing shared animation sets.
    for model in state.cutscene_human_models.drain(..) {
        let root = model.root();
        if session
            .arena
            .state(root)
            .is_ok_and(|st| st.kind == FrameKind::Model)
            && session.arena.model(model).is_ok()
        {
            let still_ours = session
                .arena
                .original_model_driver_animation_set(model, 0)
                .ok()
                .flatten()
                .is_some_and(is_owned_anim_set);
            if still_ours {
                let _ = session.arena.stop_original_model_animation(model, 0);
                let _ = session
                    .arena
                    .set_model_animation_set_host(model, None, 0, 0.0, 0);
            }
        }
    }

    // Restore original unowned callback flag bits on still-live pedestrian,
    // mission human, and cutscene human bones.
    for (child, bits) in state.saved_ped_callback_flags.drain(..) {
        if session.arena.frame(child).is_ok() {
            let _ = session.arena.graph.change_flags(child, 0, bits);
        }
    }

    // Release caller references on every shared animation set owned by CityTickState.
    for anim_key in [
        state.pedestrian_walk_anim_set.take(),
        state.pedestrian_panic_anim_set.take(),
        state.human_idle_anim_set.take(),
        state.human_idle_alt_anim_set.take(),
        state.human_hit_anim_set.take(),
        state.human_death_anim_set.take(),
        state.human_passenger_anim_set.take(),
        state.human_driver_anim_set.take(),
    ]
    .into_iter()
    .flatten()
    .chain(state.script_locomotion.drain_loaded_keys())
    {
        let _ = session.arena.animation_sets_mut().release(anim_key);
    }

    // Clear activation flags on pooled traffic cars still tracked by statics.
    for active in &state.traffic_cars {
        if let Some(elem) = session
            .traffic_car_statics
            .v_elems_external
            .get_mut(active.pool_index)
        {
            if elem.frame == Some(active.frame) {
                elem.active = false;
            }
        }
    }

    // Clear activation flags on generated pedestrian elements if actors are still live.
    if let Some(loader) = session.loader.as_mut() {
        let world = &mut loader.content.actors.world;
        for ped in &state.pedestrians {
            if let Ok(tg) = world.traffic_generator_mut(ped.generator) {
                if let Some(elements) = tg.elements.as_mut() {
                    if let Some(elem) = elements.get_mut(ped.element_index) {
                        elem.active = false;
                    }
                }
            }
        }
    }

    // Restore original transforms on still-live permissive ambient actors
    // (seagulls, airplanes + propellers, bottles, dynamic objects) before
    // `saved_frames` restores visibility and parent links.
    for gull in state.ambient_seagulls.drain(..) {
        if session.arena.frame(gull.frame).is_ok() {
            let _ = session.arena.set_frame_position(gull.frame, gull.orig_pos);
            let _ = session
                .arena
                .graph
                .assign_rotation(gull.frame, gull.orig_rot);
            let _ = session.arena.update_frame(gull.frame);
        }
    }
    for plane in state.ambient_airplanes.drain(..) {
        if let (Some(prop_frame), Some(orig_prop_rot)) = (plane.prop_frame, plane.orig_prop_rot) {
            if session.arena.frame(prop_frame).is_ok() {
                let _ = session
                    .arena
                    .graph
                    .assign_rotation(prop_frame, orig_prop_rot);
                let _ = session.arena.update_frame(prop_frame);
            }
        }
        if session.arena.frame(plane.frame).is_ok() {
            let _ = session
                .arena
                .set_frame_position(plane.frame, plane.orig_pos);
            let _ = session
                .arena
                .graph
                .assign_rotation(plane.frame, plane.orig_rot);
            let _ = session.arena.update_frame(plane.frame);
        }
    }
    for bottle in state.ambient_bottles.drain(..) {
        if session.arena.frame(bottle.frame).is_ok() {
            let _ = session
                .arena
                .set_frame_position(bottle.frame, bottle.orig_pos);
            let _ = session
                .arena
                .graph
                .assign_rotation(bottle.frame, bottle.orig_rot);
            let _ = session.arena.update_frame(bottle.frame);
        }
    }
    for dyn_obj in state.ambient_dyn_objects.drain(..) {
        if session.arena.frame(dyn_obj.frame).is_ok() {
            let _ = session
                .arena
                .set_frame_position(dyn_obj.frame, dyn_obj.orig_pos);
            let _ = session
                .arena
                .graph
                .assign_rotation(dyn_obj.frame, dyn_obj.orig_rot);
            let _ = session.arena.update_frame(dyn_obj.frame);
        }
    }

    // Restore original frame visibility and parent links on still-live frames.
    for saved in state.saved_frames.drain(..).rev() {
        if session.arena.frame(saved.frame).is_ok() {
            let restore_parent = saved
                .orig_parent
                .filter(|&parent| session.arena.frame(parent).is_ok());
            let current_parent = session
                .arena
                .links(saved.frame)
                .ok()
                .and_then(|links| links.parent);
            if current_parent != restore_parent {
                let _ = session.arena.link_frame(saved.frame, restore_parent, 0);
            }
            let _ = session.arena.set_frame_on(saved.frame, saved.orig_on);
            let _ = session.arena.update_frame(saved.frame);
        }
    }

    *state = CityTickState::default();
}

fn tick_city_actors_inner(
    session: &mut MissionLoadSession,
    state: &mut CityTickState,
    dt_ms: u32,
) -> Result<CityTickReport, String> {
    if state.prng_state == 0 {
        state.prng_state = DEFAULT_PRNG_SEED;
    }
    state.initialized = true;
    state.tick_count = state.tick_count.saturating_add(1);

    let dt_sec = flush_pc24(dt_ms as f32 * 0.001_f32);
    let scene = session
        .scene()
        .map_err(|error| format!("tick_city_actors scene: {error:?}"))?;
    let primary_sector = scene
        .and_then(|scene_key| session.arena.scene_primary_sector(scene_key).ok())
        .map(|sector| sector.frame());
    let anchor_pos = resolve_anchor_position(session, scene);
    let player_pos = resolve_player_position(session);

    let (traffic_cars_active, traffic_cars_moved) = tick_traffic_cars(
        session,
        state,
        primary_sector,
        anchor_pos,
        player_pos,
        dt_ms,
        dt_sec,
    )?;

    let headlights_lit = tick_night_headlights(session, state);

    let (pedestrians_moved, pedestrians_animated) = tick_pedestrians(
        session,
        state,
        primary_sector,
        anchor_pos,
        player_pos,
        dt_ms,
        dt_sec,
    )?;

    let mission_humans_animated = tick_mission_humans(session, state, dt_ms)?;

    let railways_moved = tick_railways(session, player_pos, dt_ms, dt_sec)?;

    let bridges_updated = tick_bridges(session, dt_ms)?;

    let ambient_actors_updated = tick_ambient_actors(session, state, dt_sec)?;

    Ok(CityTickReport {
        traffic_cars_active,
        traffic_cars_moved,
        pedestrians_moved,
        pedestrians_animated,
        mission_humans_animated,
        headlights_lit,
        railways_moved,
        bridges_updated,
        ambient_actors_updated,
    })
}

// ---------------------------------------------------------------------------
// PC24-safe math & deterministic PRNG helpers
// ---------------------------------------------------------------------------

fn flush_pc24(value: f32) -> f32 {
    if !value.is_finite() || value.abs() < 1e-12 {
        0.0
    } else {
        value
    }
}

fn flush_vec3(v: [f32; 3]) -> [f32; 3] {
    [flush_pc24(v[0]), flush_pc24(v[1]), flush_pc24(v[2])]
}

fn is_finite_vec3(v: [f32; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

fn wrap_angle(angle: f32) -> f32 {
    if !angle.is_finite() {
        return 0.0;
    }
    let mut wrapped = (angle + PI).rem_euclid(TAU) - PI;
    if wrapped <= -PI {
        wrapped += TAU;
    }
    flush_pc24(wrapped)
}

fn sanitize_direction(raw: [f32; 3]) -> [f32; 3] {
    let cleaned = raw.map(|c| {
        if !c.is_finite() || c.abs() < 1e-6 {
            0.0
        } else {
            c
        }
    });
    let len_sq = cleaned[0] * cleaned[0] + cleaned[1] * cleaned[1] + cleaned[2] * cleaned[2];
    if !len_sq.is_finite() || len_sq < 1e-10 {
        return [0.0, 0.0, 1.0];
    }
    let inv = 1.0 / len_sq.sqrt();
    let mut dir = [cleaned[0] * inv, cleaned[1] * inv, cleaned[2] * inv];
    if dir[1].abs() > 0.98 {
        dir[1] = dir[1].signum() * 0.98;
        let horiz = (dir[0] * dir[0] + dir[2] * dir[2]).sqrt();
        let target_horiz = (1.0 - dir[1] * dir[1]).sqrt();
        if horiz > 1e-5 {
            let scale = target_horiz / horiz;
            dir[0] *= scale;
            dir[2] *= scale;
        } else {
            dir[0] = 0.0;
            dir[2] = target_horiz;
        }
    }
    [
        if dir[0].abs() < 1e-6 { 0.0 } else { dir[0] },
        if dir[1].abs() < 1e-6 { 0.0 } else { dir[1] },
        if dir[2].abs() < 1e-6 { 0.0 } else { dir[2] },
    ]
}

fn yaw_from_direction(dir: [f32; 3]) -> f32 {
    let x = flush_pc24(dir[0]);
    let z = flush_pc24(dir[2]);
    if x * x + z * z < 1e-8 {
        0.0
    } else {
        wrap_angle(x.atan2(z))
    }
}

fn direction_from_yaw(yaw: f32) -> [f32; 3] {
    let (s, c) = yaw.sin_cos();
    sanitize_direction([s, 0.0, c])
}

fn move_toward(current: f32, target: f32, max_delta: f32) -> f32 {
    let diff = target - current;
    if diff.abs() <= max_delta {
        target
    } else {
        current + diff.signum() * max_delta
    }
}

fn dist_sq_3d(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

fn dist_sq_xz(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dz = a[2] - b[2];
    dx * dx + dz * dz
}

fn vec_mul_matrix(v: [f32; 3], m: &SMatrix) -> [f32; 3] {
    let e = &m.elements;
    flush_vec3([
        v[0] * e[0] + v[1] * e[4] + v[2] * e[8] + e[12],
        v[0] * e[1] + v[1] * e[5] + v[2] * e[9] + e[13],
        v[0] * e[2] + v[1] * e[6] + v[2] * e[10] + e[14],
    ])
}

/// Convert a world-space position into the parent-local coordinate space of `frame`
/// so `set_frame_position` places `frame` at `world_pos` even under rotated, scaled,
/// or translated parent frames.
fn world_pos_to_frame_local(
    arena: &mut ModelArena,
    frame: FrameKey,
    world_pos: [f32; 3],
) -> [f32; 3] {
    let parent = arena.links(frame).ok().and_then(|l| l.parent);
    let Some(parent_key) = parent else {
        return flush_vec3(world_pos);
    };
    let Ok(parent_world) = arena.world_matrix(parent_key) else {
        return flush_vec3(world_pos);
    };
    let e = &parent_world.elements;
    let d0 = f64::from(world_pos[0]) - f64::from(e[12]);
    let d1 = f64::from(world_pos[1]) - f64::from(e[13]);
    let d2 = f64::from(world_pos[2]) - f64::from(e[14]);
    let a00 = f64::from(e[0]);
    let a01 = f64::from(e[4]);
    let a02 = f64::from(e[8]);
    let a10 = f64::from(e[1]);
    let a11 = f64::from(e[5]);
    let a12 = f64::from(e[9]);
    let a20 = f64::from(e[2]);
    let a21 = f64::from(e[6]);
    let a22 = f64::from(e[10]);

    let c00 = a11 * a22 - a12 * a21;
    let c01 = a10 * a22 - a12 * a20;
    let c02 = a10 * a21 - a11 * a20;
    let det = a00 * c00 - a01 * c01 + a02 * c02;
    if !det.is_finite() || det.abs() <= 1e-12 {
        return flush_vec3([d0 as f32, d1 as f32, d2 as f32]);
    }
    let lx = (d0 * c00 - a01 * (d1 * a22 - a12 * d2) + a02 * (d1 * a21 - a11 * d2)) / det;
    let ly = (a00 * (d1 * a22 - a12 * d2) - d0 * c01 + a02 * (a10 * d2 - d1 * a20)) / det;
    let lz = (a00 * (a11 * d2 - d1 * a21) - a01 * (a10 * d2 - d1 * a20) + d0 * c02) / det;
    flush_vec3([lx as f32, ly as f32, lz as f32])
}

fn next_prng(state: &mut u32) -> u32 {
    let mut x = if *state == 0 {
        DEFAULT_PRNG_SEED
    } else {
        *state
    };
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    x
}

fn next_prng_unit(state: &mut u32) -> f32 {
    let raw = next_prng(state) & 0x00ff_ffff;
    (raw as f32) / (0x0100_0000 as f32)
}

fn wheel_roll_quat(angle_rad: f32) -> SQuat {
    // In LS3DF row-vector `SMatrix::set_rot3`, positive X-roll (top `+Y` moving
    // forward toward `+Z`) requires `q_x = -sin(angle / 2)` so `elements[6] > 0`.
    let half = -wrap_angle(angle_rad) * 0.5;
    let (s, c) = half.sin_cos();
    SQuat {
        wxyz: [flush_pc24(c), flush_pc24(s), 0.0, 0.0],
    }
}

pub(super) fn save_frame_state_once(
    arena: &ModelArena,
    saved_frames: &mut Vec<SavedFrameState>,
    frame: FrameKey,
) {
    if saved_frames.iter().any(|entry| entry.frame == frame) {
        return;
    }
    let orig_on = u32::from(arena.graph.frame_is_on(frame).unwrap_or(false));
    let orig_parent = arena.links(frame).ok().and_then(|links| links.parent);
    saved_frames.push(SavedFrameState {
        frame,
        orig_on,
        orig_parent,
    });
}

// ---------------------------------------------------------------------------
// Session anchor, player position, wheel discovery & collision ground query
// ---------------------------------------------------------------------------

fn resolve_player_actor(session: &MissionLoadSession) -> Option<ActorReferenceId> {
    if let Some(player) = session.game_inline.get_player() {
        return Some(player);
    }
    if let Some(loader) = session.loader.as_ref() {
        let world = &loader.content.actors.world;
        for slot in world.source(ActorSource::Primary).iter().rev() {
            let Some(actor) = *slot else {
                continue;
            };
            if let Ok(st) = world.state(actor) {
                if st.vtable == ActorVtable::Player || st.actor_type() == ACTOR_PLAYER {
                    return Some(actor);
                }
            }
        }
    }
    None
}

fn resolve_live_actor_frame(
    session: &MissionLoadSession,
    actor: ActorReferenceId,
) -> Option<FrameKey> {
    let loader = session.loader.as_ref()?;
    let frame_ref = loader.content.actors.world.state(actor).ok()?.frame?;
    let key = FrameKey(frame_ref.identity());
    if session.arena.lookup_reference(key) == frame_ref && session.arena.frame(key).is_ok() {
        Some(key)
    } else {
        None
    }
}

fn resolve_player_position(session: &mut MissionLoadSession) -> Option<[f32; 3]> {
    if let Some(car_actor) = session.gameplay_tick.in_car {
        if let Some(car_frame) = resolve_live_actor_frame(session, car_actor) {
            if let Ok(pos) = session.arena.frame_world_position(car_frame) {
                if is_finite_vec3(pos) {
                    return Some(flush_vec3(pos));
                }
            }
        }
    }
    if let Some(player) = resolve_player_actor(session) {
        if let Some(pframe) = resolve_live_actor_frame(session, player) {
            if let Ok(pos) = session.arena.frame_world_position(pframe) {
                if is_finite_vec3(pos) {
                    return Some(flush_vec3(pos));
                }
            }
        }
        if let Some(loader) = session.loader.as_ref() {
            if let Ok(st) = loader.content.actors.world.state(player) {
                let pos = st.pos();
                if is_finite_vec3(pos) {
                    return Some(flush_vec3(pos));
                }
            }
        }
    }
    let inline_pos = session.game_inline.player_pos();
    if is_finite_vec3(inline_pos)
        && (inline_pos[0].abs() > 1e-4 || inline_pos[1].abs() > 1e-4 || inline_pos[2].abs() > 1e-4)
    {
        return Some(flush_vec3(inline_pos));
    }
    None
}

fn resolve_anchor_position(
    session: &mut MissionLoadSession,
    scene: Option<crate::scene_ownership::SceneKey>,
) -> [f32; 3] {
    if let Some(player_pos) = resolve_player_position(session) {
        return player_pos;
    }
    if let Some(scene_key) = scene {
        if let Ok(Some(cam)) = session.arena.scene_active_camera(scene_key) {
            if let Ok(pos) = session.arena.frame_world_position(cam.frame()) {
                if is_finite_vec3(pos) {
                    return flush_vec3(pos);
                }
            }
        }
    }
    [0.0, 0.0, 0.0]
}

pub(super) fn query_ground_height_bounded(
    collision: &GameCollision,
    pos: [f32; 3],
    max_delta: f32,
) -> f32 {
    let base_y = flush_pc24(pos[1]);
    if !collision.loaded_level() {
        return base_y;
    }
    let origin = [
        flush_pc24(pos[0]),
        flush_pc24(base_y + GROUND_RAY_UP_M),
        flush_pc24(pos[2]),
    ];
    let delta = [0.0, -GROUND_RAY_SPAN_M, 0.0];
    let request = CollisionLineRequest {
        origin,
        delta,
        selector: -1,
        reject_mask: 0,
    };
    let mut outputs = CollisionLineOutputs {
        point: Some([0.0; 3]),
        normal: None,
    };
    let mut traversal = CollisionTraversalState::default();
    let mut resolver = NoDynamicCollisionResolver;
    if let Ok(Some(hit)) =
        collision.test_line_v(&request, &mut outputs, &mut traversal, &mut resolver)
    {
        let candidate_y = outputs
            .point
            .and_then(|pt| pt[1].is_finite().then_some(pt[1]))
            .unwrap_or_else(|| origin[1] + delta[1] * hit.fraction);
        if candidate_y.is_finite() && (candidate_y - base_y).abs() <= max_delta {
            return flush_pc24(candidate_y);
        }
    }
    base_y
}

fn frame_name_is_wheel(name: &[u8]) -> bool {
    let trimmed = match name.iter().position(|&b| b == 0) {
        Some(nul) => &name[..nul],
        None => name,
    };
    if trimmed.len() < 4 {
        return false;
    }
    let tail = &trimmed[trimmed.len() - 4..];
    tail.eq_ignore_ascii_case(b"WHL0")
        || tail.eq_ignore_ascii_case(b"WHR0")
        || tail.eq_ignore_ascii_case(b"WHL1")
        || tail.eq_ignore_ascii_case(b"WHR1")
}

fn collect_wheel_frames(arena: &ModelArena, car_frame: FrameKey) -> Vec<FrameKey> {
    let mut wheels = Vec::new();
    let mut stack = Vec::new();
    if let Ok(links) = arena.links(car_frame) {
        let mut child = links.child;
        while let Some(c) = child {
            stack.push(c);
            child = arena.links(c).ok().and_then(|l| l.next);
        }
    }
    let mut visited = 0usize;
    while let Some(key) = stack.pop() {
        if visited >= MAX_LOOKUP_VISITS {
            break;
        }
        visited += 1;
        if let Ok(name) = arena.frame_name_or_empty(key) {
            if frame_name_is_wheel(name) {
                wheels.push(key);
                continue;
            }
        }
        if let Ok(links) = arena.links(key) {
            let mut child = links.child;
            while let Some(c) = child {
                stack.push(c);
                child = arena.links(c).ok().and_then(|l| l.next);
            }
        }
    }
    wheels
}

fn bytes_contain_ascii_ci(haystack: &[u8], needle_upper: &[u8]) -> bool {
    if needle_upper.is_empty() || haystack.len() < needle_upper.len() {
        return false;
    }
    haystack
        .windows(needle_upper.len())
        .any(|window| window.eq_ignore_ascii_case(needle_upper))
}

fn trim_nul_and_local_name(name: &[u8]) -> &[u8] {
    let trimmed = match name.iter().position(|&b| b == 0) {
        Some(nul) => &name[..nul],
        None => name,
    };
    match trimmed.iter().rposition(|&b| b == b'.') {
        Some(dot) => &trimmed[dot + 1..],
        None => trimmed,
    }
}

/// Returns `true` for brake (`STOP`/`LIGHTBR*`), reverse (`LIGHTBA*`),
/// blinker (`LIGHTBI*`), or interior (`LIGHTIN*`) car light frames that should
/// remain off during normal nighttime cruising.
fn frame_name_is_excluded_car_light(name: &[u8]) -> bool {
    let local = trim_nul_and_local_name(name);
    if local.is_empty() {
        return false;
    }
    bytes_contain_ascii_ci(local, b"STOP")
        || bytes_contain_ascii_ci(local, b"LIGHTBR")
        || bytes_contain_ascii_ci(local, b"LIGHTBA")
        || bytes_contain_ascii_ci(local, b"LIGHTBI")
        || bytes_contain_ascii_ci(local, b"LIGHTIN")
}

/// Returns `true` for headlight/taillight glow or light child frames on a car
/// (`LIGHTLI*`, `LIGHTRE*`, generic `LIGHT*`, `SVETLO*`, `GLOW*`, `HEADLIGHT*`),
/// excluding brake, reverse, blinker, and interior frames.
fn frame_name_is_night_headlight(name: &[u8]) -> bool {
    let local = trim_nul_and_local_name(name);
    if local.is_empty() || frame_name_is_excluded_car_light(local) {
        return false;
    }
    bytes_contain_ascii_ci(local, b"HEADLIGHT")
        || bytes_contain_ascii_ci(local, b"LIGHT")
        || bytes_contain_ascii_ci(local, b"SVETLO")
        || bytes_contain_ascii_ci(local, b"GLOW")
}

fn frame_name_is_billboard(name: &[u8]) -> bool {
    let local = trim_nul_and_local_name(name);
    local.len() >= 9 && local[..9].eq_ignore_ascii_case(b"BILLBOARD")
}

fn collect_car_headlight_frames(arena: &ModelArena, car_frame: FrameKey) -> Vec<FrameKey> {
    let mut lights = Vec::new();
    // Stack entries: (frame_key, inside_matched_headlight_subtree)
    let mut stack: Vec<(FrameKey, bool)> = Vec::new();
    if let Ok(links) = arena.links(car_frame) {
        let mut child = links.child;
        while let Some(c) = child {
            stack.push((c, false));
            child = arena.links(c).ok().and_then(|l| l.next);
        }
    }
    let mut visited = 0usize;
    while let Some((key, under_headlight)) = stack.pop() {
        if visited >= MAX_LOOKUP_VISITS {
            break;
        }
        visited += 1;
        let name = arena.frame_name_or_empty(key).unwrap_or(&[]);
        if frame_name_is_excluded_car_light(name) {
            // Skip brake, reverse, blinker, and interior subtrees completely.
            continue;
        }
        let is_headlight = frame_name_is_night_headlight(name);
        let is_headlight_billboard = under_headlight && frame_name_is_billboard(name);
        if (is_headlight || is_headlight_billboard) && !lights.contains(&key) {
            lights.push(key);
        }
        let child_under_headlight = under_headlight || is_headlight;
        if let Ok(links) = arena.links(key) {
            let mut child = links.child;
            while let Some(c) = child {
                stack.push((c, child_under_headlight));
                child = arena.links(c).ok().and_then(|l| l.next);
            }
        }
    }
    lights
}

fn resolve_player_car_frame(session: &MissionLoadSession) -> Option<FrameKey> {
    if let Some(car_actor) = session.gameplay_tick.in_car {
        if let Some(frame) = resolve_live_actor_frame(session, car_actor) {
            return Some(frame);
        }
    }
    if let Some(player) = resolve_player_actor(session) {
        if let Some(loader) = session.loader.as_ref() {
            if let Ok(human) = loader.content.actors.world.human(player) {
                if let Some(car_actor) = human.car() {
                    if let Some(frame) = resolve_live_actor_frame(session, car_actor) {
                        return Some(frame);
                    }
                }
            }
        }
    }
    None
}

/// Traffic follows the mission lighting. The player's switch applies only
/// to the current driver seat and expires on exit or a change of car.
///
/// Every modified child frame's original `(orig_on, orig_parent)` is saved once
/// in [`CityTickState::saved_frames`] and cleanly restored by
/// [`release_city_tick_state`].
pub(super) fn tick_night_headlights(
    session: &mut MissionLoadSession,
    state: &mut CityTickState,
) -> usize {
    let night = session.game_inline.night_mission();
    let manual = state.driver_headlights(session);
    if manual.is_none() {
        state.headlights_override = None;
    }
    // Cars with native lamp records receive a single DoLights pass after
    // scripts. Name discovery would also toggle their source transforms.
    let player = resolve_player_car_frame(session).filter(|_| {
        session
            .gameplay_tick
            .in_car
            .and_then(|car| session.vehicle_main_lights(car))
            .is_none()
    });
    let mut car_roots = Vec::new();
    if night && session.city_traffic_visible() {
        for car in &state.traffic_cars {
            if car
                .car_actor
                .and_then(|actor| session.vehicle_main_lights(actor))
                .is_some()
            {
                continue;
            }
            if session.arena.frame(car.frame).is_ok() && !car_roots.contains(&car.frame) {
                car_roots.push(car.frame);
            }
        }
    }
    if let Some(frame) = player.filter(|_| night || manual.is_some()) {
        if !car_roots.contains(&frame) {
            car_roots.push(frame);
        }
    }

    // Return parked cars and inactive lamps to their original visibility.
    // Even a parked car must lose its glow if its engine caught fire.
    state.lit_car_headlights.retain(|(root, lamps)| {
        let disabled = session.gameplay_tick.vehicle_disabled(*root);
        if !disabled && car_roots.contains(root) {
            return true;
        }
        for &lamp in lamps {
            if let Some(saved) = state.saved_frames.iter().find(|saved| saved.frame == lamp) {
                let on = if disabled { 0 } else { saved.orig_on };
                let _ = session.arena.set_frame_on(lamp, on);
                let _ = session.arena.update_frame(lamp);
            }
        }
        false
    });

    let mut total_lit = 0usize;
    for car_frame in car_roots {
        if session.gameplay_tick.vehicle_disabled(car_frame) {
            continue;
        }
        let on = if Some(car_frame) == player {
            manual.unwrap_or(night)
        } else {
            night
        };
        let light_frames = if let Some((_, cached)) = state
            .lit_car_headlights
            .iter()
            .find(|(root, _)| *root == car_frame)
        {
            cached.clone()
        } else {
            let discovered = collect_car_headlight_frames(&session.arena, car_frame);
            state
                .lit_car_headlights
                .push((car_frame, discovered.clone()));
            discovered
        };

        for light_frame in light_frames {
            if session.arena.frame(light_frame).is_err() {
                continue;
            }
            save_frame_state_once(&session.arena, &mut state.saved_frames, light_frame);
            if session.arena.graph.frame_is_on(light_frame).ok() != Some(on) {
                let _ = session.arena.set_frame_on(light_frame, u32::from(on));
                let _ = session.arena.update_frame(light_frame);
            }
            if session
                .arena
                .graph
                .frame_is_on(light_frame)
                .unwrap_or(false)
            {
                total_lit += 1;
            }
        }
    }

    total_lit
}

// ---------------------------------------------------------------------------
// Road-network traversal helpers (`RoadNetwork`: `S_road_crossing` + `S_road_node`)
// ---------------------------------------------------------------------------

pub(super) fn road_point_position(net: &RoadNetwork, id: u16) -> Option<[f32; 3]> {
    if id == ROAD_INVALID_NODE {
        return None;
    }
    let pos = if id & ROAD_ZONE_BIT != 0 {
        net.links.get(usize::from(id & !ROAD_ZONE_BIT))?.position()
    } else {
        net.nodes.get(usize::from(id))?.position()
    };
    if is_finite_vec3(pos) {
        Some(flush_vec3(pos))
    } else {
        None
    }
}

fn read_le_f32(bytes: &[u8], offset: usize) -> Option<f32> {
    let slice: [u8; 4] = bytes.get(offset..offset + 4)?.try_into().ok()?;
    let val = f32::from_le_bytes(slice);
    val.is_finite().then_some(val)
}

fn road_point_speed(net: &RoadNetwork, id: u16, prng: &mut u32) -> f32 {
    let raw = if id == ROAD_INVALID_NODE {
        None
    } else if id & ROAD_ZONE_BIT != 0 {
        net.links
            .get(usize::from(id & !ROAD_ZONE_BIT))
            .and_then(|link| read_le_f32(&link.bytes, ROAD_LINK_SNAP_OFFSET))
    } else {
        net.nodes
            .get(usize::from(id))
            .and_then(|node| read_le_f32(&node.bytes, ROAD_NODE_SNAP_OFFSET))
    };
    let jitter = (next_prng_unit(prng) - 0.5) * 1.6;
    match raw {
        Some(speed) if (5.0..=25.0).contains(&speed) => {
            (speed + jitter).clamp(TRAFFIC_SPEED_MIN_MPS, TRAFFIC_SPEED_MAX_MPS)
        }
        _ => {
            (TRAFFIC_SPEED_DEFAULT_MPS + jitter).clamp(TRAFFIC_SPEED_MIN_MPS, TRAFFIC_SPEED_MAX_MPS)
        }
    }
}

fn push_unique_neighbor(out: &mut Vec<u16>, candidate: u16) {
    if !out.contains(&candidate) {
        out.push(candidate);
    }
}

pub(super) fn road_next_neighbors(net: &RoadNetwork, current: u16, prev: u16) -> Vec<u16> {
    let mut forward = Vec::new();
    let mut fallback_prev = false;

    if current & ROAD_ZONE_BIT != 0 {
        if let Some(link) = net.links.get(usize::from(current & !ROAD_ZONE_BIT)) {
            let (e0, e1) = link.endpoints();
            for ep in [e0, e1] {
                if ep == ROAD_INVALID_NODE || ep == current {
                    continue;
                }
                if road_point_position(net, ep).is_none() {
                    continue;
                }
                if ep == prev {
                    fallback_prev = true;
                } else {
                    push_unique_neighbor(&mut forward, ep);
                }
            }
        }
    } else if let Some(node) = net.nodes.get(usize::from(current)) {
        for lane in 0..ROAD_LANES {
            let flag = node.lane_flag(lane);
            let target = if flag != ROAD_INVALID_NODE && road_point_position(net, flag).is_some() {
                Some(flag)
            } else {
                let nbr = node.lane_neighbor(lane);
                if nbr != ROAD_INVALID_NODE && road_point_position(net, nbr).is_some() {
                    Some(nbr)
                } else {
                    None
                }
            };
            if let Some(ep) = target {
                if ep == current {
                    continue;
                }
                if ep == prev {
                    fallback_prev = true;
                } else {
                    push_unique_neighbor(&mut forward, ep);
                }
            }
        }
        // Fallback for minimal graphs where links point to a crossing without
        // populating crossing lane_flags.
        if forward.is_empty() && !fallback_prev {
            for (idx, link) in net.links.iter().enumerate() {
                if idx >= usize::from(ROAD_ZONE_BIT) {
                    break;
                }
                let (e0, e1) = link.endpoints();
                if e0 == current || e1 == current {
                    let link_id = (idx as u16) | ROAD_ZONE_BIT;
                    if link_id == prev {
                        fallback_prev = true;
                    } else {
                        push_unique_neighbor(&mut forward, link_id);
                    }
                }
            }
        }
    }

    if forward.is_empty() && fallback_prev && road_point_position(net, prev).is_some() {
        forward.push(prev);
    }
    forward
}

pub(super) fn compute_segment_pose(
    p_from: [f32; 3],
    p_to: [f32; 3],
    progress: f32,
    length: f32,
    lane_offset_m: f32,
) -> ([f32; 3], [f32; 3]) {
    let t = if length > 1e-4 {
        (progress / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = p_to[0] - p_from[0];
    let dy = p_to[1] - p_from[1];
    let dz = p_to[2] - p_from[2];
    let horiz_len = (dx * dx + dz * dz).sqrt();
    let (fwd_x, fwd_z) = if horiz_len > 1e-4 {
        (dx / horiz_len, dz / horiz_len)
    } else {
        (0.0, 1.0)
    };
    let slope = if horiz_len > 1e-4 {
        (dy / horiz_len).clamp(-0.35, 0.35)
    } else {
        0.0
    };
    let dir = sanitize_direction([fwd_x, slope, fwd_z]);
    // LS3DF left-handed frame: +X is right, +Y is up, +Z is forward -> right = (fwd_z, 0, -fwd_x).
    let right_x = fwd_z;
    let right_z = -fwd_x;
    let pos = flush_vec3([
        p_from[0] + dx * t + right_x * lane_offset_m,
        p_from[1] + dy * t,
        p_from[2] + dz * t + right_z * lane_offset_m,
    ]);
    (pos, dir)
}

// ---------------------------------------------------------------------------
// Subsystem 1: Traffic cars (`C_traffic_car::AI` 0x4afc40 / `Update` 0x4b5270)
// ---------------------------------------------------------------------------

fn tick_traffic_cars(
    session: &mut MissionLoadSession,
    state: &mut CityTickState,
    primary_sector: Option<FrameKey>,
    anchor_pos: [f32; 3],
    player_pos: Option<[f32; 3]>,
    dt_ms: u32,
    dt_sec: f32,
) -> Result<(usize, usize), String> {
    // Respect `C_traffic_car::scipni_vcil` (hidden) flag (`C_trf_c.cpp:1717`).
    if session.traffic_car_statics.scipni_vcil {
        state.traffic_yield_states.clear();
        return Ok((0, 0));
    }

    let player_driven_car = session
        .gameplay_tick
        .in_car
        .filter(|_| !session.player_is_passenger());

    // Prune stale or player-hijacked traffic cars from active tracking.
    state.traffic_cars.retain(|car| {
        if player_driven_car.is_some() && car.car_actor == player_driven_car {
            return false;
        }
        let Some(elem) = session
            .traffic_car_statics
            .v_elems_external
            .get(car.pool_index)
        else {
            return false;
        };
        elem.frame == Some(car.frame)
            && !elem.taken_over
            && !elem.driver_out
            && !elem.swapped
            && session.arena.frame(car.frame).is_ok()
    });

    // Spawn selection and braking must see the same parked cars and roadblocks.
    let mut static_obstacles = Vec::new();
    let parked = state
        .commandeered_traffic_cars
        .iter()
        .filter(|(_, actor, _)| session.gameplay_tick.in_car != Some(*actor))
        .map(|&(_, _, frame)| frame);
    let static_frames: Vec<_> = session
        .gameplay_tick
        .police_roadblock_frames()
        .chain(parked)
        .collect();
    for frame in static_frames {
        if state.traffic_cars.iter().any(|c| c.frame == frame)
            || !session.arena.graph.frame_is_on(frame).unwrap_or(false)
        {
            continue;
        }
        if let (Ok(pos), Ok(dir)) = (
            session.arena.frame_world_position(frame),
            session.arena.frame_world_direction(frame),
        ) {
            if is_finite_vec3(pos) {
                static_obstacles.push(ambient_traffic::Obstacle::static_car(
                    flush_vec3(pos),
                    sanitize_direction(dir),
                ));
            }
        }
    }

    // Host pool placement on eligible directed roads near the player / camera.
    let pool_len = session.traffic_car_statics.v_elems_external.len();
    let can_activate = !session.traffic_car_statics.dame_slofika_vcil
        && state.traffic_cars.len() < TRAFFIC_MAX_ACTIVE_CARS
        && pool_len > state.traffic_cars.len();

    if can_activate {
        let mut to_spawn: Vec<ActiveTrafficCarState> = Vec::new();
        if let Some(net) = session.roads.network() {
            let candidates = collect_candidate_road_segments(net, anchor_pos);
            if !candidates.is_empty() {
                let mut cand_cursor = 0usize;
                let reserved_patrol = (pool_len > TRAFFIC_MAX_ACTIVE_CARS)
                    .then(|| session.patrol_pool_reservation(state))
                    .flatten();

                for (pool_idx, elem) in session
                    .traffic_car_statics
                    .v_elems_external
                    .iter()
                    .enumerate()
                {
                    if state.traffic_cars.len() + to_spawn.len() >= TRAFFIC_MAX_ACTIVE_CARS {
                        break;
                    }
                    // Leave the pool (and saved pool indices) untouched. If
                    // the first eligible cruiser was already seen, ordinary
                    // traffic gets the final slot in its original order.
                    if state.traffic_cars.len() + to_spawn.len() + 1 == TRAFFIC_MAX_ACTIVE_CARS
                        && reserved_patrol.is_some_and(|index| pool_idx < index)
                    {
                        continue;
                    }
                    if state
                        .traffic_cars
                        .iter()
                        .any(|active| active.pool_index == pool_idx)
                        || state
                            .commandeered_traffic_cars
                            .iter()
                            .any(|&(idx, _, _)| idx == pool_idx)
                    {
                        continue;
                    }
                    if elem.taken_over || elem.driver_out || elem.swapped {
                        continue;
                    }
                    if player_driven_car.is_some() && elem.car == player_driven_car {
                        continue;
                    }
                    let Some(frame) = elem.frame else {
                        continue;
                    };
                    if session.arena.frame(frame).is_err()
                        || session.gameplay_tick.vehicle_disabled(frame)
                        || elem
                            .car
                            .is_some_and(|actor| session.traffic_car_hidden(actor))
                    {
                        continue;
                    }

                    // Spread spawned cars across distinct nearby road links and both
                    // directions while staying >= 12 m clear of the player and
                    // >= 10 m clear of other traffic cars.
                    let Some(chosen) = select_traffic_spawn_candidate(
                        net,
                        &session.collision,
                        &candidates,
                        cand_cursor,
                        player_pos,
                        &state.traffic_cars,
                        &to_spawn,
                        &static_obstacles,
                        &mut state.prng_state,
                    ) else {
                        // All legal positions are occupied for this tick.
                        break;
                    };
                    cand_cursor = (chosen.candidate_index + 1) % candidates.len();
                    let target_speed =
                        road_point_speed(net, chosen.seg.from_id, &mut state.prng_state);
                    let wheels = collect_wheel_frames(&session.arena, frame);
                    to_spawn.push(ActiveTrafficCarState {
                        pool_index: pool_idx,
                        frame,
                        car_actor: elem.car,
                        from_id: chosen.seg.from_id,
                        to_id: chosen.seg.to_id,
                        seg_progress: chosen.seg_progress,
                        seg_length: chosen.seg.length,
                        pos: chosen.pos,
                        dir: chosen.dir,
                        speed_mps: target_speed * 0.6,
                        target_speed_mps: target_speed,
                        lane_offset_m: TRAFFIC_LANE_OFFSET_M,
                        wheel_spin_rad: 0.0,
                        wheel_frames: wheels,
                    });
                }
            }
        }

        for car in to_spawn {
            if let Some(actor) = car.car_actor {
                session.deploy_pooled_car_entry(actor)?;
            }
            save_frame_state_once(&session.arena, &mut state.saved_frames, car.frame);
            let currently_unlinked = session
                .arena
                .links(car.frame)
                .ok()
                .is_some_and(|l| l.parent.is_none());
            if let Some(primary) = primary_sector.filter(|_| currently_unlinked) {
                let _ = session.arena.link_frame(car.frame, Some(primary), 0);
            }
            let _ = session.arena.set_frame_on(car.frame, 1);
            let _ = session.arena.set_frame_position(car.frame, car.pos);
            let _ = session.arena.set_frame_direction(car.frame, car.dir, 0.0);
            let _ = session.arena.update_frame(car.frame);
            if let Some(elem) = session
                .traffic_car_statics
                .v_elems_external
                .get_mut(car.pool_index)
            {
                elem.active = true;
                if let Some(driver) = elem.driver.as_mut() {
                    driver.prev_pos = car.pos;
                }
            }
            if let (Some(car_actor), Some(loader)) = (car.car_actor, session.loader.as_mut()) {
                if let Ok(base) = loader.content.actors.world.state_mut_inner(car_actor) {
                    base.set_pos(car.pos);
                    base.set_dir(car.dir);
                }
            }
            state.traffic_cars.push(car);
        }
    }

    if state.traffic_cars.is_empty() {
        state.traffic_yield_states.clear();
        return Ok((0, 0));
    }

    state.traffic_yield_states.retain(|entry| {
        state
            .traffic_cars
            .iter()
            .any(|car| car.frame == entry.frame)
    });

    // Keep the patrol driver's start-of-frame view. Ordinary traffic also
    // sees the poses already committed this tick, so two approaching cars
    // cannot both spend the same free space between their bumpers.
    let snapshots: Vec<_> = state
        .traffic_cars
        .iter()
        .map(|car| (car.pos, car.dir))
        .collect();
    let mut occupied: Vec<_> = state
        .traffic_cars
        .iter()
        .map(|car| {
            // A wreck still occupies its footprint but cannot claim a crossing.
            let route = session
                .roads
                .network()
                .filter(|_| !session.gameplay_tick.vehicle_disabled(car.frame));
            ambient_traffic::Obstacle::traffic(car, route)
        })
        .collect();
    occupied.extend(static_obstacles);
    let player_dir = session
        .gameplay_tick
        .in_car
        .map(|_| direction_from_yaw(session.gameplay_tick.player_yaw));
    let player = player_pos.map(|pos| ambient_traffic::Obstacle::player(pos, player_dir));

    // Combine explicit raised bridge zones with any live signaling/raised `C_bridge` actors.
    let mut raised_bridge_zones = state.raised_bridge_zones.clone();
    if let Some(loader) = session.loader.as_ref() {
        let world = &loader.content.actors.world;
        let globals = world.bridge_globals();
        for source in [ActorSource::Primary, ActorSource::Static] {
            for slot in world.source(source) {
                let Some(actor) = *slot else {
                    continue;
                };
                let Ok(st) = world.state(actor) else {
                    continue;
                };
                if st.vtable != ActorVtable::Bridge {
                    continue;
                }
                let Ok(b) = world.bridge(actor) else {
                    continue;
                };
                let is_raised = b.state != BRIDGE_DOWN
                    || b.angle.abs() > 0.02
                    || (b.index < globals.bridge_is_up.len()
                        && (globals.bridge_is_up[b.index] != 0
                            || globals.bridge_need_up[b.index] != 0));
                if !is_raised {
                    continue;
                }
                if let Some(frame) = resolve_live_actor_frame(session, actor) {
                    if let Ok(pos) = session.arena.frame_world_position(frame) {
                        if is_finite_vec3(pos) {
                            raised_bridge_zones.push(flush_vec3(pos));
                        }
                    }
                }
                if let Some(other_ref) = b.other_frame {
                    let other_key = FrameKey(other_ref.identity());
                    if session.arena.lookup_reference(other_key) == other_ref {
                        if let Ok(pos) = session.arena.frame_world_position(other_key) {
                            if is_finite_vec3(pos) {
                                raised_bridge_zones.push(flush_vec3(pos));
                            }
                        }
                    }
                }
            }
        }
    }

    let mut moved_count = 0usize;

    for (idx, car) in state.traffic_cars.iter_mut().enumerate() {
        if session.gameplay_tick.vehicle_disabled(car.frame) {
            car.speed_mps = 0.0;
            state
                .traffic_yield_states
                .retain(|entry| entry.frame != car.frame);
            continue;
        }
        let Some(braking) = session.traffic_car_brakes(car.car_actor, car.speed_mps)? else {
            state
                .traffic_yield_states
                .retain(|entry| entry.frame != car.frame);
            car.speed_mps = 0.0;
            continue;
        };
        let bridge_yield =
            car_should_yield_for_raised_bridge(car.pos, car.dir, &raised_bridge_zones);
        let effective_braking = braking || bridge_yield;
        let old_pos = car.pos;
        let patrol = session.drive_patrol_car(car, idx, &snapshots, effective_braking, dt_sec);
        let step = if let Some(travel) = patrol {
            state
                .traffic_yield_states
                .retain(|entry| entry.frame != car.frame);
            travel
        } else if let Some(net) = session.roads.network() {
            let other_player = player.filter(|_| {
                car.car_actor.is_none() || car.car_actor != session.gameplay_tick.in_car
            });
            ambient_traffic::drive(
                car,
                net,
                &session.collision,
                &occupied,
                idx,
                other_player,
                effective_braking,
                dt_sec,
                &mut state.prng_state,
                dt_ms,
                &mut state.traffic_yield_states,
            )
        } else {
            car.speed_mps = 0.0;
            state
                .traffic_yield_states
                .retain(|entry| entry.frame != car.frame);
            0.0
        };
        occupied[idx].commit(car);

        // Apply updated transform to the car's arena frame and sync actor state.
        let car_frame = car.frame;
        let new_pos = car.pos;
        let new_dir = car.dir;
        let car_actor = car.car_actor;
        let pool_index = car.pool_index;

        if session.arena.frame(car_frame).is_ok() {
            session
                .arena
                .set_frame_position(car_frame, new_pos)
                .map_err(|error| format!("traffic_car SetPos: {error:?}"))?;
            session
                .arena
                .set_frame_direction(car_frame, new_dir, 0.0)
                .map_err(|error| format!("traffic_car SetDir: {error:?}"))?;
            session
                .arena
                .update_frame(car_frame)
                .map_err(|error| format!("traffic_car Update: {error:?}"))?;

            // Spin all 4 wheel frames (`WHL0`, `WHR0`, `WHL1`, `WHR1`) proportionally
            // to distance traveled.
            if step > 1e-5 && !car.wheel_frames.is_empty() {
                car.wheel_spin_rad = wrap_angle(car.wheel_spin_rad + step / TRAFFIC_WHEEL_RADIUS_M);
                let q = wheel_roll_quat(car.wheel_spin_rad);
                for &wheel in &car.wheel_frames {
                    if session.arena.frame(wheel).is_ok() {
                        let _ = session.arena.graph.assign_rotation(wheel, q);
                        let _ = session.arena.update_frame(wheel);
                    }
                }
            }
        }

        if let Some(elem) = session
            .traffic_car_statics
            .v_elems_external
            .get_mut(pool_index)
        {
            elem.camera_dist = dist_sq_3d(new_pos, anchor_pos).sqrt();
            if let Some(driver) = elem.driver.as_mut() {
                driver.prev_pos = new_pos;
            }
        }
        if let (Some(actor), Some(loader)) = (car_actor, session.loader.as_mut()) {
            if let Ok(base) = loader.content.actors.world.state_mut_inner(actor) {
                base.set_pos(new_pos);
                base.set_dir(new_dir);
            }
            if let Ok(state) = loader.content.actors.world.car_mut(actor) {
                state.set_script_speed_mps(car.speed_mps);
            }
        }

        if dist_sq_3d(old_pos, new_pos) > 1e-8 {
            moved_count += 1;
        }
    }

    Ok((state.traffic_cars.len(), moved_count))
}

// ---------------------------------------------------------------------------
// Subsystem 2: Pedestrians (`C_traffic_generator::AI` 0x44edb0 / `TickElements` 0x44ef70)
// ---------------------------------------------------------------------------

fn build_sidewalk_waypoints(
    web: Option<&WebPathView<'_>>,
    origin: [f32; 3],
    prng: &mut u32,
) -> Vec<[f32; 3]> {
    if let Some(web) = web {
        let count = web.node_count() as usize;
        if count > 0 {
            let max_r2 = PED_SIDEWALK_SEARCH_RADIUS_M * PED_SIDEWALK_SEARCH_RADIUS_M;
            let mut nearby: Vec<usize> = Vec::new();
            for idx in 0..count {
                let Some(node) = web.node(idx) else {
                    continue;
                };
                let flags = node.flags();
                if flags & WEBF_RAIL != 0 || flags & WEBF_BLOCKED != 0 {
                    continue;
                }
                let pos = node.pos();
                if !is_finite_vec3(pos) {
                    continue;
                }
                if dist_sq_xz(pos, origin) <= max_r2 {
                    nearby.push(idx);
                    if nearby.len() >= 64 {
                        break;
                    }
                }
            }
            if !nearby.is_empty() {
                let start = nearby[(next_prng(prng) as usize) % nearby.len()];
                let mut chain = Vec::with_capacity(PED_MAX_PATH_NODES);
                let mut visited = Vec::with_capacity(PED_MAX_PATH_NODES);
                let mut cur = start;
                for _ in 0..PED_MAX_PATH_NODES {
                    let Some(node) = web.node(cur) else {
                        break;
                    };
                    let pos = node.pos();
                    if !is_finite_vec3(pos) {
                        break;
                    }
                    chain.push(flush_vec3(pos));
                    visited.push(cur);

                    let mut candidates = Vec::new();
                    for ci in 0..usize::from(node.connection_count()) {
                        let Some(conn) = node.connection(ci) else {
                            continue;
                        };
                        if conn.flags() & WEBF_ONEWAY != 0 {
                            continue;
                        }
                        let next_idx = usize::from(conn.node_index);
                        if visited.contains(&next_idx) {
                            continue;
                        }
                        if let Some(next_node) = web.node(next_idx) {
                            let nf = next_node.flags();
                            if nf & WEBF_RAIL == 0
                                && nf & WEBF_BLOCKED == 0
                                && is_finite_vec3(next_node.pos())
                            {
                                candidates.push(next_idx);
                            }
                        }
                    }
                    if candidates.is_empty() {
                        break;
                    }
                    cur = candidates[(next_prng(prng) as usize) % candidates.len()];
                }
                if chain.len() >= 2 {
                    return chain;
                }
            }
        }
    }

    // Deterministic rectangular sidewalk patrol loop around the generator origin.
    let base_angle = next_prng_unit(prng) * TAU;
    let half_w = 6.0 + next_prng_unit(prng) * 10.0;
    let half_l = 8.0 + next_prng_unit(prng) * 14.0;
    let (s, c) = base_angle.sin_cos();
    let local_corners = [
        [-half_w, -half_l],
        [half_w, -half_l],
        [half_w, half_l],
        [-half_w, half_l],
    ];
    local_corners
        .into_iter()
        .map(|[lx, lz]| {
            flush_vec3([
                origin[0] + lx * c - lz * s,
                origin[1],
                origin[2] + lx * s + lz * c,
            ])
        })
        .collect()
}

fn load_pedestrian_anim_set(
    session: &mut MissionLoadSession,
    anim_code: u32,
) -> Option<AnimationSetKey> {
    session.host_message_pump.mode()?;
    let idx = session.anim_index.get_anim_index(anim_code);
    if idx <= -1 {
        return None;
    }
    let name = original_anim_info_name(idx)?;
    let installation = &session.installation;
    let loading_anim = &mut session.ls3df_loading_anim;
    let pump = &mut session.host_message_pump;
    match session.caches.create_animation_set(
        &mut session.arena,
        name,
        &mut session.cache_memory,
        &mut |set, path| {
            let path = std::str::from_utf8(path)
                .map_err(|_| "animation path outside ASCII admission".to_string())?;
            open_animation_set_from_installation(set, path, 0, installation, loading_anim, pump)
        },
    ) {
        Ok(created) => created.set,
        Err(_) => None,
    }
}

fn mask_unowned_callback_flags(
    arena: &mut ModelArena,
    saved_callback_flags: &mut Vec<(FrameKey, u32)>,
    model: ModelKey,
) {
    let Ok(model_frames) = arena.model(model).map(|m| m.frames.clone()) else {
        return;
    };
    for child in model_frames {
        if !saved_callback_flags.iter().any(|&(f, _)| f == child) {
            if let Ok(st) = arena.state(child) {
                let bits = st.flags & UNOWNED_ANIM_CALLBACK_FLAGS;
                if bits != 0 && arena.graph.change_flags(child, bits, 0).is_ok() {
                    saved_callback_flags.push((child, bits));
                }
            }
        }
    }
}

fn ensure_pedestrian_walk_anim_set(
    session: &mut MissionLoadSession,
    state: &mut CityTickState,
) -> Option<AnimationSetKey> {
    if state.pedestrian_walk_anim_set.is_some() {
        return state.pedestrian_walk_anim_set;
    }
    if state.pedestrian_walk_anim_attempted || session.host_message_pump.mode().is_none() {
        return None;
    }
    state.pedestrian_walk_anim_attempted = true;
    let walk_set = load_pedestrian_anim_set(session, ANIM_PED_WALK_PRIMARY)
        .or_else(|| load_pedestrian_anim_set(session, ANIM_PED_WALK_FALLBACK));
    if let Some(key) = walk_set {
        if let Ok(owner) = session.arena.animation_sets_mut().get_mut(key) {
            owner.set_options(I3DANIMOP_LOOP);
        }
    }
    state.pedestrian_walk_anim_set = walk_set;
    walk_set
}

fn ensure_pedestrian_panic_anim_set(
    session: &mut MissionLoadSession,
    state: &mut CityTickState,
) -> Option<AnimationSetKey> {
    if state.pedestrian_panic_anim_set.is_some() {
        return state.pedestrian_panic_anim_set;
    }
    if state.pedestrian_panic_anim_attempted || session.host_message_pump.mode().is_none() {
        return None;
    }
    state.pedestrian_panic_anim_attempted = true;
    let panic_set = load_pedestrian_anim_set(session, ANIM_PED_PANIC_RUN_PRIMARY)
        .or_else(|| load_pedestrian_anim_set(session, ANIM_PED_PANIC_RUN_FALLBACK));
    if let Some(key) = panic_set {
        if let Ok(owner) = session.arena.animation_sets_mut().get_mut(key) {
            owner.set_options(I3DANIMOP_LOOP);
        }
    }
    state.pedestrian_panic_anim_set = panic_set;
    panic_set
}

fn ensure_human_idle_alt_anim_set(
    session: &mut MissionLoadSession,
    state: &mut CityTickState,
) -> Option<AnimationSetKey> {
    if state.human_idle_alt_anim_set.is_some() {
        return state.human_idle_alt_anim_set;
    }
    if state.human_idle_alt_anim_attempted || session.host_message_pump.mode().is_none() {
        return None;
    }
    state.human_idle_alt_anim_attempted = true;
    let alt_set = load_pedestrian_anim_set(session, ANIM_HUMAN_IDLE_ALT);
    if let Some(key) = alt_set {
        if let Ok(owner) = session.arena.animation_sets_mut().get_mut(key) {
            owner.set_options(I3DANIMOP_LOOP);
        }
    }
    state.human_idle_alt_anim_set = alt_set;
    alt_set
}

fn ensure_human_hit_anim_set(
    session: &mut MissionLoadSession,
    state: &mut CityTickState,
) -> Option<AnimationSetKey> {
    if state.human_hit_anim_set.is_some() {
        return state.human_hit_anim_set;
    }
    if state.human_hit_anim_attempted || session.host_message_pump.mode().is_none() {
        return None;
    }
    state.human_hit_anim_attempted = true;
    let hit_set = load_pedestrian_anim_set(session, ANIM_HUMAN_HIT_PRIMARY)
        .or_else(|| load_pedestrian_anim_set(session, ANIM_HUMAN_HIT_FALLBACK));
    if let Some(key) = hit_set {
        if let Ok(owner) = session.arena.animation_sets_mut().get_mut(key) {
            owner.set_options(I3DANIMOP_ONCE);
        }
    }
    state.human_hit_anim_set = hit_set;
    hit_set
}

fn ensure_human_death_anim_set(
    session: &mut MissionLoadSession,
    state: &mut CityTickState,
) -> Option<AnimationSetKey> {
    if state.human_death_anim_set.is_some() {
        return state.human_death_anim_set;
    }
    if state.human_death_anim_attempted || session.host_message_pump.mode().is_none() {
        return None;
    }
    state.human_death_anim_attempted = true;
    let death_set = load_pedestrian_anim_set(session, ANIM_HUMAN_DEATH_PRIMARY)
        .or_else(|| load_pedestrian_anim_set(session, ANIM_HUMAN_DEATH_FALLBACK));
    if let Some(key) = death_set {
        if let Ok(owner) = session.arena.animation_sets_mut().get_mut(key) {
            owner.set_options(I3DANIMOP_ONCE);
        }
    }
    state.human_death_anim_set = death_set;
    death_set
}

fn ensure_human_seated_anim_set(
    session: &mut MissionLoadSession,
    state: &mut CityTickState,
    driver: bool,
) -> Option<AnimationSetKey> {
    use crate::human_anim_blender::{
        catalog_codes_for, HumanAnimKey, HumanLocomotionKind, HumanWeaponStance,
    };
    let (cached, attempted, role) = if driver {
        (
            &mut state.human_driver_anim_set,
            &mut state.human_driver_anim_attempted,
            HumanLocomotionKind::CarDriver,
        )
    } else {
        (
            &mut state.human_passenger_anim_set,
            &mut state.human_passenger_anim_attempted,
            HumanLocomotionKind::CarPassenger,
        )
    };
    if cached.is_some() {
        return *cached;
    }
    if *attempted || session.host_message_pump.mode().is_none() {
        return None;
    }
    *attempted = true;
    let (primary, fallback) =
        catalog_codes_for(HumanAnimKey::new(HumanWeaponStance::Unarmed, role));
    let seated = load_pedestrian_anim_set(session, primary)
        .or_else(|| load_pedestrian_anim_set(session, fallback))
        .or_else(|| load_pedestrian_anim_set(session, ANIM_HUMAN_IDLE_PRIMARY));
    if let Some(key) = seated {
        if let Ok(owner) = session.arena.animation_sets_mut().get_mut(key) {
            owner.set_options(I3DANIMOP_LOOP);
        }
    }
    *cached = seated;
    seated
}

fn bind_pedestrian_loop_animation(
    arena: &mut ModelArena,
    saved_ped_callback_flags: &mut Vec<(FrameKey, u32)>,
    animated_ped_models: &mut Vec<ModelKey>,
    prng_state: &mut u32,
    ped_frame: FrameKey,
    anim_set: AnimationSetKey,
    stagger: bool,
) -> bool {
    if !arena
        .state(ped_frame)
        .is_ok_and(|st| st.kind == FrameKind::Model)
    {
        return false;
    }
    let model = ModelKey(ped_frame);
    if arena.model(model).is_err() {
        return false;
    }
    mask_unowned_callback_flags(arena, saved_ped_callback_flags, model);
    if arena
        .set_model_animation_set_host(model, Some(anim_set), 0, 1.0, I3DANIMOP_LOOP as i32)
        .is_ok()
    {
        if stagger {
            let duration_ms = arena
                .animation_sets()
                .get(anim_set)
                .map(|owner| owner.end_time_ms())
                .unwrap_or(0);
            if duration_ms > 0 {
                let stagger_ms = ((next_prng(prng_state) as usize) % (duration_ms as usize)) as i32;
                let _ = arena.set_original_model_animation_time(model, 0, stagger_ms);
            }
        }
        if !animated_ped_models.contains(&model) {
            animated_ped_models.push(model);
        }
        true
    } else {
        false
    }
}

fn compute_pedestrian_stride_delta_ms(dt_ms: u32, speed_mps: f32) -> i32 {
    if !speed_mps.is_finite() || speed_mps <= 0.0 {
        return (dt_ms as f32).clamp(6.0, 45.0).round() as i32;
    }
    ((dt_ms as f32) * (speed_mps / PED_WALK_STRIDE_REF_MPS))
        .clamp(6.0, 45.0)
        .round() as i32
}

/// Trigger a combat hit-flinch or death-collapse reaction on a live pedestrian
/// or mission human matching `target_frame_id` (`frame.0 == target_frame_id`).
///
/// - When `defeated` is `true`, marks `defeated = true` (halting walking),
///   lazily loads `human_death_anim_set` (`0x0086`, fallback `0x006a`), and
///   binds it with `I3DANIMOP_ONCE` (`1`) so subsequent ticks collapse the
///   character cleanly to the ground.
/// - When `defeated` is `false`, sets `hit_anim_ms = 450`, lazily loads
///   `human_hit_anim_set` (`0x00ca`, fallback `0x00c4`), and binds it with
///   `I3DANIMOP_ONCE` (`1`); once `hit_anim_ms` expires, normal idle/walk
///   playback resumes automatically.
pub fn trigger_pedestrian_combat_reaction(
    session: &mut MissionLoadSession,
    state: &mut CityTickState,
    target_frame_id: u32,
    defeated: bool,
) {
    if native_precision::current_precision().is_some() {
        trigger_pedestrian_combat_reaction_inner(session, state, target_frame_id, defeated);
    } else {
        Pc24PrecisionState::run_owner(
            session,
            |s| &mut s.precision,
            |s| trigger_pedestrian_combat_reaction_inner(s, state, target_frame_id, defeated),
        );
    }
}

fn trigger_pedestrian_combat_reaction_inner(
    session: &mut MissionLoadSession,
    state: &mut CityTickState,
    target_frame_id: u32,
    defeated: bool,
) {
    if let Some(ped_idx) = state
        .pedestrians
        .iter()
        .position(|ped| ped.frame.0 == target_frame_id)
    {
        if !defeated && state.pedestrians[ped_idx].defeated {
            return;
        }
        let frame = state.pedestrians[ped_idx].frame;
        if session.arena.frame(frame).is_err() {
            return;
        }
        if defeated {
            state.pedestrians[ped_idx].defeated = true;
            state.pedestrians[ped_idx].hit_anim_ms = 0;
            state.pedestrians[ped_idx].is_walking_anim = false;
        } else {
            state.pedestrians[ped_idx].hit_anim_ms = NPC_HIT_ANIM_DURATION_MS;
            state.pedestrians[ped_idx].is_walking_anim = false;
        }
        let anim_set = if defeated {
            ensure_human_death_anim_set(session, state)
        } else {
            ensure_human_hit_anim_set(session, state)
        };
        if let Some(set_key) = anim_set {
            let model = ModelKey(frame);
            if session
                .arena
                .state(frame)
                .is_ok_and(|st| st.kind == FrameKind::Model)
                && session.arena.model(model).is_ok()
            {
                mask_unowned_callback_flags(
                    &mut session.arena,
                    &mut state.saved_ped_callback_flags,
                    model,
                );
                if session
                    .arena
                    .set_model_animation_set_host(
                        model,
                        Some(set_key),
                        0,
                        1.0,
                        I3DANIMOP_ONCE as i32,
                    )
                    .is_ok()
                    && !state.animated_ped_models.contains(&model)
                {
                    state.animated_ped_models.push(model);
                }
            }
        }
        return;
    }

    // A hit can precede the first city tick. Give the terminal reaction
    // its normal model owner now, without starting other actors' idle clips.
    let target = FrameKey(target_frame_id);
    if defeated
        && !state.mission_humans.iter().any(|h| h.frame == target)
        && session.arena.model(ModelKey(target)).is_ok()
    {
        discover_mission_humans(session, state, Some(target));
    }
    if let Some(human_idx) = state
        .mission_humans
        .iter()
        .position(|human| human.frame == target)
    {
        if !defeated && state.mission_humans[human_idx].defeated {
            return;
        }
        let frame = state.mission_humans[human_idx].frame;
        if session.arena.frame(frame).is_err() {
            return;
        }
        if defeated {
            state.mission_humans[human_idx].defeated = true;
            state.mission_humans[human_idx].hit_anim_ms = 0;
            state.mission_humans[human_idx].bound_idle_anim = false;
        } else {
            state.mission_humans[human_idx].hit_anim_ms = NPC_HIT_ANIM_DURATION_MS;
            state.mission_humans[human_idx].bound_idle_anim = false;
        }
        let anim_set = if defeated {
            ensure_human_death_anim_set(session, state)
        } else {
            ensure_human_hit_anim_set(session, state)
        };
        if let Some(set_key) = anim_set {
            let model = ModelKey(frame);
            if session
                .arena
                .state(frame)
                .is_ok_and(|st| st.kind == FrameKind::Model)
                && session.arena.model(model).is_ok()
            {
                mask_unowned_callback_flags(
                    &mut session.arena,
                    &mut state.saved_ped_callback_flags,
                    model,
                );
                let _ = session.arena.set_model_animation_set_host(
                    model,
                    Some(set_key),
                    0,
                    1.0,
                    I3DANIMOP_ONCE as i32,
                );
            }
        }
    }
}

fn panic_detour(
    obstacle: [f32; 2],
    heading: [f32; 2],
    frame: FrameKey,
    nearby: impl Iterator<Item = [f32; 2]> + Clone,
) -> Option<[f32; 2]> {
    let [x, z] = obstacle;
    let len = x.hypot(z).max(1e-5);
    let mut tangent = [-z / len, x / len];
    let dot = tangent[0] * heading[0] + tangent[1] * heading[1];
    if dot < -0.025 || (dot.abs() <= 0.025 && frame.0 & 1 != 0) {
        tangent = [-tangent[0], -tangent[1]];
    }
    [tangent, [-tangent[0], -tangent[1]]].into_iter().find(|d| {
        // A tangent is perpendicular to its own obstacle up to f32 rounding.
        !nearby.clone().any(|[dx, dz]| dx * d[0] + dz * d[1] > 1e-5)
    })
}

fn tick_pedestrians(
    session: &mut MissionLoadSession,
    state: &mut CityTickState,
    primary_sector: Option<FrameKey>,
    anchor_pos: [f32; 3],
    player_pos: Option<[f32; 3]>,
    dt_ms: u32,
    dt_sec: f32,
) -> Result<(usize, usize), String> {
    // Respect `C_traffic_generator::all_visible` (`C_person_traffic.cpp:841,892`).
    if !session.traffic_generator.tick().all_visible() {
        return Ok((0, 0));
    }

    // Prune any pedestrian whose model frame is no longer live.
    state
        .pedestrians
        .retain(|ped| session.arena.frame(ped.frame).is_ok());
    state.pedestrian_panics.retain(|entry| {
        entry.panic_remaining_ms > 0
            && state
                .pedestrians
                .iter()
                .any(|ped| ped.frame == entry.frame && !ped.defeated)
    });
    state
        .animated_ped_models
        .retain(|&model| session.arena.model(model).is_ok());

    // Discover generated pedestrian elements not yet activated.
    let mut to_spawn: Vec<ActivePedestrianState> = Vec::new();
    let mut seen_generators: Vec<ActorReferenceId> = Vec::new();
    if let Some(loader) = session.loader.as_ref() {
        let world = &loader.content.actors.world;
        let web = session.navigation.web_path();
        let arena = &mut session.arena;
        let collision = &session.collision;
        for source in [ActorSource::Primary, ActorSource::Static] {
            for slot in world.source(source) {
                let Some(gen_actor) = *slot else {
                    continue;
                };
                if seen_generators.contains(&gen_actor) {
                    continue;
                }
                seen_generators.push(gen_actor);
                let Ok(base) = world.state(gen_actor) else {
                    continue;
                };
                if base.vtable != ActorVtable::TrafficGenerator {
                    continue;
                }
                let Ok(tg) = world.traffic_generator(gen_actor) else {
                    continue;
                };
                if tg.enabled_byte() == Some(0) {
                    continue;
                }
                let Some(elements) = tg.elements() else {
                    continue;
                };
                let max_active = tg
                    .total_bits()
                    .map(|bits| (bits as i32).max(0) as usize)
                    .unwrap_or(elements.len())
                    .min(elements.len())
                    .min(PED_MAX_ACTIVE_PER_GEN);
                if max_active == 0 {
                    continue;
                }

                let existing_for_gen = state
                    .pedestrians
                    .iter()
                    .filter(|p| p.generator == gen_actor)
                    .count();
                if existing_for_gen >= max_active {
                    continue;
                }

                let raw_origin = base
                    .frame
                    .and_then(|fref| {
                        let key = FrameKey(fref.identity());
                        if arena.lookup_reference(key) == fref {
                            arena.frame_world_position(key).ok()
                        } else {
                            None
                        }
                    })
                    .unwrap_or_else(|| base.pos());
                let origin = if is_finite_vec3(raw_origin)
                    && (raw_origin[0].abs() > 1e-4
                        || raw_origin[1].abs() > 1e-4
                        || raw_origin[2].abs() > 1e-4)
                {
                    flush_vec3(raw_origin)
                } else {
                    anchor_pos
                };

                let mut spawned_for_gen = 0usize;
                for (elem_idx, elem) in elements.iter().enumerate() {
                    if existing_for_gen + spawned_for_gen >= max_active {
                        break;
                    }
                    let Some(model) = elem.frame() else {
                        continue;
                    };
                    let root = model.root();
                    if arena.frame(root).is_err() {
                        continue;
                    }
                    if state
                        .pedestrians
                        .iter()
                        .any(|p| p.generator == gen_actor && p.element_index == elem_idx)
                    {
                        continue;
                    }

                    let waypoints =
                        build_sidewalk_waypoints(web.as_ref(), origin, &mut state.prng_state);
                    let waypoint_idx = usize::from(waypoints.len() > 1);
                    let mut start_pos = waypoints.first().copied().unwrap_or(origin);
                    start_pos[1] =
                        query_ground_height_bounded(collision, start_pos, GROUND_MAX_SNAP_DELTA_M);
                    let next_wp = waypoints.get(1).copied().unwrap_or(start_pos);
                    let init_yaw = yaw_from_direction([
                        next_wp[0] - start_pos[0],
                        0.0,
                        next_wp[2] - start_pos[2],
                    ]);
                    let speed = PED_WALK_SPEED_MIN_MPS
                        + next_prng_unit(&mut state.prng_state)
                            * (PED_WALK_SPEED_MAX_MPS - PED_WALK_SPEED_MIN_MPS);

                    to_spawn.push(ActivePedestrianState {
                        generator: gen_actor,
                        element_index: elem_idx,
                        frame: root,
                        origin,
                        waypoints,
                        waypoint_idx,
                        pos: start_pos,
                        yaw: init_yaw,
                        speed_mps: flush_pc24(speed),
                        is_walking_anim: false,
                        defeated: false,
                        hit_anim_ms: 0,
                    });
                    spawned_for_gen += 1;
                }
            }
        }
    }

    for ped in to_spawn {
        save_frame_state_once(&session.arena, &mut state.saved_frames, ped.frame);
        let unlinked = session
            .arena
            .links(ped.frame)
            .ok()
            .is_some_and(|l| l.parent.is_none());
        if let Some(primary) = primary_sector.filter(|_| unlinked) {
            let _ = session.arena.link_frame(ped.frame, Some(primary), 0);
        }
        let facing = direction_from_yaw(ped.yaw);
        let _ = session.arena.set_frame_on(ped.frame, 1);
        let _ = session.arena.set_frame_position(ped.frame, ped.pos);
        let _ = session.arena.set_frame_direction(ped.frame, facing, 0.0);
        let _ = session.arena.update_frame(ped.frame);

        if let Some(loader) = session.loader.as_mut() {
            if let Ok(tg) = loader
                .content
                .actors
                .world
                .traffic_generator_mut(ped.generator)
            {
                if let Some(elements) = tg.elements.as_mut() {
                    if let Some(elem) = elements.get_mut(ped.element_index) {
                        elem.active = true;
                    }
                }
            }
        }
        state.pedestrians.push(ped);
    }

    // Lazily load both the shared walk loop (`walk1`) and the standing breathing
    // idle loop (`breath01a`) once any pedestrian is active, then bind newly
    // spawned pedestrian models with staggered phases so they do not march in lockstep.
    let (walk_anim_set, idle_anim_set, panic_anim_set) = if state.pedestrians.is_empty() {
        (None, None, None)
    } else {
        let walk = ensure_pedestrian_walk_anim_set(session, state);
        let idle = ensure_human_idle_anim_set(session, state);
        let panic = if state.pedestrian_panics.is_empty() {
            state.pedestrian_panic_anim_set
        } else {
            ensure_pedestrian_panic_anim_set(session, state)
        };
        (walk, idle, panic)
    };
    let distinct_idle_set = idle_anim_set.filter(|&idle| Some(idle) != walk_anim_set);

    if walk_anim_set.is_some() || distinct_idle_set.is_some() {
        let CityTickState {
            pedestrians,
            saved_ped_callback_flags,
            animated_ped_models,
            prng_state,
            ..
        } = state;
        for ped in pedestrians.iter_mut() {
            if ped.defeated || ped.hit_anim_ms > 0 || session.arena.frame(ped.frame).is_err() {
                continue;
            }
            let model = ModelKey(ped.frame);
            if animated_ped_models.contains(&model) {
                continue;
            }
            if let Some(walk_set) = walk_anim_set {
                if bind_pedestrian_loop_animation(
                    &mut session.arena,
                    saved_ped_callback_flags,
                    animated_ped_models,
                    prng_state,
                    ped.frame,
                    walk_set,
                    true,
                ) {
                    ped.is_walking_anim = true;
                }
            } else if let Some(idle_set) = distinct_idle_set {
                if bind_pedestrian_loop_animation(
                    &mut session.arena,
                    saved_ped_callback_flags,
                    animated_ped_models,
                    prng_state,
                    ped.frame,
                    idle_set,
                    true,
                ) {
                    ped.is_walking_anim = false;
                }
            }
        }
    }

    let mut moved_count = 0usize;
    let mut animated_count = 0usize;
    let yield_r2 = PED_YIELD_DIST_M * PED_YIELD_DIST_M;

    let CityTickState {
        pedestrians,
        pedestrian_panics,
        traffic_cars,
        saved_ped_callback_flags,
        animated_ped_models,
        prng_state,
        ..
    } = state;

    for ped in pedestrians.iter_mut() {
        if session.arena.frame(ped.frame).is_err() {
            continue;
        }
        let model = ModelKey(ped.frame);

        // Defeated pedestrians stop walking and keep ticking their collapse animation.
        if ped.defeated {
            if session.arena.model(model).is_ok()
                && session
                    .arena
                    .tick_original_model_animation(model, dt_ms as i32)
                    .unwrap_or(false)
            {
                animated_count += 1;
            }
            continue;
        }

        // Hit-flinch reaction pauses walking until `hit_anim_ms` expires.
        if ped.hit_anim_ms > 0 {
            ped.hit_anim_ms = ped.hit_anim_ms.saturating_sub(dt_ms);
            if ped.hit_anim_ms > 0 {
                if session.arena.model(model).is_ok()
                    && session
                        .arena
                        .tick_original_model_animation(model, dt_ms as i32)
                        .unwrap_or(false)
                {
                    animated_count += 1;
                }
                continue;
            }
        }

        // Panicked pedestrians flee directly away from the threat at 4.1 m/s.
        let mut active_panic_dir: Option<[f32; 2]> = None;
        if let Some(panic_entry) = pedestrian_panics
            .iter_mut()
            .find(|entry| entry.frame == ped.frame && entry.panic_remaining_ms > 0)
        {
            panic_entry.panic_remaining_ms = panic_entry.panic_remaining_ms.saturating_sub(dt_ms);
            active_panic_dir = Some(panic_entry.flee_dir);
        }

        let mut stopped = active_panic_dir.is_none() && ped.waypoints.is_empty();
        let mut dir_x = 0.0f32;
        let mut dir_z = 0.0f32;
        let mut dist = 0.0f32;
        let move_speed = if active_panic_dir.is_some() {
            PED_PANIC_RUN_SPEED_MPS
        } else {
            ped.speed_mps
        };

        if let Some(flee) = active_panic_dir {
            dir_x = flee[0];
            dir_z = flee[1];
            dist = move_speed * dt_sec;
        } else if !stopped {
            let mut target = ped.waypoints[ped.waypoint_idx % ped.waypoints.len()];
            let mut dx = target[0] - ped.pos[0];
            let mut dz = target[2] - ped.pos[2];
            dist = (dx * dx + dz * dz).sqrt();
            if dist <= PED_WAYPOINT_REACH_M || !dist.is_finite() {
                ped.waypoint_idx = (ped.waypoint_idx + 1) % ped.waypoints.len();
                target = ped.waypoints[ped.waypoint_idx % ped.waypoints.len()];
                dx = target[0] - ped.pos[0];
                dz = target[2] - ped.pos[2];
                dist = (dx * dx + dz * dz).sqrt();
            }
            if dist <= PED_WAYPOINT_REACH_M || !dist.is_finite() {
                stopped = true;
            } else {
                dir_x = dx / dist;
                dir_z = dz / dist;
            }
        }

        // Calm pedestrians yield smoothly if player or an active traffic car is right in front;
        // panicked pedestrians keep running away from the player threat while still avoiding cars.
        if !stopped && active_panic_dir.is_none() {
            if let Some(pp) = player_pos {
                let pdx = pp[0] - ped.pos[0];
                let pdz = pp[2] - ped.pos[2];
                if pdx * pdx + pdz * pdz < yield_r2 && (pdx * dir_x + pdz * dir_z) > 0.0 {
                    stopped = true;
                }
            }
        }
        if !stopped {
            let nearby = traffic_cars.iter().filter_map(|car| {
                let dx = car.pos[0] - ped.pos[0];
                let dz = car.pos[2] - ped.pos[2];
                (dx * dx + dz * dz < yield_r2 && (car.pos[1] - ped.pos[1]).abs() < 2.5)
                    .then_some([dx, dz])
            });
            if let Some([dx, dz]) = nearby.clone().find(|[x, z]| x * dir_x + z * dir_z > 1e-5) {
                let detour = active_panic_dir
                    .and_then(|_| panic_detour([dx, dz], [dir_x, dir_z], ped.frame, nearby));
                if let Some([x, z]) = detour {
                    dir_x = x;
                    dir_z = z;
                } else {
                    stopped = true;
                }
            }
        }

        if !stopped {
            let step = (move_speed * dt_sec).min(dist);
            let desired_x = flush_pc24(ped.pos[0] + dir_x * step);
            let desired_z = flush_pc24(ped.pos[2] + dir_z * step);
            let (next_pos, move_dir_x, move_dir_z) = if session.collision.loaded_level() {
                let resolved = super::collision_response::resolve_human_move(
                    &session.collision,
                    ped.pos,
                    [desired_x, ped.pos[1], desired_z],
                    super::collision_response::PLAYER_COLLISION_RADIUS_M,
                    false,
                );
                let clamped_y = if resolved.pos[1].is_finite() {
                    let dy = (resolved.pos[1] - ped.pos[1])
                        .clamp(-GROUND_MAX_SNAP_DELTA_M, GROUND_MAX_SNAP_DELTA_M);
                    flush_pc24(ped.pos[1] + dy)
                } else {
                    flush_pc24(ped.pos[1])
                };
                let final_pos = flush_vec3([resolved.pos[0], clamped_y, resolved.pos[2]]);
                let mut out_dx = dir_x;
                let mut out_dz = dir_z;

                // When a panicked pedestrian encounters a static wall or impassable ledge,
                // deflect their flee vector cleanly along the wall tangent so they keep
                // scattering away from danger without clipping or pinning against facades.
                if active_panic_dir.is_some() && (resolved.hit_wall || resolved.hit_step) {
                    if let Some(panic_entry) = pedestrian_panics
                        .iter_mut()
                        .find(|entry| entry.frame == ped.frame && entry.panic_remaining_ms > 0)
                    {
                        let deflected = if let Some(wn) = resolved.wall_normal {
                            let n_len = (wn[0] * wn[0] + wn[2] * wn[2]).sqrt();
                            if n_len > 1e-4 {
                                let nx = wn[0] / n_len;
                                let nz = wn[2] / n_len;
                                let t1 = [-nz, nx];
                                let t2 = [nz, -nx];
                                let d1 = t1[0] * dir_x + t1[1] * dir_z;
                                let d2 = t2[0] * dir_x + t2[1] * dir_z;
                                let tangent = if (d1 - d2).abs() > 0.05 {
                                    if d1 >= d2 {
                                        t1
                                    } else {
                                        t2
                                    }
                                } else if (ped.frame.0 & 1) == 0 {
                                    t1
                                } else {
                                    t2
                                };
                                // Blend 12% outward normal so fleeing pedestrian stays clear of wall.
                                let bx = tangent[0] + nx * 0.12;
                                let bz = tangent[1] + nz * 0.12;
                                let bl = (bx * bx + bz * bz).sqrt().max(1e-4);
                                [flush_pc24(bx / bl), flush_pc24(bz / bl)]
                            } else if (ped.frame.0 & 1) == 0 {
                                [flush_pc24(-dir_z), flush_pc24(dir_x)]
                            } else {
                                [flush_pc24(dir_z), flush_pc24(-dir_x)]
                            }
                        } else if (ped.frame.0 & 1) == 0 {
                            [flush_pc24(-dir_z), flush_pc24(dir_x)]
                        } else {
                            [flush_pc24(dir_z), flush_pc24(-dir_x)]
                        };
                        panic_entry.flee_dir = deflected;
                        out_dx = deflected[0];
                        out_dz = deflected[1];
                    }
                }
                (final_pos, out_dx, out_dz)
            } else {
                let next_y = query_ground_height_bounded(
                    &session.collision,
                    [desired_x, ped.pos[1], desired_z],
                    GROUND_MAX_SNAP_DELTA_M,
                );
                (flush_vec3([desired_x, next_y, desired_z]), dir_x, dir_z)
            };

            let target_yaw = yaw_from_direction([move_dir_x, 0.0, move_dir_z]);
            let yaw_diff = wrap_angle(target_yaw - ped.yaw);
            let turn_rate = if active_panic_dir.is_some() {
                PED_TURN_RATE_RAD_S * 1.8
            } else {
                PED_TURN_RATE_RAD_S
            };
            let alpha = (turn_rate * dt_sec).min(1.0);
            ped.yaw = wrap_angle(ped.yaw + yaw_diff * alpha);
            let facing = direction_from_yaw(ped.yaw);

            let moved_dist = dist_sq_3d(ped.pos, next_pos).sqrt();
            ped.pos = next_pos;

            session
                .arena
                .set_frame_position(ped.frame, next_pos)
                .map_err(|error| format!("pedestrian SetPos: {error:?}"))?;
            session
                .arena
                .set_frame_direction(ped.frame, facing, 0.0)
                .map_err(|error| format!("pedestrian SetDir: {error:?}"))?;
            session
                .arena
                .update_frame(ped.frame)
                .map_err(|error| format!("pedestrian Update: {error:?}"))?;

            if moved_dist < PED_MIN_WALK_DISPLACEMENT_M {
                stopped = true;
            } else {
                moved_count += 1;
                let desired_move_set = if active_panic_dir.is_some() {
                    panic_anim_set.or(walk_anim_set)
                } else {
                    walk_anim_set
                };
                if let Some(move_set) = desired_move_set {
                    let current_set = session
                        .arena
                        .original_model_driver_animation_set(model, 0)
                        .ok()
                        .flatten();
                    if (!ped.is_walking_anim || current_set != Some(move_set))
                        && bind_pedestrian_loop_animation(
                            &mut session.arena,
                            saved_ped_callback_flags,
                            animated_ped_models,
                            prng_state,
                            ped.frame,
                            move_set,
                            false,
                        )
                    {
                        ped.is_walking_anim = true;
                    }
                    let stride_delta_ms = compute_pedestrian_stride_delta_ms(dt_ms, move_speed);
                    if animated_ped_models.contains(&model)
                        && session.arena.model(model).is_ok()
                        && session
                            .arena
                            .tick_original_model_animation(model, stride_delta_ms)
                            .unwrap_or(false)
                    {
                        animated_count += 1;
                    }
                }
            }
        }

        if stopped {
            // Switch from `walk1` to `breath01a` idle when stopped/yielding so
            // pedestrians stand naturally instead of treading water in place.
            if let Some(idle_set) = distinct_idle_set {
                let current_set = session
                    .arena
                    .original_model_driver_animation_set(model, 0)
                    .ok()
                    .flatten();
                if (ped.is_walking_anim || current_set != Some(idle_set))
                    && bind_pedestrian_loop_animation(
                        &mut session.arena,
                        saved_ped_callback_flags,
                        animated_ped_models,
                        prng_state,
                        ped.frame,
                        idle_set,
                        true,
                    )
                {
                    ped.is_walking_anim = false;
                }
                if animated_ped_models.contains(&model)
                    && session.arena.model(model).is_ok()
                    && session
                        .arena
                        .tick_original_model_animation(model, dt_ms as i32)
                        .unwrap_or(false)
                {
                    animated_count += 1;
                }
            }
        }
    }

    Ok((moved_count, animated_count))
}

// ---------------------------------------------------------------------------
// Subsystem 2b: Mission Humans / Enemies (`C_human`, `C_entity`, `C_player`)
// ---------------------------------------------------------------------------

fn ensure_human_idle_anim_set(
    session: &mut MissionLoadSession,
    state: &mut CityTickState,
) -> Option<AnimationSetKey> {
    if state.human_idle_anim_set.is_some() {
        return state.human_idle_anim_set;
    }
    if state.human_idle_anim_attempted || session.host_message_pump.mode().is_none() {
        return None;
    }
    state.human_idle_anim_attempted = true;
    let idle_set = load_pedestrian_anim_set(session, ANIM_HUMAN_IDLE_PRIMARY)
        .or_else(|| load_pedestrian_anim_set(session, ANIM_PED_WALK_PRIMARY));
    if let Some(key) = idle_set {
        if let Ok(owner) = session.arena.animation_sets_mut().get_mut(key) {
            owner.set_options(I3DANIMOP_LOOP);
        }
    }
    state.human_idle_anim_set = idle_set;
    idle_set
}

fn bind_human_idle_animation(
    arena: &mut ModelArena,
    saved_callback_flags: &mut Vec<(FrameKey, u32)>,
    prng_state: &mut u32,
    human_frame: FrameKey,
    idle_set: AnimationSetKey,
    allow_overwrite_set: Option<AnimationSetKey>,
) -> bool {
    if !arena
        .state(human_frame)
        .is_ok_and(|st| st.kind == FrameKind::Model)
    {
        return false;
    }
    let model = ModelKey(human_frame);
    if arena.model(model).is_err() {
        return false;
    }
    // Do not clobber an animation already bound on slot 0 (e.g. player walk or
    // mission script animation), unless we are explicitly recovering from our
    // own transient hit-flinch animation.
    let existing = arena
        .original_model_driver_animation_set(model, 0)
        .ok()
        .flatten();
    if existing.is_some() && existing != allow_overwrite_set {
        return false;
    }
    mask_unowned_callback_flags(arena, saved_callback_flags, model);
    if arena
        .set_model_animation_set_host(model, Some(idle_set), 0, 1.0, I3DANIMOP_LOOP as i32)
        .is_ok()
    {
        let duration_ms = arena
            .animation_sets()
            .get(idle_set)
            .map(|owner| owner.end_time_ms())
            .unwrap_or(0);
        if duration_ms > 0 {
            let stagger_ms = ((next_prng(prng_state) as usize) % (duration_ms as usize)) as i32;
            let _ = arena.set_original_model_animation_time(model, 0, stagger_ms);
        }
        true
    } else {
        false
    }
}

fn discover_mission_humans(
    session: &MissionLoadSession,
    state: &mut CityTickState,
    only: Option<FrameKey>,
) {
    // Prune any mission human whose model frame is no longer live.
    state.mission_humans.retain(|human| {
        session
            .arena
            .state(human.frame)
            .is_ok_and(|st| st.kind == FrameKind::Model)
            && session.arena.model(ModelKey(human.frame)).is_ok()
            && resolve_live_actor_frame(session, human.actor) == Some(human.frame)
    });

    // Discover live mission human/enemy/player actors with `FrameKind::Model`.
    let player_actor = resolve_player_actor(session);
    let mut discovered: Vec<ActiveMissionHumanState> = Vec::new();
    if let Some(loader) = session.loader.as_ref() {
        let world = &loader.content.actors.world;
        for source in [ActorSource::Primary, ActorSource::Static] {
            for slot in world.source(source) {
                let Some(actor) = *slot else {
                    continue;
                };
                if state.mission_humans.iter().any(|h| h.actor == actor)
                    || discovered.iter().any(|h| h.actor == actor)
                {
                    continue;
                }
                let Ok(base) = world.state(actor) else {
                    continue;
                };
                if !matches!(
                    base.vtable,
                    ActorVtable::Human | ActorVtable::Entity | ActorVtable::Player
                ) {
                    continue;
                }
                let Some(frame) = resolve_live_actor_frame(session, actor) else {
                    continue;
                };
                if only.is_some_and(|target| target != frame) {
                    continue;
                }
                if !session
                    .arena
                    .state(frame)
                    .is_ok_and(|st| st.kind == FrameKind::Model)
                    || session.arena.model(ModelKey(frame)).is_err()
                {
                    continue;
                }
                if state.pedestrians.iter().any(|p| p.frame == frame)
                    || state.mission_humans.iter().any(|h| h.frame == frame)
                    || state.cutscene_human_models.contains(&ModelKey(frame))
                    || session
                        .gameplay_tick
                        .hostile_visuals
                        .iter()
                        .any(|h| h.frame == frame)
                    || discovered.iter().any(|h| h.frame == frame)
                {
                    continue;
                }

                let is_player = base.vtable == ActorVtable::Player
                    || base.actor_type() == ACTOR_PLAYER
                    || player_actor == Some(actor);
                discovered.push(ActiveMissionHumanState {
                    actor,
                    frame,
                    is_player,
                    bound_idle_anim: false,
                    // A script may have already killed this actor before
                    // the first city tick. A fresh, pre-GameInit actor also
                    // starts with alive clear, so use the death latches.
                    defeated: base.get_dead() || world.human(actor).is_ok_and(|h| h.runtime.dead),
                    hit_anim_ms: 0,
                });
            }
        }
    }
    state.mission_humans.extend(discovered);
}

fn tick_mission_humans(
    session: &mut MissionLoadSession,
    state: &mut CityTickState,
    dt_ms: u32,
) -> Result<usize, String> {
    discover_mission_humans(session, state, None);
    if state.mission_humans.is_empty() {
        return Ok(0);
    }

    // The script vehicle owner links riders to their car and supplies the
    // model's local seat transforms. The city owns only their animation.
    let mut has_driver = false;
    let mut has_passenger = false;
    for human in state.mission_humans.iter().filter(|h| !h.is_player) {
        match session.script_human_seat(human.actor) {
            Some(0) => has_driver = true,
            Some(_) => has_passenger = true,
            None => {}
        }
    }
    let driver_set = if has_driver {
        ensure_human_seated_anim_set(session, state, true)
    } else {
        state.human_driver_anim_set
    };
    let passenger_set = if has_passenger {
        ensure_human_seated_anim_set(session, state, false)
    } else {
        state.human_passenger_anim_set
    };
    let idle_set = ensure_human_idle_anim_set(session, state);
    let hit_set = state.human_hit_anim_set;
    let death_set = state.human_death_anim_set;

    let player_managed_by_gameplay = session.gameplay_tick.active_player_anim_kind != 0
        || session.gameplay_tick.in_car.is_some();

    let mut animated_count = 0usize;
    let CityTickState {
        mission_humans,
        script_locomotion,
        saved_ped_callback_flags,
        prng_state,
        ..
    } = state;

    for human in mission_humans.iter_mut() {
        if session
            .gameplay_tick
            .cutscene_host
            .advances_model_clock(&session.arena, human.frame)
        {
            continue;
        }
        if session.script_controls_animation(human.frame) {
            human.bound_idle_anim = false;
            continue;
        }
        if human.is_player && player_managed_by_gameplay {
            continue;
        }
        if session
            .gameplay_tick
            .hostile_visuals
            .iter()
            .any(|h| h.frame == human.frame)
        {
            continue;
        }
        let model = ModelKey(human.frame);

        if human.defeated {
            if death_set.is_some()
                && session
                    .arena
                    .original_model_driver_animation_set(model, 0)
                    .ok()
                    .flatten()
                    == death_set
                && session
                    .arena
                    .tick_original_model_animation(model, dt_ms as i32)
                    .unwrap_or(false)
            {
                animated_count += 1;
            }
            continue;
        }

        if human.hit_anim_ms > 0 {
            human.hit_anim_ms = human.hit_anim_ms.saturating_sub(dt_ms);
            if human.hit_anim_ms > 0 {
                if session
                    .arena
                    .tick_original_model_animation(model, dt_ms as i32)
                    .unwrap_or(false)
                {
                    animated_count += 1;
                }
                continue;
            }
        }

        if !session
            .arena
            .graph
            .frame_is_on(human.frame)
            .unwrap_or(false)
        {
            continue;
        }

        let previous = session
            .arena
            .original_model_driver_animation_set(model, 0)
            .ok()
            .flatten();
        // mafia-re 2a0d9f5 game/actors/C_animations.cpp:329-333,491-514.
        // A missing file leaves the previous loop playing. Only advance
        // a slot that still belongs to this city's animation owner.
        let owned_loop = |cache: &crate::human_anim_blender::HumanAnimSetCache| {
            previous.filter(|&key| {
                human.bound_idle_anim
                    && (Some(key) == idle_set
                        || Some(key) == passenger_set
                        || Some(key) == driver_set
                        || cache.all_loaded_keys().any(|set| set == key))
            })
        };
        if let Some(seat) = session.script_human_seat(human.actor) {
            let seated = if seat == 0 { driver_set } else { passenger_set };
            let code = if seat == 0 {
                crate::human_actor::ANIM_AUTO_RIDIC_STATIV
            } else {
                crate::human_actor::ANIM_AUTO_SPOL_STATIV
            };
            let Some(clip) = session
                .changed_human_clip(
                    human.actor,
                    human.frame,
                    code as u32,
                    Some(script_locomotion),
                )?
                .or_catalog(|| seated)
                .or_else(|| owned_loop(script_locomotion))
            else {
                continue;
            };
            if previous != Some(clip) {
                mask_unowned_callback_flags(&mut session.arena, saved_ped_callback_flags, model);
                if session
                    .arena
                    .set_model_animation_set_host(model, Some(clip), 0, 1.0, I3DANIMOP_LOOP as i32)
                    .is_err()
                {
                    human.bound_idle_anim = false;
                    continue;
                }
            }
            human.bound_idle_anim = true;
            if session
                .arena
                .tick_original_model_animation(model, dt_ms as i32)
                .unwrap_or(false)
            {
                animated_count += 1;
            }
            continue;
        }

        let Some((loop_key, delta)) =
            script_locomotion::select(session, script_locomotion, human, idle_set, dt_ms)?
                .or_else(|| owned_loop(script_locomotion).map(|set| (set, dt_ms as i32)))
        else {
            continue;
        };

        // On exit, arrival or a pace change, only replace a pose that
        // belongs to this city. Other scripts retain their own slot zero.
        let switching = previous != Some(loop_key)
            && (owned_loop(script_locomotion).is_some()
                || previous
                    .is_some_and(|key| Some(key) == passenger_set || Some(key) == driver_set));
        if switching {
            human.bound_idle_anim = false;
        }
        if !human.bound_idle_anim
            && bind_human_idle_animation(
                &mut session.arena,
                saved_ped_callback_flags,
                prng_state,
                human.frame,
                loop_key,
                if switching { previous } else { hit_set },
            )
        {
            human.bound_idle_anim = true;
        }

        if human.bound_idle_anim {
            let still_ours = session
                .arena
                .original_model_driver_animation_set(model, 0)
                .ok()
                .flatten()
                == Some(loop_key);
            if !still_ours {
                human.bound_idle_anim = false;
                continue;
            }
            if session
                .arena
                .tick_original_model_animation(model, delta)
                .unwrap_or(false)
            {
                animated_count += 1;
            }
        }
    }

    Ok(animated_count)
}

// ---------------------------------------------------------------------------
// Subsystem 2c: Cutscene Human Idle Animation (`intro`, `intermezzo*`, `fmv*`)
// ---------------------------------------------------------------------------

fn frame_name_is_human_bone(name: &[u8]) -> bool {
    let local = trim_nul_and_local_name(name);
    local.eq_ignore_ascii_case(b"base")
        || local.eq_ignore_ascii_case(b"pelvis")
        || local.eq_ignore_ascii_case(b"neck")
        || local.eq_ignore_ascii_case(b"head")
}

fn model_has_human_skeleton_bones(arena: &ModelArena, model: ModelKey) -> bool {
    let Ok(loaded) = arena.model(model) else {
        return false;
    };
    if loaded.closing {
        return false;
    }
    let mut has_bone = false;
    for &member in &loaded.frames {
        if let Ok(name) = arena.frame_name_or_empty(member) {
            if frame_name_is_wheel(name) {
                return false;
            }
            if frame_name_is_human_bone(name) {
                has_bone = true;
            }
        }
    }
    if has_bone {
        return true;
    }
    let mut stack = Vec::new();
    if let Ok(links) = arena.links(model.root()) {
        let mut child = links.child;
        while let Some(c) = child {
            stack.push(c);
            child = arena.links(c).ok().and_then(|l| l.next);
        }
    }
    let mut visited = 0usize;
    while let Some(key) = stack.pop() {
        if visited >= MAX_LOOKUP_VISITS {
            break;
        }
        visited += 1;
        if let Ok(name) = arena.frame_name_or_empty(key) {
            if frame_name_is_wheel(name) {
                return false;
            }
            if frame_name_is_human_bone(name) {
                has_bone = true;
            }
        }
        if let Ok(links) = arena.links(key) {
            let mut child = links.child;
            while let Some(c) = child {
                stack.push(c);
                child = arena.links(c).ok().and_then(|l| l.next);
            }
        }
    }
    has_bone
}

/// Discover and tick breathing idle animations on ALL human models in a cutscene
/// (`intro`, `intermezzo*`, `fmv*`) so zero characters remain frozen in T-pose.
///
/// Discovers both `ActorVtable::Human | Entity | Player` actors AND non-actor
/// live `FrameKind::Model` frames in `session.arena` containing human skeleton
/// bones (`base`, `pelvis`, `neck`, or `head`) not already tracked. Lazily loads
/// `human_idle_anim_set` (`0x0001` `breath01a`) plus optional variety
/// `human_idle_alt_anim_set` (`0x0002` `breath01b`), masks unowned callback
/// flags (`0x1200 | 0x800`), binds without clobbering existing animations, and
/// ticks every discovered human model by `dt_ms`.
pub fn tick_cutscene_human_animations(
    session: &mut MissionLoadSession,
    state: &mut CityTickState,
    dt_ms: u32,
) -> Result<usize, String> {
    let clamped_ms = dt_ms.clamp(CITY_TICK_MIN_MS, CITY_TICK_MAX_MS);
    if native_precision::current_precision().is_some() {
        tick_cutscene_human_animations_inner(session, state, clamped_ms)
    } else {
        Pc24PrecisionState::run_owner(
            session,
            |s| &mut s.precision,
            |s| tick_cutscene_human_animations_inner(s, state, clamped_ms),
        )
    }
}

fn tick_cutscene_human_animations_inner(
    session: &mut MissionLoadSession,
    state: &mut CityTickState,
    dt_ms: u32,
) -> Result<usize, String> {
    if state.prng_state == 0 {
        state.prng_state = DEFAULT_PRNG_SEED;
    }

    let primary_idle = ensure_human_idle_anim_set(session, state);
    let alt_idle = ensure_human_idle_alt_anim_set(session, state);
    let Some(default_idle) = primary_idle.or(alt_idle) else {
        return Ok(0);
    };

    // Prune any cutscene human model whose root frame is no longer live.
    state.cutscene_human_models.retain(|&model| {
        let root = model.root();
        session
            .arena
            .state(root)
            .is_ok_and(|st| st.kind == FrameKind::Model)
            && session.arena.model(model).is_ok()
    });

    // Collect non-human actor frames so vehicle/prop models with a `base` child
    // are excluded from the arena skeleton scan.
    let mut non_human_frames: Vec<FrameKey> = state.traffic_cars.iter().map(|c| c.frame).collect();
    let mut candidates: Vec<ModelKey> = Vec::new();

    if let Some(loader) = session.loader.as_ref() {
        let world = &loader.content.actors.world;
        for source in [ActorSource::Primary, ActorSource::Static] {
            for slot in world.source(source) {
                let Some(actor) = *slot else {
                    continue;
                };
                let Ok(base) = world.state(actor) else {
                    continue;
                };
                let Some(frame) = resolve_live_actor_frame(session, actor) else {
                    continue;
                };
                if matches!(
                    base.vtable,
                    ActorVtable::Human | ActorVtable::Entity | ActorVtable::Player
                ) {
                    let model = ModelKey(frame);
                    if session
                        .arena
                        .state(frame)
                        .is_ok_and(|st| st.kind == FrameKind::Model)
                        && session.arena.model(model).is_ok()
                        && !state.pedestrians.iter().any(|p| p.frame == frame)
                        && !state.mission_humans.iter().any(|h| h.frame == frame)
                        && !state.cutscene_human_models.contains(&model)
                        && !candidates.contains(&model)
                    {
                        candidates.push(model);
                    }
                } else if matches!(
                    base.vtable,
                    ActorVtable::Car
                        | ActorVtable::CarEx
                        | ActorVtable::TrafficCar
                        | ActorVtable::Railway
                        | ActorVtable::Bridge
                        | ActorVtable::Door
                        | ActorVtable::Pumper
                ) && !non_human_frames.contains(&frame)
                {
                    non_human_frames.push(frame);
                }
            }
        }
    }

    // Also scan all live in-scene `FrameKind::Model` entries in `session.arena`
    // for cutscene character models containing human skeleton bones (`base`,
    // `pelvis`, `neck`, or `head`) that are not already tracked. Models with
    // neither a parent link nor scene ownership are off-scene cache prototypes
    // and are intentionally skipped.
    let scene_owned: Vec<FrameKey> = session
        .scene()
        .ok()
        .flatten()
        .and_then(|scene_key| session.arena.scene_owned_frames(scene_key).ok())
        .map(|frames| frames.to_vec())
        .unwrap_or_default();
    let arena_models: Vec<ModelKey> = session
        .arena
        .models
        .iter()
        .filter(|loaded| !loaded.closing)
        .map(|loaded| loaded.key)
        .collect();
    for model in arena_models {
        let root = model.root();
        if non_human_frames.contains(&root)
            || state.pedestrians.iter().any(|p| p.frame == root)
            || state.mission_humans.iter().any(|h| h.frame == root)
            || state.cutscene_human_models.contains(&model)
            || candidates.contains(&model)
        {
            continue;
        }
        let in_scene = session
            .arena
            .links(root)
            .ok()
            .is_some_and(|links| links.parent.is_some())
            || scene_owned.contains(&root);
        if !in_scene {
            continue;
        }
        if !session
            .arena
            .state(root)
            .is_ok_and(|st| st.kind == FrameKind::Model)
        {
            continue;
        }
        if model_has_human_skeleton_bones(&session.arena, model) {
            candidates.push(model);
        }
    }

    // Bind breathing idle loop onto newly discovered models without clobbering
    // any scripted animation already bound on slot 0.
    let CityTickState {
        cutscene_human_models,
        saved_ped_callback_flags,
        prng_state,
        ..
    } = state;

    for model in candidates {
        if session.script_controls_animation(model.root())
            || session
                .gameplay_tick
                .cutscene_host
                .advances_model_clock(&session.arena, model.root())
        {
            continue;
        }
        let chosen_idle = match (primary_idle, alt_idle) {
            (Some(p), Some(a)) => {
                if (next_prng(prng_state) & 1) == 1 {
                    a
                } else {
                    p
                }
            }
            _ => default_idle,
        };
        if bind_human_idle_animation(
            &mut session.arena,
            saved_ped_callback_flags,
            prng_state,
            model.root(),
            chosen_idle,
            None,
        ) {
            cutscene_human_models.push(model);
        }
    }

    let mut animated_count = 0usize;
    let mut still_owned: Vec<ModelKey> = Vec::with_capacity(cutscene_human_models.len());
    for &model in cutscene_human_models.iter() {
        if session
            .gameplay_tick
            .cutscene_host
            .advances_model_clock(&session.arena, model.root())
        {
            // The outgoing idle may still be bound when playback ends.
            // Retain its identity and recheck the set on the next city tick.
            still_owned.push(model);
            continue;
        }
        if session.script_controls_animation(model.root()) {
            continue;
        }
        let current_set = session
            .arena
            .original_model_driver_animation_set(model, 0)
            .ok()
            .flatten();
        let is_ours =
            current_set.is_some() && (current_set == primary_idle || current_set == alt_idle);
        if !is_ours {
            continue;
        }
        still_owned.push(model);
        if session
            .arena
            .tick_original_model_animation(model, dt_ms as i32)
            .unwrap_or(false)
        {
            animated_count += 1;
        }
    }
    *cutscene_human_models = still_owned;

    Ok(animated_count)
}

// ---------------------------------------------------------------------------
// Subsystem 3: Trams & Trains (`C_railway::AI` 0x488140 / `Update` 0x4894d0 / `Place` 0x48f860)
// ---------------------------------------------------------------------------

fn tick_railways(
    session: &mut MissionLoadSession,
    player_pos: Option<[f32; 3]>,
    dt_ms: u32,
    dt_sec: f32,
) -> Result<usize, String> {
    // Respect `C_railway::salina_v_kine` (`C_railway.cpp:1359`).
    if session.railway_globals.salina_v_kine {
        return Ok(0);
    }
    if session.navigation.web_path().is_none() {
        return Ok(0);
    }

    let railway_actors: Vec<(ActorReferenceId, FrameKey)> = match session.loader.as_ref() {
        Some(loader) => {
            let world = &loader.content.actors.world;
            let mut list: Vec<(ActorReferenceId, FrameKey)> = Vec::new();
            for source in [ActorSource::Primary, ActorSource::Static] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    if list.iter().any(|&(existing, _)| existing == actor) {
                        continue;
                    }
                    let Ok(st) = world.state(actor) else {
                        continue;
                    };
                    if st.vtable != ActorVtable::Railway {
                        continue;
                    }
                    let has_runtime = world
                        .railway(actor)
                        .ok()
                        .and_then(|r| r.runtime())
                        .is_some_and(|rt| !rt.back_nodes.is_empty());
                    if !has_runtime {
                        continue;
                    }
                    if let Some(frame) = resolve_live_actor_frame(session, actor) {
                        list.push((actor, frame));
                    }
                }
            }
            list
        }
        None => Vec::new(),
    };

    if railway_actors.is_empty() {
        return Ok(0);
    }

    let phase_x = session.game_inline.semaphore_phase_x().max(0) as usize;
    let phase_z = session.game_inline.semaphore_phase_z().max(0) as usize;
    let mut moved_count = 0usize;

    for (actor, main_frame) in railway_actors {
        // Snapshot wagon frames and current world matrices for `C_railway::Place`.
        let (wagon_frames, old_pos) = {
            let Some(loader) = session.loader.as_ref() else {
                continue;
            };
            let world = &loader.content.actors.world;
            let Some(rt) = world.railway(actor).ok().and_then(|r| r.runtime()) else {
                continue;
            };
            (rt.wagon_frames.clone(), rt.pos)
        };

        let mut car_matrices = Vec::with_capacity(wagon_frames.len() + 1);
        let main_mat = session
            .arena
            .world_matrix(main_frame)
            .map(|wm| SMatrix {
                elements: wm.elements,
            })
            .unwrap_or_else(|_| SMatrix::identity());
        car_matrices.push(main_mat);
        for wf in &wagon_frames {
            let m = match wf {
                Some(f) => session
                    .arena
                    .world_matrix(*f)
                    .map(|wm| SMatrix {
                        elements: wm.elements,
                    })
                    .unwrap_or_else(|_| SMatrix::identity()),
                None => SMatrix::identity(),
            };
            car_matrices.push(m);
        }
        let frame_dir = session
            .arena
            .frame_local_direction(main_frame)
            .unwrap_or([0.0, 0.0, 1.0]);

        // Step state machine, doors, speed integration, and `C_railway::Place` (GAME 0x48f860).
        let placement = {
            let Some(web) = session.navigation.web_path() else {
                continue;
            };
            let Some(loader) = session.loader.as_mut() else {
                continue;
            };
            let world = &mut loader.content.actors.world;
            let Ok(rlw) = world.railway_mut(actor) else {
                continue;
            };
            let Some(rt) = rlw.runtime_mut() else {
                continue;
            };

            rt.doors.tick(dt_ms as i32);

            let max_speed = if rt.max_speed.is_finite() && rt.max_speed > 0.5 {
                rt.max_speed.clamp(2.0, 18.0)
            } else {
                RAILWAY_DEFAULT_MAX_SPEED_MPS
            };
            let accel = if rt.acceleration.is_finite() && rt.acceleration > 0.1 {
                rt.acceleration.clamp(0.5, 8.0)
            } else {
                RAILWAY_DEFAULT_ACCEL_MPS2
            };

            match rt.rlw_state {
                RLW_STOPPED => {
                    rt.drive_speed = 0.0;
                    rt.doors.open();
                    rt.state_time = 0;
                    rt.rlw_state = RLW_DOORS_OPEN;
                }
                RLW_DOORS_OPEN => {
                    rt.drive_speed = 0.0;
                    rt.doors.open();
                    rt.state_time = rt.state_time.saturating_add(dt_ms);
                    if rt.state_time >= RAILWAY_STOP_DWELL_MS {
                        rt.state_time = 0;
                        rt.rlw_state = RLW_DEPART;
                    }
                }
                RLW_DEPART => {
                    rt.doors.close();
                    rt.safe_speed = max_speed;
                    rt.state_time = 0;
                    rt.rlw_state = RLW_DRIVE;
                }
                _ => {
                    rt.doors.close();
                    rt.state_time = rt.state_time.saturating_add(dt_ms);

                    let mut target_speed = if rt.safe_speed.is_finite() {
                        rt.safe_speed.clamp(0.0, max_speed)
                    } else {
                        max_speed
                    };
                    if target_speed <= 0.1 {
                        target_speed = max_speed;
                    }

                    // Yield smoothly if player stands directly ahead on the tracks within 8m.
                    if let Some(pp) = player_pos {
                        let dx = pp[0] - rt.front_pos[0];
                        let dz = pp[2] - rt.front_pos[2];
                        let dist = (dx * dx + dz * dz).sqrt();
                        if dist < RAILWAY_PLAYER_YIELD_DIST_M {
                            let hdir = sanitize_direction([rt.dir[0], 0.0, rt.dir[2]]);
                            let ahead = dx * hdir[0] + dz * hdir[2];
                            let lateral = (dx * hdir[2] - dz * hdir[0]).abs();
                            if ahead > -0.5 && lateral < 2.4 {
                                target_speed = 0.0;
                            }
                        }
                    }

                    let rate = if target_speed < rt.drive_speed {
                        RAILWAY_BRAKE_DECEL_MPS2
                    } else {
                        accel
                    };
                    rt.drive_speed =
                        flush_pc24(move_toward(rt.drive_speed, target_speed, rate * dt_sec));

                    if rt.drive_speed > 1e-4 {
                        if !rt.acceleration.is_finite() || rt.acceleration <= 0.1 {
                            rt.acceleration = accel;
                        }
                        rt.place(
                            dt_ms as i32,
                            &web,
                            &session.railway_globals,
                            &car_matrices,
                            frame_dir,
                            phase_x,
                            phase_z,
                        )?;
                        if rt.rlw_flags & RLWF_STOP_POINT != 0
                            && rt.state_time >= RAILWAY_MIN_DRIVE_BEFORE_STOP_MS
                        {
                            rt.rlw_state = RLW_STOPPED;
                            rt.drive_speed = 0.0;
                            rt.state_time = 0;
                        }
                    }
                }
            }

            let main_pos = if is_finite_vec3(rt.pos) {
                flush_vec3(rt.pos)
            } else {
                old_pos
            };
            let main_dir = sanitize_direction(rt.dir);
            rt.pos = main_pos;
            rt.dir = main_dir;

            let wagons: Vec<(usize, FrameKey, [f32; 3], [f32; 3])> = rt
                .wagon_frames
                .iter()
                .enumerate()
                .filter_map(|(wi, slot)| {
                    let wf = (*slot)?;
                    let wp = rt.wagon_pos.get(wi).copied()?;
                    let wd = rt.wagon_dirs.get(wi).copied()?;
                    if !is_finite_vec3(wp) {
                        return None;
                    }
                    Some((wi, wf, flush_vec3(wp), sanitize_direction(wd)))
                })
                .collect();

            (main_pos, main_dir, wagons)
        };

        let (new_pos, new_dir, wagons) = placement;

        // Apply main vehicle frame transform (`C_railway::Update`, GAME 0x4894d0).
        session
            .arena
            .set_frame_position(main_frame, new_pos)
            .map_err(|error| format!("railway main SetPos: {error:?}"))?;
        session
            .arena
            .set_frame_direction(main_frame, new_dir, 0.0)
            .map_err(|error| format!("railway main SetDir: {error:?}"))?;
        session
            .arena
            .update_frame(main_frame)
            .map_err(|error| format!("railway main Update: {error:?}"))?;

        if let Some(loader) = session.loader.as_mut() {
            if let Ok(base) = loader.content.actors.world.state_mut_inner(actor) {
                base.set_pos(new_pos);
                base.set_dir(new_dir);
            }
        }

        // Apply each trailing wagon's frame transform.
        for &(_wi, wf, wp, wd) in &wagons {
            if session.arena.frame(wf).is_ok() {
                session
                    .arena
                    .set_frame_position(wf, wp)
                    .map_err(|error| format!("railway wagon SetPos: {error:?}"))?;
                session
                    .arena
                    .set_frame_direction(wf, wd, 0.0)
                    .map_err(|error| format!("railway wagon SetDir: {error:?}"))?;
                session
                    .arena
                    .update_frame(wf)
                    .map_err(|error| format!("railway wagon Update: {error:?}"))?;
            }
        }

        // Refresh inverse world matrices & already-inserted dynamic collision cells.
        let updated_main_wm = session
            .arena
            .world_matrix(main_frame)
            .map(|wm| SMatrix {
                elements: wm.elements,
            })
            .unwrap_or_else(|_| SMatrix::identity());
        let main_bvol = session
            .arena
            .hr_bound_volume(main_frame)
            .unwrap_or(MeshBoundVolume::CONSTRUCTOR);
        let mut wagon_wms = Vec::with_capacity(wagons.len());
        for &(wi, wf, _, _) in &wagons {
            let wm = session
                .arena
                .world_matrix(wf)
                .map(|m| SMatrix {
                    elements: m.elements,
                })
                .unwrap_or_else(|_| SMatrix::identity());
            let bvol = session
                .arena
                .hr_bound_volume(wf)
                .unwrap_or(MeshBoundVolume::CONSTRUCTOR);
            wagon_wms.push((wi, wm, bvol));
        }

        if let Some(loader) = session.loader.as_mut() {
            if let Ok(rlw) = loader.content.actors.world.railway_mut(actor) {
                if let Some(rt) = rlw.runtime_mut() {
                    if let (Some(inv0), Ok((inv, _))) =
                        (rt.inv_matrices.first_mut(), updated_main_wm.inverse())
                    {
                        *inv0 = inv;
                    }
                    if let Some(coll0) = rt.colls.first_mut() {
                        coll0.sphere_pos = vec_mul_matrix(main_bvol.center, &updated_main_wm);
                        if coll0.in_cell() {
                            let _ = session.collision.dyn_update(coll0);
                        }
                    }
                    for (wi, wm, bvol) in &wagon_wms {
                        if let (Some(inv_w), Ok((inv, _))) =
                            (rt.inv_matrices.get_mut(wi + 1), wm.inverse())
                        {
                            *inv_w = inv;
                        }
                        if let Some(coll_w) = rt.colls.get_mut(wi + 1) {
                            coll_w.sphere_pos = vec_mul_matrix(bvol.center, wm);
                            if coll_w.in_cell() {
                                let _ = session.collision.dyn_update(coll_w);
                            }
                        }
                    }
                }
            }
        }

        if dist_sq_3d(old_pos, new_pos) > 1e-8 {
            moved_count += 1;
        }
    }

    Ok(moved_count)
}

// ---------------------------------------------------------------------------
// Subsystem 4: Drawbridges (`C_bridge::AI` 0x567fb0 / `Update` 0x568540)
// ---------------------------------------------------------------------------

fn tick_bridges(session: &mut MissionLoadSession, dt_ms: u32) -> Result<usize, String> {
    let bridge_actors: Vec<ActorReferenceId> = match session.loader.as_ref() {
        Some(loader) => {
            let world = &loader.content.actors.world;
            let globals = world.bridge_globals();
            let mut list: Vec<ActorReferenceId> = Vec::new();
            for source in [ActorSource::Primary, ActorSource::Static] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    if list.contains(&actor) {
                        continue;
                    }
                    let Ok(st) = world.state(actor) else {
                        continue;
                    };
                    if st.vtable != ActorVtable::Bridge {
                        continue;
                    }
                    let Ok(b) = world.bridge(actor) else {
                        continue;
                    };
                    if !b.game_init_entered || b.sound.is_none() || b.signal_sound.is_none() {
                        continue;
                    }
                    if resolve_live_actor_frame(session, actor).is_none() {
                        continue;
                    }
                    let Some(other_ref) = b.other_frame else {
                        continue;
                    };
                    let other_key = FrameKey(other_ref.identity());
                    if session.arena.lookup_reference(other_key) != other_ref
                        || session.arena.frame(other_key).is_err()
                    {
                        continue;
                    }
                    // For bridge index != 0, validate steamship route invariants
                    // before entering `C_bridge::Update` (`0x568943`).
                    if b.index != 0 {
                        let ships_valid = (0..PARNIKS).all(|i| {
                            let ship = &globals.parnik[i];
                            let r = ship.route as usize;
                            let n = ship.node as usize;
                            r < PARNIK_ROUTES
                                && n < PARNIK_NODES - 1
                                && globals.uzly_dist[r][n].is_finite()
                                && globals.uzly_dist[r][n] > 0.0
                        });
                        if !ships_valid {
                            continue;
                        }
                    }
                    list.push(actor);
                }
            }
            list
        }
        None => Vec::new(),
    };

    let mut updated = 0usize;
    for actor in bridge_actors {
        session.bridge_ai_in_session(actor, dt_ms)?;
        session.bridge_update_in_session(actor, dt_ms)?;
        updated += 1;
    }
    Ok(updated)
}

// ---------------------------------------------------------------------------
// Subsystem 5: Permissive Ambient Actors (`C_seagull` 23, `C_airplane` 22,
// `C_bottle` 10, `C_dyn_object` 9)
// ---------------------------------------------------------------------------

fn ambient_bytes_contain_ci(haystack: &[u8], needle_upper: &[u8]) -> bool {
    if needle_upper.is_empty() || haystack.len() < needle_upper.len() {
        return false;
    }
    haystack
        .windows(needle_upper.len())
        .any(|window| window.eq_ignore_ascii_case(needle_upper))
}

fn find_airplane_propeller_frame(arena: &ModelArena, root: FrameKey) -> Option<FrameKey> {
    let mut stack = Vec::new();
    if let Ok(links) = arena.links(root) {
        let mut child = links.child;
        while let Some(c) = child {
            stack.push(c);
            child = arena.links(c).ok().and_then(|l| l.next);
        }
    }
    let mut visited = 0usize;
    while let Some(key) = stack.pop() {
        if visited >= MAX_LOOKUP_VISITS {
            break;
        }
        visited += 1;
        if let Ok(name) = arena.frame_name_or_empty(key) {
            let trimmed = match name.iter().position(|&b| b == 0) {
                Some(nul) => &name[..nul],
                None => name,
            };
            if ambient_bytes_contain_ci(trimmed, b"VRTUL")
                || ambient_bytes_contain_ci(trimmed, b"PROP")
            {
                return Some(key);
            }
        }
        if let Ok(links) = arena.links(key) {
            let mut child = links.child;
            while let Some(c) = child {
                stack.push(c);
                child = arena.links(c).ok().and_then(|l| l.next);
            }
        }
    }
    None
}

fn discover_ambient_actors(session: &mut MissionLoadSession, state: &mut CityTickState) {
    if state.prng_state == 0 {
        state.prng_state = DEFAULT_PRNG_SEED;
    }
    let mut candidates: Vec<(ActorReferenceId, u32, FrameKey)> = Vec::new();
    if let Some(loader) = session.loader.as_ref() {
        let world = &loader.content.actors.world;
        for source in [ActorSource::Primary, ActorSource::Static] {
            for slot in world.source(source) {
                let Some(actor) = *slot else {
                    continue;
                };
                if candidates.iter().any(|&(existing, _, _)| existing == actor) {
                    continue;
                }
                let Ok(base) = world.state(actor) else {
                    continue;
                };
                if !matches!(
                    base.vtable,
                    ActorVtable::DynObject
                        | ActorVtable::Bottle
                        | ActorVtable::Airplane
                        | ActorVtable::Seagull
                        | ActorVtable::Base
                ) {
                    continue;
                }
                let kind = base.actor_type();
                if !matches!(
                    kind,
                    ACTOR_TYPE_DYN_OBJECT
                        | ACTOR_TYPE_BOTTLE
                        | ACTOR_TYPE_AIRPLANE
                        | ACTOR_TYPE_SEAGULL
                ) {
                    continue;
                }
                let already_tracked = match kind {
                    ACTOR_TYPE_SEAGULL => state.ambient_seagulls.iter().any(|g| g.actor == actor),
                    ACTOR_TYPE_AIRPLANE => state.ambient_airplanes.iter().any(|p| p.actor == actor),
                    ACTOR_TYPE_BOTTLE => state.ambient_bottles.iter().any(|b| b.actor == actor),
                    ACTOR_TYPE_DYN_OBJECT => {
                        state.ambient_dyn_objects.iter().any(|d| d.actor == actor)
                    }
                    _ => true,
                };
                if already_tracked {
                    continue;
                }
                if let Some(frame) = resolve_live_actor_frame(session, actor) {
                    candidates.push((actor, kind, frame));
                }
            }
        }
    }

    for (actor, kind, frame) in candidates {
        let Ok(raw_world_pos) = session.arena.frame_world_position(frame) else {
            continue;
        };
        if !is_finite_vec3(raw_world_pos) {
            continue;
        }
        let world_pos = flush_vec3(raw_world_pos);
        let orig_pos = session
            .arena
            .graph
            .frame_local_position(frame)
            .ok()
            .filter(|&p| is_finite_vec3(p))
            .map(flush_vec3)
            .unwrap_or(world_pos);
        let orig_dir = session
            .arena
            .frame_world_direction(frame)
            .map(sanitize_direction)
            .unwrap_or([0.0, 0.0, 1.0]);
        let orig_rot = session.arena.graph.frame_rotation(frame).unwrap_or(SQuat {
            wxyz: [1.0, 0.0, 0.0, 0.0],
        });

        match kind {
            ACTOR_TYPE_SEAGULL => {
                save_frame_state_once(&session.arena, &mut state.saved_frames, frame);
                let radius_m = flush_pc24(12.0 + next_prng_unit(&mut state.prng_state) * 14.0);
                let angular_speed = flush_pc24(0.45 + next_prng_unit(&mut state.prng_state) * 0.40);
                let bob_phase = flush_pc24(next_prng_unit(&mut state.prng_state) * TAU);
                let bob_amp_m = flush_pc24(0.65 + next_prng_unit(&mut state.prng_state) * 0.75);
                let center = [
                    flush_pc24(world_pos[0] - radius_m),
                    world_pos[1],
                    world_pos[2],
                ];
                state.ambient_seagulls.push(ActiveSeagullState {
                    actor,
                    frame,
                    center,
                    orig_pos,
                    orig_dir,
                    orig_rot,
                    radius_m,
                    angle_rad: 0.0,
                    angular_speed,
                    bob_phase,
                    bob_amp_m,
                });
            }
            ACTOR_TYPE_AIRPLANE => {
                save_frame_state_once(&session.arena, &mut state.saved_frames, frame);
                let prop_frame = find_airplane_propeller_frame(&session.arena, frame);
                let orig_prop_rot = prop_frame.and_then(|pf| {
                    save_frame_state_once(&session.arena, &mut state.saved_frames, pf);
                    session.arena.graph.frame_rotation(pf).ok()
                });
                let radius_m = flush_pc24(150.0 + next_prng_unit(&mut state.prng_state) * 80.0);
                let angular_speed = flush_pc24(0.14 + next_prng_unit(&mut state.prng_state) * 0.08);
                let center = [
                    flush_pc24(world_pos[0] - radius_m),
                    world_pos[1],
                    world_pos[2],
                ];
                state.ambient_airplanes.push(ActiveAirplaneState {
                    actor,
                    frame,
                    prop_frame,
                    orig_prop_rot,
                    center,
                    orig_pos,
                    orig_dir,
                    orig_rot,
                    radius_m,
                    angle_rad: 0.0,
                    angular_speed,
                    prop_spin_rad: 0.0,
                });
            }
            ACTOR_TYPE_BOTTLE => {
                save_frame_state_once(&session.arena, &mut state.saved_frames, frame);
                state.ambient_bottles.push(ActiveBottleState {
                    actor,
                    frame,
                    orig_pos,
                    orig_dir,
                    orig_rot,
                    shattered: false,
                });
            }
            ACTOR_TYPE_DYN_OBJECT => {
                save_frame_state_once(&session.arena, &mut state.saved_frames, frame);
                let ground_y = query_ground_height_bounded(
                    &session.collision,
                    world_pos,
                    GROUND_MAX_SNAP_DELTA_M,
                );
                state.ambient_dyn_objects.push(ActiveDynObjectState {
                    actor,
                    frame,
                    orig_pos,
                    orig_dir,
                    orig_rot,
                    pos: world_pos,
                    vel: [0.0; 3],
                    spin_rad: 0.0,
                    spin_vel: 0.0,
                    ground_y,
                    active_physics: false,
                });
            }
            _ => {}
        }
    }
}

fn tick_ambient_actors(
    session: &mut MissionLoadSession,
    state: &mut CityTickState,
    dt_sec: f32,
) -> Result<usize, String> {
    discover_ambient_actors(session, state);

    state
        .ambient_seagulls
        .retain(|g| session.arena.frame(g.frame).is_ok());
    state
        .ambient_airplanes
        .retain(|p| session.arena.frame(p.frame).is_ok());
    state
        .ambient_bottles
        .retain(|b| session.arena.frame(b.frame).is_ok());
    state
        .ambient_dyn_objects
        .retain(|d| session.arena.frame(d.frame).is_ok());

    let mut updated = 0usize;

    // 1. Seagulls (`C_seagull`, type 23): circular flight + sine bobbing + bank.
    for gull in &mut state.ambient_seagulls {
        gull.angle_rad = wrap_angle(gull.angle_rad + gull.angular_speed * dt_sec);
        gull.bob_phase = wrap_angle(gull.bob_phase + 2.2 * dt_sec);
        let (sin_a, cos_a) = gull.angle_rad.sin_cos();
        let next_pos = [
            flush_pc24(gull.center[0] + gull.radius_m * cos_a),
            flush_pc24(gull.center[1] + gull.bob_amp_m * gull.bob_phase.sin()),
            flush_pc24(gull.center[2] + gull.radius_m * sin_a),
        ];
        let tangent =
            sanitize_direction([-sin_a, gull.bob_amp_m * 0.22 * gull.bob_phase.cos(), cos_a]);
        let local_pos = world_pos_to_frame_local(&mut session.arena, gull.frame, next_pos);
        let _ = session.arena.set_frame_position(gull.frame, local_pos);
        let _ = session.arena.set_frame_direction(gull.frame, tangent, 0.26);
        let _ = session.arena.update_frame(gull.frame);
        updated += 1;
    }

    // 2. Airplanes (`C_airplane`, type 22): wide circular flight + propeller spin.
    for plane in &mut state.ambient_airplanes {
        plane.angle_rad = wrap_angle(plane.angle_rad + plane.angular_speed * dt_sec);
        let (sin_a, cos_a) = plane.angle_rad.sin_cos();
        let next_pos = [
            flush_pc24(plane.center[0] + plane.radius_m * cos_a),
            plane.center[1],
            flush_pc24(plane.center[2] + plane.radius_m * sin_a),
        ];
        let tangent = sanitize_direction([-sin_a, 0.0, cos_a]);
        let local_pos = world_pos_to_frame_local(&mut session.arena, plane.frame, next_pos);
        let _ = session.arena.set_frame_position(plane.frame, local_pos);
        let _ = session
            .arena
            .set_frame_direction(plane.frame, tangent, 0.16);
        let _ = session.arena.update_frame(plane.frame);

        if let Some(prop_frame) = plane.prop_frame {
            if session.arena.frame(prop_frame).is_ok() {
                plane.prop_spin_rad = wrap_angle(plane.prop_spin_rad + 28.0 * dt_sec);
                let half = plane.prop_spin_rad * 0.5;
                let (s, c) = half.sin_cos();
                let spin_q = SQuat {
                    wxyz: [flush_pc24(c), 0.0, 0.0, flush_pc24(s)],
                };
                let base_q = plane.orig_prop_rot.unwrap_or(SQuat {
                    wxyz: [1.0, 0.0, 0.0, 0.0],
                });
                let _ = session
                    .arena
                    .graph
                    .assign_rotation(prop_frame, base_q.compose(spin_q));
                let _ = session.arena.update_frame(prop_frame);
            }
        }
        updated += 1;
    }

    // 3. Dynamic objects (`C_dyn_object`, type 9): launched/bouncing gravity & damping.
    for obj in &mut state.ambient_dyn_objects {
        if !obj.active_physics {
            continue;
        }
        obj.vel[1] = flush_pc24(obj.vel[1] - 9.81 * dt_sec);
        let next_x = flush_pc24(obj.pos[0] + obj.vel[0] * dt_sec);
        let mut next_y = flush_pc24(obj.pos[1] + obj.vel[1] * dt_sec);
        let next_z = flush_pc24(obj.pos[2] + obj.vel[2] * dt_sec);

        let gy = if session.collision.loaded_level() {
            query_ground_height_bounded(
                &session.collision,
                [next_x, next_y.max(obj.ground_y), next_z],
                GROUND_MAX_SNAP_DELTA_M,
            )
        } else {
            obj.ground_y
        };
        if next_y <= gy {
            next_y = gy;
            if obj.vel[1] < -0.6 {
                obj.vel[1] = flush_pc24(-obj.vel[1] * 0.35);
            } else {
                obj.vel[1] = 0.0;
            }
            let damp = (1.0 - 4.5 * dt_sec).clamp(0.0, 1.0);
            obj.vel[0] = flush_pc24(obj.vel[0] * damp);
            obj.vel[2] = flush_pc24(obj.vel[2] * damp);
            obj.spin_vel = flush_pc24(obj.spin_vel * damp);
        }

        obj.pos = [next_x, next_y, next_z];
        obj.spin_rad = wrap_angle(obj.spin_rad + obj.spin_vel * dt_sec);
        let speed_sq = obj.vel[0] * obj.vel[0] + obj.vel[1] * obj.vel[1] + obj.vel[2] * obj.vel[2];
        if speed_sq < 0.01 && next_y <= gy + 0.01 {
            obj.vel = [0.0; 3];
            obj.spin_vel = 0.0;
            obj.active_physics = false;
        }

        let local_pos = world_pos_to_frame_local(&mut session.arena, obj.frame, obj.pos);
        let _ = session.arena.set_frame_position(obj.frame, local_pos);
        let half = obj.spin_rad * 0.5;
        let (s, c) = half.sin_cos();
        let spin_q = SQuat {
            wxyz: [flush_pc24(c), 0.0, flush_pc24(s), 0.0],
        };
        let _ = session
            .arena
            .graph
            .assign_rotation(obj.frame, obj.orig_rot.compose(spin_q));
        let _ = session.arena.update_frame(obj.frame);
        updated += 1;
    }

    Ok(updated)
}

/// Apply a gunshot, melee, or explosion impact at `pos` (`radius` m, impulse `power`)
/// to shatter nearby `C_bottle` (type 10) actors and launch nearby `C_dyn_object`
/// (type 9) props with gravity and bounce damping.
///
/// Returns `(bottles_shattered, dyn_objects_launched)`.
pub fn apply_ambient_impact(
    session: &mut MissionLoadSession,
    state: &mut CityTickState,
    pos: [f32; 3],
    radius: f32,
    power: f32,
) -> (usize, usize) {
    if !is_finite_vec3(pos)
        || !radius.is_finite()
        || radius <= 0.0
        || !power.is_finite()
        || power <= 0.0
    {
        return (0, 0);
    }
    discover_ambient_actors(session, state);

    let r_sq = radius * radius;
    let mut bottles_shattered = 0usize;
    let mut dyn_launched = 0usize;

    for bottle in &mut state.ambient_bottles {
        if bottle.shattered || session.arena.frame(bottle.frame).is_err() {
            continue;
        }
        let bpos = session
            .arena
            .frame_world_position(bottle.frame)
            .unwrap_or(bottle.orig_pos);
        if dist_sq_3d(pos, bpos) <= r_sq {
            save_frame_state_once(&session.arena, &mut state.saved_frames, bottle.frame);
            let _ = session.arena.set_frame_on(bottle.frame, 0);
            let _ = session.arena.update_frame(bottle.frame);
            bottle.shattered = true;
            bottles_shattered += 1;
        }
    }

    for obj in &mut state.ambient_dyn_objects {
        if session.arena.frame(obj.frame).is_err() {
            continue;
        }
        let d_sq = dist_sq_3d(pos, obj.pos);
        if d_sq <= r_sq {
            save_frame_state_once(&session.arena, &mut state.saved_frames, obj.frame);
            let dist = d_sq.sqrt();
            let falloff = (1.0 - dist / radius).clamp(0.25, 1.0);
            let dx = obj.pos[0] - pos[0];
            let dz = obj.pos[2] - pos[2];
            let horiz = (dx * dx + dz * dz).sqrt();
            let (dir_x, dir_z) = if horiz > 1e-4 {
                (dx / horiz, dz / horiz)
            } else {
                (1.0, 0.0)
            };
            let impulse = power * falloff;
            obj.vel[0] = flush_pc24(obj.vel[0] + dir_x * impulse);
            obj.vel[1] = flush_pc24((obj.vel[1] + impulse * 0.55).clamp(2.2, 9.5));
            obj.vel[2] = flush_pc24(obj.vel[2] + dir_z * impulse);
            obj.spin_vel = flush_pc24((impulse * 1.4).clamp(2.0, 12.0));
            obj.active_physics = true;
            dyn_launched += 1;
        }
    }

    (bottles_shattered, dyn_launched)
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "session_city_tick_inline_tests.rs"]
mod tests;
