//! Live interactive gameplay tick loop (`C_game::Tick` `0x5a51c0` host
//! composition) over [`MissionLoadSession`].
//!
//! Coordinates player on-foot locomotion, vehicle boarding/exiting and
//! arcade-faithful 1930s driving physics, static level ground/wall collision
//! raycasts (`gifCollision`), live chase/orbit camera updates (`G_Camera`),
//! Tommy idle/walk `.5ds` animation playback, `C_rmorf` / `C_Debris` /
//! light-cache ticks, bounded `cache.bin` base-block streaming, live
//! `mafiaIndicators` HUD telemetry, and leak-free teardown
//! (`release_gameplay_tick_host`).
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;
use std::f32::consts::{PI, TAU};

use super::{
    city_tick::{self, SavedFrameState},
    mission_script_tick, CityTickReport, CityTickState, MissionLoadSession,
    MissionScriptTickReport, MissionScriptTickState,
};
use crate::actor_world::{
    ActorPhase, ActorProgramKind, ActorSource, ActorVtable, ACTSTATE_ACTIVE, ACTSTATE_NONE,
};
use crate::animation_blending::I3DANIMOP_LOOP;
use crate::animation_catalog::original_anim_info_name;
use crate::animation_set_store::{open_animation_set_from_installation, AnimationSetKey};
use crate::ballistics_fx::{ImpactSpark, MAX_IMPACT_SPARKS};
use crate::collision_query::{CollisionLineOutputs, CollisionLineRequest, CollisionTraversalState};
use crate::combat_gameplay::MAX_HOSTILE_SHOOTERS;
use crate::dabing::{
    DabingFaceId, DabingFaceSink, DabingOwner, DABING_FRAME_TIME_MS, NUM_DABING_CHANELS,
};
use crate::door_actor::{DoorMotionState, DOORF_IN_GAMEINIT, DOORF_LOCKED, DOORF_NO_USE};
use crate::frame_camera::CameraKey;
use crate::frame_lookup::{find_child_frame, MAX_LOOKUP_VISITS};
use crate::frame_sector::{sector_is_prepared, sector_is_retained};
use crate::frame_transform::{FrameKey, FrameKind};
use crate::game_camera_begin::{CameraSettings, CAMERA_C_BEHIND_HELLBOY, CAMERA_P_BEHIND};
use crate::game_collision::NoDynamicCollisionResolver;
use crate::human_actor::ACTOR_PLAYER;
use crate::human_anim_blender::{
    catalog_codes_for, stride_synced_delta_ms, HumanAnimBlender, HumanAnimKey, HumanAnimSetCache,
    HumanLocomotionKind, HumanWeaponStance,
};
use crate::i3d_object::ObjectResourceKey;
use crate::indicators::{INDF_PLAYER, INDF_TACHOMETR, INDF_THIEF};
use crate::model_loading::{ModelArena, ModelKey};
use crate::native_precision::Pc24PrecisionState;
use crate::native_transform::SQuat;
use crate::rmorf::{RmorfVisualBackend, RmorfVisualHandle};
use crate::scene_ownership::{SceneKey, SectorKey};
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};
use crate::session_hud_overlay::PoliceAlertKind;
use crate::session_vehicle_audio_bridge::speech::{Speaker, SpeechOwner, SpeechPlayback};
use crate::session_vehicle_audio_bridge::{
    chassis_direction_and_roll, collect_car_wheel_frames, release_gameplay_audio_bridge,
    step_vehicle_drive_with_limit, sync_gameplay_audio, wheel_local_rotation_quat, AudioCueInput,
    GameplayAudioBridge, VehicleDrive6DofInput, VehicleDriveInput, VehicleDriveParams,
    VehicleDriveState, VehicleDriveStepOutput,
};
use crate::visual_resources::{FaceGroupKey, MaterialKey, MeshLevelKey, MeshObjectKey, TextureKey};
use crate::weapon_models;

#[path = "session_game_tick/combat_tick.rs"]
mod combat_tick;
#[path = "session_game_tick/cutscene.rs"]
mod cutscene;
#[path = "session_game_tick/dead_body.rs"]
mod dead_body;
#[path = "session_game_tick/destruction.rs"]
mod destruction;
#[path = "session_game_tick/detector.rs"]
mod detector;
#[path = "session_game_tick/detector_hit.rs"]
mod detector_hit;
#[path = "session_game_tick/gunshot.rs"]
mod gunshot;
#[path = "session_game_tick/helpers.rs"]
mod helpers;
#[path = "session_game_tick/human_animation.rs"]
mod human_animation;
#[path = "session_game_tick/human_damage.rs"]
pub(super) mod human_damage;
#[path = "session_game_tick/human_target.rs"]
mod human_target;
#[path = "session_game_tick/native_ai.rs"]
mod native_ai;
#[path = "session_game_tick/navigation.rs"]
mod navigation;
#[path = "session_game_tick/on_foot.rs"]
mod on_foot;
#[path = "session_game_tick/player_inventory.rs"]
mod player_inventory;
#[path = "session_game_tick/pursuit.rs"]
mod pursuit;
#[path = "session_game_tick/race.rs"]
mod race;
#[path = "session_game_tick/script_actions.rs"]
pub(super) mod script_actions;
#[path = "session_game_tick/script_explosion.rs"]
mod script_explosion;
#[path = "session_game_tick/script_race.rs"]
mod script_race;
#[path = "session_game_tick/script_stacks.rs"]
mod script_stacks;
#[path = "session_game_tick/script_vehicle.rs"]
pub(super) mod script_vehicle;
#[path = "session_game_tick/speech.rs"]
mod speech;
#[cfg(test)]
#[path = "session_game_tick/speech_tests.rs"]
mod speech_tests;
#[path = "session_game_tick/throwable_collision.rs"]
mod throwable_collision;
#[path = "session_game_tick/tram_collisions.rs"]
mod tram_collisions;
#[path = "session_game_tick/transition.rs"]
pub(super) mod transition;
#[path = "session_game_tick/vehicle_spawn.rs"]
mod vehicle_spawn;
#[path = "session_game_tick/weapon_visual.rs"]
mod weapon_visual;
use helpers::{
    actor_frame_name, apply_wheel_camber_wobble, bytes_contain_ascii_ci, clamp01,
    classify_wheel_slot_for_frame, collect_car_brake_light_frames,
    collect_prepared_interior_sectors, decode_dabing_dat_words, deform_hash_signed,
    direction_from_yaw, dist_xz_finite, finite_or_zero, flush_pc24, flush_vec3,
    frame_name_is_camera_or_intro, frame_name_is_energy_meter, frame_name_is_interior_detector,
    frame_name_is_player_spawn_dummy, frame_name_is_tommy_or_player,
    has_static_line_of_sight_in_collision, is_default_editor_camera_pos,
    is_frame_inside_interior_sector, is_glass_frame_name, is_inside_interior_sector,
    is_lip_sync_jaw_frame_name, is_valid_non_origin_pos, is_wheel_frame_name,
    is_windshield_frame_name, median_f32, pitch_from_direction, point_to_segment_dist_sq,
    query_ground_height_in_collision, query_ground_hit_y_in_collision,
    raycast_static_fraction_in_collision, resolve_actor_stable_name, resolve_frame_key_stable_name,
    resolve_frame_ref_stable_name, resolve_program_stable_name, sanitize_direction,
    synthesize_lip_sync_dat_words, trim_nul_and_local_name, trim_nul_bytes,
    world_dir_to_matrix_local, world_point_to_matrix_local, wrap_angle, yaw_from_direction,
    ArenaDabingFaceSink, FallbackSpawnPose,
};
pub(super) use helpers::{host_wheel_touches_road, weapon_open_input_name};
#[path = "session_game_tick/npc_sync_tick.rs"]
mod npc_sync_tick;
#[path = "session_game_tick/police_pursuit_tick.rs"]
mod police_pursuit_tick;
#[path = "session_game_tick/save_restore.rs"]
mod save_restore;
#[path = "session_game_tick/spawn_init.rs"]
mod spawn_init;
#[path = "session_game_tick/tick_pipeline.rs"]
mod tick_pipeline;
#[path = "session_game_tick/vehicle_damage_fx.rs"]
mod vehicle_damage_fx;
#[path = "session_game_tick/vehicle_tick.rs"]
mod vehicle_tick;
#[path = "session_game_tick/weapon_inventory.rs"]
mod weapon_inventory;
pub use weapon_inventory::{
    GlassShardParticle, LiveWeaponInventory, VehicleDeformBackup, WeaponSlotState,
};

impl crate::session_vehicle_native_sim::VehicleDeformBackupSink for VehicleDeformBackup {
    fn has_backup(&self, level: MeshLevelKey) -> bool {
        self.get(level).is_some()
    }

    fn store_pristine_vertices(&mut self, level: MeshLevelKey, vertices: Vec<[f32; 3]>) {
        let _ = self.get_or_insert_with(level, || vertices);
    }
}
#[path = "session_game_tick/world_interact_tick.rs"]
mod world_interact_tick;

/// `ENUMF_ALL` (`I3d_common.h:229`).
const ENUMF_ALL: u32 = 0xffff;
/// Native Mafia frame-step clamp matching `C_game::Tick` / `C_Debris::Tick` (`1..=83` ms).
const GAME_TICK_MIN_MS: u32 = 1;
const GAME_TICK_MAX_MS: u32 = 83;

/// `ORIGINAL_ANIMATION_CATALOG` codes for Tommy's standing idle & walk loops.
const ANIM_PLAYER_IDLE_PRIMARY: u32 = 0x0001; // "breath01a.i3d"
const ANIM_PLAYER_IDLE_FALLBACK: u32 = 0x0002; // "breath01b.i3d"
const ANIM_PLAYER_WALK_PRIMARY: u32 = 0x0006; // "walk1.i3d"
const ANIM_PLAYER_WALK_FALLBACK: u32 = 0x0005; // "run1.i3d"

const ANIM_KIND_NONE: u8 = 0;
const ANIM_KIND_IDLE: u8 = 1;
const ANIM_KIND_WALK: u8 = 2;

/// On-foot locomotion constants (m/s), stride-accurate for Mafia 1 `.5ds` clips.
const FOOT_WALK_SPEED_MPS: f32 = 1.75;
const FOOT_SPRINT_SPEED_MPS: f32 = 4.35;
const FOOT_BACK_SPEED_MPS: f32 = 1.35;
const FOOT_STRAFE_SPEED_MPS: f32 = 1.65;
const FOOT_TURN_RATE: f32 = 10.0;
const CROUCH_SPEED_MULTIPLIER: f32 = 0.55;
const CROUCH_CAMERA_Y_OFFSET_M: f32 = -0.50;
const JUMP_INITIAL_VEL_MPS: f32 = 4.8;
const JUMP_GRAVITY_MPS2: f32 = 12.5;

/// Interactive pickup, door, tram, lockpicking, and hostile NPC constants.
const DROPPED_WEAPON_AUTO_PICKUP_DIST_M: f32 = 1.25;
const DROPPED_WEAPON_USE_DIST_M: f32 = 2.2;
const DOOR_INTERACT_MAX_DIST_M: f32 = 2.4;
const TRAM_BOARD_MAX_DIST_M: f32 = 4.5;
const TRAM_EXIT_RIGHT_OFFSET_M: f32 = 2.2;
const MAX_DROPPED_WEAPONS: usize = 16;
const HOSTILE_FIRE_ANIM_DURATION_MS: u32 = 260;
const HOSTILE_HIT_ANIM_DURATION_MS: u32 = 450;
const UNOWNED_ANIM_CALLBACK_FLAGS: u32 = 0x1200 | 0x800;

/// Officer models used by patrol crews and roadblocks.
const POLICE_HOSTILE_MODEL_CANDIDATES: &[&str] = &[
    "models/Policeman01.4ds",
    "models/Policeman02.4ds",
    "models/pol01.4ds",
    "models/pol11.4ds",
];

/// Authentic Mafia 1 `.4ds` police cruiser models for Tier 3 roadblocks.
const POLICE_ROADBLOCK_CAR_CANDIDATES: &[&str] = &[
    "models/poli00.4ds",
    "models/polimfor00.4ds",
    "models/polimtud00.4ds",
    "models/polcad00.4ds",
];

/// Authentic Mafia 1 `.4ds` character model fallback chain for Tier-B spawned
/// hostile combatants when no unclaimed scene human actor is available.
const HOSTILE_MODEL_CANDIDATES: &[&str] = &[
    "models/Gangster01.4ds",
    "models/Mafian01.4ds",
    "models/SalMan01K.4ds",
    "models/Boxer01.4ds",
    "models/Tommy.4ds",
];

/// Preferred scene human/entity frame name substrings when claiming Tier-A
/// scene actors as hostile combatant visuals.
const HOSTILE_ACTOR_NAME_KEYWORDS: &[&[u8]] = &[
    b"SALMAN", b"GUARD", b"MORELLO", b"GANG", b"MAFIAN", b"ENEMY", b"VRAH", b"RADNI",
];

/// Car interaction & slope-sampling constants.
const CAR_BOARD_MAX_DIST_SQ: f32 = 6.0 * 6.0;
const CAR_EXIT_LEFT_OFFSET_M: f32 = 2.0;
const CAR_SLOPE_HALF_SPAN_M: f32 = 1.4;
/// Local driver-seat offset inside a vehicle frame so Tommy sits visibly behind the wheel.
const DRIVER_SEAT_LOCAL_OFFSET: [f32; 3] = [-0.38, 0.28, 0.05];

/// Incremental city `cache.bin` streaming radius & per-tick activation budget.
pub(in crate::mission_load_session) const BASE_BLOCK_STREAM_RADIUS_M: f32 = 170.0;
const BASE_BLOCK_MAX_PER_TICK: usize = 2;

/// Ground raycast vertical envelope (`pos.y + 1.2` down to `pos.y - 3.0`).
const GROUND_RAY_UP_M: f32 = 1.2;
const GROUND_RAY_SPAN_M: f32 = 4.2;

/// Camera pitch clamp (radians).
const CAMERA_PITCH_MIN: f32 = -0.65;
const CAMERA_PITCH_MAX: f32 = 0.85;

/// Authentic Mafia 1 city speed limiter cap (`60 km/h` / `~40 mph` = `16.6667 m/s`).
const SPEED_LIMITER_MAX_MPS: f32 = 60.0 / 3.6;
/// Smooth deceleration rate (m/s^2) when speed limiter engages above the cap.
const SPEED_LIMITER_DECEL_MPS2: f32 = 12.0;

/// Minimum squared distance from the world origin required for a scene-grounded
/// fallback spawn candidate when `player_actor` is `None`.
const FALLBACK_SPAWN_MIN_ORIGIN_DIST_SQ: f32 = 0.25;
/// Last-resort fallback spawn position when a `player_actor == None` scene has
/// no finite non-origin actor or camera anchor.
const FALLBACK_DEFAULT_SPAWN_POS: [f32; 3] = [10.0, 5.0, 10.0];
/// Default eye height (meters) above a ground-level free-camera anchor.
const FREE_CAM_EYE_HEIGHT_M: f32 = 1.65;
/// Slight forward offset (meters) when spawning at a human/entity actor so the
/// eye-level camera sits just in front of the character's head mesh.
const FREE_CAM_HUMAN_FWD_OFFSET_M: f32 = 0.25;
/// Interior gameplay detector name substrings prioritized for `player_actor == None`
/// interior/cutscene scenes.
const INTERIOR_DETECTOR_KEYWORDS: &[&[u8]] = &[
    b"RECEPC",
    b"BAR",
    b"START",
    b"SUPERVISOR",
    b"REDITEL",
    b"GALER",
    b"BANK",
    b"SALIERY",
    b"PAULIE",
    b"SAM",
    b"TOMMY",
    b"NORMAN",
    b"PLAYER",
    b"PLAYERA",
];
/// Minimum horizontal clearance (meters) before an interior fallback spawn
/// rotates away from a nearby wall toward an open sightline.
const FALLBACK_SIGHTLINE_MIN_CLEARANCE_M: f32 = 3.0;
/// Probe distance (meters) for interior fallback open-sightline raycasts.
const FALLBACK_SIGHTLINE_PROBE_DIST_M: f32 = 20.0;
/// Default downrange distance (meters) for 3D player bullet tracers when no
/// combat target or wall is intersected within range.
const DEFAULT_PLAYER_TRACER_RANGE_M: f32 = 35.0;

/// Maximum per-vertex total displacement from pristine car mesh positions (meters).
const VEHICLE_DEFORM_MAX_DISP_M: f32 = 0.28;
/// Punctured-tire top-speed cap factor (`55%` of normal top speed).
const PUNCTURED_WHEEL_SPEED_CAP_FACTOR: f32 = 0.55;
/// Local `+Y` wheel frame tuck (meters) applied to punctured wheels for visual droop.
const PUNCTURED_WHEEL_TUCK_Y_M: f32 = 0.07;
/// Sinusoidal camber wobble amplitude (radians) synced to wheel spin on flat tires.
const PUNCTURED_WHEEL_WOBBLE_RAD: f32 = 0.14;
/// Minimum rolling speed (`m/s`) required for punctured-tire rim sparks.
const PUNCTURED_WHEEL_SPARK_MIN_SPEED_MPS: f32 = 2.5;
/// Maximum gunfire ray distance (meters) from a wheel frame to puncture a tire.
const GUNFIRE_WHEEL_PUNCTURE_DIST_M: f32 = 0.45;
/// Maximum gunfire ray distance (meters) from an intact glass frame to shatter it.
const GUNFIRE_GLASS_SHATTER_DIST_M: f32 = 1.2;
/// Fixed capacity for active 3D tumbling glass shards (zero-alloc tick).
const MAX_GLASS_SHARDS: usize = 96;
/// Number of tumbling 3D glass shards spawned per shattered glass frame.
const GLASS_SHATTER_SHARD_COUNT: usize = 20;
/// Gravity acceleration (`m/s^2`) applied to tumbling 3D glass shards.
const GLASS_SHARD_GRAVITY_MPS2: f32 = -9.81;

/// Stable host combat ID for the remaining steamship controller.
const PARNIK_GUARD_HOSTILE_ID: u32 = 102;
/// Combat target ID namespace boundaries shared across hitscan, melee, and sync.
const PEDESTRIAN_TARGET_ID_BASE: u32 = 1_000;
const PEDESTRIAN_TARGET_RADIUS_M: f32 = 1.0;
const CHAPTER_ENEMY_TARGET_ID_BASE: u32 = 100_000;
const HOSTILE_AI_TARGET_ID_BASE: u32 = 200_000;
const HOSTILE_AI_TARGET_ID_END: u32 = 1_000_000;

/// Maximum number of persistent 3D world decals (skidmarks, bullet holes, blood pools).
pub const MAX_WORLD_DECALS: usize = 160;
/// Smooth animated car boarding/exiting door transition duration (ms).
const CAR_ENTRY_TRANSITION_DURATION_MS: u32 = 220;

/// 3D skinned visual binding for one active [`crate::combat_gameplay::HostileCombatant`].
#[derive(Clone, Debug, PartialEq)]
pub struct HostileVisualBinding {
    pub hostile_id: u32,
    /// Only a borrowed scene model has a human whose ChangeAnim slots apply.
    pub actor: Option<ActorReferenceId>,
    pub frame: FrameKey,
    pub owned_model: Option<ModelKey>,
    pub blender: HumanAnimBlender,
    pub saved_frame: Option<SavedFrameState>,
    pub saved_orig_pos_dir: Option<([f32; 3], [f32; 3])>,
    pub hit_anim_ms: u32,
    pub fire_anim_ms: u32,
    pub defeated: bool,
    pub last_health: i32,
    pub last_shots_fired: u32,
    pub last_pos: [f32; 3],
    pub weapon_drop_spawned: bool,
    /// Equipped retail `GAMEITEM_*` ID dropped when this hostile is defeated.
    pub weapon_item_id: Option<u16>,
    /// Selected directional `ORIGINAL_ANIMATION_CATALOG` death clip code from `death_anim_id_for_hit`.
    pub death_anim_code: Option<u32>,
    /// Most recent vertical hit zone recorded on this hostile (for directional death selection).
    pub last_hit_zone: crate::combat_gameplay::HitZone,
    /// Whether the fatal/last strike came from in front of the hostile.
    pub last_hit_from_front: bool,
    /// Last known crouching posture of this hostile combatant.
    pub last_crouching: bool,
}

/// Active vehicle lockpicking progress (`INDF_THIEF` / `KradeniAuta01.i3d`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LockpickState {
    pub player_actor: ActorReferenceId,
    pub car_actor: ActorReferenceId,
    pub car_frame: FrameKey,
    pub elapsed_ms: u32,
    pub duration_ms: u32,
}

/// One swapped face-group entry recorded for a Stage 1 cracked-glass mesh
/// across all LOD levels and face groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrackedGlassGroupSwap {
    pub level_idx: u32,
    pub face_group_idx: u32,
    pub face_group: FaceGroupKey,
    pub orig_material: MaterialKey,
    pub cracked_material: MaterialKey,
}

/// Reversible record of a glass pane currently in the Stage 1 cracked-glass
/// state (`VE_BreakageGlass` / `2ft19r.bmp` + `2ft19r+.bmp`) before shattering,
/// storing original mesh/material handles across all LODs and face groups for
/// shared-mesh isolation and zero-leak retry/teardown restoration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrackedGlassRecord {
    pub frame: FrameKey,
    pub object: ObjectResourceKey,
    pub orig_mesh: Option<MeshObjectKey>,
    pub cracked_mesh: Option<MeshObjectKey>,
    pub swaps: Vec<CrackedGlassGroupSwap>,
    pub cracked_materials: Vec<MaterialKey>,
}

/// Dropped 3D `.4ds` weapon pickup spawned when a hostile combatant is defeated.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DroppedWeaponPickup {
    pub pos: [f32; 3],
    pub weapon_slot: usize,
    pub weapon_item_id: Option<u16>,
    pub ammo: u16,
    pub model_frame: Option<FrameKey>,
    pub phase: f32,
}

/// Smooth ~220 ms car boarding/exiting visual door transition state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarEntryPhase {
    Entering,
    Exiting,
}

/// Active smooth boarding/exiting transition swinging a vehicle door frame over ~220 ms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarEntryTransition {
    pub phase: CarEntryPhase,
    pub car_frame: FrameKey,
    pub door_frame: Option<(FrameKey, SQuat)>,
    pub exit_right_side: bool,
    pub elapsed_ms: u32,
    pub duration_ms: u32,
}

/// Traffic driver cleanly ejected outside the door during carjacking, fleeing in panic
/// and restored cleanly to original parent/transform on teardown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarjackedDriverState {
    pub pool_index: usize,
    pub frame: FrameKey,
    pub orig_parent: Option<FrameKey>,
    pub orig_local_pos: [f32; 3],
    pub orig_local_rot: SQuat,
    pub pos: [f32; 3],
    pub flee_dir: [f32; 2],
    pub panic_remaining_ms: u32,
}

/// Host-driven smooth swing animation state for an interacted `C_door` actor,
/// storing `orig_rot` so teardown restores the scene frame cleanly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActiveDoorState {
    pub actor: ActorReferenceId,
    pub frame: FrameKey,
    pub orig_rot: SQuat,
    pub base_rot: SQuat,
    pub angle: f32,
    pub max_angle: f32,
    pub open_speed: f32,
    pub close_speed: f32,
    pub reverse: bool,
    pub motion: DoorMotionState,
}

/// Per-frame host player input sampled by the window/runner for [`MissionLoadSession::tick_gameplay`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameplayInputState {
    pub forward: f32,
    pub backward: f32,
    pub left: f32,
    pub right: f32,
    pub sprint_or_handbrake: bool,
    pub handbrake: bool,
    pub crouch: bool,
    pub jump_pressed: bool,
    pub horn_pressed: bool,
    pub enter_exit_car_pressed: bool,
    pub camera_cycle_pressed: bool,
    pub toggle_headlights: bool,
    /// Toggle authentic Mafia 1 `60 km/h` (`F5`) city speed limiter.
    pub toggle_speed_limiter: bool,
    /// `Some(1)` for Colt 1911, `Some(2)` for Thompson 1928,
    /// `Some(3)` for Pump Shotgun, `Some(4)` for Baseball Bat,
    /// `Some(5)` for Molotov, `Some(6)` for Frag Grenade.
    pub select_weapon_slot: Option<u8>,
    /// Cycle across owned weapons (`-1` = `[` / wheel down, `+1` = `]` / wheel up).
    pub cycle_weapon_delta: i8,
    pub toggle_holster: bool,
    /// Toggle optical sniper scope (`Z`) when carrying a scoped rifle (Mosin-Nagant).
    pub toggle_sniper_scope_pressed: bool,
    pub fire_weapon: bool,
    /// Continuous trigger hold for full-auto firearms (Thompson 1928) and charged attacks.
    pub fire_held: bool,
    /// Continuous aim hold (RMB / LT) tightening over-the-shoulder camera and dispersion.
    pub aim_held: bool,
    pub reload_weapon: bool,
    /// Press `G` to use a nearby wall Medkit station (`+50 HP`).
    pub use_medkit_pressed: bool,
    pub retry_game_over: bool,
    /// When `true`, enables manual transmission (disables automatic shifting).
    pub manual_transmission: bool,
    /// One-shot manual gear shift request (`+1` upshift, `-1` downshift, `0` hold).
    pub manual_shift_delta: i8,
    /// Toggle player-controlled police cruiser siren (`KeyK`).
    pub siren_toggle_pressed: bool,
    /// Toggle manual vehicle turn signals (`-1` left / `,`, `+1` right / `.`, `0` hold).
    pub turn_signal_delta: i8,
    /// Hold melee guard/block stance while unarmed or carrying a melee weapon (`KeyB` / RMB).
    pub melee_block_held: bool,
    pub look_yaw_delta: f32,
    pub look_pitch_delta: f32,
}

/// Persistent interactive gameplay state stored on [`MissionLoadSession`] as `gameplay_tick`.
#[derive(Clone, Debug)]
pub struct GameplaySessionState {
    pub tick_count: u64,
    pub elapsed_ms: u64,
    pub player_yaw: f32,
    pub camera_yaw_offset: f32,
    pub camera_pitch: f32,
    last_view: Option<destruction::PlayerView>,
    /// `0` = normal behind, `1` = far behind, `2` = hood/first-person.
    pub camera_distance_mode: u8,
    pub in_car: Option<ActorReferenceId>,
    pub in_tram: Option<ActorReferenceId>,
    pub in_tram_frame: Option<FrameKey>,
    pub player_pre_tram_parent: Option<FrameKey>,
    tram_rider: Option<tram_collisions::TramRider>,
    pub crouching: bool,
    pub vertical_vel_mps: f32,
    pub airborne: bool,
    pub jump_ground_y: f32,
    pub unlocked_cars: Vec<ActorReferenceId>,
    pub lockpick: Option<LockpickState>,
    pub active_doors: Vec<ActiveDoorState>,
    pub hostile_visuals: Vec<HostileVisualBinding>,
    pub saved_hostile_callback_flags: Vec<(FrameKey, u32)>,
    pub dropped_weapons: Vec<DroppedWeaponPickup>,
    pub interaction_prompt_text: Option<String>,
    /// Currently offered scripted actor and its special action text.
    pub(crate) detector_prompt: Option<(ActorReferenceId, i32)>,
    /// Presentation only. E probes the live registrations again.
    pickup_prompt: Option<dead_body::PickupPrompt>,
    pub car_speed_mps: f32,
    pub prev_car_speed_mps: f32,
    pub car_steer_rad: f32,
    pub car_gear: i32,
    pub car_rpm: f32,
    pub speed_limiter_enabled: bool,
    pub crash_shake_ms: u32,
    pub crash_shake_intensity: f32,
    pub crosshair_hit_flash_ms: u32,
    pub engine_smoke_alpha: f32,
    pub player_moving: bool,
    pub player_idle_anim_set: Option<AnimationSetKey>,
    pub player_walk_anim_set: Option<AnimationSetKey>,
    /// `0` = none, `1` = idle, `2` = walk.
    pub active_player_anim_kind: u8,
    pub player_anim_blender: HumanAnimBlender,
    pub player_anim_cache: HumanAnimSetCache,
    pub player_pre_car_parent: Option<FrameKey>,
    /// Original note/boundary callback flags (`0x1200 | 0x800`) masked off
    /// Tommy's child frames while host gameplay animation playback runs,
    /// restored cleanly on `release_gameplay_tick_host`.
    pub saved_player_callback_flags: Vec<(FrameKey, u32)>,
    /// Cached brake-light child frames (`STOP` / `LIGHTBR*` and nested
    /// `BILLBOARD*` glows) for the currently driven vehicle `(car_frame, frames)`.
    pub active_car_brake_lights: Option<(FrameKey, Vec<FrameKey>)>,
    /// Original `frame_is_on` values (`0` or `1`) of brake-light frames toggled
    /// during live driving, restored on car exit and `release_gameplay_tick_host`.
    pub saved_brake_light_states: Vec<(FrameKey, u32)>,
    pub vehicle_drive: VehicleDriveState,
    pub audio_bridge: GameplayAudioBridge,
    pub city_tick: CityTickState,
    pub mission_scripts: MissionScriptTickState,
    pub cutscene_host: crate::session_cutscene_host::SessionCutsceneHost,
    pub weapons: LiveWeaponInventory,
    pub weapon_visual: crate::weapon_models::EquippedWeaponVisualState,
    pub carcyclopedia_car_model: Option<ModelKey>,
    pub carcyclopedia_car_key: Option<(String, u32)>,
    pub carcyclopedia_turntable_saved: Option<(FrameKey, SavedFrameState, SQuat)>,
    pub police: crate::police_pursuit::PolicePursuitState,
    police_patrols: pursuit::PolicePatrols,
    police_roadblock_models: Vec<ModelKey>,
    police_roadblock_pos: Option<[f32; 3]>,
    pub police_alert: PoliceAlertKind,
    pub police_progress: f32,
    pub championship: crate::racing_championship::RacingChampionshipState,
    race_grid: Option<race::RaceGrid>,
    pending_transition: Option<Box<transition::PendingTransition>>,
    script_stacks: script_stacks::ScriptStacks,
    pub(super) script_race: script_race::ScriptRace,
    pub mise01: crate::mise01_mission::Mise01MissionState,
    /// Presentation position sampled from SETCOMPASS after the current script tick.
    pub script_waypoint: Option<[f32; 2]>,
    pub autodrom_race: crate::campaign_missions::AutodromRaceState,
    pub mise14_parnik: crate::campaign_missions::Mise14ParnikState,
    pub campaign_chapter: crate::campaign_missions::CampaignChapterState,
    pub active_mission_name: String,
    pub combat: crate::combat_gameplay::CombatState,
    pub grenade_explosions: crate::grenade_explosions::GrenadeExplosionsState,
    pub hostile_ai: crate::combat_gameplay::HostileAiTracker,
    pub(crate) native_ai: native_ai::NativeAiState,
    pub ballistics_fx: crate::ballistics_fx::BallisticsFxState,
    pub freeride_economy: crate::freeride_gameplay::FreerideEconomyState,
    pub combat_targets: Vec<crate::combat_gameplay::CombatTarget>,
    pub weather_particles: crate::weather_particles::WeatherParticleState,
    pub rain_effects_enabled: bool,
    /// `true` when gameplay initialized without a real `ACTOR_PLAYER`
    /// (interior / cutscene / script-spawned scene) using a scene-grounded
    /// free-camera anchor.
    pub free_camera_anchor_active: bool,
    /// Eye height above the free-camera anchor (meters). Defaults to `1.65` for
    /// ground-level actor/detector anchors, or `0.0` / floor-relative height
    /// when spawned directly at an eye-level scene camera frame.
    pub free_camera_eye_height: f32,
    /// Forward horizontal camera offset (meters) in free-camera first-person mode.
    pub free_camera_forward_offset: f32,
    /// Initial mission/scene spawn pose captured for Game-Over retry (`R`).
    pub initial_spawn_pos: Option<[f32; 3]>,
    pub initial_spawn_yaw: f32,
    /// Snapshot of pristine car body vertices prior to 3D crash deformation,
    /// restored cleanly on retry and `release_gameplay_tick_host`.
    pub vehicle_deform_backup: VehicleDeformBackup,
    vehicle_damage: destruction::VehicleDamageState,
    /// Per-vehicle wheel puncture flags keyed by car root [`FrameKey`] raw ID
    /// (`0 = FL`, `1 = FR`, `2 = RL`, `3 = RR`).
    pub punctured_wheels_by_car: BTreeMap<u32, [bool; 4]>,
    /// Original local positions of punctured wheel frames tucked upward for droop,
    /// restored cleanly on retry and `release_gameplay_tick_host`.
    pub saved_wheel_local_positions: Vec<(FrameKey, [f32; 3])>,
    /// World-space road contact positions under rolling punctured wheels (`|speed| > 2.5 m/s`).
    pub punctured_wheel_spark_positions: Vec<[f32; 3]>,
    /// Intact glass frames hidden (`set_frame_on(f, 0)`) on shatter along with their
    /// original `is_on` value, restored on retry and `release_gameplay_tick_host`.
    pub shattered_glass_frames: Vec<(FrameKey, u32)>,
    /// Intact glass frames currently in the Stage 1 cracked-glass state
    /// (`2ft19r.bmp` / `2ft19r+.bmp`), restored cleanly on shatter, retry, and teardown.
    pub cracked_glass_frames: Vec<CrackedGlassRecord>,
    /// Lazily loaded cracked-glass diffuse+alpha texture (`2ft19r.bmp` / `2ft19r+.bmp`),
    /// released on glass restoration and teardown so `live_textures() == 0`.
    pub cracked_glass_texture: Option<TextureKey>,
    /// Active 3D tumbling glass shard particles (fixed cap `96`, zero-alloc tick).
    pub glass_shards: Vec<GlassShardParticle>,
    /// One-shot audio trigger consumed by [`MissionLoadSession::take_glass_shatter_audio_trigger`].
    pub pending_glass_shatter_sfx: bool,
    /// Lip-sync dubbing owner driving facial morph weights (`tables/dat/{speech}.dat`).
    pub dabing_owner: DabingOwner,
    pub(in crate::mission_load_session) active_speech: speech::ActiveSpeechPool,
    /// Active speaking face frame with morph regions/levels driven by `dabing_owner`.
    pub lip_sync_face_frame: Option<FrameKey>,
    /// Fallback jaw/head bone `(frame, orig_local_pos, orig_local_rot)` when no
    /// morph-capable face frame exists in the active scene.
    pub lip_sync_fallback_jaw: Option<(FrameKey, [f32; 3], SQuat)>,
    /// Remaining duration (ms) for fallback jaw lip-sync articulation.
    pub lip_sync_fallback_ms: u32,
    /// `true` while looking through the optical sniper scope (Mosin-Nagant `id=14`).
    pub sniper_scope_active: bool,
    /// Saved camera key and vertical FOV (radians) prior to entering sniper scope zoom,
    /// restored cleanly on scope exit, camera switch, retry, and `release_gameplay_tick_host`.
    pub sniper_saved_fov: Option<(CameraKey, f32)>,
    /// Contextual city-service HUD prompt (e.g. gas station refueling).
    pub city_service_prompt: Option<String>,
    /// Salieri's Garage persistent vehicle roster & modal UI state.
    pub salieri_garage: crate::city_services::SalieriGarageState,
    /// Currently spawned 3D vehicle model from Salieri's Garage (`F6`), released with zero leaks.
    pub garage_spawned_car: Option<ModelKey>,
    /// Live boardable `ActorVtable::Car` actor backing `garage_spawned_car`, if actor binding succeeded.
    pub garage_spawned_car_actor: Option<ActorReferenceId>,
    /// Optional arena actor-data record attached to `garage_spawned_car`'s root frame.
    garage_spawned_car_record: Option<crate::actor_frames::ActorDataRecordId>,
    /// Display/model identifier of `garage_spawned_car`.
    pub garage_spawned_car_name: Option<String>,
    /// Real 3D feet world Y coordinates for `combat_targets` keyed by `CombatTarget::id`.
    pub combat_target_y: BTreeMap<u32, f32>,
    /// Real 3D vertical hit zone (`Head` / `Body` / `Legs`) recorded by the most recent player gunshot.
    pub last_shot_hit_zone: Option<crate::combat_gameplay::HitZone>,
    /// Throttle cooldown (ms) preventing empty-fuel toast spam while holding accelerator.
    fuel_empty_toast_cooldown_ms: u32,
    /// Yellow Pete's Gunshop modal UI state.
    pub yellow_pete_gunshop: crate::city_services::YellowPeteGunshopState,
    /// Transient per-tick flag set when a weapon reload begins on this tick.
    pub reload_started_this_tick: bool,
    /// Transient per-tick car crash audio intensity (`0.0` = no crash, `0.2..=1.0` on crash).
    pub crash_audio_intensity: f32,
    /// World-space position of the nearest living-city traffic vehicle (for 3D audio).
    pub nearest_traffic_pos: Option<[f32; 3]>,
    /// World-space position of the nearest active tram/wagon (for 3D audio).
    pub nearest_tram_pos: Option<[f32; 3]>,
    /// World-space position of the nearest chasing pursuer vehicle (for 3D audio).
    pub pursuer_pos: Option<[f32; 3]>,
    /// World-space position of an explosion triggered on the most recent tick (for 3D audio).
    pub recent_explosion_pos: Option<[f32; 3]>,
    /// Persistent 3D world-space ground decals (tire skidmarks, bullet holes, blood pools),
    /// FIFO-capped at [`MAX_WORLD_DECALS`] (`160`) and aged/pruned each tick.
    pub world_decals: Vec<crate::session_world_fx::PersistentWorldDecal>,
    /// Detected horizontal water plane elevation `Y` (meters) from scene water geometry.
    pub detected_water_plane_y: Option<f32>,
    /// Active smooth `Do_Jump` waist-high ledge vault arc on foot.
    pub ledge_vault: Option<on_foot::LedgeVaultState>,
    /// Active ~220 ms smooth car boarding/exiting visual door transition.
    pub car_entry_transition: Option<CarEntryTransition>,
    /// Traffic drivers cleanly ejected outside car doors during carjacking.
    pub carjacked_drivers: Vec<CarjackedDriverState>,
    /// Player-toggled police cruiser siren state (`KeyK`).
    pub player_police_siren_active: bool,
    /// Player manual turn-signal indicator state (`-1` left, `0` off, `+1` right).
    pub player_turn_signal: i8,
    /// Directional `ORIGINAL_ANIMATION_CATALOG` death clip code selected for Tommy on death.
    pub player_death_anim_code: Option<u32>,
    /// Original facing directions of `C_pumper` gas attendants oriented toward Tommy's car,
    /// restored cleanly on teardown.
    saved_pumper_dirs: Vec<(FrameKey, [f32; 3])>,
    /// Restored usability (`DOORF_NO_USE` / usable) overrides for doors loaded from `WRL1`,
    /// ensuring non-GameInit doors respect saved usability without leaking `UsingObjects`.
    pub restored_door_usable: BTreeMap<u32, bool>,
    /// Live player input sampled on the current gameplay frame (for `CTRL_READ` / `CTRL_READEX`).
    pub current_input: GameplayInputState,
    /// Previous gameplay frame's player input (for `CTRL_READEX` rising-edge detection).
    pub prev_input: GameplayInputState,
    pub initialized_from_scene: bool,
}

fn dabing_owners_eq(a: &DabingOwner, b: &DabingOwner) -> bool {
    if a.morph_count() != b.morph_count() {
        return false;
    }
    for ch in 0..NUM_DABING_CHANELS {
        let (Ok(ca), Ok(cb)) = (a.channel(ch), b.channel(ch)) else {
            return false;
        };
        if ca.data_words != cb.data_words
            || ca.time_ms != cb.time_ms
            || ca.fade_ms != cb.fade_ms
            || ca.state != cb.state
            || ca.sound != cb.sound
            || ca.speaker != cb.speaker
            || ca.face != cb.face
            || ca.weight != cb.weight
            || ca.blend != cb.blend
        {
            return false;
        }
    }
    true
}

impl PartialEq for GameplaySessionState {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            tick_count,
            elapsed_ms,
            player_yaw,
            camera_yaw_offset,
            camera_pitch,
            last_view,
            camera_distance_mode,
            in_car,
            in_tram,
            in_tram_frame,
            player_pre_tram_parent,
            tram_rider,
            crouching,
            vertical_vel_mps,
            airborne,
            jump_ground_y,
            unlocked_cars,
            lockpick,
            active_doors,
            hostile_visuals,
            saved_hostile_callback_flags,
            dropped_weapons,
            interaction_prompt_text,
            detector_prompt,
            pickup_prompt,
            car_speed_mps,
            prev_car_speed_mps,
            car_steer_rad,
            car_gear,
            car_rpm,
            speed_limiter_enabled,
            crash_shake_ms,
            crash_shake_intensity,
            crosshair_hit_flash_ms,
            engine_smoke_alpha,
            player_moving,
            player_idle_anim_set,
            player_walk_anim_set,
            active_player_anim_kind,
            player_anim_blender,
            player_anim_cache,
            player_pre_car_parent,
            saved_player_callback_flags,
            active_car_brake_lights,
            saved_brake_light_states,
            vehicle_drive,
            audio_bridge,
            city_tick,
            mission_scripts,
            cutscene_host,
            weapons,
            weapon_visual,
            carcyclopedia_car_model,
            carcyclopedia_car_key,
            carcyclopedia_turntable_saved,
            police,
            police_patrols,
            police_roadblock_models,
            police_roadblock_pos,
            police_alert,
            police_progress,
            championship,
            race_grid,
            pending_transition,
            script_stacks,
            script_race,
            mise01,
            script_waypoint,
            autodrom_race,
            mise14_parnik,
            campaign_chapter,
            active_mission_name,
            combat,
            grenade_explosions,
            hostile_ai,
            native_ai,
            ballistics_fx,
            freeride_economy,
            combat_targets,
            weather_particles,
            rain_effects_enabled,
            free_camera_anchor_active,
            free_camera_eye_height,
            free_camera_forward_offset,
            initial_spawn_pos,
            initial_spawn_yaw,
            vehicle_deform_backup,
            vehicle_damage,
            punctured_wheels_by_car,
            saved_wheel_local_positions,
            punctured_wheel_spark_positions,
            shattered_glass_frames,
            cracked_glass_frames,
            cracked_glass_texture,
            glass_shards,
            pending_glass_shatter_sfx,
            dabing_owner,
            active_speech,
            lip_sync_face_frame,
            lip_sync_fallback_jaw,
            lip_sync_fallback_ms,
            sniper_scope_active,
            sniper_saved_fov,
            city_service_prompt,
            salieri_garage,
            garage_spawned_car,
            garage_spawned_car_actor,
            garage_spawned_car_record,
            garage_spawned_car_name,
            combat_target_y,
            last_shot_hit_zone,
            fuel_empty_toast_cooldown_ms,
            yellow_pete_gunshop,
            reload_started_this_tick,
            crash_audio_intensity,
            nearest_traffic_pos,
            nearest_tram_pos,
            pursuer_pos,
            recent_explosion_pos,
            world_decals,
            detected_water_plane_y,
            ledge_vault,
            car_entry_transition,
            carjacked_drivers,
            player_police_siren_active,
            player_turn_signal,
            player_death_anim_code,
            saved_pumper_dirs,
            restored_door_usable,
            current_input,
            prev_input,
            initialized_from_scene,
        } = self;

        *tick_count == other.tick_count
            && *elapsed_ms == other.elapsed_ms
            && *player_yaw == other.player_yaw
            && *camera_yaw_offset == other.camera_yaw_offset
            && *camera_pitch == other.camera_pitch
            && *last_view == other.last_view
            && *camera_distance_mode == other.camera_distance_mode
            && *in_car == other.in_car
            && *in_tram == other.in_tram
            && *in_tram_frame == other.in_tram_frame
            && *player_pre_tram_parent == other.player_pre_tram_parent
            && *tram_rider == other.tram_rider
            && *crouching == other.crouching
            && *vertical_vel_mps == other.vertical_vel_mps
            && *airborne == other.airborne
            && *jump_ground_y == other.jump_ground_y
            && *unlocked_cars == other.unlocked_cars
            && *lockpick == other.lockpick
            && *active_doors == other.active_doors
            && *hostile_visuals == other.hostile_visuals
            && *saved_hostile_callback_flags == other.saved_hostile_callback_flags
            && *dropped_weapons == other.dropped_weapons
            && *interaction_prompt_text == other.interaction_prompt_text
            && *detector_prompt == other.detector_prompt
            && *pickup_prompt == other.pickup_prompt
            && *car_speed_mps == other.car_speed_mps
            && *prev_car_speed_mps == other.prev_car_speed_mps
            && *car_steer_rad == other.car_steer_rad
            && *car_gear == other.car_gear
            && *car_rpm == other.car_rpm
            && *speed_limiter_enabled == other.speed_limiter_enabled
            && *crash_shake_ms == other.crash_shake_ms
            && *crash_shake_intensity == other.crash_shake_intensity
            && *crosshair_hit_flash_ms == other.crosshair_hit_flash_ms
            && *engine_smoke_alpha == other.engine_smoke_alpha
            && *player_moving == other.player_moving
            && *player_idle_anim_set == other.player_idle_anim_set
            && *player_walk_anim_set == other.player_walk_anim_set
            && *active_player_anim_kind == other.active_player_anim_kind
            && *player_anim_blender == other.player_anim_blender
            && *player_anim_cache == other.player_anim_cache
            && *player_pre_car_parent == other.player_pre_car_parent
            && *saved_player_callback_flags == other.saved_player_callback_flags
            && *active_car_brake_lights == other.active_car_brake_lights
            && *saved_brake_light_states == other.saved_brake_light_states
            && *vehicle_drive == other.vehicle_drive
            && *audio_bridge == other.audio_bridge
            && *city_tick == other.city_tick
            && *mission_scripts == other.mission_scripts
            && *cutscene_host == other.cutscene_host
            && *weapons == other.weapons
            && *weapon_visual == other.weapon_visual
            && *carcyclopedia_car_model == other.carcyclopedia_car_model
            && *carcyclopedia_car_key == other.carcyclopedia_car_key
            && *carcyclopedia_turntable_saved == other.carcyclopedia_turntable_saved
            && *police == other.police
            && *police_patrols == other.police_patrols
            && *police_roadblock_models == other.police_roadblock_models
            && *police_roadblock_pos == other.police_roadblock_pos
            && *police_alert == other.police_alert
            && *police_progress == other.police_progress
            && *championship == other.championship
            && *race_grid == other.race_grid
            && *pending_transition == other.pending_transition
            && *script_stacks == other.script_stacks
            && *script_race == other.script_race
            && *mise01 == other.mise01
            && *script_waypoint == other.script_waypoint
            && *autodrom_race == other.autodrom_race
            && *mise14_parnik == other.mise14_parnik
            && *campaign_chapter == other.campaign_chapter
            && *active_mission_name == other.active_mission_name
            && *combat == other.combat
            && *grenade_explosions == other.grenade_explosions
            && *hostile_ai == other.hostile_ai
            && *native_ai == other.native_ai
            && *ballistics_fx == other.ballistics_fx
            && *freeride_economy == other.freeride_economy
            && *combat_targets == other.combat_targets
            && *weather_particles == other.weather_particles
            && *rain_effects_enabled == other.rain_effects_enabled
            && *free_camera_anchor_active == other.free_camera_anchor_active
            && *free_camera_eye_height == other.free_camera_eye_height
            && *free_camera_forward_offset == other.free_camera_forward_offset
            && *initial_spawn_pos == other.initial_spawn_pos
            && *initial_spawn_yaw == other.initial_spawn_yaw
            && *vehicle_deform_backup == other.vehicle_deform_backup
            && *vehicle_damage == other.vehicle_damage
            && *punctured_wheels_by_car == other.punctured_wheels_by_car
            && *saved_wheel_local_positions == other.saved_wheel_local_positions
            && *punctured_wheel_spark_positions == other.punctured_wheel_spark_positions
            && *shattered_glass_frames == other.shattered_glass_frames
            && *cracked_glass_frames == other.cracked_glass_frames
            && *cracked_glass_texture == other.cracked_glass_texture
            && *glass_shards == other.glass_shards
            && *pending_glass_shatter_sfx == other.pending_glass_shatter_sfx
            && dabing_owners_eq(dabing_owner, &other.dabing_owner)
            && *active_speech == other.active_speech
            && *lip_sync_face_frame == other.lip_sync_face_frame
            && *lip_sync_fallback_jaw == other.lip_sync_fallback_jaw
            && *lip_sync_fallback_ms == other.lip_sync_fallback_ms
            && *sniper_scope_active == other.sniper_scope_active
            && *sniper_saved_fov == other.sniper_saved_fov
            && *city_service_prompt == other.city_service_prompt
            && *salieri_garage == other.salieri_garage
            && *garage_spawned_car == other.garage_spawned_car
            && *garage_spawned_car_actor == other.garage_spawned_car_actor
            && *garage_spawned_car_record == other.garage_spawned_car_record
            && *garage_spawned_car_name == other.garage_spawned_car_name
            && *combat_target_y == other.combat_target_y
            && *last_shot_hit_zone == other.last_shot_hit_zone
            && *fuel_empty_toast_cooldown_ms == other.fuel_empty_toast_cooldown_ms
            && *yellow_pete_gunshop == other.yellow_pete_gunshop
            && *reload_started_this_tick == other.reload_started_this_tick
            && *crash_audio_intensity == other.crash_audio_intensity
            && *nearest_traffic_pos == other.nearest_traffic_pos
            && *nearest_tram_pos == other.nearest_tram_pos
            && *pursuer_pos == other.pursuer_pos
            && *recent_explosion_pos == other.recent_explosion_pos
            && *world_decals == other.world_decals
            && *detected_water_plane_y == other.detected_water_plane_y
            && *ledge_vault == other.ledge_vault
            && *car_entry_transition == other.car_entry_transition
            && *carjacked_drivers == other.carjacked_drivers
            && *player_police_siren_active == other.player_police_siren_active
            && *player_turn_signal == other.player_turn_signal
            && *player_death_anim_code == other.player_death_anim_code
            && *saved_pumper_dirs == other.saved_pumper_dirs
            && *restored_door_usable == other.restored_door_usable
            && *current_input == other.current_input
            && *prev_input == other.prev_input
            && *initialized_from_scene == other.initialized_from_scene
    }
}

impl Default for GameplaySessionState {
    fn default() -> Self {
        Self {
            tick_count: 0,
            elapsed_ms: 0,
            player_yaw: 0.0,
            camera_yaw_offset: 0.0,
            camera_pitch: 0.0,
            last_view: None,
            camera_distance_mode: 0,
            in_car: None,
            in_tram: None,
            in_tram_frame: None,
            player_pre_tram_parent: None,
            tram_rider: None,
            crouching: false,
            vertical_vel_mps: 0.0,
            airborne: false,
            jump_ground_y: 0.0,
            unlocked_cars: Vec::new(),
            lockpick: None,
            active_doors: Vec::new(),
            hostile_visuals: Vec::new(),
            saved_hostile_callback_flags: Vec::new(),
            dropped_weapons: Vec::new(),
            interaction_prompt_text: None,
            detector_prompt: None,
            pickup_prompt: None,
            car_speed_mps: 0.0,
            prev_car_speed_mps: 0.0,
            car_steer_rad: 0.0,
            car_gear: 0,
            car_rpm: 0.0,
            speed_limiter_enabled: false,
            crash_shake_ms: 0,
            crash_shake_intensity: 0.0,
            crosshair_hit_flash_ms: 0,
            engine_smoke_alpha: 0.0,
            player_moving: false,
            player_idle_anim_set: None,
            player_walk_anim_set: None,
            active_player_anim_kind: 0,
            player_anim_blender: HumanAnimBlender::new(),
            player_anim_cache: HumanAnimSetCache::new(),
            player_pre_car_parent: None,
            saved_player_callback_flags: Vec::new(),
            active_car_brake_lights: None,
            saved_brake_light_states: Vec::new(),
            vehicle_drive: VehicleDriveState::default(),
            audio_bridge: GameplayAudioBridge::default(),
            city_tick: CityTickState::default(),
            mission_scripts: MissionScriptTickState::default(),
            cutscene_host: crate::session_cutscene_host::SessionCutsceneHost::new(),
            weapons: LiveWeaponInventory::default(),
            weapon_visual: crate::weapon_models::EquippedWeaponVisualState::default(),
            carcyclopedia_car_model: None,
            carcyclopedia_car_key: None,
            carcyclopedia_turntable_saved: None,
            police: crate::police_pursuit::PolicePursuitState::new(),
            police_patrols: pursuit::PolicePatrols::default(),
            police_roadblock_models: Vec::new(),
            police_roadblock_pos: None,
            police_alert: PoliceAlertKind::default(),
            police_progress: 0.0,
            race_grid: None,
            pending_transition: None,
            script_stacks: Default::default(),
            script_race: Default::default(),
            championship: Default::default(),
            mise01: Default::default(),
            script_waypoint: None,
            autodrom_race: crate::campaign_missions::AutodromRaceState::default(),
            mise14_parnik: crate::campaign_missions::Mise14ParnikState::default(),
            campaign_chapter: crate::campaign_missions::CampaignChapterState::default(),
            active_mission_name: String::new(),
            combat: crate::combat_gameplay::CombatState::default(),
            grenade_explosions: crate::grenade_explosions::GrenadeExplosionsState::default(),
            hostile_ai: crate::combat_gameplay::HostileAiTracker::default(),
            native_ai: native_ai::NativeAiState::default(),
            ballistics_fx: crate::ballistics_fx::BallisticsFxState::default(),
            freeride_economy: crate::freeride_gameplay::FreerideEconomyState::default(),
            combat_targets: Vec::new(),
            weather_particles: crate::weather_particles::WeatherParticleState::default(),
            rain_effects_enabled: true,
            free_camera_anchor_active: false,
            free_camera_eye_height: FREE_CAM_EYE_HEIGHT_M,
            free_camera_forward_offset: 0.0,
            initial_spawn_pos: None,
            initial_spawn_yaw: 0.0,
            vehicle_deform_backup: VehicleDeformBackup::new(),
            vehicle_damage: destruction::VehicleDamageState::default(),
            punctured_wheels_by_car: BTreeMap::new(),
            saved_wheel_local_positions: Vec::new(),
            punctured_wheel_spark_positions: Vec::with_capacity(4),
            shattered_glass_frames: Vec::new(),
            cracked_glass_frames: Vec::new(),
            cracked_glass_texture: None,
            glass_shards: Vec::with_capacity(MAX_GLASS_SHARDS),
            pending_glass_shatter_sfx: false,
            dabing_owner: DabingOwner::new(),
            active_speech: speech::ActiveSpeechPool::new(),
            lip_sync_face_frame: None,
            lip_sync_fallback_jaw: None,
            lip_sync_fallback_ms: 0,
            sniper_scope_active: false,
            sniper_saved_fov: None,
            city_service_prompt: None,
            salieri_garage: crate::city_services::SalieriGarageState::default(),
            garage_spawned_car: None,
            garage_spawned_car_actor: None,
            garage_spawned_car_record: None,
            garage_spawned_car_name: None,
            combat_target_y: BTreeMap::new(),
            last_shot_hit_zone: None,
            fuel_empty_toast_cooldown_ms: 0,
            yellow_pete_gunshop: crate::city_services::YellowPeteGunshopState::default(),
            reload_started_this_tick: false,
            crash_audio_intensity: 0.0,
            nearest_traffic_pos: None,
            nearest_tram_pos: None,
            pursuer_pos: None,
            recent_explosion_pos: None,
            world_decals: Vec::new(),
            detected_water_plane_y: None,
            ledge_vault: None,
            car_entry_transition: None,
            carjacked_drivers: Vec::new(),
            player_police_siren_active: false,
            player_turn_signal: 0,
            player_death_anim_code: None,
            saved_pumper_dirs: Vec::new(),
            restored_door_usable: BTreeMap::new(),
            current_input: GameplayInputState::default(),
            prev_input: GameplayInputState::default(),
            initialized_from_scene: false,
        }
    }
}

impl GameplaySessionState {
    /// Activate (or deactivate) campaign mission state machines, universal
    /// chapter controller, hostile return-fire trackers, and Freeride economy
    /// state for `mission_name`.
    pub fn enable_mise01_mission(
        &mut self,
        mission_name: &str,
        start_pos: [f32; 3],
        start_yaw: f32,
    ) {
        self.active_mission_name = mission_name.to_string();
        if start_pos.iter().all(|v| v.is_finite()) {
            self.initial_spawn_pos = Some(flush_vec3(start_pos));
        }
        self.initial_spawn_yaw = wrap_angle(start_yaw);
        self.mise01 = crate::mise01_mission::Mise01MissionState::for_mission(mission_name);
        self.script_waypoint = None;
        self.autodrom_race = crate::campaign_missions::AutodromRaceState::for_mission(
            mission_name,
            start_pos,
            start_yaw,
        );
        // All 20/20 story chapters (including `mise14-parnik`) are natively owned by `scene2.bin` VM.
        // The synthetic `Mise14ParnikState` host controller is only activated when explicitly invoked
        // via `enable_synthetic_parnik_mission` (e.g. `--gameplay-script parnik-mission`).
        self.mise14_parnik = crate::campaign_missions::Mise14ParnikState::default();
        self.campaign_chapter = crate::campaign_missions::CampaignChapterState::for_mission(
            mission_name,
            start_pos,
            start_yaw,
        );
        self.grenade_explosions.clear();
        self.register_mission_hostiles(finite_or_zero(start_pos[1]));
        self.weather_particles =
            crate::weather_particles::WeatherParticleState::for_mission(mission_name);
        self.enable_freeride_economy(mission_name, start_pos, start_yaw);
    }

    /// Explicitly activate a synthetic host `CampaignChapterState` fallback
    /// (for tests and legacy non-VM save restore compatibility).
    #[cfg(test)]
    pub(crate) fn enable_synthetic_chapter_fallback(
        &mut self,
        mission_name: &str,
        start_pos: [f32; 3],
        start_yaw: f32,
    ) {
        self.enable_mise01_mission(mission_name, start_pos, start_yaw);
        self.campaign_chapter =
            crate::campaign_missions::CampaignChapterState::for_synthetic_fallback(
                mission_name,
                start_pos,
                start_yaw,
            );
        self.register_mission_hostiles(finite_or_zero(start_pos[1]));
    }

    /// Explicitly activate the synthetic host `Mise14ParnikState` harness (used
    /// only for `--gameplay-script parnik-mission` and synthetic parnik tests).
    pub fn enable_synthetic_parnik_mission(&mut self, start_pos: [f32; 3], start_yaw: f32) {
        self.enable_mise01_mission("mise14-parnik", start_pos, start_yaw);
        self.mise14_parnik = crate::campaign_missions::Mise14ParnikState::for_mission(
            "mise14-parnik",
            start_pos,
            start_yaw,
        );
        self.register_mission_hostiles(finite_or_zero(start_pos[1]));
    }

    /// Clear and register all active mission/chapter hostile combatants into
    /// `self.hostile_ai` using deterministic IDs and floor height `ground_y`.
    fn register_mission_hostiles(&mut self, ground_y: f32) {
        self.hostile_ai.clear();
        self.native_ai.reset_dynamic_state();
        let y = finite_or_zero(ground_y);
        if self.campaign_chapter.active {
            for (idx, enemy) in self.campaign_chapter.enemies_slice().iter().enumerate() {
                if !enemy.alive {
                    continue;
                }
                let id = (idx + 1) as u32;
                let hp = enemy.hp.ceil().max(1.0) as i32;
                self.hostile_ai
                    .register_shooter(crate::combat_gameplay::HostileCombatant::new(
                        id,
                        [enemy.pos_xz[0], y, enemy.pos_xz[1]],
                        hp,
                    ));
            }
        }
        if self.mise14_parnik.active
            && matches!(
                self.mise14_parnik.phase,
                crate::campaign_missions::ParnikPhase::FindCouncilman
                    | crate::campaign_missions::ParnikPhase::EliminateCouncilman
            )
        {
            let guard = self.mise14_parnik.councilman_xz;
            self.hostile_ai
                .register_shooter(crate::combat_gameplay::HostileCombatant::new(
                    PARNIK_GUARD_HOSTILE_ID,
                    [guard[0], y, guard[1]],
                    100,
                ));
        }
    }

    /// Activate (or deactivate) the Freeride taxi economy state machine for `mission_name`.
    pub fn enable_freeride_economy(
        &mut self,
        mission_name: &str,
        start_pos: [f32; 3],
        start_yaw: f32,
    ) {
        self.freeride_economy = crate::freeride_gameplay::FreerideEconomyState::for_mission(
            mission_name,
            [start_pos[0], start_pos[2]],
            start_yaw,
        );
        self.weather_particles =
            crate::weather_particles::WeatherParticleState::for_mission(mission_name);
    }

    /// Record a persistent 3D world-space decal (tire skidmark, bullet hole, ground blood pool),
    /// enforcing the FIFO cap of [`MAX_WORLD_DECALS`] (`160`).
    pub fn push_world_decal(&mut self, decal: crate::session_world_fx::PersistentWorldDecal) {
        if self.world_decals.len() >= MAX_WORLD_DECALS {
            self.world_decals.remove(0);
        }
        self.world_decals.push(decal);
    }

    /// Advance lifetimes and prune expired persistent 3D world decals.
    pub fn tick_world_decals(&mut self, dt_ms: u32) {
        if dt_ms == 0 || self.world_decals.is_empty() {
            return;
        }
        for decal in &mut self.world_decals {
            decal.age_ms = decal.age_ms.saturating_add(dt_ms);
        }
        self.world_decals.retain(|d| d.age_ms < d.max_age_ms);
    }

    /// Record a `CombatTarget`'s real 3D feet world Y coordinate (for stairs, balconies, slopes).
    pub fn set_combat_target_y(&mut self, target_id: u32, feet_y: f32) {
        if feet_y.is_finite() {
            self.combat_target_y.insert(target_id, feet_y);
        }
    }

    /// Normalized `[0.0, 1.0]` dynamic crosshair bloom combining weapon recoil
    /// kick, on-foot movement spread, and crouch tightening.
    pub fn crosshair_spread(&self) -> f32 {
        let recoil = if self.combat.recoil_pitch_rad.is_finite() {
            self.combat.recoil_pitch_rad
        } else {
            0.0
        };
        let moving_bloom = if self.player_moving { 0.25 } else { 0.0 };
        let crouch_scale = if self.crouching { 0.60 } else { 1.0 };
        let raw = (recoil * 6.0 + moving_bloom) * crouch_scale;
        if raw.is_finite() {
            raw.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Normalized `[0.0, 1.0]` hit-marker flash alpha after landing a shot.
    pub fn crosshair_hit_flash(&self) -> f32 {
        (self.crosshair_hit_flash_ms as f32 / 220.0).clamp(0.0, 1.0)
    }

    /// Whether Tommy is currently crouched on foot.
    pub fn is_crouching(&self) -> bool {
        self.crouching
    }

    /// Whether Tommy is currently riding inside a `C_railway` tram/wagon.
    pub fn is_in_tram(&self) -> bool {
        self.in_tram.is_some()
    }

    /// Current car lockpicking progress in `[0.0, 1.0]`, or `None` when idle.
    pub fn lockpick_progress(&self) -> Option<f32> {
        self.lockpick.map(|pick| pick.progress())
    }

    /// Current contextual Czech interaction prompt (e.g. `"[E] Otevřít dveře"`),
    /// or `None` when no interactable is in range.
    pub fn interaction_prompt(&self) -> Option<&str> {
        if self.detector_prompt.is_some() {
            Some("[E] Použít")
        } else {
            self.interaction_prompt_text.as_deref()
        }
    }

    pub(crate) fn detector_action_id(&self) -> Option<u32> {
        let (_, action) = self.detector_prompt?;
        u32::try_from(action).ok().filter(|id| *id != 0)
    }

    pub(super) fn retire_detector_prompt(&mut self, actor: ActorReferenceId) {
        if self.detector_prompt.is_some_and(|(id, _)| id == actor) {
            self.detector_prompt = None;
        }
    }

    /// Number of living hostile combatants currently bound to 3D skinned visuals.
    pub fn active_hostile_visual_count(&self) -> usize {
        self.hostile_visuals.iter().filter(|h| !h.defeated).count()
    }

    /// Number of dropped 3D weapon pickups currently lying in the world.
    pub fn dropped_weapon_count(&self) -> usize {
        self.dropped_weapons.len()
    }

    /// Active 3D tumbling glass shard particles spawned by shattered windows/windshields.
    pub fn glass_shards(&self) -> &[GlassShardParticle] {
        &self.glass_shards
    }

    /// World-space contact positions under currently rolling punctured wheels
    /// (`|speed_mps| > 2.5 m/s`) for rim-scrape spark emitters.
    pub fn punctured_wheel_world_positions(&self) -> &[[f32; 3]] {
        &self.punctured_wheel_spark_positions
    }

    /// Return the 4-wheel puncture mask `[FL, FR, RL, RR]` for a specific car root frame.
    pub fn punctured_wheels_for_car(&self, car_frame: FrameKey) -> [bool; 4] {
        self.punctured_wheels_by_car
            .get(&car_frame.0)
            .copied()
            .unwrap_or([false; 4])
    }

    /// Mark wheel `slot` (`0..4`) punctured on a specific car root frame.
    pub fn set_wheel_punctured(&mut self, car_frame: FrameKey, slot: usize) {
        if slot < 4 {
            let entry = self
                .punctured_wheels_by_car
                .entry(car_frame.0)
                .or_insert([false; 4]);
            entry[slot] = true;
        }
    }

    /// Current 3-tier police pursuit escalation level (`0 = Clear`, `1 = Ticket`,
    /// `2 = Arrest`, `3 = Shootout`).
    pub fn police_tier(&self) -> u8 {
        self.police.tier().as_u8()
    }

    /// Active localized Czech police prompt for HUD display.
    pub fn police_prompt(&self) -> Option<&str> {
        self.police.prompt()
    }

    /// Normalized Tier 2 arrest meter fill (`0.0..=1.0`).
    pub fn police_arrest_progress(&self) -> f32 {
        self.police.arrest_progress()
    }

    /// Whether Tommy has been arrested (`arrest_progress >= 1.0`).
    pub fn is_busted(&self) -> bool {
        self.police.is_busted()
    }

    /// World-space center position of the currently deployed Tier 3 police roadblock, if any.
    pub fn police_roadblock_pos(&self) -> Option<[f32; 3]> {
        self.police_roadblock_pos
    }
}

/// Observable per-frame summary returned by [`MissionLoadSession::tick_gameplay`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameTickReport {
    pub tick_count: u64,
    pub dt_ms: u32,
    pub player_pos: [f32; 3],
    pub player_yaw: f32,
    pub in_car: bool,
    pub car_speed_kmh: f32,
    pub car_gear: i32,
    pub speed_limiter_enabled: bool,
    pub camera_pos: [f32; 3],
    pub camera_target: [f32; 3],
    pub streamed_blocks_activated: usize,
    pub streamed_models_spawned: usize,
    pub player_anim_ticked: bool,
    pub rmorf_entries: usize,
    pub debris_active: usize,
    pub light_cache_evaluated: bool,
    pub city_tick: CityTickReport,
    pub mission_scripts: MissionScriptTickReport,
    pub shots_fired: u32,
    pub hits_landed: u32,
    pub enemies_defeated: u32,
    pub cash_usd: i32,
    pub fares_completed: u32,
    pub fines_paid: u32,
    pub game_over: bool,
    pub on_foot_speed_mps: f32,
    pub skid_intensity: f32,
    pub just_shifted: bool,
    pub engine_load: f32,
    pub clutch_engagement: f32,
    /// The same filtered cues consumed by the simulation's audio bridge.
    pub audio_input: AudioCueInput,
}

/// Default profile camera modes for `GameCameraRuntime::set_car`.
pub(super) struct GameplayCameraSettings;

impl CameraSettings for GameplayCameraSettings {
    type Error = Infallible;

    fn car_camera(&mut self) -> Result<u32, Self::Error> {
        Ok(CAMERA_C_BEHIND_HELLBOY)
    }

    fn foot_camera(&mut self) -> Result<u32, Self::Error> {
        Ok(CAMERA_P_BEHIND)
    }
}

/// Live [`RmorfVisualBackend`] over the session's `ModelArena` and active scene.
struct GameplayRmorfBackend<'a> {
    arena: &'a mut ModelArena,
    scene: Option<SceneKey>,
}

impl RmorfVisualBackend for GameplayRmorfBackend<'_> {
    fn find_visual(&self, name: &str) -> Option<RmorfVisualHandle> {
        let scene = self.scene?;
        let key = self
            .arena
            .scene_find_frame(scene, Some(name.as_bytes()), ENUMF_ALL, MAX_LOOKUP_VISITS)
            .ok()??;
        let num_levels = self.arena.morph_level_count(key).ok()? as u32;
        let num_regions = self.arena.morph_region_count(key).ok()? as u32;
        Some(RmorfVisualHandle {
            frame: self.arena.lookup_reference(key),
            num_levels,
            num_regions,
        })
    }

    fn set_weight(&mut self, frame: FrameReferenceId, region: u32, level: u32, weight: f32) {
        let key = FrameKey(frame.identity());
        if self.arena.lookup_reference(key) == frame {
            let _ = self
                .arena
                .set_morph_weight(key, region as i32, level as i32, weight);
        }
    }
}

struct CoreTickOutput {
    player_pos: [f32; 3],
    camera_pos: [f32; 3],
    camera_target: [f32; 3],
    player_anim_ticked: bool,
    rmorf_entries: usize,
    debris_active: usize,
    drive_step: Option<VehicleDriveStepOutput>,
    shot_fired: bool,
    pending_shot: Option<gunshot::PlayerRound>,
}

impl MissionLoadSession {
    /// Read-only view of the live interactive gameplay tick state.
    pub fn gameplay_tick_state(&self) -> &GameplaySessionState {
        &self.gameplay_tick
    }

    /// Mutable view of the live interactive gameplay tick state (e.g., for
    /// host toast notifications and saved-profile restore).
    pub fn gameplay_tick_state_mut(&mut self) -> &mut GameplaySessionState {
        &mut self.gameplay_tick
    }

    /// Initialize presentation and the remaining host controllers for this scene.
    /// First-mission progression is owned by the loaded programs.
    /// Shared handle to the active Mafia 1 installation (archives + loose assets).
    pub fn installation_arc(&self) -> std::sync::Arc<lhr_assets::Installation> {
        std::sync::Arc::clone(&self.installation)
    }

    pub fn enable_mise01_mission(
        &mut self,
        mission_name: &str,
        start_pos: [f32; 3],
        start_yaw: f32,
    ) {
        self.gameplay_tick
            .enable_mise01_mission(mission_name, start_pos, start_yaw);
        self.ground_mission_hostiles(start_pos[1]);
        self.bind_chapter_inventory();
    }

    /// Explicitly activate a synthetic host `CampaignChapterState` fallback
    /// with host weapons and grounded hostiles (for synthetic unit tests).
    #[cfg(test)]
    pub(crate) fn enable_synthetic_chapter_fallback(
        &mut self,
        mission_name: &str,
        start_pos: [f32; 3],
        start_yaw: f32,
    ) {
        self.gameplay_tick.weapon_visual.inventory_owner = None;
        self.gameplay_tick.weapons = LiveWeaponInventory::default();
        self.gameplay_tick
            .enable_synthetic_chapter_fallback(mission_name, start_pos, start_yaw);
        self.ground_mission_hostiles(start_pos[1]);
    }

    /// Explicitly activate the synthetic host `Mise14ParnikState` fallback
    /// (for `--gameplay-script parnik-mission` and synthetic parnik tests).
    pub fn enable_synthetic_parnik_mission(&mut self, start_pos: [f32; 3], start_yaw: f32) {
        self.gameplay_tick.weapon_visual.inventory_owner = None;
        self.gameplay_tick.weapons = LiveWeaponInventory::default();
        self.gameplay_tick
            .enable_synthetic_parnik_mission(start_pos, start_yaw);
        self.ground_mission_hostiles(start_pos[1]);
    }

    /// Query ground hit elevation and optional KLZ material byte at `pos`.
    pub(in crate::mission_load_session) fn query_ground_material_at(
        &self,
        pos: [f32; 3],
    ) -> Option<(f32, Option<u8>)> {
        on_foot::query_ground_hit_y_and_material(&self.collision, pos)
    }

    /// Enable the Freeride taxi economy state machine for `mission_name`
    /// (active on `"free*"` missions, inactive otherwise).
    pub fn enable_freeride_economy(
        &mut self,
        mission_name: &str,
        start_pos: [f32; 3],
        start_yaw: f32,
    ) {
        self.gameplay_tick
            .enable_freeride_economy(mission_name, start_pos, start_yaw);
    }

    /// A live VM request takes priority over the host chapter completion path.
    pub fn next_campaign_transition_target(&self) -> Option<&str> {
        self.pending_mission_change()
            .map(transition::MissionDestination::target)
            .or_else(|| self.manual_campaign_transition_target())
    }

    /// The host offers Enter only when a script is not already changing scenes.
    pub fn manual_campaign_transition_target(&self) -> Option<&str> {
        let gt = &self.gameplay_tick;
        if gt.combat.game_over
            || self.mission_failure().is_some()
            || self.game_inline.mission_end() != 0
            || gt.championship.active
            || gt.story_race()
            || self.pending_mission_change().is_some()
        {
            return None;
        }
        if gt.autodrom_race.active {
            return (gt.autodrom_race.finished && gt.autodrom_race.won)
                .then(|| crate::campaign_missions::next_campaign_scene(&gt.active_mission_name))
                .flatten();
        }
        if crate::campaign_missions::script_owns_chapter(&gt.active_mission_name)
            && !gt.campaign_chapter.active
        {
            return None;
        }
        let completed = (gt.mise14_parnik.active
            && gt.mise14_parnik.phase == crate::campaign_missions::ParnikPhase::MissionComplete)
            || (gt.campaign_chapter.active
                && gt.campaign_chapter.phase == crate::campaign_missions::ChapterPhase::Complete);
        if !completed {
            return None;
        }
        crate::campaign_missions::next_campaign_scene(&gt.active_mission_name)
    }

    /// Execute one interactive gameplay frame (`C_game::Tick` host composition)
    /// over this session's live actors, `ModelArena`, `GameCollision`,
    /// `GameCameraRuntime`, `RmorfState`, `DebrisState`, `IndicatorsState`,
    /// light cache, and city `cache.bin` streamer.
    pub fn tick_gameplay(
        &mut self,
        dt_ms: u32,
        input: &GameplayInputState,
    ) -> Result<GameTickReport, String> {
        self.begin_mission_tick()?;
        self.gameplay_tick.reload_started_this_tick = false;
        self.gameplay_tick.crash_audio_intensity = 0.0;
        let clamped_ms = dt_ms.clamp(GAME_TICK_MIN_MS, GAME_TICK_MAX_MS);
        let dt_sec = clamped_ms as f32 * 0.001_f32;

        // Handle game-over retry or freeze movement/combat inputs while game over.
        let mut effective_input = input.clone();
        if input.retry_game_over && self.requires_scene_retry() {
            return Err("this campaign scene must be reloaded to retry".into());
        }
        if input.retry_game_over
            && !self.gameplay_tick.combat.game_over
            && self.gameplay_tick.race_retry_available()
        {
            self.restart_current_race();
            effective_input = GameplayInputState::default();
        }
        if self.gameplay_tick.combat.game_over {
            if input.retry_game_over {
                self.restore_car_entry_transition();
                self.restore_carjacked_drivers();
                self.restore_pumper_dirs();
                self.restore_cracked_glass_frames();
                self.release_garage_spawned_car();
                self.release_police_roadblocks();
                self.release_hostile_visuals();
                self.release_dropped_weapons();
                self.cancel_lockpick();
                self.restore_active_doors();
                self.restore_vehicle_damage()?;
                self.restore_vehicle_deform_backups();
                self.restore_punctured_wheels();
                self.restore_shattered_glass_frames();
                self.reset_lip_sync_state();
                self.detach_equipped_weapon_mesh()?;

                let primary_sector = self
                    .scene()
                    .ok()
                    .flatten()
                    .and_then(|scene_key| self.arena.scene_primary_sector(scene_key).ok())
                    .map(|sector| sector.frame());
                let player_actor = self.resolve_gameplay_player_actor();
                let player_frame = self.resolve_gameplay_player_frame(player_actor);

                // Exit tram cleanly if died riding a tram/wagon.
                if self.gameplay_tick.in_tram.is_some() {
                    if let Some(pframe) = player_frame {
                        let restore_parent = self
                            .gameplay_tick
                            .player_pre_tram_parent
                            .take()
                            .filter(|&p| self.arena.frame(p).is_ok())
                            .or(primary_sector);
                        let _ = self.arena.link_frame(pframe, restore_parent, 0);
                        let _ = self.arena.set_frame_on(pframe, 1);
                        let _ = self.arena.update_frame(pframe);
                    } else {
                        self.gameplay_tick.player_pre_tram_parent = None;
                    }
                    self.gameplay_tick.in_tram = None;
                    self.gameplay_tick.in_tram_frame = None;
                }

                // Exit car cleanly if died seated inside a vehicle.
                if self.gameplay_tick.in_car.is_some() {
                    self.restore_saved_brake_lights();
                    if let Some(pframe) = player_frame {
                        let restore_parent = self
                            .gameplay_tick
                            .player_pre_car_parent
                            .take()
                            .filter(|&p| self.arena.frame(p).is_ok())
                            .or(primary_sector);
                        let _ = self.arena.link_frame(pframe, restore_parent, 0);
                        let _ = self.arena.set_frame_on(pframe, 1);
                        let _ = self.arena.update_frame(pframe);
                    } else {
                        self.gameplay_tick.player_pre_car_parent = None;
                    }
                    self.leave_gameplay_seat(player_actor)?;
                    self.gameplay_tick.in_car = None;
                    self.gameplay_tick.car_speed_mps = 0.0;
                    self.gameplay_tick.prev_car_speed_mps = 0.0;
                    self.gameplay_tick.car_steer_rad = 0.0;
                    self.gameplay_tick.car_gear = 0;
                    self.gameplay_tick.car_rpm = 0.0;
                    self.gameplay_tick.vehicle_drive = VehicleDriveState::default();
                    let mut settings = GameplayCameraSettings;
                    let _ = self
                        .camera_runtime
                        .set_car(&mut self.arena, None, &mut settings);
                    if let Some(indicators) = self.indicators.as_mut() {
                        indicators.radar_set_player_car(None);
                        indicators.remove_flags(INDF_TACHOMETR);
                    }
                }

                self.gameplay_tick.combat.reset_for_retry();
                self.restore_sniper_scope_fov();
                self.gameplay_tick.city_service_prompt = None;
                self.gameplay_tick.combat_target_y.clear();
                self.gameplay_tick.last_shot_hit_zone = None;
                self.gameplay_tick.fuel_empty_toast_cooldown_ms = 0;
                self.gameplay_tick.nearest_traffic_pos = None;
                self.gameplay_tick.nearest_tram_pos = None;
                self.gameplay_tick.pursuer_pos = None;
                self.gameplay_tick.recent_explosion_pos = None;
                self.gameplay_tick.world_decals.clear();
                self.gameplay_tick.ledge_vault = None;
                self.gameplay_tick.player_police_siren_active = false;
                self.gameplay_tick.player_turn_signal = 0;
                self.gameplay_tick.player_death_anim_code = None;
                self.restore_player_lives(100, 100);
                self.gameplay_tick.weapons = LiveWeaponInventory::default();
                self.gameplay_tick.police.reset();
                self.gameplay_tick.police_alert = PoliceAlertKind::None;
                self.gameplay_tick.police_progress = 0.0;
                self.gameplay_tick.prev_car_speed_mps = 0.0;
                self.gameplay_tick.crash_shake_ms = 0;
                self.gameplay_tick.crash_shake_intensity = 0.0;
                self.gameplay_tick.crosshair_hit_flash_ms = 0;
                self.gameplay_tick.engine_smoke_alpha = 0.0;
                self.gameplay_tick.player_moving = false;
                self.gameplay_tick.crouching = false;
                self.gameplay_tick.vertical_vel_mps = 0.0;
                self.gameplay_tick.airborne = false;
                self.gameplay_tick.ballistics_fx.clear();
                self.gameplay_tick.grenade_explosions.clear();
                self.gameplay_tick.hostile_ai.clear();
                self.gameplay_tick.native_ai.clear();
                self.gameplay_tick.combat_targets.clear();

                let retry_y = self.game_inline.player_pos()[1];
                let start_pos = self
                    .gameplay_tick
                    .initial_spawn_pos
                    .filter(|p| p.iter().all(|v| v.is_finite()))
                    .unwrap_or_else(|| {
                        if self.gameplay_tick.campaign_chapter.active {
                            let spawn_xz = self.gameplay_tick.campaign_chapter.spawn_xz;
                            [spawn_xz[0], retry_y, spawn_xz[1]]
                        } else {
                            flush_vec3(self.game_inline.player_pos())
                        }
                    });
                let start_yaw = if self.gameplay_tick.initial_spawn_yaw.is_finite() {
                    wrap_angle(self.gameplay_tick.initial_spawn_yaw)
                } else {
                    self.gameplay_tick.player_yaw
                };

                if !self.gameplay_tick.active_mission_name.is_empty() {
                    let mission_name = self.gameplay_tick.active_mission_name.clone();
                    self.gameplay_tick.mise01 =
                        crate::mise01_mission::Mise01MissionState::for_mission(&mission_name);
                    self.gameplay_tick.script_waypoint = None;
                    if self.gameplay_tick.mise14_parnik.active {
                        self.gameplay_tick.mise14_parnik =
                            crate::campaign_missions::Mise14ParnikState::for_mission(
                                &mission_name,
                                start_pos,
                                start_yaw,
                            );
                    }
                    if self.gameplay_tick.autodrom_race.active {
                        self.restart_current_race();
                    }
                    if self.gameplay_tick.campaign_chapter.active {
                        self.gameplay_tick.campaign_chapter =
                            crate::campaign_missions::CampaignChapterState::for_mission(
                                &mission_name,
                                start_pos,
                                start_yaw,
                            );
                    }
                }

                // Teleport player back to initial mission spawn.
                self.gameplay_tick.player_yaw = start_yaw;
                self.gameplay_tick.camera_yaw_offset = 0.0;
                self.gameplay_tick.camera_pitch = 0.0;
                self.gameplay_tick.last_view = None;
                self.game_inline.set_player_pos(start_pos);
                self.game_inline.set_player_speed(0.0);
                let spawn_dir = direction_from_yaw(start_yaw);
                if let Some(pframe) = player_frame {
                    if self.arena.frame(pframe).is_ok() {
                        let local_pos = self.world_pos_to_frame_local(pframe, start_pos);
                        let _ = self.arena.set_frame_position(pframe, local_pos);
                        let _ = self.arena.set_frame_direction(pframe, spawn_dir, 0.0);
                        let _ = self.arena.set_frame_on(pframe, 1);
                        let _ = self.arena.update_frame(pframe);
                    }
                }
                if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
                    if let Ok(base) = loader.content.actors.world.state_mut_inner(actor) {
                        base.set_pos(start_pos);
                        base.set_dir(spawn_dir);
                    }
                }

                self.restore_tram_collisions()?;
                self.gameplay_tick.register_mission_hostiles(start_pos[1]);
                if let Some(indicators) = self.indicators.as_mut() {
                    indicators
                        .player_set_lives(self.gameplay_tick.combat.player_health.max(0) as u32);
                }
            } else {
                effective_input.forward = 0.0;
                effective_input.backward = 0.0;
                effective_input.left = 0.0;
                effective_input.right = 0.0;
                effective_input.sprint_or_handbrake = false;
                effective_input.handbrake = false;
                effective_input.horn_pressed = false;
                effective_input.toggle_headlights = false;
                effective_input.crouch = false;
                effective_input.jump_pressed = false;
                effective_input.enter_exit_car_pressed = false;
                effective_input.fire_weapon = false;
                effective_input.fire_held = false;
                effective_input.aim_held = false;
                effective_input.reload_weapon = false;
                effective_input.use_medkit_pressed = false;
                effective_input.cycle_weapon_delta = 0;
                effective_input.toggle_sniper_scope_pressed = false;
                effective_input.siren_toggle_pressed = false;
                effective_input.turn_signal_delta = 0;
                effective_input.melee_block_held = false;
            }
        }

        if self.script_menu.blocks_player_input() || self.player_controls_locked()? {
            effective_input = GameplayInputState::default();
        }
        self.gameplay_tick.prev_input = std::mem::replace(
            &mut self.gameplay_tick.current_input,
            effective_input.clone(),
        );
        let input = &effective_input;
        self.reset_race_grid_if_requested()?;
        self.bind_chapter_inventory();
        let mut core = Pc24PrecisionState::run_owner(
            self,
            |session| &mut session.precision,
            |session| session.tick_gameplay_core(clamped_ms, dt_sec, &effective_input),
        )?;

        let control_car = self.player_controlled_car();
        let horn = effective_input.horn_pressed && control_car.is_some();
        self.player_action_events(self.resolve_gameplay_player_actor(), core.shot_fired, horn)?;

        // Light-cache evaluation and bounded base-block streaming each manage
        // their own `Pc24PrecisionState::run_owner` scope, so invoke them
        // outside `tick_gameplay_core` to avoid nested precision scopes.
        let light_cache_evaluated = self
            .tick_owned_light_cache(clamped_ms)
            .map(|outcome| outcome.evaluated)
            .unwrap_or(false);

        let stream_report = self
            .tick_base_blocks_in_session_bounded(
                core.player_pos,
                BASE_BLOCK_STREAM_RADIUS_M,
                Some(BASE_BLOCK_MAX_PER_TICK),
            )
            .unwrap_or_default();

        // Handle interactive headlights toggle (`L`) before city tick runs.
        if let Some(car) = control_car.filter(|_| input.toggle_headlights) {
            let want_lights = !self.headlights_active();
            self.gameplay_tick.city_tick.headlights_override = Some((car, want_lights));
        }

        // Sync raised `C_bridge` zones so ambient city traffic yields before open drawbridges.
        self.sync_raised_bridge_zones();

        // Living city AI tick (traffic cars, pedestrians, railways, drawbridges)
        // manages its own PC24 precision scope.
        let mut city_state = std::mem::take(&mut self.gameplay_tick.city_tick);
        let city_res = city_tick::tick_city_actors(self, &mut city_state, clamped_ms);
        self.gameplay_tick.city_tick = city_state;
        let mut city_tick_report = city_res?;

        // Live mission script tick (entity & detector scripts with graceful
        // per-actor frontier isolation). Suppressed during Racing Championship
        // so Fairplay story `mise06-autodrom` garage cutscenes never hijack the race.
        let seat_before_scripts = self.current_player_seat();
        let player_pos_before_scripts = self.game_inline.player_pos();
        let mission_scripts_report = if !self.run_story_scripts_this_tick() {
            // In story mode tick_script_indicators already owns this
            // step. A nested race suspends script timers, not the fade.
            if let Some(hud) = &mut self.indicators {
                hud.tick_fade(clamped_ms);
            }
            self.gameplay_tick
                .mission_scripts
                .pending_cutscene_commands
                .clear();
            self.gameplay_tick.mission_scripts.cutscene_playing_flag = false;
            MissionScriptTickReport::default()
        } else {
            let mut script_state = std::mem::take(&mut self.gameplay_tick.mission_scripts);
            let script_res = mission_script_tick::tick_mission_scripts_in_gameplay(
                self,
                &mut script_state,
                clamped_ms,
            );
            self.gameplay_tick.mission_scripts = script_state;
            script_res?
        };
        if let Some(round) = core.pending_shot.take() {
            self.commit_pending_shot(round)?;
        }
        self.begin_requested_race()?;

        // A script can move the player's car without changing the seat.
        let seat_changed = self.current_player_seat() != seat_before_scripts;
        if seat_changed
            || (self.gameplay_tick.in_car.is_some()
                && self.game_inline.player_pos() != player_pos_before_scripts)
        {
            Pc24PrecisionState::run_owner(
                self,
                |session| &mut session.precision,
                |session| {
                    if seat_changed {
                        // Match the visible lamps to the new seat before this
                        // frame is drawn, without advancing city traffic twice.
                        let mut city = std::mem::take(&mut session.gameplay_tick.city_tick);
                        city_tick_report.headlights_lit =
                            city_tick::tick_night_headlights(session, &mut city);
                        session.gameplay_tick.city_tick = city;
                    }
                    session.refresh_script_seat(&mut core)
                },
            )?;
        }

        city_tick_report.headlights_lit += self.tick_vehicle_lights(clamped_ms)?;

        // A script track can move the player after the locomotion pass.
        if self.gameplay_tick.in_car.is_none()
            && self.game_inline.player_pos() != player_pos_before_scripts
        {
            core.player_pos = self.game_inline.player_pos();
        }

        Pc24PrecisionState::run_owner(
            self,
            |session| &mut session.precision,
            |session| session.refresh_foot_sector(),
        )?;
        self.refresh_player_inventory()?;
        // Publish the prompt after scripts have armed or consumed actions
        // and updated the player's frame, including a scripted seat change.
        if !self.gameplay_tick.championship_results_open() {
            Pc24PrecisionState::run_owner(
                self,
                |session| &mut session.precision,
                |session| session.update_interaction_prompt(core.player_pos),
            );
        }

        // The script pass may have just moved the active camera. Read its
        // new pose before publishing this frame or updating the listener.
        if self.camera_runtime.mode() == crate::game_camera_begin::CAMERA_C_LOCK {
            if let Some((pos, target)) = Pc24PrecisionState::run_owner(
                self,
                |session| &mut session.precision,
                |session| session.active_locked_camera_pose(),
            )? {
                core.camera_pos = pos;
                core.camera_target = target;
            }
        }

        self.gameplay_tick.last_view =
            destruction::PlayerView::new(core.camera_pos, core.camera_target);

        // Synchronize RuntimeAudio listener pose and driving/footstep cues.
        let in_car = self.gameplay_tick.in_car.is_some();
        let (fwd_x, fwd_z) = self.gameplay_tick.player_yaw.sin_cos();
        let player_speed = self.game_inline.player_speed();
        let signed_speed = if in_car {
            self.gameplay_tick.car_speed_mps
        } else {
            player_speed
        };
        // A mission program can change seats or disable a car after input
        // dispatch. Do not replay a held key on the new driver or car.
        let driven_car = self.player_controlled_car();
        let controls_current = driven_car.is_some() && driven_car == control_car;
        let drive_out = core.drive_step.as_ref().filter(|_| controls_current);
        let cue_input = AudioCueInput {
            dt_s: dt_sec,
            in_car,
            engine_running: driven_car.is_some(),
            car_speed_mps: self.gameplay_tick.car_speed_mps,
            car_gear: self.gameplay_tick.car_gear,
            car_rpm_norm: self.gameplay_tick.car_rpm,
            engine_load: drive_out.map_or(0.0, |d| d.engine_load),
            clutch_engagement: drive_out.map_or(1.0, |d| d.clutch_engagement),
            just_shifted: drive_out.is_some_and(|d| d.just_shifted),
            skid_intensity: drive_out.map_or(0.0, |d| d.skid_intensity),
            brake_input: if controls_current {
                clamp01(effective_input.backward)
            } else {
                0.0
            },
            handbrake: controls_current
                && (effective_input.sprint_or_handbrake || effective_input.handbrake),
            horn_pressed: controls_current && horn,
            on_foot_speed_mps: if in_car { 0.0 } else { player_speed },
            player_pos: core.player_pos,
            player_velocity: [fwd_x * signed_speed, 0.0, fwd_z * signed_speed],
            camera_pos: core.camera_pos,
            camera_target: core.camera_target,
            master_volume: 1.0,
        };
        self.sample_script_guidance();
        let (nearest_traffic, nearest_tram, pursuer_dist) =
            self.compute_spatial_audio_distances(core.player_pos);
        let siren = self.gameplay_tick.police_siren_active();
        let mut audio_bridge = std::mem::take(&mut self.gameplay_tick.audio_bridge);
        audio_bridge.set_siren(siren);
        audio_bridge.set_spatial_distances(nearest_traffic, nearest_tram, pursuer_dist);
        if core.shot_fired {
            audio_bridge.trigger_gunshot();
        }
        let _ = sync_gameplay_audio(self, &mut audio_bridge, &cue_input);
        self.gameplay_tick.audio_bridge = audio_bridge;

        let car_speed_kmh = self.gameplay_tick.car_speed_mps.abs() * 3.6;

        let player_yaw = self.gameplay_tick.player_yaw;
        let in_taxi = in_car && self.is_driven_car_taxi();
        let taxi_ev = self
            .gameplay_tick
            .freeride_economy
            .tick_taxi_loop_authentic(
                clamped_ms,
                core.player_pos,
                player_yaw,
                in_taxi,
                car_speed_kmh,
            );
        if let Some(hint) = taxi_ev.hint {
            if self.gameplay_tick.city_service_prompt.is_none()
                && !self.gameplay_tick.combat.game_over
                && (in_taxi
                    || (in_car
                        && self.gameplay_tick.freeride_economy.distance_to_waypoint_m <= 28.0))
            {
                self.gameplay_tick.city_service_prompt = Some(hint.to_string());
            }
        }

        // Keep combat targets synced with newly ticked pedestrians.
        self.sync_combat_targets();

        Ok(GameTickReport {
            tick_count: self.gameplay_tick.tick_count,
            dt_ms: clamped_ms,
            player_pos: core.player_pos,
            player_yaw: self.gameplay_tick.player_yaw,
            in_car,
            car_speed_kmh,
            car_gear: self.gameplay_tick.car_gear,
            speed_limiter_enabled: self.gameplay_tick.speed_limiter_enabled,
            camera_pos: core.camera_pos,
            camera_target: core.camera_target,
            streamed_blocks_activated: stream_report.blocks_activated,
            streamed_models_spawned: stream_report.models_spawned,
            player_anim_ticked: core.player_anim_ticked,
            rmorf_entries: core.rmorf_entries,
            debris_active: core.debris_active,
            light_cache_evaluated,
            city_tick: city_tick_report,
            mission_scripts: mission_scripts_report,
            shots_fired: self.gameplay_tick.combat.shots_fired,
            hits_landed: self.gameplay_tick.combat.hits_landed,
            enemies_defeated: self.gameplay_tick.combat.enemies_defeated,
            cash_usd: self.gameplay_tick.freeride_economy.cash_usd,
            fares_completed: self.gameplay_tick.freeride_economy.fares_completed,
            fines_paid: self.gameplay_tick.freeride_economy.fines_paid,
            game_over: self.gameplay_tick.combat.game_over,
            on_foot_speed_mps: cue_input.on_foot_speed_mps,
            skid_intensity: cue_input.skid_intensity,
            just_shifted: cue_input.just_shifted,
            engine_load: cue_input.engine_load,
            clutch_engagement: cue_input.clutch_engagement,
            audio_input: cue_input,
        })
    }

    fn tick_gameplay_core(
        &mut self,
        dt_ms: u32,
        dt_sec: f32,
        input: &GameplayInputState,
    ) -> Result<CoreTickOutput, String> {
        self.gameplay_tick.recent_explosion_pos = None;
        self.gameplay_tick.city_service_prompt = None;
        let scene = self
            .scene()
            .map_err(|error| format!("tick_gameplay scene: {error:?}"))?;
        let active_camera = match scene {
            Some(scene_key) => self
                .arena
                .scene_active_camera(scene_key)
                .map_err(|error| format!("tick_gameplay active camera: {error:?}"))?,
            None => None,
        };
        let primary_sector = match scene {
            Some(scene_key) => self
                .arena
                .scene_primary_sector(scene_key)
                .ok()
                .map(|sector| sector.frame()),
            None => None,
        };

        let player_actor = self.resolve_gameplay_player_actor();
        let player_frame = self.resolve_gameplay_player_frame(player_actor);

        let is_first_tick = !self.gameplay_tick.initialized_from_scene;
        if is_first_tick {
            self.initialize_gameplay_from_scene(scene, active_camera, player_actor, player_frame)?;
        }

        // Advance counters and decay transient crash-shake / hit-flash timers.
        self.gameplay_tick.tick_count = self.gameplay_tick.tick_count.saturating_add(1);
        self.gameplay_tick.elapsed_ms = self
            .gameplay_tick
            .elapsed_ms
            .saturating_add(u64::from(dt_ms));
        self.gameplay_tick.crash_shake_ms = self.gameplay_tick.crash_shake_ms.saturating_sub(dt_ms);
        if self.gameplay_tick.crash_shake_ms == 0 {
            self.gameplay_tick.crash_shake_intensity = 0.0;
        }
        self.gameplay_tick.crosshair_hit_flash_ms = self
            .gameplay_tick
            .crosshair_hit_flash_ms
            .saturating_sub(dt_ms);
        self.gameplay_tick.tick_world_decals(dt_ms);
        self.tick_car_entry_transition(dt_ms);
        self.tick_carjacked_drivers(dt_ms, dt_sec);

        if self.gameplay_tick.championship_results_open() {
            self.gameplay_tick.combat.tick_status_toast(dt_ms);
            return self.hold_race_results(active_camera, primary_sector, dt_sec);
        }

        let ctx = tick_pipeline::TickContext {
            scene,
            active_camera,
            primary_sector,
            player_actor,
            player_frame,
            is_first_tick,
        };

        let interact = self.tick_stage_doors_and_interact(&ctx, dt_ms, input)?;
        let mut loco = self.tick_stage_locomotion(&ctx, dt_ms, dt_sec, input)?;
        let Some(vw) = self.tick_stage_vehicle_and_world_weather(dt_ms, input, &loco)? else {
            self.gameplay_tick.combat.tick_status_toast(dt_ms);
            return self.hold_race_results(active_camera, primary_sector, dt_sec);
        };
        let combat = self.tick_stage_combat_and_explosions(
            &ctx,
            dt_ms,
            dt_sec,
            input,
            &interact,
            loco.player_pos,
            vw.in_car_now,
        )?;
        self.tick_stage_hostiles_and_police(
            &ctx,
            dt_ms,
            dt_sec,
            &interact,
            loco.player_pos,
            &vw,
            &combat,
        )?;
        self.tick_stage_world_fx_and_services(
            &ctx,
            dt_ms,
            dt_sec,
            input,
            loco.player_pos,
            &vw,
            &combat,
            &mut loco.player_anim_ticked,
        )?;
        self.tick_stage_camera_and_sync(&ctx, dt_ms, dt_sec, &interact, loco, combat)
    }

    fn query_ground_hit_y(&self, pos: [f32; 3]) -> Option<f32> {
        query_ground_hit_y_in_collision(&self.collision, pos)
    }

    fn query_ground_height(&self, pos: [f32; 3]) -> f32 {
        query_ground_height_in_collision(&self.collision, pos)
    }

    fn raycast_static_fraction(&self, from: [f32; 3], to: [f32; 3]) -> Option<f32> {
        raycast_static_fraction_in_collision(&self.collision, from, to, 0)
    }

    fn has_static_line_of_sight(&self, from_ground_pos: [f32; 3], target_xz: [f32; 2]) -> bool {
        has_static_line_of_sight_in_collision(&self.collision, from_ground_pos, target_xz)
    }

    /// Convert a world-space position into the parent-local coordinate space of `frame`
    /// so `set_frame_position` places `frame` accurately even under translated, rotated,
    /// or scaled parent frames.
    fn world_pos_to_frame_local(&mut self, frame: FrameKey, world_pos: [f32; 3]) -> [f32; 3] {
        let Some(parent_key) = self.arena.links(frame).ok().and_then(|l| l.parent) else {
            return flush_vec3(world_pos);
        };
        let Ok(parent_world) = self.arena.world_matrix(parent_key) else {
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

    /// Case-insensitive scene-graph search for a named frame.
    fn find_scene_frame_ci(&self, target_name: &str) -> Option<FrameKey> {
        let scene_key = self.scene().ok().flatten()?;
        let mut stack = vec![scene_key.root()];
        if let Ok(scene) = self.arena.scene(scene_key) {
            for &sector in &scene.sectors {
                stack.push(sector.frame());
            }
        }
        if let Ok(Some(cam)) = self.arena.scene_active_camera(scene_key) {
            stack.push(cam.frame());
        }

        let mut visited = std::collections::HashSet::<u32>::new();
        while let Some(key) = stack.pop() {
            if !visited.insert(key.0) || visited.len() > MAX_LOOKUP_VISITS {
                continue;
            }
            if let Ok(links) = self.arena.links(key) {
                if let Some(child) = links.child {
                    stack.push(child);
                }
                if let Some(next) = links.next {
                    stack.push(next);
                }
            }
            let raw = self.arena.frame_name_or_empty(key).unwrap_or(&[]);
            let trimmed = trim_nul_bytes(raw);
            if std::str::from_utf8(trimmed)
                .is_ok_and(|name| name.trim().eq_ignore_ascii_case(target_name))
            {
                return Some(key);
            }
        }
        None
    }

    fn frame_world_or_local_pos(&self, key: FrameKey) -> Option<[f32; 3]> {
        let state = self.arena.state(key).ok()?;
        let world = [
            state.world.elements[12],
            state.world.elements[13],
            state.world.elements[14],
        ];
        let local = [
            state.local.elements[12],
            state.local.elements[13],
            state.local.elements[14],
        ];
        let is_finite = |v: [f32; 3]| v.iter().all(|c| c.is_finite());
        let is_nonzero = |v: [f32; 3]| v[0] * v[0] + v[1] * v[1] + v[2] * v[2] > 1e-8;
        if is_finite(world) && (is_nonzero(world) || !is_nonzero(local)) {
            Some(world)
        } else if is_finite(local) {
            Some(local)
        } else {
            None
        }
    }

    /// Zero-leak host teardown for interactive gameplay tick state:
    /// detaches any attached 3D weapon model, stops and detaches any animation
    /// bound on Tommy's model, restores Tommy's pre-car parent frame and
    /// visibility if currently seated in a vehicle, releases caller references
    /// on loaded idle/walk animation sets, and resets `self.gameplay_tick` to
    /// its default state.
    pub fn release_gameplay_tick_host(&mut self) -> Result<(), String> {
        self.finish_failed_mission_garage()?;
        self.release_script_drives()?;
        self.release_script_presentation()?;
        // Release cutscene recorder animation sets and restore saved transforms
        // BEFORE releasing gameplay animation caches so zero_leaks=true holds.
        crate::session_cutscene_host::release_session_cutscene_host(self);

        self.restore_car_entry_transition();
        self.restore_carjacked_drivers();
        self.restore_pumper_dirs();
        self.restore_cracked_glass_frames();
        self.detach_carcyclopedia_car_model();
        self.release_garage_spawned_car();
        self.detach_equipped_weapon_mesh()?;
        self.release_police_roadblocks();
        self.gameplay_tick.police.reset();
        self.release_hostile_visuals();
        self.release_dropped_weapons();
        self.restore_active_doors();
        self.cancel_lockpick();
        self.restore_vehicle_damage()?;
        self.restore_vehicle_deform_backups();
        self.restore_punctured_wheels();
        self.restore_shattered_glass_frames();
        self.reset_lip_sync_state();

        let player_actor = self.resolve_gameplay_player_actor();
        let player_frame = self.resolve_gameplay_player_frame(player_actor);

        if let Some(pframe) = player_frame {
            if self.gameplay_tick.active_player_anim_kind != ANIM_KIND_NONE
                || self.gameplay_tick.player_anim_blender.active_key.is_some()
                || self.gameplay_tick.player_anim_blender.slot_sets[0].is_some()
                || self.gameplay_tick.player_anim_blender.slot_sets[1].is_some()
            {
                if self
                    .arena
                    .state(pframe)
                    .is_ok_and(|st| st.kind == FrameKind::Model)
                    && self.arena.model(ModelKey(pframe)).is_ok()
                {
                    let model = ModelKey(pframe);
                    for slot in [0u32, 1u32] {
                        let _ = self.arena.stop_original_model_animation(model, slot);
                        let _ = self
                            .arena
                            .set_model_animation_set_host(model, None, slot, 0.0, 0);
                    }
                }
                self.gameplay_tick.active_player_anim_kind = ANIM_KIND_NONE;
            }

            if self.gameplay_tick.in_car.is_some()
                || self.gameplay_tick.player_pre_car_parent.is_some()
            {
                let primary_sector = self
                    .scene()
                    .ok()
                    .flatten()
                    .and_then(|s| self.arena.scene_primary_sector(s).ok())
                    .map(|sector| sector.frame());
                let restore_parent = self
                    .gameplay_tick
                    .player_pre_car_parent
                    .take()
                    .filter(|&parent| self.arena.frame(parent).is_ok())
                    .or(primary_sector);
                let _ = self.arena.link_frame(pframe, restore_parent, 0);
                let _ = self.arena.set_frame_on(pframe, 1);
                let _ = self.arena.update_frame(pframe);

                let _ = self.leave_gameplay_seat(player_actor);
            }

            if self.gameplay_tick.in_tram.is_some()
                || self.gameplay_tick.player_pre_tram_parent.is_some()
            {
                let primary_sector = self
                    .scene()
                    .ok()
                    .flatten()
                    .and_then(|s| self.arena.scene_primary_sector(s).ok())
                    .map(|sector| sector.frame());
                let restore_parent = self
                    .gameplay_tick
                    .player_pre_tram_parent
                    .take()
                    .filter(|&parent| self.arena.frame(parent).is_ok())
                    .or(primary_sector);
                let _ = self.arena.link_frame(pframe, restore_parent, 0);
                let _ = self.arena.set_frame_on(pframe, 1);
                let _ = self.arena.update_frame(pframe);
                self.gameplay_tick.in_tram = None;
                self.gameplay_tick.in_tram_frame = None;
            }
        }

        if let Some(loader) = &mut self.loader {
            self.gameplay_tick
                .discard_tram_rider(&mut loader.content.actors.world);
        }
        self.gameplay_tick.player_anim_blender.reset();
        self.restore_saved_brake_lights();

        for (child, bits) in self.gameplay_tick.saved_player_callback_flags.drain(..) {
            if self.arena.frame(child).is_ok() {
                let _ = self.arena.graph.change_flags(child, 0, bits);
            }
        }

        self.release_race_drivers()?;
        let cached_keys: Vec<AnimationSetKey> = self
            .gameplay_tick
            .player_anim_cache
            .drain_loaded_keys()
            .collect();
        let mut released_cache_keys = Vec::with_capacity(cached_keys.len());
        for key in cached_keys {
            if let Err(error) = self.arena.animation_sets_mut().release(key) {
                return Err(format!(
                    "gameplay_tick cached I3D_animation_set::Release: {error:?}"
                ));
            }
            released_cache_keys.push(key);
        }

        if let Some(idle_key) = self.gameplay_tick.player_idle_anim_set.take() {
            if !released_cache_keys.contains(&idle_key) {
                if let Err(error) = self.arena.animation_sets_mut().release(idle_key) {
                    self.gameplay_tick.player_idle_anim_set = Some(idle_key);
                    return Err(format!(
                        "gameplay_tick idle I3D_animation_set::Release: {error:?}"
                    ));
                }
                released_cache_keys.push(idle_key);
            }
        }
        if let Some(walk_key) = self.gameplay_tick.player_walk_anim_set.take() {
            if !released_cache_keys.contains(&walk_key) {
                if let Err(error) = self.arena.animation_sets_mut().release(walk_key) {
                    self.gameplay_tick.player_walk_anim_set = Some(walk_key);
                    return Err(format!(
                        "gameplay_tick walk I3D_animation_set::Release: {error:?}"
                    ));
                }
            }
        }

        let mut city_state = std::mem::take(&mut self.gameplay_tick.city_tick);
        city_tick::release_city_tick_state(self, &mut city_state);

        let mut script_state = std::mem::take(&mut self.gameplay_tick.mission_scripts);
        mission_script_tick::release_mission_script_tick_state(self, &mut script_state);
        // The legacy script release has no error channel. Retry only the
        // remaining registrations here, before the actors or grid go away.
        if let Some(loader) = &mut self.loader {
            loader
                .content
                .actors
                .world
                .release_detector_collisions(&mut self.collision)?;
        }
        self.release_script_vehicle_seats()?;

        let mut audio_bridge = std::mem::take(&mut self.gameplay_tick.audio_bridge);
        if let Err(error) = release_gameplay_audio_bridge(self, &mut audio_bridge) {
            self.gameplay_tick.audio_bridge = audio_bridge;
            return Err(error);
        }

        self.gameplay_tick.grenade_explosions.clear();
        self.gameplay_tick.hostile_ai.clear();
        self.gameplay_tick.native_ai.clear();
        self.restore_sniper_scope_fov();
        self.gameplay_tick = GameplaySessionState::default();
        Ok(())
    }

    /// Restores the saved camera FOV if sniper scope zoom was active and clears
    /// scope state cleanly.
    fn restore_sniper_scope_fov(&mut self) {
        self.gameplay_tick.sniper_scope_active = false;
        if let Some((saved_cam, saved_fov)) = self.gameplay_tick.sniper_saved_fov.take() {
            let _ = self.arena.camera_set_fov(saved_cam, saved_fov);
        }
    }

    /// Snapshot the loaded scene with a user-configured draw-distance multiplier
    /// (`0.75`, `1.0`, or `1.5`).
    pub fn snapshot_loaded_scene_with_draw_distance(
        &mut self,
        target: [u32; 2],
        sequence: &mut crate::scene_render::SceneSnapshotSequence,
        draw_distance_multiplier: f32,
    ) -> Result<crate::scene_render::CanonicalSceneSnapshot, String> {
        self.global_program_source_admission()?;
        if target.contains(&0) || target.iter().any(|&v| v > 8192) {
            return Err("mission snapshot viewport outside supported range".into());
        }
        let number = sequence.next_number()?;
        Pc24PrecisionState::run_owner(
            self,
            |session| &mut session.precision,
            |session| {
                let scene = session
                    .scene()
                    .map_err(|error| format!("mission snapshot scene: {error:?}"))?
                    .ok_or("mission snapshot Scene unavailable")?;
                session
                    .resources
                    .set_viewport(
                        &session.arena,
                        scene,
                        [0, 0, target[0] as i32, target[1] as i32],
                    )
                    .map_err(|error| format!("mission snapshot viewport: {error:?}"))?;
                let camera = session
                    .arena
                    .scene_active_camera(scene)
                    .map_err(|error| format!("mission snapshot camera: {error:?}"))?
                    .ok_or("mission snapshot active camera unavailable")?;
                session
                    .arena
                    .camera_set_aspect_ratio(camera, target[0] as f32 / target[1] as f32)
                    .map_err(|error| format!("mission snapshot aspect: {error:?}"))?;
                let viewport = session
                    .resources
                    .construction(scene)
                    .and_then(|construction| construction.viewport_projection)
                    .ok_or("mission snapshot canonical viewport unavailable")?;
                let mut snapshot = crate::scene_render::snapshot_scene_with_draw_distance(
                    &mut session.arena,
                    scene,
                    viewport,
                    target,
                    number,
                    draw_distance_multiplier,
                )?;
                session.shade_vehicle_wrecks(&mut snapshot);
                Ok(snapshot)
            },
        )
    }
}

#[cfg(test)]
#[path = "session_game_tick/inline_tests.rs"]
pub(super) mod tests;
