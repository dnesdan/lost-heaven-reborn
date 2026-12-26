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
//! hit, death, and seated passenger), all released by
//! [`release_city_tick_state`]. Every pre-existing frame whose visibility or
//! parent link is modified is recorded in [`CityTickState::saved_frames`], and
//! every masked animation callback flag is recorded in
//! [`CityTickState::saved_ped_callback_flags`]; all are cleanly restored by
//! [`release_city_tick_state`], guaranteeing zero leaks across all 44
//! `MissionOwnedCounts` fields on terminal disposal.

#![forbid(unsafe_code)]

use std::f32::consts::{PI, TAU};

use crate::actor_world::{ActorSource, ActorVtable};
use crate::animation_blending::{I3DANIMOP_LOOP, I3DANIMOP_ONCE};
use crate::animation_catalog::original_anim_info_name;
use crate::animation_set_store::{open_animation_set_from_installation, AnimationSetKey};
use crate::bridge_actor::{PARNIKS, PARNIK_NODES, PARNIK_ROUTES};
use crate::collision_query::{CollisionLineOutputs, CollisionLineRequest, CollisionTraversalState};
use crate::frame_lookup::MAX_LOOKUP_VISITS;
use crate::frame_transform::{FrameKey, FrameKind};
use crate::game_collision::{GameCollision, NoDynamicCollisionResolver};
use crate::human_actor::ACTOR_PLAYER;
use crate::mesh_bounds::MeshBoundVolume;
use crate::mise01_mission::Mise01Phase;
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

/// Native Mafia frame-step clamp matching `C_game::Tick` (`1..=83` ms).
const CITY_TICK_MIN_MS: u32 = 1;
const CITY_TICK_MAX_MS: u32 = 83;

/// Default non-zero deterministic seed for xorshift32 turn/patrol selection.
const DEFAULT_PRNG_SEED: u32 = 0x1930_cafe;

/// Authentic 1930s Lost Heaven city traffic speed envelope (m/s, ~29..48 km/h).
const TRAFFIC_SPEED_MIN_MPS: f32 = 8.0;
const TRAFFIC_SPEED_MAX_MPS: f32 = 13.3;
const TRAFFIC_SPEED_DEFAULT_MPS: f32 = 10.5;
const TRAFFIC_ACCEL_MPS2: f32 = 4.5;
const TRAFFIC_BRAKE_DECEL_MPS2: f32 = 24.0;

/// Proximity yield / braking threshold for player or traffic car ahead (meters).
const TRAFFIC_YIELD_DIST_M: f32 = 8.0;
const TRAFFIC_STOP_PLAYER_DIST_M: f32 = 3.0;
const TRAFFIC_STOP_CAR_DIST_M: f32 = 4.2;
const TRAFFIC_LATERAL_LANE_WIDTH_M: f32 = 3.0;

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

/// `ORIGINAL_ANIMATION_CATALOG` codes for generated pedestrian walk loops.
const ANIM_PED_WALK_PRIMARY: u32 = 0x0006; // "walk1.i3d"
const ANIM_PED_WALK_FALLBACK: u32 = 0x0005; // "run1.i3d"

/// `ORIGINAL_ANIMATION_CATALOG` codes for standing human breathing idle loops.
const ANIM_HUMAN_IDLE_PRIMARY: u32 = 0x0001; // "breath01a.i3d" ("anims/breath01a.5ds")
const ANIM_HUMAN_IDLE_ALT: u32 = 0x0002; // "breath01b.i3d" ("anims/breath01b.5ds")

/// `ORIGINAL_ANIMATION_CATALOG` codes for NPC combat hit reactions (`I3DANIMOP_ONCE`).
const ANIM_HUMAN_HIT_PRIMARY: u32 = 0x00ca; // "zasah Sm bricho.i3d"
const ANIM_HUMAN_HIT_FALLBACK: u32 = 0x00c4; // "zasah Sm rameno FR.i3d"

/// `ORIGINAL_ANIMATION_CATALOG` codes for NPC combat death collapse (`I3DANIMOP_ONCE`).
const ANIM_HUMAN_DEATH_PRIMARY: u32 = 0x0086; // "smrt stoj bricho A.i3d"
const ANIM_HUMAN_DEATH_FALLBACK: u32 = 0x006a; // "smrt pad dozadu.I3D"

/// `ORIGINAL_ANIMATION_CATALOG` codes for seated car passenger idle loop.
const ANIM_HUMAN_PASSENGER_PRIMARY: u32 = 0x00f8; // "AutoSpolStativ.i3d"
const ANIM_HUMAN_PASSENGER_FALLBACK: u32 = 0x00f6; // "AutoRidicStativ.i3d"

/// Hit reaction stagger duration (ms) before resuming normal idle/walk playback.
const NPC_HIT_ANIM_DURATION_MS: u32 = 450;

/// Reference walking speed (m/s) for stride-synced pedestrian walk animation playback.
const PED_WALK_STRIDE_REF_MPS: f32 = 1.55;

/// Minimum frame displacement (m) to treat a pedestrian as actively walking.
const PED_MIN_WALK_DISPLACEMENT_M: f32 = 0.002;

/// Horizontal spawn radius (meters) around Tommy's taxi in `MISE01` within
/// which mission companions (Paulie & Sam) board the taxi once Tommy gets in.
const MISE01_TAXI_BOARD_RADIUS_M: f32 = 20.0;

/// Car-local passenger seat positions for `MISE01` seated companions (Paulie & Sam).
const MISE01_PASSENGER_SEAT_OFFSETS: [[f32; 3]; 2] = [[-0.42, 0.25, -0.50], [0.42, 0.25, -0.50]];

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

/// Runtime idle-animation and taxi-boarding state for one mission human/enemy/player actor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActiveMissionHumanState {
    pub actor: ActorReferenceId,
    pub frame: FrameKey,
    pub is_player: bool,
    pub spawn_pos: [f32; 3],
    pub bound_idle_anim: bool,
    pub boarded_taxi: bool,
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
    /// Tracked mission human/enemy/player actors animated with the shared
    /// breathing idle loop (and boarded into Tommy's taxi in `MISE01`).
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
    /// lazily loaded for `MISE01` companions and released cleanly in
    /// [`release_city_tick_state`].
    pub human_passenger_anim_set: Option<AnimationSetKey>,
    /// Guards one-shot lazy loading of [`Self::human_passenger_anim_set`].
    pub human_passenger_anim_attempted: bool,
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
    /// Optional interactive override for vehicle headlights (`None` = follow
    /// `session.game_inline.night_mission()`, `Some(true)` = force ON,
    /// `Some(false)` = force OFF).
    pub headlights_override: Option<bool>,
    pub initialized: bool,
}

impl CityTickState {
    pub fn new() -> Self {
        Self::default()
    }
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
/// disposal; guarantees zero resource leaks across all 44 `MissionOwnedCounts`.
pub fn release_city_tick_state(session: &mut MissionLoadSession, state: &mut CityTickState) {
    let owned_anim_sets: [Option<AnimationSetKey>; 6] = [
        state.pedestrian_walk_anim_set,
        state.human_idle_anim_set,
        state.human_idle_alt_anim_set,
        state.human_hit_anim_set,
        state.human_death_anim_set,
        state.human_passenger_anim_set,
    ];
    let is_owned_anim_set = |key: AnimationSetKey| owned_anim_sets.contains(&Some(key));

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

    // Stop and unbind idle, passenger, hit, or death animations on mission
    // human/enemy models before releasing shared animation sets.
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
        state.human_idle_anim_set.take(),
        state.human_idle_alt_anim_set.take(),
        state.human_hit_anim_set.take(),
        state.human_death_anim_set.take(),
        state.human_passenger_anim_set.take(),
    ]
    .into_iter()
    .flatten()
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

/// Enable headlight/taillight glow frames on active traffic cars and the
/// player's car during night missions (`session.game_inline.night_mission()`)
/// or when overridden via [`CityTickState::headlights_override`].
///
/// Every modified child frame's original `(orig_on, orig_parent)` is saved once
/// in [`CityTickState::saved_frames`] and cleanly restored by
/// [`release_city_tick_state`].
fn tick_night_headlights(session: &mut MissionLoadSession, state: &mut CityTickState) -> usize {
    // A burning car may have been parked since it was last lit. Extinguish
    // the cached lamps even when that root is no longer in the active set.
    state.lit_car_headlights.retain(|(car, lamps)| {
        if !session.gameplay_tick.vehicle_disabled(*car) {
            return true;
        }
        for &lamp in lamps {
            let _ = session.arena.set_frame_on(lamp, 0);
            let _ = session.arena.update_frame(lamp);
        }
        false
    });
    let want_lights = state
        .headlights_override
        .unwrap_or_else(|| session.game_inline.night_mission());
    if !want_lights {
        if !state.lit_car_headlights.is_empty() {
            for (_, light_frames) in state.lit_car_headlights.drain(..) {
                for light_frame in light_frames {
                    if let Some(saved) = state
                        .saved_frames
                        .iter()
                        .find(|entry| entry.frame == light_frame)
                    {
                        if session.arena.frame(light_frame).is_ok() {
                            let _ = session.arena.set_frame_on(light_frame, saved.orig_on);
                            let _ = session.arena.update_frame(light_frame);
                        }
                    }
                }
            }
        }
        return 0;
    }

    // Prune any car roots whose frames are no longer live.
    state
        .lit_car_headlights
        .retain(|(car_frame, _)| session.arena.frame(*car_frame).is_ok());

    let mut car_roots: Vec<FrameKey> = Vec::with_capacity(state.traffic_cars.len() + 1);
    for car in &state.traffic_cars {
        if session.arena.frame(car.frame).is_ok() && !car_roots.contains(&car.frame) {
            car_roots.push(car.frame);
        }
    }
    if let Some(player_car_frame) = resolve_player_car_frame(session) {
        if !car_roots.contains(&player_car_frame) {
            car_roots.push(player_car_frame);
        }
    }

    let mut total_lit = 0usize;
    for car_frame in car_roots {
        if session.gameplay_tick.vehicle_disabled(car_frame) {
            continue;
        }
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
            if !session
                .arena
                .graph
                .frame_is_on(light_frame)
                .unwrap_or(false)
            {
                let _ = session.arena.set_frame_on(light_frame, 1);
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

#[derive(Clone, Copy)]
struct CandidateRoadSegment {
    from_id: u16,
    to_id: u16,
    length: f32,
    anchor_dist_sq: f32,
}

fn collect_candidate_road_segments(
    net: &RoadNetwork,
    anchor: [f32; 3],
) -> Vec<CandidateRoadSegment> {
    let mut segments = Vec::new();
    for (idx, link) in net.links.iter().enumerate() {
        if idx >= usize::from(ROAD_ZONE_BIT) {
            break;
        }
        let idx_u16 = idx as u16;
        let from_id = idx_u16 | ROAD_ZONE_BIT;
        let p_from = link.position();
        if !is_finite_vec3(p_from) {
            continue;
        }
        let (e0, e1) = link.endpoints();
        for ep in [e0, e1] {
            if ep == ROAD_INVALID_NODE || ep == from_id {
                continue;
            }
            let Some(p_to) = road_point_position(net, ep) else {
                continue;
            };
            let d2 = dist_sq_3d(p_from, p_to);
            if d2.is_finite() && d2 > 0.25 {
                let mid = [
                    (p_from[0] + p_to[0]) * 0.5,
                    (p_from[1] + p_to[1]) * 0.5,
                    (p_from[2] + p_to[2]) * 0.5,
                ];
                segments.push(CandidateRoadSegment {
                    from_id,
                    to_id: ep,
                    length: d2.sqrt(),
                    anchor_dist_sq: dist_sq_xz(mid, anchor),
                });
            }
        }
    }

    // Fallback: direct crossing-to-crossing segments when a graph has only crossings.
    if segments.is_empty() {
        for (idx, node) in net.nodes.iter().enumerate() {
            let Ok(from_id) = u16::try_from(idx) else {
                break;
            };
            let p_from = node.position();
            if !is_finite_vec3(p_from) {
                continue;
            }
            for lane in 0..ROAD_LANES {
                let ep = node.lane_neighbor(lane);
                if ep == ROAD_INVALID_NODE || ep == from_id {
                    continue;
                }
                if let Some(p_to) = road_point_position(net, ep) {
                    let d2 = dist_sq_3d(p_from, p_to);
                    if d2.is_finite() && d2 > 0.25 {
                        let mid = [
                            (p_from[0] + p_to[0]) * 0.5,
                            (p_from[1] + p_to[1]) * 0.5,
                            (p_from[2] + p_to[2]) * 0.5,
                        ];
                        segments.push(CandidateRoadSegment {
                            from_id,
                            to_id: ep,
                            length: d2.sqrt(),
                            anchor_dist_sq: dist_sq_xz(mid, anchor),
                        });
                    }
                }
            }
        }
    }

    segments.sort_by(|a, b| {
        a.anchor_dist_sq
            .partial_cmp(&b.anchor_dist_sq)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.from_id.cmp(&b.from_id))
            .then_with(|| a.to_id.cmp(&b.to_id))
    });
    segments
}

struct ChosenTrafficSpawn {
    candidate_index: usize,
    seg: CandidateRoadSegment,
    seg_progress: f32,
    pos: [f32; 3],
    dir: [f32; 3],
}

fn select_traffic_spawn_candidate(
    net: &RoadNetwork,
    collision: &GameCollision,
    candidates: &[CandidateRoadSegment],
    start_cursor: usize,
    player_pos: Option<[f32; 3]>,
    existing_active: &[ActiveTrafficCarState],
    staged: &[ActiveTrafficCarState],
    prng_state: &mut u32,
) -> Option<ChosenTrafficSpawn> {
    if candidates.is_empty() {
        return None;
    }
    let min_player_d2 = TRAFFIC_SPAWN_MIN_PLAYER_DIST_M * TRAFFIC_SPAWN_MIN_PLAYER_DIST_M;
    let min_car_d2 = TRAFFIC_SPAWN_MIN_CAR_SPACING_M * TRAFFIC_SPAWN_MIN_CAR_SPACING_M;
    let progress_frac = next_prng_unit(prng_state) * 0.5;

    let mut fallback_player_and_cars_clear: Option<ChosenTrafficSpawn> = None;
    let mut fallback_player_clear: Option<ChosenTrafficSpawn> = None;
    let mut fallback_any: Option<ChosenTrafficSpawn> = None;

    for step in 0..candidates.len() {
        let idx = (start_cursor + step) % candidates.len();
        let seg = candidates[idx];
        let Some(p_from) = road_point_position(net, seg.from_id) else {
            continue;
        };
        let Some(p_to) = road_point_position(net, seg.to_id) else {
            continue;
        };
        let seg_progress = progress_frac * seg.length;
        let (mut pos, dir) = compute_segment_pose(
            p_from,
            p_to,
            seg_progress,
            seg.length,
            TRAFFIC_LANE_OFFSET_M,
        );
        pos[1] = query_ground_height_bounded(collision, pos, GROUND_MAX_SNAP_DELTA_M);

        let clear_of_player = player_pos.is_none_or(|pp| dist_sq_xz(pos, pp) >= min_player_d2);
        let clear_of_cars = existing_active
            .iter()
            .chain(staged.iter())
            .all(|other| dist_sq_xz(pos, other.pos) >= min_car_d2);
        let segment_unused = !existing_active
            .iter()
            .chain(staged.iter())
            .any(|other| other.from_id == seg.from_id && other.to_id == seg.to_id);

        if clear_of_player && clear_of_cars && segment_unused {
            return Some(ChosenTrafficSpawn {
                candidate_index: idx,
                seg,
                seg_progress,
                pos,
                dir,
            });
        }
        if clear_of_player && clear_of_cars && fallback_player_and_cars_clear.is_none() {
            fallback_player_and_cars_clear = Some(ChosenTrafficSpawn {
                candidate_index: idx,
                seg,
                seg_progress,
                pos,
                dir,
            });
        }
        if clear_of_player && fallback_player_clear.is_none() {
            fallback_player_clear = Some(ChosenTrafficSpawn {
                candidate_index: idx,
                seg,
                seg_progress,
                pos,
                dir,
            });
        }
        if fallback_any.is_none() {
            fallback_any = Some(ChosenTrafficSpawn {
                candidate_index: idx,
                seg,
                seg_progress,
                pos,
                dir,
            });
        }
    }

    fallback_player_and_cars_clear
        .or(fallback_player_clear)
        .or(fallback_any)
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
    dt_sec: f32,
) -> Result<(usize, usize), String> {
    // Respect `C_traffic_car::scipni_vcil` (hidden) flag (`C_trf_c.cpp:1717`).
    if session.traffic_car_statics.scipni_vcil {
        return Ok((0, 0));
    }

    let player_driven_car = session.gameplay_tick.in_car;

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

    // Activate pooled traffic cars onto loaded road links nearest the player/camera
    // (`C_traffic_car::ActivateElems`, GAME 0x4ab910).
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
                        &mut state.prng_state,
                    ) else {
                        continue;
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
        return Ok((0, 0));
    }

    let mise01_pursuer_active =
        session.gameplay_tick.mise01.active && session.gameplay_tick.mise01.pursuer_active;

    // Snapshot current positions/headings for symmetric proximity braking.
    let snapshots: Vec<([f32; 3], [f32; 3])> = state
        .traffic_cars
        .iter()
        .map(|car| (car.pos, car.dir))
        .collect();

    let mut moved_count = 0usize;

    for (idx, car) in state.traffic_cars.iter_mut().enumerate() {
        if session.gameplay_tick.vehicle_disabled(car.frame) {
            car.speed_mps = 0.0;
            continue;
        }
        let old_pos = car.pos;
        let step: f32;

        if idx == 0 && mise01_pursuer_active {
            // Reserve `traffic_cars[0]` as Morello's live 3D gangster chase car
            // during `MISE01`'s `EscapeMorello` phase. Road-graph fields
            // (`from_id`, `to_id`, `seg_progress`, `seg_length`) remain intact
            // so normal driving resumes seamlessly once `pursuer_active` ends.
            let pursuer_x = flush_pc24(session.gameplay_tick.mise01.pursuer_xz[0]);
            let pursuer_z = flush_pc24(session.gameplay_tick.mise01.pursuer_xz[1]);
            let pursuer_yaw = wrap_angle(session.gameplay_tick.mise01.pursuer_yaw);
            let base_y = flush_pc24(player_pos.map_or(anchor_pos[1], |p| p[1]));
            let ground_y = query_ground_height_bounded(
                &session.collision,
                [pursuer_x, base_y, pursuer_z],
                GROUND_MAX_SNAP_DELTA_M,
            );
            car.pos = flush_vec3([pursuer_x, ground_y, pursuer_z]);
            car.dir = direction_from_yaw(pursuer_yaw);
            let pursuer_mps =
                flush_pc24((session.gameplay_tick.mise01.pursuer_speed_kmh / 3.6).max(0.0));
            step = flush_pc24(pursuer_mps * dt_sec);

            if session.arena.frame(car.frame).is_ok() {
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
            }
        } else if let Some(travel) = session.drive_patrol_car(car, idx, &snapshots, dt_sec) {
            // Use this same car's actor, wheel, driver and collision state.
            step = travel;
        } else {
            let (my_pos, my_dir) = snapshots[idx];
            let horiz = sanitize_direction([my_dir[0], 0.0, my_dir[2]]);
            let fwd_x = horiz[0];
            let fwd_z = horiz[2];

            // Compute yield factor in [0.0, 1.0]: brake smoothly within 8m of
            // the player or another traffic car ahead in the same lane.
            let mut yield_factor = 1.0_f32;

            if let Some(pp) = player_pos {
                let dx = pp[0] - my_pos[0];
                let dz = pp[2] - my_pos[2];
                let dist = (dx * dx + dz * dz).sqrt();
                if dist < TRAFFIC_YIELD_DIST_M {
                    let ahead = dx * fwd_x + dz * fwd_z;
                    let lateral = (dx * fwd_z - dz * fwd_x).abs();
                    if ahead > -1.0 && lateral < TRAFFIC_LATERAL_LANE_WIDTH_M + 1.0 {
                        let f = ((dist - TRAFFIC_STOP_PLAYER_DIST_M)
                            / (TRAFFIC_YIELD_DIST_M - TRAFFIC_STOP_PLAYER_DIST_M))
                            .clamp(0.0, 1.0);
                        if f < yield_factor {
                            yield_factor = f;
                        }
                    }
                }
            }

            for (other_idx, &(other_pos, _)) in snapshots.iter().enumerate() {
                if other_idx == idx {
                    continue;
                }
                let dx = other_pos[0] - my_pos[0];
                let dz = other_pos[2] - my_pos[2];
                let dist = (dx * dx + dz * dz).sqrt();
                if dist < TRAFFIC_YIELD_DIST_M {
                    let ahead = dx * fwd_x + dz * fwd_z;
                    let lateral = (dx * fwd_z - dz * fwd_x).abs();
                    if ahead > 0.5 && lateral < TRAFFIC_LATERAL_LANE_WIDTH_M {
                        let f = ((dist - TRAFFIC_STOP_CAR_DIST_M)
                            / (TRAFFIC_YIELD_DIST_M - TRAFFIC_STOP_CAR_DIST_M))
                            .clamp(0.0, 1.0);
                        if f < yield_factor {
                            yield_factor = f;
                        }
                    }
                }
            }

            let desired_speed = flush_pc24(car.target_speed_mps * yield_factor);
            let rate = if desired_speed < car.speed_mps {
                TRAFFIC_BRAKE_DECEL_MPS2
            } else {
                TRAFFIC_ACCEL_MPS2
            };
            car.speed_mps = flush_pc24(move_toward(car.speed_mps, desired_speed, rate * dt_sec));

            step = flush_pc24(car.speed_mps * dt_sec);

            // Advance along the road network, transitioning across connected links/crossings.
            if let Some(net) = session.roads.network() {
                let mut remaining = step;
                let mut transitions = 0usize;
                while remaining > 0.0
                    && car.seg_length > 1e-3
                    && car.seg_progress + remaining >= car.seg_length
                    && transitions < TRAFFIC_MAX_SEG_TRANSITIONS
                {
                    let to_end = (car.seg_length - car.seg_progress).max(0.0);
                    remaining = (remaining - to_end).max(0.0);
                    transitions += 1;

                    let neighbors = road_next_neighbors(net, car.to_id, car.from_id);
                    if neighbors.is_empty() {
                        car.seg_progress = car.seg_length;
                        car.speed_mps = 0.0;
                        remaining = 0.0;
                        break;
                    }
                    let pick = (next_prng(&mut state.prng_state) as usize) % neighbors.len();
                    let next_id = neighbors[pick];
                    let prev_to = car.to_id;
                    car.from_id = prev_to;
                    car.to_id = next_id;
                    car.seg_progress = 0.0;
                    if let (Some(pf), Some(pt)) = (
                        road_point_position(net, car.from_id),
                        road_point_position(net, car.to_id),
                    ) {
                        let len = dist_sq_3d(pf, pt).sqrt();
                        car.seg_length = if len.is_finite() && len > 1e-3 {
                            len
                        } else {
                            0.0
                        };
                        car.target_speed_mps =
                            road_point_speed(net, car.to_id, &mut state.prng_state);
                    } else {
                        car.seg_length = 0.0;
                        break;
                    }
                }

                if car.seg_length > 1e-3 {
                    car.seg_progress = (car.seg_progress + remaining).min(car.seg_length);
                }

                if let (Some(pf), Some(pt)) = (
                    road_point_position(net, car.from_id),
                    road_point_position(net, car.to_id),
                ) {
                    let (mut new_pos, new_dir) = compute_segment_pose(
                        pf,
                        pt,
                        car.seg_progress,
                        car.seg_length,
                        car.lane_offset_m,
                    );
                    new_pos[1] = query_ground_height_bounded(
                        &session.collision,
                        new_pos,
                        GROUND_MAX_SNAP_DELTA_M,
                    );
                    car.pos = new_pos;
                    car.dir = new_dir;
                }
            }
        }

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

fn ensure_human_passenger_anim_set(
    session: &mut MissionLoadSession,
    state: &mut CityTickState,
) -> Option<AnimationSetKey> {
    if state.human_passenger_anim_set.is_some() {
        return state.human_passenger_anim_set;
    }
    if state.human_passenger_anim_attempted || session.host_message_pump.mode().is_none() {
        return None;
    }
    state.human_passenger_anim_attempted = true;
    let pass_set = load_pedestrian_anim_set(session, ANIM_HUMAN_PASSENGER_PRIMARY)
        .or_else(|| load_pedestrian_anim_set(session, ANIM_HUMAN_PASSENGER_FALLBACK))
        .or_else(|| load_pedestrian_anim_set(session, ANIM_HUMAN_IDLE_PRIMARY));
    if let Some(key) = pass_set {
        if let Ok(owner) = session.arena.animation_sets_mut().get_mut(key) {
            owner.set_options(I3DANIMOP_LOOP);
        }
    }
    state.human_passenger_anim_set = pass_set;
    pass_set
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

    if let Some(human_idx) = state
        .mission_humans
        .iter()
        .position(|human| human.frame.0 == target_frame_id)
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
    let (walk_anim_set, idle_anim_set) = if state.pedestrians.is_empty() {
        (None, None)
    } else {
        (
            ensure_pedestrian_walk_anim_set(session, state),
            ensure_human_idle_anim_set(session, state),
        )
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

        let mut stopped = ped.waypoints.is_empty();
        let mut dir_x = 0.0f32;
        let mut dir_z = 0.0f32;
        let mut dist = 0.0f32;

        if !stopped {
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

        // Yield smoothly if player or an active traffic car is right in front.
        if !stopped {
            if let Some(pp) = player_pos {
                let pdx = pp[0] - ped.pos[0];
                let pdz = pp[2] - ped.pos[2];
                if pdx * pdx + pdz * pdz < yield_r2 && (pdx * dir_x + pdz * dir_z) > 0.0 {
                    stopped = true;
                }
            }
        }
        if !stopped {
            for car in traffic_cars.iter() {
                let cdx = car.pos[0] - ped.pos[0];
                let cdz = car.pos[2] - ped.pos[2];
                if cdx * cdx + cdz * cdz < yield_r2 && (cdx * dir_x + cdz * dir_z) > 0.0 {
                    stopped = true;
                    break;
                }
            }
        }

        if !stopped {
            let step = (ped.speed_mps * dt_sec).min(dist);
            let next_x = flush_pc24(ped.pos[0] + dir_x * step);
            let next_z = flush_pc24(ped.pos[2] + dir_z * step);
            let next_y = query_ground_height_bounded(
                &session.collision,
                [next_x, ped.pos[1], next_z],
                GROUND_MAX_SNAP_DELTA_M,
            );
            let next_pos = flush_vec3([next_x, next_y, next_z]);

            let target_yaw = yaw_from_direction([dir_x, 0.0, dir_z]);
            let yaw_diff = wrap_angle(target_yaw - ped.yaw);
            let alpha = (PED_TURN_RATE_RAD_S * dt_sec).min(1.0);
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
                if let Some(walk_set) = walk_anim_set {
                    let current_set = session
                        .arena
                        .original_model_driver_animation_set(model, 0)
                        .ok()
                        .flatten();
                    if (!ped.is_walking_anim || current_set != Some(walk_set))
                        && bind_pedestrian_loop_animation(
                            &mut session.arena,
                            saved_ped_callback_flags,
                            animated_ped_models,
                            prng_state,
                            ped.frame,
                            walk_set,
                            false,
                        )
                    {
                        ped.is_walking_anim = true;
                    }
                    let stride_delta_ms = compute_pedestrian_stride_delta_ms(dt_ms, ped.speed_mps);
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

fn tick_mission_humans(
    session: &mut MissionLoadSession,
    state: &mut CityTickState,
    dt_ms: u32,
) -> Result<usize, String> {
    // Prune any mission human whose model frame is no longer live.
    state.mission_humans.retain(|human| {
        session
            .arena
            .state(human.frame)
            .is_ok_and(|st| st.kind == FrameKind::Model)
            && session.arena.model(ModelKey(human.frame)).is_ok()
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
                let spawn_pos = session
                    .arena
                    .frame_world_position(frame)
                    .ok()
                    .filter(|&p| is_finite_vec3(p))
                    .map(flush_vec3)
                    .or_else(|| {
                        let bp = base.pos();
                        is_finite_vec3(bp).then_some(flush_vec3(bp))
                    })
                    .unwrap_or([0.0, 0.0, 0.0]);

                discovered.push(ActiveMissionHumanState {
                    actor,
                    frame,
                    is_player,
                    spawn_pos,
                    bound_idle_anim: false,
                    boarded_taxi: false,
                    defeated: false,
                    hit_anim_ms: 0,
                });
            }
        }
    }
    state.mission_humans.extend(discovered);

    if state.mission_humans.is_empty() {
        return Ok(0);
    }

    // In `MISE01`, once Tommy boards his taxi (`phase != Mise01Phase::BoardTaxi`),
    // seat nearby companions (Paulie & Sam within 20 m of the taxi) visibly
    // inside the cab linked to `car_frame` with `AutoSpolStativ` passenger pose.
    let mise01_boarded = session.gameplay_tick.mise01.active
        && session.gameplay_tick.mise01.phase != Mise01Phase::BoardTaxi;
    let player_car_frame = if mise01_boarded {
        resolve_player_car_frame(session)
    } else {
        None
    };
    let passenger_set = if mise01_boarded && player_car_frame.is_some() {
        ensure_human_passenger_anim_set(session, state)
    } else {
        state.human_passenger_anim_set
    };
    if mise01_boarded {
        let taxi_xz = session.gameplay_tick.mise01.taxi_xz;
        let taxi_pos = [taxi_xz[0], 0.0, taxi_xz[1]];
        let board_r2 = MISE01_TAXI_BOARD_RADIUS_M * MISE01_TAXI_BOARD_RADIUS_M;
        let mut boarded_count = state
            .mission_humans
            .iter()
            .filter(|h| h.boarded_taxi)
            .count();
        let CityTickState {
            mission_humans,
            saved_frames,
            saved_ped_callback_flags,
            prng_state,
            ..
        } = state;
        for human in mission_humans.iter_mut() {
            if human.is_player || human.boarded_taxi || human.defeated {
                continue;
            }
            if dist_sq_xz(human.spawn_pos, taxi_pos) <= board_r2 {
                save_frame_state_once(&session.arena, saved_frames, human.frame);
                if let Some(car_frame) = player_car_frame {
                    let seat_offset = MISE01_PASSENGER_SEAT_OFFSETS
                        [boarded_count % MISE01_PASSENGER_SEAT_OFFSETS.len()];
                    boarded_count += 1;
                    let _ = session.arena.link_frame(human.frame, Some(car_frame), 0);
                    let _ = session.arena.set_frame_on(human.frame, 1);
                    let _ = session.arena.set_frame_position(human.frame, seat_offset);
                    let _ = session
                        .arena
                        .set_frame_direction(human.frame, [0.0, 0.0, 1.0], 0.0);
                    let _ = session.arena.update_frame(human.frame);
                    if let Some(pass_set) = passenger_set {
                        let model = ModelKey(human.frame);
                        mask_unowned_callback_flags(
                            &mut session.arena,
                            saved_ped_callback_flags,
                            model,
                        );
                        if session
                            .arena
                            .set_model_animation_set_host(
                                model,
                                Some(pass_set),
                                0,
                                1.0,
                                I3DANIMOP_LOOP as i32,
                            )
                            .is_ok()
                        {
                            let duration_ms = session
                                .arena
                                .animation_sets()
                                .get(pass_set)
                                .map(|owner| owner.end_time_ms())
                                .unwrap_or(0);
                            if duration_ms > 0 {
                                let stagger_ms = ((next_prng(prng_state) as usize)
                                    % (duration_ms as usize))
                                    as i32;
                                let _ = session
                                    .arena
                                    .set_original_model_animation_time(model, 0, stagger_ms);
                            }
                            human.bound_idle_anim = true;
                        }
                    }
                } else {
                    let _ = session.arena.set_frame_on(human.frame, 0);
                    let _ = session.arena.update_frame(human.frame);
                }
                human.boarded_taxi = true;
            }
        }
    }

    let idle_set = ensure_human_idle_anim_set(session, state);
    let hit_set = state.human_hit_anim_set;
    let death_set = state.human_death_anim_set;

    let player_managed_by_gameplay = session.gameplay_tick.active_player_anim_kind != 0
        || session.gameplay_tick.in_car.is_some();

    let mut animated_count = 0usize;
    let CityTickState {
        mission_humans,
        saved_ped_callback_flags,
        prng_state,
        ..
    } = state;

    for human in mission_humans.iter_mut() {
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

        if human.boarded_taxi {
            if let Some(pass_set) = passenger_set {
                let current_set = session
                    .arena
                    .original_model_driver_animation_set(model, 0)
                    .ok()
                    .flatten();
                if current_set != Some(pass_set) {
                    mask_unowned_callback_flags(
                        &mut session.arena,
                        saved_ped_callback_flags,
                        model,
                    );
                    if session
                        .arena
                        .set_model_animation_set_host(
                            model,
                            Some(pass_set),
                            0,
                            1.0,
                            I3DANIMOP_LOOP as i32,
                        )
                        .is_ok()
                    {
                        human.bound_idle_anim = true;
                    }
                }
                if session
                    .arena
                    .tick_original_model_animation(model, dt_ms as i32)
                    .unwrap_or(false)
                {
                    animated_count += 1;
                }
            }
            continue;
        }

        let Some(idle_key) = idle_set else {
            continue;
        };

        if !human.bound_idle_anim
            && bind_human_idle_animation(
                &mut session.arena,
                saved_ped_callback_flags,
                prng_state,
                human.frame,
                idle_key,
                hit_set,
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
                == Some(idle_key);
            if !still_ours {
                human.bound_idle_anim = false;
                continue;
            }
            if session
                .arena
                .tick_original_model_animation(model, dt_ms as i32)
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
                if base.vtable != ActorVtable::Base {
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
mod tests {
    use super::*;
    use crate::actor_world::TrafficGameInitOwners;
    use crate::animation_set_keys::ANIMF_ROT;
    use crate::frame_camera::CameraKey;
    use crate::game_camera_projection::GameCameraProjection;
    use crate::host_message_pump::HostMessagePumpMode;
    use crate::host_scene_adapters::InspectionScreen;
    use crate::indicators::{IndicatorsState, TimerClock};
    use crate::load_scene_callback::{LoadingScreenDevice, LoadingScreenFrame};
    use crate::mission_load_session::MissionOwnedCounts;
    use crate::mission_open_order::{OpenAttempt, OpenResult};
    use crate::model_loading::ModelError;
    use crate::road_network::{
        ROAD_LANE_FLAG_OFFSET, ROAD_LANE_NEIGHBOR_OFFSET, ROAD_LANE_STRIDE,
        ROAD_LINK_ENDPOINT_OFFSET, ROAD_LINK_SIZE, ROAD_NODE_SIZE, ROAD_VERSION,
    };
    use crate::scene_ownership::SceneKey;
    use crate::scene_projection::SceneRenderBackend;
    use crate::traffic_car_actor::driver::AiDriver;
    use crate::traffic_car_actor::TrafficCarElement;

    struct TestFixture(std::path::PathBuf);

    impl TestFixture {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "lhr-city-tick-{tag}-{}-{}",
                std::process::id(),
                crate::frame_lookup::incarnation()
            ));
            std::fs::create_dir_all(path.join("missions/mise01")).unwrap();
            std::fs::create_dir_all(path.join("Models")).unwrap();
            Self(path)
        }

        fn write(&self, rel: &str, bytes: &[u8]) {
            let full = self.0.join(rel);
            if let Some(parent) = full.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(full, bytes).unwrap();
        }
    }

    impl Drop for TestFixture {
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
        bytes.push(0);
        bytes.push(u8::try_from(name.len()).unwrap());
        bytes.extend(name);
        bytes.push(0);
        bytes
    }

    fn dummy_frame_bytes(name: &[u8]) -> Vec<u8> {
        let mut bytes = frame_prefix(6, 0, name);
        bytes.extend([0u8; 24]);
        bytes
    }

    fn four_ds(frames: &[Vec<u8>]) -> Vec<u8> {
        let mut bytes = b"4DS\0".to_vec();
        bytes.extend(29u16.to_le_bytes());
        bytes.extend([0u8; 8]);
        bytes.extend(0u16.to_le_bytes());
        bytes.extend(u16::try_from(frames.len()).unwrap().to_le_bytes());
        for frame in frames {
            bytes.extend(frame);
        }
        bytes.push(0);
        bytes
    }

    fn minimal_scene2() -> Vec<u8> {
        fn chunk(kind: u16, payload: &[u8]) -> Vec<u8> {
            [
                kind.to_le_bytes().as_slice(),
                &u32::try_from(payload.len() + 6).unwrap().to_le_bytes(),
                payload,
            ]
            .concat()
        }
        chunk(0x4c53, &chunk(1, &[5, 0, 1, 0]))
    }

    fn build_road_node(pos: [f32; 3], speed: f32, lanes: &[(u16, u16)]) -> [u8; ROAD_NODE_SIZE] {
        let mut buf = [0u8; ROAD_NODE_SIZE];
        buf[0..4].copy_from_slice(&pos[0].to_le_bytes());
        buf[4..8].copy_from_slice(&pos[1].to_le_bytes());
        buf[8..12].copy_from_slice(&pos[2].to_le_bytes());
        buf[ROAD_NODE_SNAP_OFFSET..ROAD_NODE_SNAP_OFFSET + 4].copy_from_slice(&speed.to_le_bytes());
        for lane in 0..ROAD_LANES {
            let (flag, nbr) = lanes
                .get(lane)
                .copied()
                .unwrap_or((ROAD_INVALID_NODE, ROAD_INVALID_NODE));
            buf[ROAD_LANE_FLAG_OFFSET + lane * 2..ROAD_LANE_FLAG_OFFSET + lane * 2 + 2]
                .copy_from_slice(&flag.to_le_bytes());
            let nbr_off = ROAD_LANE_NEIGHBOR_OFFSET + lane * ROAD_LANE_STRIDE;
            buf[nbr_off..nbr_off + 2].copy_from_slice(&nbr.to_le_bytes());
        }
        buf
    }

    fn build_road_link(pos: [f32; 3], speed: f32, e0: u16, e1: u16) -> [u8; ROAD_LINK_SIZE] {
        let mut buf = [0u8; ROAD_LINK_SIZE];
        buf[0..4].copy_from_slice(&pos[0].to_le_bytes());
        buf[4..8].copy_from_slice(&pos[1].to_le_bytes());
        buf[8..12].copy_from_slice(&pos[2].to_le_bytes());
        buf[ROAD_LINK_SNAP_OFFSET..ROAD_LINK_SNAP_OFFSET + 4].copy_from_slice(&speed.to_le_bytes());
        buf[ROAD_LINK_ENDPOINT_OFFSET..ROAD_LINK_ENDPOINT_OFFSET + 2]
            .copy_from_slice(&e0.to_le_bytes());
        buf[ROAD_LINK_ENDPOINT_OFFSET + 2..ROAD_LINK_ENDPOINT_OFFSET + 4]
            .copy_from_slice(&e1.to_le_bytes());
        buf
    }

    fn build_road_bin(nodes: &[[u8; ROAD_NODE_SIZE]], links: &[[u8; ROAD_LINK_SIZE]]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&ROAD_VERSION.to_le_bytes());
        out.extend_from_slice(&(nodes.len() as u32).to_le_bytes());
        for n in nodes {
            out.extend_from_slice(n);
        }
        out.extend_from_slice(&(links.len() as u32).to_le_bytes());
        for l in links {
            out.extend_from_slice(l);
        }
        out
    }

    type CheckNodeSpec = ([f32; 3], u16, Vec<(u16, u16, f32)>);

    fn build_check_bin(nodes: &[CheckNodeSpec]) -> Vec<u8> {
        let mut out = 0x01ab_cedfu32.to_le_bytes().to_vec();
        out.extend_from_slice(&(nodes.len() as u32).to_le_bytes());
        for (idx, (pos, flags, conns)) in nodes.iter().enumerate() {
            let mut rec = [0u8; 30];
            rec[0..4].copy_from_slice(&pos[0].to_le_bytes());
            rec[4..8].copy_from_slice(&pos[1].to_le_bytes());
            rec[8..12].copy_from_slice(&pos[2].to_le_bytes());
            rec[12..14].copy_from_slice(&flags.to_le_bytes());
            rec[14..16].copy_from_slice(&(idx as u16).to_le_bytes());
            let count = u8::try_from(conns.len()).unwrap();
            rec[28] = count;
            rec[29] = count;
            out.extend_from_slice(&rec);
        }
        for (_, _, conns) in nodes {
            for &(target, cflags, dist) in conns {
                out.extend_from_slice(&target.to_le_bytes());
                out.extend_from_slice(&cflags.to_le_bytes());
                out.extend_from_slice(&dist.to_le_bytes());
            }
        }
        out
    }

    fn open_city_test_session(fixture: &TestFixture) -> (MissionLoadSession, SceneKey, CameraKey) {
        fixture.write("tables/version.txt", b"en");
        let mut language = vec![0; 56 + 256 * 2];
        language[..4].copy_from_slice(b"Lang");
        language[4..6].copy_from_slice(b"en");
        fixture.write("tables/lang_en.def", &language);
        fixture.write("missions/mise01/scene.4ds", &four_ds(&[]));
        fixture.write("missions/mise01/scene2.bin", &minimal_scene2());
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
                "mise01",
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
        (session, scene, cam)
    }

    fn spawn_dummy_actor(
        session: &mut MissionLoadSession,
        scene: SceneKey,
        actor_kind: u32,
        name: Option<&[u8]>,
        pos: [f32; 3],
        dir: [f32; 3],
    ) -> (ActorReferenceId, FrameKey) {
        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
        let actor = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(actor_kind);
        let frame = session.arena.create_dummy_frame().unwrap();
        if let Some(n) = name {
            session.arena.set_frame_name(frame, Some(n)).unwrap();
        }
        session.arena.link_frame(frame, Some(primary), 0).unwrap();
        session.arena.set_frame_position(frame, pos).unwrap();
        session.arena.set_frame_direction(frame, dir, 0.0).unwrap();
        session.arena.update_frame(frame).unwrap();
        session.arena.scene_add_frame(scene, frame).unwrap();
        session.arena.release(frame).unwrap();
        let frame_ref = session.arena.lookup_reference(frame);
        let base = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .base_state_mut_for_test(actor);
        base.frame = Some(frame_ref);
        base.set_pos(pos);
        base.set_dir(dir);
        (actor, frame)
    }

    fn attach_pooled_traffic_car(
        session: &mut MissionLoadSession,
        scene: SceneKey,
        with_wheels: bool,
    ) -> (ActorReferenceId, FrameKey, Vec<FrameKey>) {
        let car_actor = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(4);
        let frame = session.arena.create_dummy_frame().unwrap();
        session
            .arena
            .set_frame_name(frame, Some(b"traffic_element"))
            .unwrap();
        session.arena.set_frame_on(frame, 0).unwrap();
        let frame_ref = session.arena.lookup_reference(frame);
        let base = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .base_state_mut_for_test(car_actor);
        base.frame = Some(frame_ref);
        base.set_own_frame(true);

        let mut wheels = Vec::new();
        if with_wheels {
            for wname in [
                b"car.WHL0".as_slice(),
                b"car.WHR0".as_slice(),
                b"car.WHL1".as_slice(),
                b"car.WHR1".as_slice(),
            ] {
                let w = session.arena.create_dummy_frame().unwrap();
                session.arena.set_frame_name(w, Some(wname)).unwrap();
                session.arena.link_frame(w, Some(frame), 0).unwrap();
                session.arena.scene_add_frame(scene, w).unwrap();
                session.arena.release(w).unwrap();
                wheels.push(w);
            }
        }

        let mut ai_driver = AiDriver::new();
        ai_driver.set_car(Some(car_actor), [1.8, 1.5, 4.2], [0.0; 3]);
        session
            .traffic_car_statics
            .v_elems_external
            .push(TrafficCarElement {
                active: false,
                frame: Some(frame),
                car: Some(car_actor),
                driver: Some(ai_driver),
                ..TrafficCarElement::default()
            });
        (car_actor, frame, wheels)
    }

    #[test]
    fn traffic_car_link_traversal_intersection_transitions_wheels_and_player_yield() {
        let fixture = TestFixture::new("traffic-car-flow");
        // Square road loop: 4 crossings (0..3) connected by 4 links (0x8000..0x8003).
        let nodes = [
            build_road_node([0.0, 0.0, 0.0], 11.0, &[(0x8000, 1), (0x8003, 3)]),
            build_road_node([0.0, 0.0, 20.0], 11.0, &[(0x8000, 0), (0x8001, 2)]),
            build_road_node([20.0, 0.0, 20.0], 11.0, &[(0x8001, 1), (0x8002, 3)]),
            build_road_node([20.0, 0.0, 0.0], 11.0, &[(0x8002, 2), (0x8003, 0)]),
        ];
        let links = [
            build_road_link([0.0, 0.0, 10.0], 11.0, 0, 1),
            build_road_link([10.0, 0.0, 20.0], 11.0, 1, 2),
            build_road_link([20.0, 0.0, 10.0], 11.0, 2, 3),
            build_road_link([10.0, 0.0, 0.0], 11.0, 3, 0),
        ];
        fixture.write("missions/mise01/road.bin", &build_road_bin(&nodes, &links));

        let (mut session, scene, _cam) = open_city_test_session(&fixture);
        // Place player far away initially so the car drives freely.
        let (player, player_frame) = spawn_dummy_actor(
            &mut session,
            scene,
            2,
            Some(b"Tommy"),
            [-80.0, 0.0, -80.0],
            [0.0, 0.0, 1.0],
        );
        session.game_inline.set_player(Some(player));

        let (_car_actor, car_frame, wheels) = attach_pooled_traffic_car(&mut session, scene, true);
        assert!(!session.arena.graph.frame_is_on(car_frame).unwrap());

        let mut city_state = CityTickState::default();

        // Tick 1 activates the pooled car onto a road link, enables its frame, and moves it.
        let r1 = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        assert_eq!(r1.traffic_cars_active, 1);
        assert_eq!(r1.traffic_cars_moved, 1);
        assert!(session.arena.graph.frame_is_on(car_frame).unwrap());
        assert_eq!(city_state.traffic_cars[0].wheel_frames.len(), 4);
        let initial_to = city_state.traffic_cars[0].to_id;
        let initial_pos = session.arena.frame_world_position(car_frame).unwrap();

        // Run ~4 seconds of city driving so the car traverses multiple links and turns at intersections.
        let mut transitioned = false;
        for _ in 0..80 {
            let rep = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
            assert_eq!(rep.traffic_cars_active, 1);
            assert_eq!(rep.traffic_cars_moved, 1);
            if city_state.traffic_cars[0].to_id != initial_to {
                transitioned = true;
            }
        }
        assert!(
            transitioned,
            "car should transition across road intersections"
        );

        let moved_pos = session.arena.frame_world_position(car_frame).unwrap();
        assert!(is_finite_vec3(moved_pos));
        assert!(
            dist_sq_3d(initial_pos, moved_pos) > 1.0,
            "car should have moved along the road loop"
        );

        // Verify wheel_roll_quat spins the wheel top (+Y) forward (+Z) in LS3DF row-vector layout.
        let mut forward_mat = SMatrix::identity();
        forward_mat.set_rot3(wheel_roll_quat(0.4));
        assert!(
            forward_mat.elements[6] > 0.3,
            "forward wheel roll must move +Y toward +Z: elements[6]={}",
            forward_mat.elements[6]
        );

        // Verify all 4 wheels spun away from identity rotation.
        assert!(city_state.traffic_cars[0].wheel_spin_rad.abs() > 1e-3);
        for &wheel in &wheels {
            let rot = session.arena.graph.frame_rotation(wheel).unwrap();
            assert!(
                rot.wxyz[1].abs() > 1e-4,
                "wheel frame should have non-zero X roll quaternion: {:?}",
                rot.wxyz
            );
        }

        // Move Tommy 4.0m directly ahead of the traffic car: car must brake smoothly.
        let car_pos = city_state.traffic_cars[0].pos;
        let car_dir = sanitize_direction([
            city_state.traffic_cars[0].dir[0],
            0.0,
            city_state.traffic_cars[0].dir[2],
        ]);
        let speed_before_yield = city_state.traffic_cars[0].speed_mps;
        assert!(speed_before_yield > 5.0, "speed={speed_before_yield}");

        let block_pos = [
            car_pos[0] + car_dir[0] * 4.0,
            car_pos[1],
            car_pos[2] + car_dir[2] * 4.0,
        ];
        session
            .arena
            .set_frame_position(player_frame, block_pos)
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();

        for _ in 0..25 {
            tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        }
        let speed_after_yield = city_state.traffic_cars[0].speed_mps;
        assert!(
            speed_after_yield < speed_before_yield * 0.25,
            "car must yield smoothly for player within 8m: before={speed_before_yield} after={speed_after_yield}"
        );

        // Clean release restores original visibility & parent, and terminal disposal
        // tears down `v_elems_external` via `release_traffic_cars_host` with zero leaks.
        release_city_tick_state(&mut session, &mut city_state);
        assert!(!session.arena.graph.frame_is_on(car_frame).unwrap());
        assert!(city_state.traffic_cars.is_empty());
        assert!(city_state.saved_frames.is_empty());

        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn traffic_car_yields_to_car_ahead() {
        let fixture = TestFixture::new("traffic-car-yield-car");
        let nodes = [
            build_road_node([0.0, 0.0, 0.0], 12.0, &[(0x8000, 1)]),
            build_road_node([0.0, 0.0, 100.0], 12.0, &[(0x8000, 0)]),
        ];
        let links = [build_road_link([0.0, 0.0, 50.0], 12.0, 0, 1)];
        fixture.write("missions/mise01/road.bin", &build_road_bin(&nodes, &links));

        let (mut session, scene, _cam) = open_city_test_session(&fixture);
        let (_c0, f0, _) = attach_pooled_traffic_car(&mut session, scene, false);
        let (_c1, f1, _) = attach_pooled_traffic_car(&mut session, scene, false);

        let mut city_state = CityTickState::default();
        tick_city_actors(&mut session, &mut city_state, 16).unwrap();
        assert_eq!(city_state.traffic_cars.len(), 2);

        // Place car 0 stopped directly 5.0m ahead of car 1 along +Z on the same link.
        city_state.traffic_cars[0].from_id = 0x8000;
        city_state.traffic_cars[0].to_id = 1;
        city_state.traffic_cars[0].seg_length = 50.0;
        city_state.traffic_cars[0].seg_progress = 20.0;
        city_state.traffic_cars[0].pos = [TRAFFIC_LANE_OFFSET_M, 0.0, 70.0];
        city_state.traffic_cars[0].dir = [0.0, 0.0, 1.0];
        city_state.traffic_cars[0].speed_mps = 0.0;
        city_state.traffic_cars[0].target_speed_mps = 0.0;

        city_state.traffic_cars[1].from_id = 0x8000;
        city_state.traffic_cars[1].to_id = 1;
        city_state.traffic_cars[1].seg_length = 50.0;
        city_state.traffic_cars[1].seg_progress = 15.0;
        city_state.traffic_cars[1].pos = [TRAFFIC_LANE_OFFSET_M, 0.0, 65.0];
        city_state.traffic_cars[1].dir = [0.0, 0.0, 1.0];
        city_state.traffic_cars[1].speed_mps = 10.0;
        city_state.traffic_cars[1].target_speed_mps = 10.0;

        for _ in 0..20 {
            tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        }
        assert!(
            city_state.traffic_cars[1].speed_mps < 2.5,
            "trailing car must brake for car ahead within 8m: speed={}",
            city_state.traffic_cars[1].speed_mps
        );

        release_city_tick_state(&mut session, &mut city_state);
        assert!(!session.arena.graph.frame_is_on(f0).unwrap());
        assert!(!session.arena.graph.frame_is_on(f1).unwrap());
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn pedestrian_walk_advance_and_clean_release() {
        let fixture = TestFixture::new("pedestrian-walk");
        fixture.write("Models/ped01.4ds", &four_ds(&[dummy_frame_bytes(b"base")]));
        // Sidewalk check.bin loop (non-rail flag 0x0001).
        let walk_nodes = [
            ([0.0, 0.0, 0.0], 0x0001, vec![(1, 0, 10.0)]),
            ([0.0, 0.0, 10.0], 0x0001, vec![(2, 0, 10.0)]),
            ([10.0, 0.0, 10.0], 0x0001, vec![(3, 0, 10.0)]),
            ([10.0, 0.0, 0.0], 0x0001, vec![(0, 0, 10.0)]),
        ];
        fixture.write("missions/mise01/check.bin", &build_check_bin(&walk_nodes));

        let (mut session, scene, _cam) = open_city_test_session(&fixture);
        let (gen_actor, _gen_frame) = spawn_dummy_actor(
            &mut session,
            scene,
            18,
            Some(b"ped_gen"),
            [5.0, 0.0, 5.0],
            [0.0, 0.0, 1.0],
        );

        // Load C_traffic_generator payload: version=1, enabled=1, 5 scalars, total=2, count=1,
        // 17-byte NUL-terminated name "ped01.i3d", weight=2.
        let mut payload = Vec::new();
        payload.extend_from_slice(&1u32.to_le_bytes()); // version 1
        payload.push(1u8); // enabled
        for scalar in [100.0f32, 100.0, 50.0, 90.0, 50.0] {
            payload.extend_from_slice(&scalar.to_le_bytes());
        }
        payload.extend_from_slice(&2u32.to_le_bytes()); // total (max_active)
        payload.extend_from_slice(&1u32.to_le_bytes()); // count (num_models)
        let mut name_rec = [0u8; 17];
        name_rec[..9].copy_from_slice(b"ped01.i3d");
        payload.extend_from_slice(&name_rec);
        payload.extend_from_slice(&2u32.to_le_bytes()); // weight (2 elements)

        session
            .loader
            .as_mut()
            .unwrap()
            .content
            .load_traffic_generator_for_test(gen_actor, &payload);

        // Run real `C_traffic_generator::GameInit` so elements & poses are genuinely owned.
        {
            let driver = &mut session.driver;
            let resources = &session.resources;
            let mut create_model = |arena: &mut ModelArena| {
                driver
                    .create_model_frame(arena, resources, scene)
                    .map_err(|error| format!("{error:?}"))
            };
            let caches = &mut session.caches;
            let installation = &session.installation;
            let cache_memory = &mut session.cache_memory;
            let mut open_model = |arena: &mut ModelArena, target: ModelKey, name: &[u8]| {
                caches
                    .open_static_model(arena, installation, target, name, cache_memory)
                    .map_err(|error| format!("{error:?}"))
            };
            let mut rng = session.game_inline.random_source();
            let mut rand = || rng.next_raw().ok_or_else(|| "rng gone".to_string());
            let mut owners = TrafficGameInitOwners {
                arena: &mut session.arena,
                scene,
                frame_actor_buffer: &mut session.frame_actor_buffer,
                create_model: &mut create_model,
                open_model: &mut open_model,
                rand: &mut rand,
                ratios: &session.traffic_ratios,
                statics: &mut session.traffic_generator,
                don_ocas: session.game_inline.don_ocas(),
            };
            session
                .loader
                .as_mut()
                .unwrap()
                .content
                .actors
                .world
                .traffic_generator_game_init(&mut owners, gen_actor)
                .unwrap();
        }
        assert!(session.traffic_generator.tick().all_visible());

        let mut city_state = CityTickState::default();
        let r1 = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        assert_eq!(city_state.pedestrians.len(), 2);
        assert_eq!(r1.pedestrians_moved, 2);

        let p0_frame = city_state.pedestrians[0].frame;
        assert!(session.arena.graph.frame_is_on(p0_frame).unwrap());
        let pos_after_1 = session.arena.frame_world_position(p0_frame).unwrap();

        for _ in 0..20 {
            let rep = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
            assert!(rep.pedestrians_moved >= 1);
        }
        let pos_after_21 = session.arena.frame_world_position(p0_frame).unwrap();
        assert!(is_finite_vec3(pos_after_21));
        assert!(
            dist_sq_3d(pos_after_1, pos_after_21) > 0.5,
            "pedestrian should walk cleanly along sidewalk waypoints: p1={pos_after_1:?} p21={pos_after_21:?}"
        );

        // Release city tick state restores visibility & parent, and `discard_terminal`
        // releases every model, pose, and actor slot with zero leaks.
        release_city_tick_state(&mut session, &mut city_state);
        assert!(!session.arena.graph.frame_is_on(p0_frame).unwrap());
        assert!(city_state.pedestrians.is_empty());

        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn railway_tram_advances_along_rail_spline_and_updates_wagons() {
        let fixture = TestFixture::new("railway-advance");
        // Closed square `WEBF_RAIL` navigation loop (sorted by X for GetNearNode):
        // 0:(0,0,0) -> 1:(0,0,40) -> 2:(40,0,40) -> 3:(40,0,0) -> 0
        // Forward edges carry flags=0, backward edges carry flags=WEBF_ONEWAY.
        let rail_nodes = [
            (
                [0.0, 0.0, 0.0],
                WEBF_RAIL,
                vec![(1, 0, 40.0), (3, WEBF_ONEWAY, 40.0)],
            ),
            (
                [0.0, 0.0, 40.0],
                WEBF_RAIL,
                vec![(2, 0, 40.0), (0, WEBF_ONEWAY, 40.0)],
            ),
            (
                [40.0, 0.0, 40.0],
                WEBF_RAIL,
                vec![(3, 0, 40.0), (1, WEBF_ONEWAY, 40.0)],
            ),
            (
                [40.0, 0.0, 0.0],
                WEBF_RAIL,
                vec![(0, 0, 40.0), (2, WEBF_ONEWAY, 40.0)],
            ),
        ];
        fixture.write("missions/mise01/check.bin", &build_check_bin(&rail_nodes));

        let (mut session, scene, _cam) = open_city_test_session(&fixture);
        let (rlw_actor, rlw_frame) = spawn_dummy_actor(
            &mut session,
            scene,
            8,
            Some(b"tram01"),
            [0.0, 0.0, 2.0],
            [0.0, 0.0, 1.0],
        );

        let init_rep = session
            .railway_game_init_in_session(scene, rlw_actor)
            .unwrap();
        assert!(init_rep.placed_on_web);

        let mut city_state = CityTickState::default();
        let r1 = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        assert_eq!(r1.railways_moved, 1);
        let pos_after_1 = session.arena.frame_world_position(rlw_frame).unwrap();

        for _ in 0..40 {
            let rep = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
            assert_eq!(rep.railways_moved, 1);
        }

        let end_pos = session.arena.frame_world_position(rlw_frame).unwrap();
        let end_dir = session.arena.frame_world_direction(rlw_frame).unwrap();
        assert!(is_finite_vec3(end_pos));
        assert!(is_finite_vec3(end_dir));
        assert!(
            dist_sq_3d(pos_after_1, end_pos) > 16.0,
            "tram should advance smoothly along rail spline: p1={pos_after_1:?} end={end_pos:?}"
        );

        release_city_tick_state(&mut session, &mut city_state);
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn bridge_steps_cleanly_without_corrupting_obbs_or_leaking() {
        let fixture = TestFixture::new("bridge-step");
        let (mut session, scene, _cam) = open_city_test_session(&fixture);

        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
        let (bridge_actor, _leaf_a) = spawn_dummy_actor(
            &mut session,
            scene,
            20,
            Some(b"LLsklap01"),
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        );
        let leaf_b = session.arena.create_dummy_frame().unwrap();
        session
            .arena
            .set_frame_name(leaf_b, Some(b"LLsklap02"))
            .unwrap();
        session.arena.link_frame(leaf_b, Some(primary), 0).unwrap();
        session
            .arena
            .set_frame_position(leaf_b, [0.0, 0.0, 20.0])
            .unwrap();
        session.arena.update_frame(leaf_b).unwrap();
        session.arena.scene_add_frame(scene, leaf_b).unwrap();
        session.arena.release(leaf_b).unwrap();
        let leaf_b_ref = session.arena.lookup_reference(leaf_b);

        {
            let b = session
                .loader
                .as_mut()
                .unwrap()
                .content
                .actors
                .world
                .bridge_mut(bridge_actor)
                .unwrap();
            b.other_frame = Some(leaf_b_ref);
            b.index = 0;
            b.down_time = 5_000;
        }

        let init_rep = session
            .bridge_game_init_in_session(scene, bridge_actor)
            .unwrap();
        assert_eq!(init_rep.index, 0);

        let timer_before = session
            .loader
            .as_ref()
            .unwrap()
            .content
            .actors
            .world
            .bridge(bridge_actor)
            .unwrap()
            .timer;

        let mut city_state = CityTickState::default();
        for _ in 0..10 {
            let rep = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
            assert_eq!(rep.bridges_updated, 1);
        }

        let timer_after = session
            .loader
            .as_ref()
            .unwrap()
            .content
            .actors
            .world
            .bridge(bridge_actor)
            .unwrap()
            .timer;
        assert!(
            timer_after < timer_before,
            "bridge timer should advance cleanly: before={timer_before} after={timer_after}"
        );

        release_city_tick_state(&mut session, &mut city_state);
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn release_city_tick_state_is_idempotent_and_restores_visibility() {
        let fixture = TestFixture::new("release-idempotent");
        let (mut session, scene, _cam) = open_city_test_session(&fixture);
        let frame = session.arena.create_dummy_frame().unwrap();
        session.arena.set_frame_on(frame, 0).unwrap();
        session.arena.scene_add_frame(scene, frame).unwrap();
        session.arena.release(frame).unwrap();

        let mut state = CityTickState::default();
        save_frame_state_once(&session.arena, &mut state.saved_frames, frame);
        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
        session.arena.link_frame(frame, Some(primary), 0).unwrap();
        session.arena.set_frame_on(frame, 1).unwrap();

        release_city_tick_state(&mut session, &mut state);
        assert!(!session.arena.graph.frame_is_on(frame).unwrap());
        assert_eq!(session.arena.links(frame).unwrap().parent, None);
        assert_eq!(state, CityTickState::default());

        // Calling release a second time is a safe no-op.
        release_city_tick_state(&mut session, &mut state);
        assert_eq!(state, CityTickState::default());

        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn traffic_car_multi_spawn_spreads_across_links_and_keeps_player_and_car_clearance() {
        let fixture = TestFixture::new("traffic-car-spacing");
        // Avenue of 6 crossings spanning 150 m along +Z with 5 links between them.
        let nodes = [
            build_road_node([0.0, 0.0, 0.0], 11.0, &[(0x8000, 1)]),
            build_road_node([0.0, 0.0, 30.0], 11.0, &[(0x8000, 0), (0x8001, 2)]),
            build_road_node([0.0, 0.0, 60.0], 11.0, &[(0x8001, 1), (0x8002, 3)]),
            build_road_node([0.0, 0.0, 90.0], 11.0, &[(0x8002, 2), (0x8003, 4)]),
            build_road_node([0.0, 0.0, 120.0], 11.0, &[(0x8003, 3), (0x8004, 5)]),
            build_road_node([0.0, 0.0, 150.0], 11.0, &[(0x8004, 4)]),
        ];
        let links = [
            build_road_link([0.0, 0.0, 15.0], 11.0, 0, 1),
            build_road_link([0.0, 0.0, 45.0], 11.0, 1, 2),
            build_road_link([0.0, 0.0, 75.0], 11.0, 2, 3),
            build_road_link([0.0, 0.0, 105.0], 11.0, 3, 4),
            build_road_link([0.0, 0.0, 135.0], 11.0, 4, 5),
        ];
        fixture.write("missions/mise01/road.bin", &build_road_bin(&nodes, &links));

        let (mut session, scene, _cam) = open_city_test_session(&fixture);
        // Place player directly on the middle link at z = 75.
        let player_pos = [0.0, 0.0, 75.0];
        let (player, _player_frame) = spawn_dummy_actor(
            &mut session,
            scene,
            2,
            Some(b"Tommy"),
            player_pos,
            [0.0, 0.0, 1.0],
        );
        session.game_inline.set_player(Some(player));

        let mut car_frames = Vec::new();
        for _ in 0..4 {
            let (_actor, frame, _wheels) = attach_pooled_traffic_car(&mut session, scene, true);
            car_frames.push(frame);
        }

        let mut city_state = CityTickState::default();
        let rep = tick_city_actors(&mut session, &mut city_state, 16).unwrap();
        assert_eq!(rep.traffic_cars_active, 4);
        assert_eq!(rep.traffic_cars_moved, 4);

        // Every spawned car must stay >= 12 m from the player and >= 10 m from other cars
        // (checked with slight 0.5 m tolerance for one 16 ms tick of travel).
        for (i, car) in city_state.traffic_cars.iter().enumerate() {
            let player_dist = dist_sq_xz(car.pos, player_pos).sqrt();
            assert!(
                player_dist >= TRAFFIC_SPAWN_MIN_PLAYER_DIST_M - 0.5,
                "car {i} spawned too close to player: dist={player_dist}"
            );
            for (j, other) in city_state.traffic_cars.iter().enumerate() {
                if i == j {
                    continue;
                }
                let car_dist = dist_sq_xz(car.pos, other.pos).sqrt();
                assert!(
                    car_dist >= TRAFFIC_SPAWN_MIN_CAR_SPACING_M - 0.5,
                    "cars {i} and {j} spawned stacked together: dist={car_dist}"
                );
            }
        }

        release_city_tick_state(&mut session, &mut city_state);
        for frame in car_frames {
            assert!(!session.arena.graph.frame_is_on(frame).unwrap());
        }
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    fn synthetic_5ds(bone_name: &[u8]) -> Vec<u8> {
        synthetic_5ds_bones(&[bone_name])
    }

    fn synthetic_5ds_bones(bone_names: &[&[u8]]) -> Vec<u8> {
        let mut key_words: Vec<u16> = vec![ANIMF_ROT as u16, 0, 1, 0];
        for bits in [1.0f32.to_bits(), 0u32, 0u32, 0u32] {
            key_words.push((bits & 0xffff) as u16);
            key_words.push((bits >> 16) as u16);
        }
        let mut payload = Vec::new();
        payload.extend_from_slice(&(bone_names.len() as u16).to_le_bytes()); // num_anims
        payload.extend_from_slice(&10u16.to_le_bytes()); // end_time (400 ms)
        let table = payload.len();
        payload.resize(table + bone_names.len() * 8, 0);
        for (i, bone_name) in bone_names.iter().enumerate() {
            let name_at = payload.len() as u32;
            payload.extend_from_slice(bone_name);
            payload.push(0);
            if !payload.len().is_multiple_of(2) {
                payload.push(0);
            }
            let keys_at = payload.len() as u32;
            for &word in &key_words {
                payload.extend_from_slice(&word.to_le_bytes());
            }
            let entry = table + i * 8;
            payload[entry..entry + 4].copy_from_slice(&name_at.to_le_bytes());
            payload[entry + 4..entry + 8].copy_from_slice(&keys_at.to_le_bytes());
        }

        let mut bytes = b"5DS\0".to_vec();
        bytes.extend_from_slice(&20u16.to_le_bytes());
        bytes.extend_from_slice(&[0u8; 8]);
        bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&payload);
        bytes
    }

    #[test]
    fn pedestrian_walk_animation_binds_staggers_pauses_on_yield_and_releases_zero_leaks() {
        let fixture = TestFixture::new("pedestrian-walk-anim");
        fixture.write("Models/ped01.4ds", &four_ds(&[dummy_frame_bytes(b"base")]));
        fixture.write("Anims/walk1.5ds", &synthetic_5ds(b"base"));
        let walk_nodes = [
            ([0.0, 0.0, 0.0], 0x0001, vec![(1, 0, 20.0)]),
            ([0.0, 0.0, 20.0], 0x0001, vec![(2, 0, 20.0)]),
            ([20.0, 0.0, 20.0], 0x0001, vec![(3, 0, 20.0)]),
            ([20.0, 0.0, 0.0], 0x0001, vec![(0, 0, 20.0)]),
        ];
        fixture.write("missions/mise01/check.bin", &build_check_bin(&walk_nodes));

        let (mut session, scene, _cam) = open_city_test_session(&fixture);
        session
            .select_host_message_pump(HostMessagePumpMode::NoWindow)
            .unwrap();

        let (player, player_frame) = spawn_dummy_actor(
            &mut session,
            scene,
            2,
            Some(b"Tommy"),
            [-100.0, 0.0, -100.0],
            [0.0, 0.0, 1.0],
        );
        session.game_inline.set_player(Some(player));

        let (gen_actor, _gen_frame) = spawn_dummy_actor(
            &mut session,
            scene,
            18,
            Some(b"ped_gen"),
            [10.0, 0.0, 10.0],
            [0.0, 0.0, 1.0],
        );

        let mut payload = Vec::new();
        payload.extend_from_slice(&1u32.to_le_bytes()); // version 1
        payload.push(1u8); // enabled
        for scalar in [100.0f32, 100.0, 50.0, 90.0, 50.0] {
            payload.extend_from_slice(&scalar.to_le_bytes());
        }
        payload.extend_from_slice(&2u32.to_le_bytes()); // total
        payload.extend_from_slice(&1u32.to_le_bytes()); // count
        let mut name_rec = [0u8; 17];
        name_rec[..9].copy_from_slice(b"ped01.i3d");
        payload.extend_from_slice(&name_rec);
        payload.extend_from_slice(&2u32.to_le_bytes()); // weight (2 elements)

        session
            .loader
            .as_mut()
            .unwrap()
            .content
            .load_traffic_generator_for_test(gen_actor, &payload);

        {
            let driver = &mut session.driver;
            let resources = &session.resources;
            let mut create_model = |arena: &mut ModelArena| {
                driver
                    .create_model_frame(arena, resources, scene)
                    .map_err(|error| format!("{error:?}"))
            };
            let caches = &mut session.caches;
            let installation = &session.installation;
            let cache_memory = &mut session.cache_memory;
            let mut open_model = |arena: &mut ModelArena, target: ModelKey, name: &[u8]| {
                caches
                    .open_static_model(arena, installation, target, name, cache_memory)
                    .map_err(|error| format!("{error:?}"))
            };
            let mut rng = session.game_inline.random_source();
            let mut rand = || rng.next_raw().ok_or_else(|| "rng gone".to_string());
            let mut owners = TrafficGameInitOwners {
                arena: &mut session.arena,
                scene,
                frame_actor_buffer: &mut session.frame_actor_buffer,
                create_model: &mut create_model,
                open_model: &mut open_model,
                rand: &mut rand,
                ratios: &session.traffic_ratios,
                statics: &mut session.traffic_generator,
                don_ocas: session.game_inline.don_ocas(),
            };
            session
                .loader
                .as_mut()
                .unwrap()
                .content
                .actors
                .world
                .traffic_generator_game_init(&mut owners, gen_actor)
                .unwrap();
        }

        // Plant unowned callback flags (`0x1200 | 0x800`) on the first pedestrian's
        // bone child to verify masking during playback and exact restoration on release.
        let first_ped_model = session
            .loader
            .as_ref()
            .unwrap()
            .content
            .actors
            .world
            .traffic_generator(gen_actor)
            .unwrap()
            .elements()
            .unwrap()[0]
            .frame()
            .unwrap();
        let bone_child = session.arena.model(first_ped_model).unwrap().frames[0];
        session
            .arena
            .graph
            .change_flags(bone_child, 0, UNOWNED_ANIM_CALLBACK_FLAGS)
            .unwrap();
        assert_eq!(
            session.arena.state(bone_child).unwrap().flags & UNOWNED_ANIM_CALLBACK_FLAGS,
            UNOWNED_ANIM_CALLBACK_FLAGS
        );

        let mut city_state = CityTickState::default();
        let r1 = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        assert_eq!(r1.pedestrians_moved, 2);
        assert_eq!(r1.pedestrians_animated, 2);
        assert!(city_state.pedestrian_walk_anim_attempted);
        assert!(city_state.pedestrian_walk_anim_set.is_some());
        assert_eq!(city_state.animated_ped_models.len(), 2);

        // Callback flags must be masked off during active walk animation playback.
        assert_eq!(
            session.arena.state(bone_child).unwrap().flags & UNOWNED_ANIM_CALLBACK_FLAGS,
            0
        );
        assert!(city_state
            .saved_ped_callback_flags
            .iter()
            .any(|&(f, bits)| f == bone_child && bits == UNOWNED_ANIM_CALLBACK_FLAGS));

        let m0 = ModelKey(city_state.pedestrians[0].frame);
        let m1 = ModelKey(city_state.pedestrians[1].frame);
        let t0_after_1 = session.arena.original_model_animation_time(m0, 0).unwrap();
        let t1_after_1 = session.arena.original_model_animation_time(m1, 0).unwrap();
        assert_ne!(
            t0_after_1, t1_after_1,
            "pedestrians should start with staggered walk phases: t0={t0_after_1} t1={t1_after_1}"
        );

        // Tick 2: both pedestrians walk and advance their animation clocks.
        let r2 = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        assert_eq!(r2.pedestrians_moved, 2);
        assert_eq!(r2.pedestrians_animated, 2);
        let t0_after_2 = session.arena.original_model_animation_time(m0, 0).unwrap();
        assert_ne!(t0_after_2, t0_after_1);

        // Place Tommy directly ahead of pedestrian 0 so pedestrian 0 yields and pauses
        // its walk animation, while pedestrian 1 remains far away and keeps animating.
        city_state.pedestrians[1].pos = [50.0, 0.0, 50.0];
        city_state.pedestrians[1].waypoints = vec![[50.0, 0.0, 50.0], [50.0, 0.0, 80.0]];
        city_state.pedestrians[1].waypoint_idx = 1;

        let p0 = &city_state.pedestrians[0];
        let wp0 = p0.waypoints[p0.waypoint_idx % p0.waypoints.len()];
        let dir0 = sanitize_direction([wp0[0] - p0.pos[0], 0.0, wp0[2] - p0.pos[2]]);
        let block_pos = [
            p0.pos[0] + dir0[0] * 1.0,
            p0.pos[1],
            p0.pos[2] + dir0[2] * 1.0,
        ];
        session
            .arena
            .set_frame_position(player_frame, block_pos)
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();

        let t0_before_yield = session.arena.original_model_animation_time(m0, 0).unwrap();
        let t1_before_yield = session.arena.original_model_animation_time(m1, 0).unwrap();
        let r_yield = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        assert_eq!(r_yield.pedestrians_moved, 1);
        assert_eq!(r_yield.pedestrians_animated, 1);
        assert_eq!(
            session.arena.original_model_animation_time(m0, 0).unwrap(),
            t0_before_yield,
            "yielding pedestrian must pause walk animation cleanly"
        );
        assert_ne!(
            session.arena.original_model_animation_time(m1, 0).unwrap(),
            t1_before_yield,
            "unblocked pedestrian must keep advancing walk animation"
        );

        // Clean release unbinds animations, restores callback flags, and releases anim set.
        release_city_tick_state(&mut session, &mut city_state);
        assert_eq!(city_state, CityTickState::default());
        assert_eq!(
            session.arena.state(bone_child).unwrap().flags & UNOWNED_ANIM_CALLBACK_FLAGS,
            UNOWNED_ANIM_CALLBACK_FLAGS
        );
        assert_eq!(
            session
                .arena
                .original_model_driver_animation_set(m0, 0)
                .unwrap(),
            None
        );
        assert_eq!(
            session
                .arena
                .original_model_driver_animation_set(m1, 0)
                .unwrap(),
            None
        );

        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn nighttime_car_headlights_activate_and_restore_with_zero_leaks() {
        let fixture = TestFixture::new("night-headlights");
        let nodes = [
            build_road_node([0.0, 0.0, 0.0], 11.0, &[(0x8000, 1)]),
            build_road_node([0.0, 0.0, 60.0], 11.0, &[(0x8000, 0)]),
        ];
        let links = [build_road_link([0.0, 0.0, 30.0], 11.0, 0, 1)];
        fixture.write("missions/mise01/road.bin", &build_road_bin(&nodes, &links));

        let (mut session, scene, _cam) = open_city_test_session(&fixture);
        let (player, _player_frame) = spawn_dummy_actor(
            &mut session,
            scene,
            2,
            Some(b"Tommy"),
            [-60.0, 0.0, -60.0],
            [0.0, 0.0, 1.0],
        );
        session.game_inline.set_player(Some(player));

        // Player's car seated via `gameplay_tick.in_car`.
        let (player_car, player_car_frame) = spawn_dummy_actor(
            &mut session,
            scene,
            4,
            Some(b"YellowCab"),
            [-60.0, 0.0, -60.0],
            [0.0, 0.0, 1.0],
        );
        session.gameplay_tick.in_car = Some(player_car);

        // Helper to attach an initially-off child dummy frame under a parent.
        let attach_child =
            |session: &mut MissionLoadSession, parent: FrameKey, name: &[u8]| -> FrameKey {
                let child = session.arena.create_dummy_frame().unwrap();
                session.arena.set_frame_name(child, Some(name)).unwrap();
                session.arena.link_frame(child, Some(parent), 0).unwrap();
                session.arena.set_frame_on(child, 0).unwrap();
                session.arena.scene_add_frame(scene, child).unwrap();
                session.arena.release(child).unwrap();
                child
            };

        let player_headlight = attach_child(&mut session, player_car_frame, b"cab.LIGHTLI0");
        let player_stop = attach_child(&mut session, player_car_frame, b"cab.STOP_R");

        let (_traffic_actor, traffic_frame, _wheels) =
            attach_pooled_traffic_car(&mut session, scene, false);
        let front_light = attach_child(&mut session, traffic_frame, b"car.LIGHTLI0");
        let front_billboard = attach_child(&mut session, front_light, b"BILLBOARD");
        let rear_light = attach_child(&mut session, traffic_frame, b"car.LIGHTRE0");
        let svetlo = attach_child(&mut session, traffic_frame, b"car.SVETLO_L");
        let headlight = attach_child(&mut session, traffic_frame, b"car.HEADLIGHT_R");
        let glow = attach_child(&mut session, traffic_frame, b"car.GLOW_FRONT");
        let brake_light = attach_child(&mut session, traffic_frame, b"car.LIGHTBR0");
        let brake_billboard = attach_child(&mut session, brake_light, b"BILLBOARD");
        let stop_light = attach_child(&mut session, traffic_frame, b"car.STOP_LIGHT");

        let should_light = [
            player_headlight,
            front_light,
            front_billboard,
            rear_light,
            svetlo,
            headlight,
            glow,
        ];
        let should_stay_off = [player_stop, brake_light, brake_billboard, stop_light];

        let mut city_state = CityTickState::default();

        // Daytime mission: headlights must stay off by default.
        session.game_inline.set_night_mission(false);
        let r_day = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        assert_eq!(r_day.traffic_cars_active, 1);
        assert_eq!(r_day.headlights_lit, 0);
        for &f in should_light.iter().chain(should_stay_off.iter()) {
            assert!(!session.arena.graph.frame_is_on(f).unwrap());
        }

        // Interactive headlights override ON during daytime lights headlights cleanly.
        city_state.headlights_override = Some(true);
        let r_override_on = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        assert_eq!(r_override_on.headlights_lit, should_light.len());
        for &f in &should_light {
            assert!(session.arena.graph.frame_is_on(f).unwrap());
        }
        for &f in &should_stay_off {
            assert!(!session.arena.graph.frame_is_on(f).unwrap());
        }

        // Interactive headlights override OFF restores original OFF state cleanly.
        city_state.headlights_override = Some(false);
        let r_override_off = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        assert_eq!(r_override_off.headlights_lit, 0);
        for &f in should_light.iter().chain(should_stay_off.iter()) {
            assert!(!session.arena.graph.frame_is_on(f).unwrap());
        }
        city_state.headlights_override = None;

        // Nighttime mission (`MISE01`): headlights/taillights/glows light up, brakes stay off.
        session.game_inline.set_night_mission(true);
        let r_night = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        assert_eq!(r_night.headlights_lit, should_light.len());
        for &f in &should_light {
            assert!(
                session.arena.graph.frame_is_on(f).unwrap(),
                "expected headlight frame {f:?} to be lit at night"
            );
        }
        for &f in &should_stay_off {
            assert!(
                !session.arena.graph.frame_is_on(f).unwrap(),
                "excluded brake/stop frame {f:?} must remain off while cruising"
            );
        }

        // Clean release restores original off state & parent links with zero leaks.
        release_city_tick_state(&mut session, &mut city_state);
        assert_eq!(city_state, CityTickState::default());
        for &f in should_light.iter().chain(should_stay_off.iter()) {
            assert!(
                !session.arena.graph.frame_is_on(f).unwrap(),
                "headlight frame {f:?} must be restored to off on release"
            );
        }
        assert_eq!(
            session.arena.links(front_billboard).unwrap().parent,
            Some(front_light)
        );
        assert_eq!(
            session.arena.links(player_headlight).unwrap().parent,
            Some(player_car_frame)
        );

        session.gameplay_tick.in_car = None;
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    fn spawn_model_actor(
        session: &mut MissionLoadSession,
        scene: SceneKey,
        actor_kind: u32,
        name: &[u8],
        model_name: &[u8],
        pos: [f32; 3],
    ) -> (ActorReferenceId, ModelKey) {
        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
        let actor = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(actor_kind);
        let model = session
            .driver
            .create_model_frame(&mut session.arena, &session.resources, scene)
            .unwrap();
        session
            .caches
            .open_static_model(
                &mut session.arena,
                &session.installation,
                model,
                model_name,
                &mut session.cache_memory,
            )
            .unwrap();
        let root = model.root();
        session.arena.set_frame_name(root, Some(name)).unwrap();
        session.arena.link_frame(root, Some(primary), 0).unwrap();
        session.arena.set_frame_position(root, pos).unwrap();
        session
            .arena
            .set_frame_direction(root, [0.0, 0.0, 1.0], 0.0)
            .unwrap();
        session.arena.set_frame_on(root, 1).unwrap();
        session.arena.update_frame(root).unwrap();
        session.arena.scene_add_frame(scene, root).unwrap();
        session.arena.release(root).unwrap();
        let frame_ref = session.arena.lookup_reference(root);
        let base = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .base_state_mut_for_test(actor);
        base.frame = Some(frame_ref);
        base.set_pos(pos);
        base.set_dir([0.0, 0.0, 1.0]);
        (actor, model)
    }

    #[test]
    fn mission_humans_play_breath_idle_board_mise01_taxi_and_release_zero_leaks() {
        let fixture = TestFixture::new("mission-humans-idle");
        fixture.write("Models/paulie.4ds", &four_ds(&[dummy_frame_bytes(b"base")]));
        fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/AutoSpolStativ.5ds", &synthetic_5ds(b"base"));

        let (mut session, scene, _cam) = open_city_test_session(&fixture);
        session
            .select_host_message_pump(HostMessagePumpMode::NoWindow)
            .unwrap();
        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();

        let (tommy, tommy_model) = spawn_model_actor(
            &mut session,
            scene,
            2,
            b"Tommy",
            b"paulie.i3d",
            [12.0, 0.0, 10.0],
        );
        session.game_inline.set_player(Some(tommy));

        let (_paulie, paulie_model) = spawn_model_actor(
            &mut session,
            scene,
            27,
            b"Paulie",
            b"paulie.i3d",
            [14.0, 0.0, 12.0],
        );
        let (_sam, sam_model) = spawn_model_actor(
            &mut session,
            scene,
            27,
            b"Sam",
            b"paulie.i3d",
            [8.0, 0.0, 15.0],
        );
        let (_far_npc, far_npc_model) = spawn_model_actor(
            &mut session,
            scene,
            27,
            b"FarGuard",
            b"paulie.i3d",
            [60.0, 0.0, 60.0],
        );
        let (taxi_actor, taxi_frame) = spawn_dummy_actor(
            &mut session,
            scene,
            4,
            Some(b"YellowCab"),
            [10.0, 0.0, 10.0],
            [0.0, 0.0, 1.0],
        );

        // Plant unowned callback flags on Paulie's bone child to verify masking & restoration.
        let paulie_bone = session.arena.model(paulie_model).unwrap().frames[0];
        session
            .arena
            .graph
            .change_flags(paulie_bone, 0, UNOWNED_ANIM_CALLBACK_FLAGS)
            .unwrap();

        // Activate MISE01 in BoardTaxi phase at taxi_xz = [10.0, 10.0].
        session.enable_mise01_mission("mise01", [10.0, 0.0, 10.0], 0.0);
        assert_eq!(session.gameplay_tick.mise01.phase, Mise01Phase::BoardTaxi);

        let mut city_state = CityTickState::default();
        let r1 = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        assert_eq!(r1.mission_humans_animated, 4);
        assert!(city_state.human_idle_anim_attempted);
        assert!(city_state.human_idle_anim_set.is_some());
        assert_eq!(city_state.mission_humans.len(), 4);

        // Callback flags masked off during playback.
        assert_eq!(
            session.arena.state(paulie_bone).unwrap().flags & UNOWNED_ANIM_CALLBACK_FLAGS,
            0
        );

        // Paulie and Sam remain visible while waiting to board.
        assert!(session
            .arena
            .graph
            .frame_is_on(paulie_model.root())
            .unwrap());
        assert!(session.arena.graph.frame_is_on(sam_model.root()).unwrap());
        assert!(session
            .arena
            .graph
            .frame_is_on(far_npc_model.root())
            .unwrap());

        let t_paulie_1 = session
            .arena
            .original_model_animation_time(paulie_model, 0)
            .unwrap();
        let t_sam_1 = session
            .arena
            .original_model_animation_time(sam_model, 0)
            .unwrap();
        assert_ne!(
            t_paulie_1, t_sam_1,
            "mission humans should have staggered idle phases"
        );

        // Tommy boards his taxi -> MISE01 transitions to EscapeMorello.
        session.gameplay_tick.in_car = Some(taxi_actor);
        session.gameplay_tick.mise01.phase = Mise01Phase::EscapeMorello;

        let r2 = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        // Paulie & Sam (within 20 m of taxi) stay visible, linked inside the cab in
        // passenger seats playing `AutoSpolStativ`; Tommy is in_car; FarGuard idles.
        assert_eq!(r2.mission_humans_animated, 3);
        let pass_set = city_state
            .human_passenger_anim_set
            .expect("AutoSpolStativ passenger anim set should be loaded");
        assert!(session
            .arena
            .graph
            .frame_is_on(paulie_model.root())
            .unwrap());
        assert!(session.arena.graph.frame_is_on(sam_model.root()).unwrap());
        assert!(session
            .arena
            .graph
            .frame_is_on(far_npc_model.root())
            .unwrap());
        assert_eq!(
            session.arena.links(paulie_model.root()).unwrap().parent,
            Some(taxi_frame)
        );
        assert_eq!(
            session.arena.links(sam_model.root()).unwrap().parent,
            Some(taxi_frame)
        );
        let paulie_local = session
            .arena
            .frame_local_position(paulie_model.root())
            .unwrap();
        let sam_local = session
            .arena
            .frame_local_position(sam_model.root())
            .unwrap();
        assert!(
            dist_sq_3d(paulie_local, [-0.42, 0.25, -0.50]) < 1e-4,
            "Paulie should sit in left passenger seat: {paulie_local:?}"
        );
        assert!(
            dist_sq_3d(sam_local, [0.42, 0.25, -0.50]) < 1e-4,
            "Sam should sit in right passenger seat: {sam_local:?}"
        );
        assert_eq!(
            session
                .arena
                .original_model_driver_animation_set(paulie_model, 0)
                .unwrap(),
            Some(pass_set)
        );
        assert_eq!(
            session
                .arena
                .original_model_driver_animation_set(sam_model, 0)
                .unwrap(),
            Some(pass_set)
        );

        // Clean release restores original parents, visibility, callback flags, and unbinds all animations.
        release_city_tick_state(&mut session, &mut city_state);
        assert_eq!(city_state, CityTickState::default());
        assert!(session
            .arena
            .graph
            .frame_is_on(paulie_model.root())
            .unwrap());
        assert!(session.arena.graph.frame_is_on(sam_model.root()).unwrap());
        assert_eq!(
            session.arena.links(paulie_model.root()).unwrap().parent,
            Some(primary)
        );
        assert_eq!(
            session.arena.links(sam_model.root()).unwrap().parent,
            Some(primary)
        );
        assert_eq!(
            session.arena.state(paulie_bone).unwrap().flags & UNOWNED_ANIM_CALLBACK_FLAGS,
            UNOWNED_ANIM_CALLBACK_FLAGS
        );
        for m in [tommy_model, paulie_model, sam_model, far_npc_model] {
            assert_eq!(
                session
                    .arena
                    .original_model_driver_animation_set(m, 0)
                    .unwrap(),
                None
            );
        }

        session.gameplay_tick.in_car = None;
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn pedestrian_switches_to_breath_idle_on_yield_resumes_walk_with_stride_sync_and_zero_leaks() {
        let fixture = TestFixture::new("pedestrian-idle-switch");
        fixture.write("Models/ped01.4ds", &four_ds(&[dummy_frame_bytes(b"base")]));
        fixture.write("Anims/walk1.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
        let walk_nodes = [
            ([0.0, 0.0, 0.0], 0x0001, vec![(1, 0, 20.0)]),
            ([0.0, 0.0, 20.0], 0x0001, vec![(2, 0, 20.0)]),
            ([20.0, 0.0, 20.0], 0x0001, vec![(3, 0, 20.0)]),
            ([20.0, 0.0, 0.0], 0x0001, vec![(0, 0, 20.0)]),
        ];
        fixture.write("missions/mise01/check.bin", &build_check_bin(&walk_nodes));

        let (mut session, scene, _cam) = open_city_test_session(&fixture);
        session
            .select_host_message_pump(HostMessagePumpMode::NoWindow)
            .unwrap();

        let (player, player_frame) = spawn_dummy_actor(
            &mut session,
            scene,
            2,
            Some(b"Tommy"),
            [-100.0, 0.0, -100.0],
            [0.0, 0.0, 1.0],
        );
        session.game_inline.set_player(Some(player));

        let (gen_actor, _gen_frame) = spawn_dummy_actor(
            &mut session,
            scene,
            18,
            Some(b"ped_gen"),
            [10.0, 0.0, 10.0],
            [0.0, 0.0, 1.0],
        );

        let mut payload = Vec::new();
        payload.extend_from_slice(&1u32.to_le_bytes());
        payload.push(1u8);
        for scalar in [100.0f32, 100.0, 50.0, 90.0, 50.0] {
            payload.extend_from_slice(&scalar.to_le_bytes());
        }
        payload.extend_from_slice(&1u32.to_le_bytes());
        payload.extend_from_slice(&1u32.to_le_bytes());
        let mut name_rec = [0u8; 17];
        name_rec[..9].copy_from_slice(b"ped01.i3d");
        payload.extend_from_slice(&name_rec);
        payload.extend_from_slice(&1u32.to_le_bytes());

        session
            .loader
            .as_mut()
            .unwrap()
            .content
            .load_traffic_generator_for_test(gen_actor, &payload);

        {
            let driver = &mut session.driver;
            let resources = &session.resources;
            let mut create_model = |arena: &mut ModelArena| {
                driver
                    .create_model_frame(arena, resources, scene)
                    .map_err(|error| format!("{error:?}"))
            };
            let caches = &mut session.caches;
            let installation = &session.installation;
            let cache_memory = &mut session.cache_memory;
            let mut open_model = |arena: &mut ModelArena, target: ModelKey, name: &[u8]| {
                caches
                    .open_static_model(arena, installation, target, name, cache_memory)
                    .map_err(|error| format!("{error:?}"))
            };
            let mut rng = session.game_inline.random_source();
            let mut rand = || rng.next_raw().ok_or_else(|| "rng gone".to_string());
            let mut owners = TrafficGameInitOwners {
                arena: &mut session.arena,
                scene,
                frame_actor_buffer: &mut session.frame_actor_buffer,
                create_model: &mut create_model,
                open_model: &mut open_model,
                rand: &mut rand,
                ratios: &session.traffic_ratios,
                statics: &mut session.traffic_generator,
                don_ocas: session.game_inline.don_ocas(),
            };
            session
                .loader
                .as_mut()
                .unwrap()
                .content
                .actors
                .world
                .traffic_generator_game_init(&mut owners, gen_actor)
                .unwrap();
        }

        let mut city_state = CityTickState::default();
        let r1 = tick_city_actors(&mut session, &mut city_state, 33).unwrap();
        assert_eq!(r1.pedestrians_moved, 1);
        assert_eq!(r1.pedestrians_animated, 1);
        let walk_set = city_state.pedestrian_walk_anim_set.unwrap();
        let idle_set = city_state.human_idle_anim_set.unwrap();
        assert_ne!(walk_set, idle_set);
        assert!(city_state.pedestrians[0].is_walking_anim);
        let m0 = ModelKey(city_state.pedestrians[0].frame);
        assert_eq!(
            session
                .arena
                .original_model_driver_animation_set(m0, 0)
                .unwrap(),
            Some(walk_set)
        );

        // Verify stride-synced delta calculation formula.
        assert_eq!(compute_pedestrian_stride_delta_ms(30, 1.55), 30);
        assert_eq!(compute_pedestrian_stride_delta_ms(50, 1.75), 45);
        assert_eq!(compute_pedestrian_stride_delta_ms(4, 1.25), 6);

        // Block pedestrian with Tommy -> switches from walk1 to breath01a idle.
        let p0 = &city_state.pedestrians[0];
        let wp0 = p0.waypoints[p0.waypoint_idx % p0.waypoints.len()];
        let dir0 = sanitize_direction([wp0[0] - p0.pos[0], 0.0, wp0[2] - p0.pos[2]]);
        let block_pos = [
            p0.pos[0] + dir0[0] * 1.0,
            p0.pos[1],
            p0.pos[2] + dir0[2] * 1.0,
        ];
        session
            .arena
            .set_frame_position(player_frame, block_pos)
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();

        let r_yield = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        assert_eq!(r_yield.pedestrians_moved, 0);
        assert_eq!(r_yield.pedestrians_animated, 1);
        assert!(!city_state.pedestrians[0].is_walking_anim);
        assert_eq!(
            session
                .arena
                .original_model_driver_animation_set(m0, 0)
                .unwrap(),
            Some(idle_set)
        );

        // Move Tommy away -> switches back to walk1 and resumes walking.
        session
            .arena
            .set_frame_position(player_frame, [-100.0, 0.0, -100.0])
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();

        let r_resume = tick_city_actors(&mut session, &mut city_state, 33).unwrap();
        assert_eq!(r_resume.pedestrians_moved, 1);
        assert_eq!(r_resume.pedestrians_animated, 1);
        assert!(city_state.pedestrians[0].is_walking_anim);
        assert_eq!(
            session
                .arena
                .original_model_driver_animation_set(m0, 0)
                .unwrap(),
            Some(walk_set)
        );

        release_city_tick_state(&mut session, &mut city_state);
        assert_eq!(city_state, CityTickState::default());
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn npc_combat_hit_and_death_reactions_play_once_resume_or_collapse_with_zero_leaks() {
        let fixture = TestFixture::new("npc-combat-reactions");
        fixture.write("Models/ped01.4ds", &four_ds(&[dummy_frame_bytes(b"base")]));
        fixture.write("Anims/walk1.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/zasah Sm bricho.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/smrt stoj bricho A.5ds", &synthetic_5ds(b"base"));
        let walk_nodes = [
            ([0.0, 0.0, 0.0], 0x0001, vec![(1, 0, 25.0)]),
            ([0.0, 0.0, 25.0], 0x0001, vec![(0, 0, 25.0)]),
        ];
        fixture.write("missions/mise01/check.bin", &build_check_bin(&walk_nodes));

        let (mut session, scene, _cam) = open_city_test_session(&fixture);
        session
            .select_host_message_pump(HostMessagePumpMode::NoWindow)
            .unwrap();

        let (gen_actor, _) = spawn_dummy_actor(
            &mut session,
            scene,
            18,
            Some(b"ped_gen"),
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        );
        let mut payload = Vec::new();
        payload.extend_from_slice(&1u32.to_le_bytes());
        payload.push(1u8);
        for scalar in [100.0f32, 100.0, 50.0, 90.0, 50.0] {
            payload.extend_from_slice(&scalar.to_le_bytes());
        }
        payload.extend_from_slice(&1u32.to_le_bytes());
        payload.extend_from_slice(&1u32.to_le_bytes());
        let mut name_rec = [0u8; 17];
        name_rec[..9].copy_from_slice(b"ped01.i3d");
        payload.extend_from_slice(&name_rec);
        payload.extend_from_slice(&1u32.to_le_bytes());
        session
            .loader
            .as_mut()
            .unwrap()
            .content
            .load_traffic_generator_for_test(gen_actor, &payload);
        {
            let driver = &mut session.driver;
            let resources = &session.resources;
            let mut create_model = |arena: &mut ModelArena| {
                driver
                    .create_model_frame(arena, resources, scene)
                    .map_err(|error| format!("{error:?}"))
            };
            let caches = &mut session.caches;
            let installation = &session.installation;
            let cache_memory = &mut session.cache_memory;
            let mut open_model = |arena: &mut ModelArena, target: ModelKey, name: &[u8]| {
                caches
                    .open_static_model(arena, installation, target, name, cache_memory)
                    .map_err(|error| format!("{error:?}"))
            };
            let mut rng = session.game_inline.random_source();
            let mut rand = || rng.next_raw().ok_or_else(|| "rng gone".to_string());
            let mut owners = TrafficGameInitOwners {
                arena: &mut session.arena,
                scene,
                frame_actor_buffer: &mut session.frame_actor_buffer,
                create_model: &mut create_model,
                open_model: &mut open_model,
                rand: &mut rand,
                ratios: &session.traffic_ratios,
                statics: &mut session.traffic_generator,
                don_ocas: session.game_inline.don_ocas(),
            };
            session
                .loader
                .as_mut()
                .unwrap()
                .content
                .actors
                .world
                .traffic_generator_game_init(&mut owners, gen_actor)
                .unwrap();
        }

        let (_guard_actor, guard_model) = spawn_model_actor(
            &mut session,
            scene,
            27,
            b"Guard",
            b"ped01.i3d",
            [15.0, 0.0, 15.0],
        );

        let mut city_state = CityTickState::default();
        tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        let ped_frame = city_state.pedestrians[0].frame;
        let ped_model = ModelKey(ped_frame);
        let walk_set = city_state.pedestrian_walk_anim_set.unwrap();
        let idle_set = city_state.human_idle_anim_set.unwrap();

        // Non-lethal hit on pedestrian & mission guard -> binds hit anim for 450 ms.
        trigger_pedestrian_combat_reaction(&mut session, &mut city_state, ped_frame.0, false);
        trigger_pedestrian_combat_reaction(
            &mut session,
            &mut city_state,
            guard_model.root().0,
            false,
        );
        let hit_set = city_state
            .human_hit_anim_set
            .expect("human_hit_anim_set should load");
        assert_eq!(city_state.pedestrians[0].hit_anim_ms, 450);
        assert_eq!(city_state.mission_humans[0].hit_anim_ms, 450);
        assert_eq!(
            session
                .arena
                .original_model_driver_animation_set(ped_model, 0)
                .unwrap(),
            Some(hit_set)
        );
        assert_eq!(
            session
                .arena
                .original_model_driver_animation_set(guard_model, 0)
                .unwrap(),
            Some(hit_set)
        );

        // During the 450 ms stagger, pedestrian stays put and plays hit anim.
        let pos_during_hit = city_state.pedestrians[0].pos;
        let r_hit = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        assert_eq!(r_hit.pedestrians_moved, 0);
        assert_eq!(r_hit.pedestrians_animated, 1);
        assert_eq!(r_hit.mission_humans_animated, 1);
        assert_eq!(city_state.pedestrians[0].pos, pos_during_hit);

        // After 450 ms expires, pedestrian resumes walking and guard resumes idle.
        for _ in 0..8 {
            tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        }
        assert_eq!(city_state.pedestrians[0].hit_anim_ms, 0);
        assert!(city_state.pedestrians[0].is_walking_anim);
        assert_eq!(
            session
                .arena
                .original_model_driver_animation_set(ped_model, 0)
                .unwrap(),
            Some(walk_set)
        );
        assert_eq!(
            session
                .arena
                .original_model_driver_animation_set(guard_model, 0)
                .unwrap(),
            Some(idle_set)
        );

        // Defeat both pedestrian and mission guard -> stop walking, bind death collapse.
        trigger_pedestrian_combat_reaction(&mut session, &mut city_state, ped_frame.0, true);
        trigger_pedestrian_combat_reaction(
            &mut session,
            &mut city_state,
            guard_model.root().0,
            true,
        );
        let death_set = city_state
            .human_death_anim_set
            .expect("human_death_anim_set should load");
        assert!(city_state.pedestrians[0].defeated);
        assert!(city_state.mission_humans[0].defeated);
        assert_eq!(
            session
                .arena
                .original_model_driver_animation_set(ped_model, 0)
                .unwrap(),
            Some(death_set)
        );
        assert_eq!(
            session
                .arena
                .original_model_driver_animation_set(guard_model, 0)
                .unwrap(),
            Some(death_set)
        );

        let pos_at_death = city_state.pedestrians[0].pos;
        let r_dead = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        assert_eq!(r_dead.pedestrians_moved, 0);
        assert_eq!(r_dead.pedestrians_animated, 1);
        assert_eq!(r_dead.mission_humans_animated, 1);
        assert_eq!(city_state.pedestrians[0].pos, pos_at_death);

        // Clean release unbinds & releases all anim sets with zero leaks.
        release_city_tick_state(&mut session, &mut city_state);
        assert_eq!(city_state, CityTickState::default());
        assert_eq!(
            session
                .arena
                .original_model_driver_animation_set(ped_model, 0)
                .unwrap(),
            None
        );
        assert_eq!(
            session
                .arena
                .original_model_driver_animation_set(guard_model, 0)
                .unwrap(),
            None
        );

        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn cutscene_human_animations_discover_actors_and_arena_skeletons_with_zero_leaks() {
        let fixture = TestFixture::new("cutscene-humans");
        fixture.write(
            "Models/detective.4ds",
            &four_ds(&[dummy_frame_bytes(b"base"), dummy_frame_bytes(b"head")]),
        );
        fixture.write(
            "Models/scene_npc.4ds",
            &four_ds(&[dummy_frame_bytes(b"pelvis"), dummy_frame_bytes(b"neck")]),
        );
        fixture.write(
            "Models/crate_prop.4ds",
            &four_ds(&[dummy_frame_bytes(b"box_mesh")]),
        );
        fixture.write(
            "Anims/breath01a.5ds",
            &synthetic_5ds_bones(&[b"base", b"pelvis", b"neck", b"head"]),
        );
        fixture.write(
            "Anims/breath01b.5ds",
            &synthetic_5ds_bones(&[b"base", b"pelvis", b"neck", b"head"]),
        );

        let (mut session, scene, _cam) = open_city_test_session(&fixture);
        session
            .select_host_message_pump(HostMessagePumpMode::NoWindow)
            .unwrap();
        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();

        // 1. Actor-backed cutscene character (`ActorVtable::Entity`).
        let (_detective_actor, detective_model) = spawn_model_actor(
            &mut session,
            scene,
            27,
            b"Norman",
            b"detective.i3d",
            [2.0, 0.0, 2.0],
        );

        // 2. Non-actor raw `FrameKind::Model` in `session.arena` with human bones (`pelvis`, `neck`).
        let raw_human_model = session
            .driver
            .create_model_frame(&mut session.arena, &session.resources, scene)
            .unwrap();
        session
            .caches
            .open_static_model(
                &mut session.arena,
                &session.installation,
                raw_human_model,
                b"scene_npc.i3d",
                &mut session.cache_memory,
            )
            .unwrap();
        session
            .arena
            .link_frame(raw_human_model.root(), Some(primary), 0)
            .unwrap();
        session
            .arena
            .set_frame_on(raw_human_model.root(), 1)
            .unwrap();
        session
            .arena
            .scene_add_frame(scene, raw_human_model.root())
            .unwrap();
        session.arena.release(raw_human_model.root()).unwrap();

        // 3. Non-human static prop model (no human skeleton bones) must NOT be animated.
        let prop_model = session
            .driver
            .create_model_frame(&mut session.arena, &session.resources, scene)
            .unwrap();
        session
            .caches
            .open_static_model(
                &mut session.arena,
                &session.installation,
                prop_model,
                b"crate_prop.i3d",
                &mut session.cache_memory,
            )
            .unwrap();
        session
            .arena
            .link_frame(prop_model.root(), Some(primary), 0)
            .unwrap();
        session.arena.set_frame_on(prop_model.root(), 1).unwrap();
        session
            .arena
            .scene_add_frame(scene, prop_model.root())
            .unwrap();
        session.arena.release(prop_model.root()).unwrap();

        // Plant unowned callback flags on the non-actor cutscene skeleton bone.
        let raw_bone = session.arena.model(raw_human_model).unwrap().frames[0];
        session
            .arena
            .graph
            .change_flags(raw_bone, 0, UNOWNED_ANIM_CALLBACK_FLAGS)
            .unwrap();

        let mut city_state = CityTickState::default();
        let animated = tick_cutscene_human_animations(&mut session, &mut city_state, 33).unwrap();
        assert_eq!(animated, 2);
        assert!(city_state.human_idle_anim_set.is_some());
        assert!(city_state.human_idle_alt_anim_set.is_some());
        assert_eq!(city_state.cutscene_human_models.len(), 2);

        // Callback flags masked off during playback.
        assert_eq!(
            session.arena.state(raw_bone).unwrap().flags & UNOWNED_ANIM_CALLBACK_FLAGS,
            0
        );

        // Both human models are bound; prop model remains untouched.
        assert!(session
            .arena
            .original_model_driver_animation_set(detective_model, 0)
            .unwrap()
            .is_some());
        assert!(session
            .arena
            .original_model_driver_animation_set(raw_human_model, 0)
            .unwrap()
            .is_some());
        assert_eq!(
            session
                .arena
                .original_model_driver_animation_set(prop_model, 0)
                .unwrap(),
            None
        );

        // Clean release restores callback flags, unbinds animations, and releases both idle sets.
        release_city_tick_state(&mut session, &mut city_state);
        assert_eq!(city_state, CityTickState::default());
        assert_eq!(
            session.arena.state(raw_bone).unwrap().flags & UNOWNED_ANIM_CALLBACK_FLAGS,
            UNOWNED_ANIM_CALLBACK_FLAGS
        );
        assert_eq!(
            session
                .arena
                .original_model_driver_animation_set(detective_model, 0)
                .unwrap(),
            None
        );
        assert_eq!(
            session
                .arena
                .original_model_driver_animation_set(raw_human_model, 0)
                .unwrap(),
            None
        );

        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn mission_humans_fallback_to_walk1_when_breath01a_missing_and_release_zero_leaks() {
        let fixture = TestFixture::new("mission-humans-fallback");
        fixture.write("Models/paulie.4ds", &four_ds(&[dummy_frame_bytes(b"base")]));
        fixture.write("Anims/walk1.5ds", &synthetic_5ds(b"base"));

        let (mut session, scene, _cam) = open_city_test_session(&fixture);
        session
            .select_host_message_pump(HostMessagePumpMode::NoWindow)
            .unwrap();

        let (_npc, npc_model) = spawn_model_actor(
            &mut session,
            scene,
            27,
            b"Paulie",
            b"paulie.i3d",
            [0.0, 0.0, 0.0],
        );

        let mut city_state = CityTickState::default();
        let rep = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        assert_eq!(rep.mission_humans_animated, 1);
        assert!(city_state.human_idle_anim_set.is_some());

        release_city_tick_state(&mut session, &mut city_state);
        assert_eq!(city_state, CityTickState::default());
        assert_eq!(
            session
                .arena
                .original_model_driver_animation_set(npc_model, 0)
                .unwrap(),
            None
        );

        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn mise01_pursuer_chase_car_tracks_pursuer_xz_resumes_traffic_and_cleans_up_zero_leaks() {
        let fixture = TestFixture::new("mise01-pursuer-chase-car");
        let nodes = [
            build_road_node([0.0, 0.0, 0.0], 12.0, &[(0x8000, 1)]),
            build_road_node([0.0, 0.0, 100.0], 12.0, &[(0x8000, 0)]),
        ];
        let links = [build_road_link([0.0, 0.0, 50.0], 12.0, 0, 1)];
        fixture.write("missions/mise01/road.bin", &build_road_bin(&nodes, &links));

        let (mut session, scene, _cam) = open_city_test_session(&fixture);
        let (player_actor, _player_frame) = spawn_dummy_actor(
            &mut session,
            scene,
            2,
            Some(b"Tommy"),
            [25.0, 3.25, 40.0],
            [0.0, 0.0, 1.0],
        );
        session.game_inline.set_player(Some(player_actor));

        let (_car0, chase_frame, _) = attach_pooled_traffic_car(&mut session, scene, true);
        let (_car1, other_frame, _) = attach_pooled_traffic_car(&mut session, scene, false);

        // Start with normal traffic driving so both cars enter the road pool.
        let mut city_state = CityTickState::default();
        tick_city_actors(&mut session, &mut city_state, 16).unwrap();
        assert_eq!(city_state.traffic_cars.len(), 2);
        assert_eq!(city_state.traffic_cars[0].frame, chase_frame);

        // Hide chase_frame temporarily to verify pursuer tick re-enables it cleanly.
        session.arena.set_frame_on(chase_frame, 0).unwrap();
        assert!(!session.arena.graph.frame_is_on(chase_frame).unwrap());

        // Activate MISE01 EscapeMorello with live pursuer coordinates & yaw.
        session.enable_mise01_mission("mise01", [25.0, 3.25, 40.0], 0.0);
        session.gameplay_tick.mise01.phase = Mise01Phase::EscapeMorello;
        session.gameplay_tick.mise01.pursuer_active = true;
        session.gameplay_tick.mise01.pursuer_xz = [18.5, 14.0];
        session.gameplay_tick.mise01.pursuer_yaw = PI * 0.25;
        session.gameplay_tick.mise01.pursuer_speed_kmh = 36.0;

        let rep = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        assert_eq!(rep.traffic_cars_active, 2);
        assert!(session.arena.graph.frame_is_on(chase_frame).unwrap());

        let chase_pos = session.arena.frame_world_position(chase_frame).unwrap();
        assert!(
            (chase_pos[0] - 18.5).abs() < 1e-3
                && (chase_pos[1] - 3.25).abs() < 1e-3
                && (chase_pos[2] - 14.0).abs() < 1e-3,
            "chase car frame must sit at [pursuer_xz[0], player_y, pursuer_xz[1]]: got {chase_pos:?}"
        );
        let expected_dir = direction_from_yaw(PI * 0.25);
        assert!(
            (city_state.traffic_cars[0].dir[0] - expected_dir[0]).abs() < 1e-3
                && (city_state.traffic_cars[0].dir[2] - expected_dir[2]).abs() < 1e-3,
            "chase car dir must match pursuer_yaw: got {:?}, expected {expected_dir:?}",
            city_state.traffic_cars[0].dir
        );

        // Move pursuer further along chase and verify frame follows.
        session.gameplay_tick.mise01.pursuer_xz = [22.0, 20.0];
        tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        let chase_pos_2 = session.arena.frame_world_position(chase_frame).unwrap();
        assert!(
            (chase_pos_2[0] - 22.0).abs() < 1e-3 && (chase_pos_2[2] - 20.0).abs() < 1e-3,
            "chase car frame must track updated pursuer_xz: got {chase_pos_2:?}"
        );

        // Once pursuer_active becomes false, traffic_cars[0] seamlessly resumes road-graph driving.
        session.gameplay_tick.mise01.pursuer_active = false;
        let seg_before = city_state.traffic_cars[0].seg_progress;
        for _ in 0..5 {
            tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        }
        assert!(
            city_state.traffic_cars[0].seg_progress > seg_before,
            "chase car must resume normal road-graph driving after pursuer_active becomes false"
        );

        // Clean release restores original off state & parent links with zero leaks.
        release_city_tick_state(&mut session, &mut city_state);
        assert_eq!(city_state, CityTickState::default());
        assert!(!session.arena.graph.frame_is_on(chase_frame).unwrap());
        assert!(!session.arena.graph.frame_is_on(other_frame).unwrap());

        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn permissive_ambient_actors_seagull_airplane_bottle_dyn_object_zero_leaks() {
        let fixture = TestFixture::new("permissive-ambient");
        let (mut session, scene, _cam) = open_city_test_session(&fixture);

        let spawn_permissive_base = |session: &mut MissionLoadSession,
                                     actor_type: u32,
                                     name: &[u8],
                                     pos: [f32; 3]|
         -> (ActorReferenceId, FrameKey) {
            let (actor, frame) =
                spawn_dummy_actor(session, scene, 1, Some(name), pos, [0.0, 0.0, 1.0]);
            session
                .loader
                .as_mut()
                .unwrap()
                .content
                .actors
                .world
                .base_state_mut_for_test(actor)
                .word_10 = actor_type;
            (actor, frame)
        };

        let (_gull_actor, gull_frame) = spawn_permissive_base(
            &mut session,
            ACTOR_TYPE_SEAGULL,
            b"racek01",
            [30.0, 18.0, 40.0],
        );
        let (_plane_actor, plane_frame) = spawn_permissive_base(
            &mut session,
            ACTOR_TYPE_AIRPLANE,
            b"letadlo01",
            [100.0, 80.0, 100.0],
        );
        let prop_frame = session.arena.create_dummy_frame().unwrap();
        session
            .arena
            .set_frame_name(prop_frame, Some(b"letadlo01.vrtule"))
            .unwrap();
        session
            .arena
            .link_frame(prop_frame, Some(plane_frame), 0)
            .unwrap();
        session.arena.scene_add_frame(scene, prop_frame).unwrap();
        session.arena.release(prop_frame).unwrap();

        let (_bottle_actor, bottle_frame) =
            spawn_permissive_base(&mut session, ACTOR_TYPE_BOTTLE, b"lahev01", [5.0, 0.0, 5.0]);
        let (_crate_actor, crate_frame) = spawn_permissive_base(
            &mut session,
            ACTOR_TYPE_DYN_OBJECT,
            b"bedna01",
            [6.0, 0.0, 5.0],
        );

        let orig_gull_pos = session.arena.frame_world_position(gull_frame).unwrap();
        let orig_plane_pos = session.arena.frame_world_position(plane_frame).unwrap();
        let orig_prop_rot = session.arena.graph.frame_rotation(prop_frame).unwrap();
        let orig_crate_pos = session.arena.frame_world_position(crate_frame).unwrap();

        let mut city_state = CityTickState::default();
        let rep1 = tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        assert_eq!(city_state.ambient_seagulls.len(), 1);
        assert_eq!(city_state.ambient_airplanes.len(), 1);
        assert_eq!(city_state.ambient_airplanes[0].prop_frame, Some(prop_frame));
        assert_eq!(city_state.ambient_bottles.len(), 1);
        assert_eq!(city_state.ambient_dyn_objects.len(), 1);
        assert!(rep1.ambient_actors_updated >= 2);

        // Seagull & airplane fly along circular paths, propeller spins.
        for _ in 0..5 {
            tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        }
        let gull_moved_pos = session.arena.frame_world_position(gull_frame).unwrap();
        let plane_moved_pos = session.arena.frame_world_position(plane_frame).unwrap();
        let prop_moved_rot = session.arena.graph.frame_rotation(prop_frame).unwrap();
        assert!(dist_sq_3d(orig_gull_pos, gull_moved_pos) > 0.5);
        assert!(dist_sq_3d(orig_plane_pos, plane_moved_pos) > 1.0);
        assert_ne!(prop_moved_rot, orig_prop_rot);

        // Apply impact near bottle & crate: bottle shatters (set_frame_on 0), crate launches!
        let (shattered, launched) =
            apply_ambient_impact(&mut session, &mut city_state, [5.2, 0.0, 5.0], 2.5, 6.0);
        assert_eq!(shattered, 1);
        assert_eq!(launched, 1);
        assert!(!session.arena.graph.frame_is_on(bottle_frame).unwrap());
        assert!(city_state.ambient_dyn_objects[0].active_physics);

        // Tick physics: crate launches up & away, then bounces and settles back onto ground.
        tick_city_actors(&mut session, &mut city_state, 50).unwrap();
        let crate_air_pos = session.arena.frame_world_position(crate_frame).unwrap();
        assert!(
            crate_air_pos[1] > 0.05,
            "crate should pop upward: {crate_air_pos:?}"
        );
        assert!(dist_sq_xz(orig_crate_pos, crate_air_pos) > 0.01);

        // Teardown restores all transforms, propeller rotation, and bottle visibility with zero leaks.
        release_city_tick_state(&mut session, &mut city_state);
        assert_eq!(city_state, CityTickState::default());
        assert!(session.arena.graph.frame_is_on(bottle_frame).unwrap());
        let restored_gull = session.arena.frame_world_position(gull_frame).unwrap();
        let restored_crate = session.arena.frame_world_position(crate_frame).unwrap();
        assert!(dist_sq_3d(orig_gull_pos, restored_gull) < 1e-4);
        assert!(dist_sq_3d(orig_crate_pos, restored_crate) < 1e-4);
        assert_eq!(
            session.arena.graph.frame_rotation(prop_frame).unwrap(),
            orig_prop_rot
        );

        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}
