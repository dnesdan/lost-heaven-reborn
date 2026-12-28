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
use crate::actor_world::{ActorSource, ActorVtable};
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
    step_vehicle_drive_with_input, sync_gameplay_audio, wheel_local_rotation_quat, AudioCueInput,
    GameplayAudioBridge, VehicleDriveInput, VehicleDriveParams, VehicleDriveState,
    VehicleDriveStepOutput,
};
use crate::visual_resources::MeshLevelKey;
use crate::weapon_models;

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
#[path = "session_game_tick/human_animation.rs"]
mod human_animation;
#[path = "session_game_tick/human_damage.rs"]
pub(super) mod human_damage;
#[path = "session_game_tick/human_target.rs"]
mod human_target;
#[path = "session_game_tick/navigation.rs"]
mod navigation;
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
const BASE_BLOCK_STREAM_RADIUS_M: f32 = 170.0;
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

/// Pristine original vertex position backup per deformed vehicle `MeshLevelKey`,
/// keyed by `(level.arena(), level.slot())`, restored verbatim on retry and
/// `release_gameplay_tick_host`.
type VehicleDeformEntry = (MeshLevelKey, Vec<[f32; 3]>);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VehicleDeformBackup {
    entries: BTreeMap<(u64, u32), VehicleDeformEntry>,
}

impl VehicleDeformBackup {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn get(&self, level: MeshLevelKey) -> Option<&[[f32; 3]]> {
        self.entries
            .get(&(level.arena(), level.slot()))
            .map(|(_, verts)| verts.as_slice())
    }

    pub fn get_or_insert_with<F>(&mut self, level: MeshLevelKey, build: F) -> &[[f32; 3]]
    where
        F: FnOnce() -> Vec<[f32; 3]>,
    {
        &self
            .entries
            .entry((level.arena(), level.slot()))
            .or_insert_with(|| (level, build()))
            .1
    }

    pub fn drain_all(&mut self) -> impl Iterator<Item = (MeshLevelKey, Vec<[f32; 3]>)> + '_ {
        std::mem::take(&mut self.entries).into_values()
    }
}

/// One 3D tumbling glass shard particle spawned when a vehicle windshield/window
/// or scene glass frame shatters from a heavy crash or gunfire.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassShardParticle {
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub rot_angle: f32,
    pub rot_vel: f32,
    pub half_size: f32,
    pub age_ms: u32,
    pub lifetime_ms: u32,
}

/// Stable host combat ID for the remaining steamship controller.
const PARNIK_GUARD_HOSTILE_ID: u32 = 102;
/// Combat target ID namespace boundaries shared across hitscan, melee, and sync.
const PEDESTRIAN_TARGET_ID_BASE: u32 = 1_000;
const PEDESTRIAN_TARGET_RADIUS_M: f32 = 1.0;
const CHAPTER_ENEMY_TARGET_ID_BASE: u32 = 100_000;
const HOSTILE_AI_TARGET_ID_BASE: u32 = 200_000;
const HOSTILE_AI_TARGET_ID_END: u32 = 1_000_000;

/// Lightweight ammo state for one carried weapon slot (firearm, melee, or throwable).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeaponSlotState {
    pub label: &'static str,
    pub loaded: u16,
    pub reserve: u16,
    pub mag_size: u16,
    pub cooldown_ms: u32,
    pub is_throwable: bool,
}

/// Lightweight player weapon inventory and holster state for live gameplay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveWeaponInventory {
    pub slots: [WeaponSlotState; 6],
    /// Exact carried items backing the six shortcuts when the VM owns them.
    /// The standalone host inventory has no actor items.
    pub inventory_items: [Option<u16>; 6],
    /// Bitmask of unlocked `GAMEITEM_*` weapons across the 15-weapon Mafia 1 arsenal.
    pub unlocked_weapons_mask: u32,
    /// Active retail `GAMEITEM_*` ID assigned to each of the 6 quick slots.
    pub slot_item_ids: [u16; 6],
    /// Per-item `(loaded, reserve)` ammo indexed by `MAFIA_WEAPON_SPECS` position,
    /// preserving remaining ammunition across same-slot weapon cycling.
    pub item_ammo: [Option<(u16, u16)>; 15],
    /// Selected family (pistol, long gun, shotgun, melee, Molotov, grenade).
    pub active_slot: usize,
    /// `true` when holstered (`POUZDRO`), `false` when drawn.
    pub holstered: bool,
}

impl Default for LiveWeaponInventory {
    fn default() -> Self {
        Self {
            inventory_items: [None; 6],
            unlocked_weapons_mask: crate::combat_gameplay::DEFAULT_UNLOCKED_WEAPONS_MASK,
            slot_item_ids: [
                crate::combat_gameplay::GAMEITEM_COLT_1911,
                crate::combat_gameplay::GAMEITEM_THOMPSON_1928,
                crate::combat_gameplay::GAMEITEM_PUMP_SHOTGUN,
                crate::combat_gameplay::GAMEITEM_BASEBALL_BAT,
                crate::combat_gameplay::GAMEITEM_MOLOTOV,
                crate::combat_gameplay::GAMEITEM_FRAG_GRENADE,
            ],
            item_ammo: [None; 15],
            slots: [
                WeaponSlotState {
                    label: "COLT 1911",
                    loaded: 7,
                    reserve: 42,
                    mag_size: 7,
                    cooldown_ms: crate::combat_gameplay::COLT_FIRE_COOLDOWN_MS,
                    is_throwable: false,
                },
                WeaponSlotState {
                    label: "THOMPSON 1928",
                    loaded: 50,
                    reserve: 150,
                    mag_size: 50,
                    cooldown_ms: crate::combat_gameplay::THOMPSON_FIRE_COOLDOWN_MS,
                    is_throwable: false,
                },
                WeaponSlotState {
                    label: "PUMP SHOTGUN",
                    loaded: 8,
                    reserve: 32,
                    mag_size: 8,
                    cooldown_ms: crate::combat_gameplay::SHOTGUN_FIRE_COOLDOWN_MS,
                    is_throwable: false,
                },
                WeaponSlotState {
                    label: "BASEBALLKA",
                    loaded: 0,
                    reserve: 0,
                    mag_size: 0,
                    cooldown_ms: crate::combat_gameplay::BAT_SWING_COOLDOWN_MS,
                    is_throwable: false,
                },
                WeaponSlotState {
                    label: crate::combat_gameplay::MOLOTOV_LABEL,
                    loaded: crate::combat_gameplay::MOLOTOV_INITIAL_AMMO as u16,
                    reserve: 0,
                    mag_size: crate::combat_gameplay::MOLOTOV_INITIAL_AMMO as u16,
                    cooldown_ms: crate::combat_gameplay::MOLOTOV_COOLDOWN_MS,
                    is_throwable: true,
                },
                WeaponSlotState {
                    label: crate::combat_gameplay::GRENADE_LABEL,
                    loaded: crate::combat_gameplay::GRENADE_INITIAL_AMMO as u16,
                    reserve: 0,
                    mag_size: crate::combat_gameplay::GRENADE_INITIAL_AMMO as u16,
                    cooldown_ms: crate::combat_gameplay::GRENADE_COOLDOWN_MS,
                    is_throwable: true,
                },
            ],
            active_slot: 0,
            holstered: true,
        }
    }
}

impl LiveWeaponInventory {
    /// Return the currently selected weapon slot.
    pub fn active(&self) -> &WeaponSlotState {
        let idx = self.active_slot.min(self.slots.len() - 1);
        &self.slots[idx]
    }

    /// Returns the active retail `GAMEITEM_*` ID for the selected slot.
    pub fn active_item_id(&self) -> u16 {
        let idx = self.active_slot.min(self.slots.len() - 1);
        self.inventory_items[idx].unwrap_or(self.slot_item_ids[idx])
    }

    /// Returns the [`crate::combat_gameplay::MafiaWeaponSpec`] for the currently active weapon.
    pub fn active_spec(&self) -> Option<&'static crate::combat_gameplay::MafiaWeaponSpec> {
        crate::combat_gameplay::mafia_weapon_spec(self.active_item_id())
    }

    /// Returns `true` when the active weapon has an optical scope (`ITEMF_SCOPE`, Mosin-Nagant).
    pub fn active_has_scope(&self) -> bool {
        self.active_spec().is_some_and(|spec| spec.has_scope)
    }

    /// Returns `true` when the active weapon is a rifle (Springfield or Mosin-Nagant).
    pub fn active_is_rifle(&self) -> bool {
        self.active_spec()
            .is_some_and(|spec| spec.kind == crate::combat_gameplay::MafiaWeaponKind::Rifle)
    }

    /// Returns `true` when `item_id` is unlocked in `unlocked_weapons_mask`.
    pub const fn is_weapon_unlocked(&self, item_id: u16) -> bool {
        (self.unlocked_weapons_mask & crate::combat_gameplay::weapon_unlock_bit(item_id)) != 0
    }

    /// Unlocks `item_id`, assigns it to its quick slot, draws it, and updates
    /// label/ammo/fire-rate metadata.
    pub fn equip_item_id(&mut self, item_id: u16, refill_ammo: bool) -> bool {
        let Some(spec_idx) = crate::combat_gameplay::mafia_weapon_spec_index(item_id) else {
            return false;
        };
        let spec = &crate::combat_gameplay::MAFIA_WEAPON_SPECS[spec_idx];
        let slot_idx = spec.slot_index.min(self.slots.len() - 1);
        let prev_item_id = self.slot_item_ids[slot_idx];
        let changed_item = prev_item_id != item_id;
        if changed_item {
            if let Some(prev_idx) = crate::combat_gameplay::mafia_weapon_spec_index(prev_item_id) {
                let prev_entry = &self.slots[slot_idx];
                self.item_ammo[prev_idx] = Some((prev_entry.loaded, prev_entry.reserve));
            }
        }
        let was_unlocked = self.is_weapon_unlocked(item_id);
        self.unlocked_weapons_mask |= crate::combat_gameplay::weapon_unlock_bit(item_id);
        self.slot_item_ids[slot_idx] = item_id;
        self.active_slot = slot_idx;
        self.holstered = false;

        let saved_ammo = self.item_ammo[spec_idx];
        let entry = &mut self.slots[slot_idx];
        entry.label = spec.hud_label;
        entry.cooldown_ms = spec.cooldown_ms;
        entry.is_throwable = spec.kind == crate::combat_gameplay::MafiaWeaponKind::Thrown;

        match spec.kind {
            crate::combat_gameplay::MafiaWeaponKind::Melee => {
                entry.loaded = 0;
                entry.reserve = 0;
                entry.mag_size = 0;
            }
            crate::combat_gameplay::MafiaWeaponKind::Thrown => {
                let cap = if item_id == crate::combat_gameplay::GAMEITEM_MOLOTOV {
                    crate::combat_gameplay::MOLOTOV_MAX_AMMO
                } else {
                    crate::combat_gameplay::GRENADE_MAX_AMMO
                }
                .min(u32::from(u16::MAX)) as u16;
                entry.mag_size = cap;
                entry.reserve = 0;
                if refill_ammo {
                    entry.loaded = cap;
                } else if changed_item {
                    if let Some((saved_loaded, _)) = saved_ammo {
                        entry.loaded = saved_loaded.min(cap);
                    } else if !was_unlocked || saved_ammo.is_none() {
                        entry.loaded = (spec.mag_size.min(u32::from(u16::MAX)) as u16).min(cap);
                    }
                }
            }
            crate::combat_gameplay::MafiaWeaponKind::Pistol
            | crate::combat_gameplay::MafiaWeaponKind::Smg
            | crate::combat_gameplay::MafiaWeaponKind::Shotgun
            | crate::combat_gameplay::MafiaWeaponKind::Rifle => {
                let mag = spec.mag_size.min(u32::from(u16::MAX)) as u16;
                let res = spec.max_reserve.min(u32::from(u16::MAX)) as u16;
                entry.mag_size = mag;
                if refill_ammo {
                    entry.loaded = mag;
                    entry.reserve = res;
                } else if changed_item {
                    if let Some((saved_loaded, saved_reserve)) = saved_ammo {
                        entry.loaded = saved_loaded.min(mag);
                        entry.reserve = saved_reserve.min(res);
                    } else {
                        entry.loaded = mag;
                        entry.reserve = res;
                    }
                } else if !was_unlocked && saved_ammo.is_none() {
                    entry.loaded = mag;
                    entry.reserve = res;
                }
            }
        }
        self.item_ammo[spec_idx] = Some((entry.loaded, entry.reserve));
        true
    }

    /// Cycles across all unlocked `GAMEITEM_*` weapons in deterministic arsenal order
    /// (`[` / `]` / mouse wheel), equipping and returning the newly active `item_id`.
    pub fn cycle_owned_weapon(&mut self, delta: i8) -> Option<u16> {
        let mut owned = [0u16; 15];
        let mut count = 0usize;
        for spec in &crate::combat_gameplay::MAFIA_WEAPON_SPECS {
            if self.is_weapon_unlocked(spec.item_id) {
                owned[count] = spec.item_id;
                count += 1;
            }
        }
        if count == 0 {
            return None;
        }
        let step = if delta == 0 {
            1isize
        } else {
            isize::from(delta)
        };
        let current_id = self.active_item_id();
        let next_idx = if self.holstered {
            if step >= 0 {
                0
            } else {
                count - 1
            }
        } else if let Some(pos) = owned[..count].iter().position(|&id| id == current_id) {
            (pos as isize + step).rem_euclid(count as isize) as usize
        } else {
            0
        };
        let next_id = owned[next_idx];
        self.equip_item_id(next_id, false);
        Some(next_id)
    }

    /// Projects this live inventory into a [`crate::combat_gameplay::WeaponLoadout`]
    /// for city services such as Yellow Pete's Gunshop.
    pub fn to_weapon_loadout(self) -> crate::combat_gameplay::WeaponLoadout {
        let mut loadout = crate::combat_gameplay::WeaponLoadout::default();
        loadout.active_slot = self.active_slot.min(loadout.slots.len() - 1);
        loadout.holstered = self.holstered;
        loadout.unlocked_weapons_mask = self.unlocked_weapons_mask;
        loadout.slot_item_ids = self.slot_item_ids;
        loadout.item_ammo = self.item_ammo;
        for (dst, src) in loadout.slots.iter_mut().zip(self.slots.iter()) {
            dst.label = src.label;
            dst.loaded = u32::from(src.loaded);
            dst.reserve = u32::from(src.reserve);
            dst.cooldown_ms = src.cooldown_ms;
        }
        loadout
    }

    /// Synchronizes unlocked arsenal, slot assignments, and ammo back from a
    /// [`crate::combat_gameplay::WeaponLoadout`] after a gunshop purchase.
    pub fn sync_from_weapon_loadout(&mut self, loadout: &crate::combat_gameplay::WeaponLoadout) {
        self.active_slot = loadout.active_slot.min(self.slots.len() - 1);
        self.holstered = loadout.holstered;
        self.unlocked_weapons_mask = loadout.unlocked_weapons_mask;
        self.slot_item_ids = loadout.slot_item_ids;
        self.item_ammo = loadout.item_ammo;
        for (idx, (dst, src)) in self.slots.iter_mut().zip(loadout.slots.iter()).enumerate() {
            dst.label = src.label;
            dst.loaded = src.loaded.min(u32::from(u16::MAX)) as u16;
            dst.reserve = src.reserve.min(u32::from(u16::MAX)) as u16;
            dst.cooldown_ms = src.cooldown_ms;
            if let Some(spec) = crate::combat_gameplay::mafia_weapon_spec(self.slot_item_ids[idx]) {
                dst.is_throwable = spec.kind == crate::combat_gameplay::MafiaWeaponKind::Thrown;
                dst.mag_size = match spec.kind {
                    crate::combat_gameplay::MafiaWeaponKind::Melee => 0,
                    crate::combat_gameplay::MafiaWeaponKind::Thrown => {
                        if spec.item_id == crate::combat_gameplay::GAMEITEM_MOLOTOV {
                            crate::combat_gameplay::MOLOTOV_MAX_AMMO as u16
                        } else {
                            crate::combat_gameplay::GRENADE_MAX_AMMO as u16
                        }
                    }
                    _ => spec.mag_size.min(u32::from(u16::MAX)) as u16,
                };
            }
        }
    }

    /// Select a 1-based weapon slot (`1` = Colt 1911, `2` = Thompson 1928,
    /// `3` = Pump Shotgun, `4` = Baseball Bat, `5` = Molotov, `6` = Frag Grenade)
    /// and draw it.
    pub fn select_and_draw(&mut self, slot_1_based: u8) {
        if let Some(idx) = usize::from(slot_1_based).checked_sub(1) {
            if idx < self.slots.len() {
                self.active_slot = idx;
                self.holstered = false;
            }
        }
    }

    /// Toggle between holstered (`POUZDRO`) and drawn.
    pub fn toggle_holster(&mut self) {
        self.holstered = !self.holstered;
    }

    /// Returns `true` when the active weapon is drawn and ready to fire, swing, or throw.
    pub fn can_fire_now(&self) -> bool {
        !self.holstered
            && (crate::combat_gameplay::is_melee_slot(self.active_slot) || self.active().loaded > 0)
    }

    /// Returns `true` when the active firearm is drawn, below magazine capacity,
    /// and has reserve ammunition available.
    pub fn can_reload_now(&self) -> bool {
        !self.holstered
            && !crate::combat_gameplay::is_melee_slot(self.active_slot)
            && !crate::combat_gameplay::is_throwable_slot(self.active_slot)
            && {
                let s = self.active();
                s.loaded < s.mag_size && s.reserve > 0
            }
    }

    /// Decrement `loaded` by 1 if the weapon is drawn and has loaded rounds.
    /// Does not auto-reload instantaneously so reload timers can run.
    pub fn consume_one_round(&mut self) -> bool {
        if self.holstered {
            return false;
        }
        let idx = self.active_slot.min(self.slots.len() - 1);
        let slot = &mut self.slots[idx];
        if slot.loaded == 0 {
            return false;
        }
        slot.loaded -= 1;
        true
    }

    /// Fill `loaded` up to `mag_size` from `reserve`. Returns `true` if any rounds were loaded.
    pub fn finish_reload(&mut self) -> bool {
        let idx = self.active_slot.min(self.slots.len() - 1);
        let slot = &mut self.slots[idx];
        if slot.loaded >= slot.mag_size || slot.reserve == 0 {
            return false;
        }
        let needed = slot.mag_size - slot.loaded;
        let loaded_now = needed.min(slot.reserve);
        slot.loaded += loaded_now;
        slot.reserve -= loaded_now;
        loaded_now > 0
    }

    /// Attempt to fire one round from the active drawn weapon, auto-reloading
    /// from reserve when the magazine empties. Returns `true` if a round fired.
    pub fn fire(&mut self) -> bool {
        if self.holstered {
            return false;
        }
        let idx = self.active_slot.min(self.slots.len() - 1);
        let slot = &mut self.slots[idx];
        if slot.loaded == 0 {
            if slot.reserve == 0 {
                return false;
            }
            let reload = slot.reserve.min(slot.mag_size);
            slot.loaded = reload;
            slot.reserve -= reload;
        }
        slot.loaded -= 1;
        if slot.loaded == 0 && slot.reserve > 0 {
            let reload = slot.reserve.min(slot.mag_size);
            slot.loaded = reload;
            slot.reserve -= reload;
        }
        true
    }
}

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

/// Dropped 3D `.4ds` weapon pickup spawned when a hostile combatant is defeated.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DroppedWeaponPickup {
    pub pos: [f32; 3],
    pub weapon_slot: usize,
    pub ammo: u16,
    pub model_frame: Option<FrameKey>,
    pub phase: f32,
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
    pub reload_weapon: bool,
    /// Press `G` to use a nearby wall Medkit station (`+50 HP`).
    pub use_medkit_pressed: bool,
    pub retry_game_over: bool,
    /// When `true`, enables manual transmission (disables automatic shifting).
    pub manual_transmission: bool,
    /// One-shot manual gear shift request (`+1` upshift, `-1` downshift, `0` hold).
    pub manual_shift_delta: i8,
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
        self.mise14_parnik = crate::campaign_missions::Mise14ParnikState::for_mission(
            mission_name,
            start_pos,
            start_yaw,
        );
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

    /// Clear and register all active mission/chapter hostile combatants into
    /// `self.hostile_ai` using deterministic IDs and floor height `ground_y`.
    fn register_mission_hostiles(&mut self, ground_y: f32) {
        self.hostile_ai.clear();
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

/// Flush non-finite or subnormal floats to `0.0` so every value passed into
/// LS3DF's PC24 transform and collision pipelines stays strictly normal-or-zero.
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

fn clamp01(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn finite_or_zero(value: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

fn dist_xz_finite(a: [f32; 2], b: [f32; 2]) -> Option<f32> {
    if !a[0].is_finite() || !a[1].is_finite() || !b[0].is_finite() || !b[1].is_finite() {
        return None;
    }
    let dx = a[0] - b[0];
    let dz = a[1] - b[1];
    let d = (dx * dx + dz * dz).sqrt();
    d.is_finite().then_some(d)
}

/// Wrap an angle in radians into `(-PI, PI]`.
fn wrap_angle(mut angle: f32) -> f32 {
    if !angle.is_finite() {
        return 0.0;
    }
    while angle > PI {
        angle -= TAU;
    }
    while angle <= -PI {
        angle += TAU;
    }
    flush_pc24(angle)
}

/// Normalize a direction vector safely inside LS3DF's PC24 domain, avoiding
/// subnormals, zero-length vectors, and vertical gimbal lock.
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

pub(super) fn weapon_open_input_name(candidate: &str) -> String {
    if candidate.len() >= 4
        && candidate.is_char_boundary(candidate.len() - 4)
        && candidate[candidate.len() - 4..].eq_ignore_ascii_case(".4ds")
    {
        format!("{}.i3d", &candidate[..candidate.len() - 4])
    } else if candidate.contains('.') {
        candidate.to_string()
    } else {
        format!("{candidate}.i3d")
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct FallbackSpawnPose {
    anchor_pos: [f32; 3],
    yaw: f32,
    pitch: f32,
    eye_height: f32,
    forward_offset: f32,
}

fn trim_nul_bytes(name: &[u8]) -> &[u8] {
    match name.iter().position(|&b| b == 0) {
        Some(nul) => &name[..nul],
        None => name,
    }
}

fn bytes_contain_ascii_ci(haystack: &[u8], needle_upper: &[u8]) -> bool {
    if needle_upper.is_empty() || haystack.len() < needle_upper.len() {
        return false;
    }
    haystack
        .windows(needle_upper.len())
        .any(|window| window.eq_ignore_ascii_case(needle_upper))
}

fn bytes_start_with_ascii_ci(haystack: &[u8], prefix_upper: &[u8]) -> bool {
    haystack.len() >= prefix_upper.len()
        && haystack[..prefix_upper.len()].eq_ignore_ascii_case(prefix_upper)
}

fn bytes_start_with_token_ci(haystack: &[u8], prefix_upper: &[u8]) -> bool {
    if !bytes_start_with_ascii_ci(haystack, prefix_upper) {
        return false;
    }
    match haystack.get(prefix_upper.len()) {
        None => true,
        Some(&b) => !b.is_ascii_alphabetic(),
    }
}

fn trim_nul_and_local_name(name: &[u8]) -> &[u8] {
    let trimmed = trim_nul_bytes(name);
    match trimmed.iter().rposition(|&b| b == b'.') {
        Some(dot) => &trimmed[dot + 1..],
        None => trimmed,
    }
}

fn is_valid_non_origin_pos(pos: [f32; 3]) -> bool {
    if !pos[0].is_finite() || !pos[1].is_finite() || !pos[2].is_finite() {
        return false;
    }
    let len_sq = pos[0] * pos[0] + pos[1] * pos[1] + pos[2] * pos[2];
    len_sq.is_finite() && len_sq > FALLBACK_SPAWN_MIN_ORIGIN_DIST_SQ
}

/// Default LS3D editor camera position saved in `scene2.bin` when a scene relies
/// on scripts to place the gameplay camera (`[10.0, 5.0, 10.0]`). Skipping this
/// sentinel allows real interior actors and detectors to anchor the camera.
fn is_default_editor_camera_pos(pos: [f32; 3]) -> bool {
    (pos[0] - FALLBACK_DEFAULT_SPAWN_POS[0]).abs() < 0.05
        && (pos[1] - FALLBACK_DEFAULT_SPAWN_POS[1]).abs() < 0.05
        && (pos[2] - FALLBACK_DEFAULT_SPAWN_POS[2]).abs() < 0.05
}

fn frame_name_is_energy_meter(name: &[u8]) -> bool {
    let trimmed = trim_nul_bytes(name);
    !trimmed.is_empty() && bytes_contain_ascii_ci(trimmed, b"ENERGYMETER")
}

fn frame_name_is_tommy_or_player(name: &[u8]) -> bool {
    let trimmed = trim_nul_bytes(name);
    if trimmed.is_empty() || frame_name_is_energy_meter(trimmed) {
        return false;
    }
    let local = trim_nul_and_local_name(trimmed);
    bytes_start_with_ascii_ci(trimmed, b"TOMMY")
        || bytes_start_with_ascii_ci(trimmed, b"PLAYER")
        || bytes_start_with_ascii_ci(local, b"TOMMY")
        || bytes_start_with_ascii_ci(local, b"PLAYER")
}

fn frame_name_is_camera_or_intro(name: &[u8], is_camera_kind: bool) -> bool {
    let trimmed = trim_nul_bytes(name);
    if trimmed.is_empty() || frame_name_is_energy_meter(trimmed) {
        return false;
    }
    let local = trim_nul_and_local_name(trimmed);
    let check = |s: &[u8]| {
        bytes_contain_ascii_ci(s, b"CAMERA")
            || bytes_contain_ascii_ci(s, b"KAMERA")
            || bytes_contain_ascii_ci(s, b"_CAM")
            || bytes_contain_ascii_ci(s, b"_INTRO")
            || bytes_start_with_token_ci(s, b"CAM")
            || bytes_start_with_token_ci(s, b"INTRO")
            || (is_camera_kind
                && (bytes_contain_ascii_ci(s, b"CAM") || bytes_contain_ascii_ci(s, b"INTRO")))
    };
    check(trimmed) || check(local)
}

fn query_ground_hit_y_in_collision(
    collision: &crate::game_collision::GameCollision,
    pos: [f32; 3],
) -> Option<f32> {
    let origin = [
        flush_pc24(pos[0]),
        flush_pc24(pos[1] + GROUND_RAY_UP_M),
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
        if let Some(point) = outputs.point {
            if point[1].is_finite() {
                return Some(flush_pc24(point[1]));
            }
        }
        let hit_y = origin[1] + delta[1] * hit.fraction;
        if hit_y.is_finite() {
            return Some(flush_pc24(hit_y));
        }
    }
    None
}

/// Host wheel support uses the same step envelope as the driving collision
/// pass. An absent hit must never be treated as ground at the query height.
pub(super) fn host_wheel_touches_road(
    collision: &crate::game_collision::GameCollision,
    bottom: [f32; 3],
) -> bool {
    query_ground_hit_y_in_collision(collision, bottom).is_some_and(|ground| {
        (bottom[1] - ground).abs() <= super::collision_response::MAX_VEHICLE_CURB_STEP_M
    })
}

fn query_ground_height_in_collision(
    collision: &crate::game_collision::GameCollision,
    pos: [f32; 3],
) -> f32 {
    query_ground_hit_y_in_collision(collision, pos).unwrap_or_else(|| flush_pc24(pos[1]))
}

fn raycast_static_fraction_in_collision(
    collision: &crate::game_collision::GameCollision,
    from: [f32; 3],
    to: [f32; 3],
    reject_mask: u32,
) -> Option<f32> {
    if !collision.loaded_level() {
        return None;
    }
    let delta = [
        flush_pc24(to[0] - from[0]),
        flush_pc24(to[1] - from[1]),
        flush_pc24(to[2] - from[2]),
    ];
    if delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2] < 1e-6 {
        return None;
    }
    let request = CollisionLineRequest {
        origin: flush_vec3(from),
        delta,
        selector: -1,
        reject_mask,
    };
    let mut outputs = CollisionLineOutputs::default();
    let mut traversal = CollisionTraversalState::default();
    let mut resolver = NoDynamicCollisionResolver;
    match collision.test_line_v(&request, &mut outputs, &mut traversal, &mut resolver) {
        Ok(Some(hit)) if hit.fraction.is_finite() && hit.fraction < 1.0 => Some(hit.fraction),
        _ => None,
    }
}

fn has_static_line_of_sight_in_collision(
    collision: &crate::game_collision::GameCollision,
    from_ground_pos: [f32; 3],
    target_xz: [f32; 2],
) -> bool {
    if !collision.loaded_level() {
        return true;
    }
    let from = [
        flush_pc24(from_ground_pos[0]),
        flush_pc24(from_ground_pos[1] + 1.35),
        flush_pc24(from_ground_pos[2]),
    ];
    let target_ground_y = query_ground_height_in_collision(
        collision,
        [target_xz[0], from_ground_pos[1], target_xz[1]],
    );
    let to = [
        flush_pc24(target_xz[0]),
        flush_pc24(target_ground_y + 1.25),
        flush_pc24(target_xz[1]),
    ];
    !matches!(
        raycast_static_fraction_in_collision(
            collision,
            from,
            to,
            crate::collision_queries::COLF2_SEE_THROUGH,
        ),
        Some(frac) if frac < 0.95
    )
}

fn frame_name_is_interior_detector(name: &[u8]) -> bool {
    let trimmed = trim_nul_bytes(name);
    if trimmed.is_empty() || frame_name_is_energy_meter(trimmed) {
        return false;
    }
    INTERIOR_DETECTOR_KEYWORDS
        .iter()
        .any(|kw| bytes_contain_ascii_ci(trimmed, kw))
}

fn frame_name_is_player_spawn_dummy(name: &[u8]) -> bool {
    let trimmed = trim_nul_bytes(name);
    if trimmed.is_empty() || frame_name_is_energy_meter(trimmed) {
        return false;
    }
    let local = trim_nul_and_local_name(trimmed);
    let check = |s: &[u8]| {
        bytes_contain_ascii_ci(s, b"POLOHA PLAYERA")
            || bytes_contain_ascii_ci(s, b"POLOHA_PLAYERA")
            || bytes_contain_ascii_ci(s, b"PLAYER_START")
            || bytes_contain_ascii_ci(s, b"PLAYER START")
    };
    check(trimmed) || check(local)
}

fn median_f32(values: &mut [f32]) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|a, b| a.total_cmp(b));
    let mid = values.len() / 2;
    if values.len().is_multiple_of(2) {
        flush_pc24((values[mid - 1] + values[mid]) * 0.5)
    } else {
        flush_pc24(values[mid])
    }
}

/// Walk the scene's circular sector ring (`scene_sector_head` ->
/// `sector_next_in_scene_of`) and collect all non-retained, prepared interior
/// sectors (`!sector_is_retained(flags) && sector_is_prepared(flags)`).
fn collect_prepared_interior_sectors(arena: &ModelArena, scene: SceneKey) -> Vec<SectorKey> {
    let mut result = Vec::new();
    let Ok(Some(head)) = arena.scene_sector_head(scene) else {
        return result;
    };
    let mut current = Some(head);
    let mut visited = std::collections::HashSet::<u32>::new();
    for _ in 0..MAX_LOOKUP_VISITS {
        let Some(sector) = current else {
            break;
        };
        if !visited.insert(sector.frame().0) {
            break;
        }
        if let Ok(flags) = arena.sector_flags_word(sector) {
            if !sector_is_retained(flags) && sector_is_prepared(flags) {
                result.push(sector);
            }
        }
        current = arena.sector_next_in_scene_of(sector).ok().flatten();
        if current == Some(head) {
            break;
        }
    }
    result
}

/// Returns `true` when `pos` falls inside a non-retained interior sector via
/// `scene_get_sector(scene_key, pos, None)`.
fn is_inside_interior_sector(arena: &mut ModelArena, scene_key: SceneKey, pos: [f32; 3]) -> bool {
    if !pos[0].is_finite() || !pos[1].is_finite() || !pos[2].is_finite() {
        return false;
    }
    let clean = flush_vec3(pos);
    arena
        .scene_get_sector(scene_key, clean, None)
        .ok()
        .and_then(|sector| arena.sector_flags_word(sector).ok())
        .is_some_and(|flags| !sector_is_retained(flags))
}

/// Walks a frame's parent chain to detect whether it is parented inside a
/// non-retained interior sector.
fn frame_has_interior_sector_ancestor(arena: &ModelArena, frame: FrameKey) -> bool {
    let mut current = arena.links(frame).ok().and_then(|links| links.parent);
    for _ in 0..64 {
        let Some(parent) = current else {
            break;
        };
        if arena
            .state(parent)
            .is_ok_and(|st| st.kind == FrameKind::Sector)
        {
            if let Ok(flags) = arena.sector_flags_word(SectorKey(parent)) {
                return !sector_is_retained(flags);
            }
        }
        current = arena.links(parent).ok().and_then(|links| links.parent);
    }
    false
}

/// Returns `true` when `pos` is inside a non-retained interior sector or, if
/// `scene_get_sector` returns `Primary` (e.g. floor/hull boundary), when
/// `frame` has a non-retained interior sector ancestor.
fn is_frame_inside_interior_sector(
    arena: &mut ModelArena,
    scene_key: SceneKey,
    frame: FrameKey,
    pos: [f32; 3],
) -> bool {
    is_inside_interior_sector(arena, scene_key, pos)
        || frame_has_interior_sector_ancestor(arena, frame)
}

fn actor_frame_name(arena: &ModelArena, frame: FrameKey) -> &[u8] {
    let primary = arena.frame_name_or_empty(frame).unwrap_or(&[]);
    if !trim_nul_bytes(primary).is_empty() {
        primary
    } else {
        arena.frame_orig_name_or_empty(frame).unwrap_or(&[])
    }
}

fn pitch_from_direction(dir: [f32; 3]) -> f32 {
    let clean = sanitize_direction(dir);
    flush_pc24((-clean[1]).clamp(-0.98, 0.98).asin()).clamp(CAMERA_PITCH_MIN, CAMERA_PITCH_MAX)
}

fn frame_name_is_brake_light(name: &[u8]) -> bool {
    let local = trim_nul_and_local_name(name);
    if local.is_empty() {
        return false;
    }
    bytes_contain_ascii_ci(local, b"STOP") || bytes_contain_ascii_ci(local, b"LIGHTBR")
}

fn frame_name_is_billboard(name: &[u8]) -> bool {
    let local = trim_nul_and_local_name(name);
    !local.is_empty() && bytes_contain_ascii_ci(local, b"BILLBOARD")
}

/// Collect brake-light child frames (`STOP` / `LIGHTBR*`) and any nested
/// `BILLBOARD*` glow frames under `car_frame` (bounded iterative DFS).
fn collect_car_brake_light_frames(arena: &ModelArena, car_frame: FrameKey) -> Vec<FrameKey> {
    let mut result = Vec::new();
    let mut stack: Vec<(FrameKey, bool)> = Vec::new();
    if let Ok(links) = arena.links(car_frame) {
        let mut child = links.child;
        while let Some(c) = child {
            stack.push((c, false));
            child = arena.links(c).ok().and_then(|l| l.next);
        }
    }
    let mut visited = 0usize;
    while let Some((key, under_brake_light)) = stack.pop() {
        if visited >= MAX_LOOKUP_VISITS {
            break;
        }
        visited += 1;
        let name = arena.frame_name_or_empty(key).unwrap_or(&[]);
        let is_brake = frame_name_is_brake_light(name);
        let is_billboard_child = under_brake_light && frame_name_is_billboard(name);
        if (is_brake || is_billboard_child) && !result.contains(&key) {
            result.push(key);
        }
        let next_under = under_brake_light || is_brake;
        if let Ok(links) = arena.links(key) {
            let mut child = links.child;
            while let Some(c) = child {
                stack.push((c, next_under));
                child = arena.links(c).ok().and_then(|l| l.next);
            }
        }
    }
    result
}

fn is_wheel_frame_name(name: &[u8]) -> bool {
    let local = trim_nul_and_local_name(name);
    !local.is_empty()
        && (bytes_contain_ascii_ci(local, b"WHL") || bytes_contain_ascii_ci(local, b"WHR"))
}

fn classify_wheel_slot_for_frame(
    arena: &ModelArena,
    frame: FrameKey,
    front_hint: Option<bool>,
) -> Option<usize> {
    let name = actor_frame_name(arena, frame);
    let local = trim_nul_and_local_name(name);
    if local.is_empty() {
        return None;
    }
    let is_left = bytes_contain_ascii_ci(local, b"WHL");
    let is_right = !is_left && bytes_contain_ascii_ci(local, b"WHR");
    if !is_left && !is_right {
        return None;
    }
    let is_front =
        if bytes_contain_ascii_ci(local, b"WHL0") || bytes_contain_ascii_ci(local, b"WHR0") {
            true
        } else if bytes_contain_ascii_ci(local, b"WHL1")
            || bytes_contain_ascii_ci(local, b"WHR1")
            || bytes_contain_ascii_ci(local, b"WHL2")
            || bytes_contain_ascii_ci(local, b"WHR2")
        {
            false
        } else if let Some(hint) = front_hint {
            hint
        } else {
            arena
                .frame_local_position(frame)
                .map(|p| p[2] >= 0.0)
                .unwrap_or(true)
        };
    Some(match (is_front, is_right) {
        (true, false) => 0,  // FL
        (true, true) => 1,   // FR
        (false, false) => 2, // RL
        (false, true) => 3,  // RR
    })
}

fn is_glass_frame_name(name: &[u8]) -> bool {
    let local = trim_nul_and_local_name(name);
    if local.is_empty() {
        return false;
    }
    const GLASS_TOKENS: &[&[u8]] = &[
        b"WINDOW", b"WINDS", b"GLASS", b"SKLO", b"OKNO", b"WIN_", b"WND",
    ];
    GLASS_TOKENS
        .iter()
        .any(|token| bytes_contain_ascii_ci(local, token))
}

fn is_windshield_frame_name(name: &[u8]) -> bool {
    let local = trim_nul_and_local_name(name);
    is_glass_frame_name(local)
        && (bytes_contain_ascii_ci(local, b"WINDOW_F")
            || bytes_contain_ascii_ci(local, b"WINDS")
            || bytes_contain_ascii_ci(local, b"FRONT")
            || bytes_contain_ascii_ci(local, b"PREDNI")
            || bytes_contain_ascii_ci(local, b"_F"))
}

fn is_lip_sync_jaw_frame_name(name: &[u8]) -> bool {
    let local = trim_nul_and_local_name(name);
    !local.is_empty()
        && (bytes_contain_ascii_ci(local, b"JAW")
            || bytes_contain_ascii_ci(local, b"HLAVA")
            || bytes_contain_ascii_ci(local, b"HEAD"))
}

fn apply_wheel_camber_wobble(base_rot: SQuat, spin_rad: f32) -> SQuat {
    let spin = if spin_rad.is_finite() { spin_rad } else { 0.0 };
    let wobble = spin.sin() * PUNCTURED_WHEEL_WOBBLE_RAD;
    let Ok(q_wobble) = SQuat::try_make_axis_angle_reduced([0.0, 0.0, 1.0], wobble) else {
        return base_rot;
    };
    let mut combined = base_rot.compose(q_wobble);
    let len_sq = combined.wxyz[0] * combined.wxyz[0]
        + combined.wxyz[1] * combined.wxyz[1]
        + combined.wxyz[2] * combined.wxyz[2]
        + combined.wxyz[3] * combined.wxyz[3];
    if len_sq.is_finite() && len_sq > 1e-8 {
        let inv = 1.0 / len_sq.sqrt();
        for c in &mut combined.wxyz {
            *c = flush_pc24(*c * inv);
        }
        combined
    } else {
        base_rot
    }
}

fn point_to_segment_dist_sq(point: [f32; 3], seg_a: [f32; 3], seg_b: [f32; 3]) -> f32 {
    if !point.iter().all(|v| v.is_finite())
        || !seg_a.iter().all(|v| v.is_finite())
        || !seg_b.iter().all(|v| v.is_finite())
    {
        return f32::INFINITY;
    }
    let ab = [
        seg_b[0] - seg_a[0],
        seg_b[1] - seg_a[1],
        seg_b[2] - seg_a[2],
    ];
    let ap = [
        point[0] - seg_a[0],
        point[1] - seg_a[1],
        point[2] - seg_a[2],
    ];
    let ab_len_sq = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    let t = if ab_len_sq.is_finite() && ab_len_sq > 1e-10 {
        ((ap[0] * ab[0] + ap[1] * ab[1] + ap[2] * ab[2]) / ab_len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let cx = seg_a[0] + ab[0] * t - point[0];
    let cy = seg_a[1] + ab[1] * t - point[1];
    let cz = seg_a[2] + ab[2] * t - point[2];
    let d_sq = cx * cx + cy * cy + cz * cz;
    if d_sq.is_finite() {
        d_sq
    } else {
        f32::INFINITY
    }
}

fn solve_row_matrix_local_3x3(e: &[f32; 16], d0: f64, d1: f64, d2: f64) -> [f32; 3] {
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

fn world_point_to_matrix_local(
    mat: &crate::native_transform::SMatrix,
    world_pt: [f32; 3],
) -> [f32; 3] {
    let e = &mat.elements;
    solve_row_matrix_local_3x3(
        e,
        f64::from(world_pt[0]) - f64::from(e[12]),
        f64::from(world_pt[1]) - f64::from(e[13]),
        f64::from(world_pt[2]) - f64::from(e[14]),
    )
}

fn world_dir_to_matrix_local(
    mat: &crate::native_transform::SMatrix,
    world_dir: [f32; 3],
) -> [f32; 3] {
    let raw = solve_row_matrix_local_3x3(
        &mat.elements,
        f64::from(world_dir[0]),
        f64::from(world_dir[1]),
        f64::from(world_dir[2]),
    );
    let len_sq = raw[0] * raw[0] + raw[1] * raw[1] + raw[2] * raw[2];
    if len_sq.is_finite() && len_sq > 1e-10 {
        let inv = 1.0 / len_sq.sqrt();
        flush_vec3([raw[0] * inv, raw[1] * inv, raw[2] * inv])
    } else {
        [0.0, 0.0, -1.0]
    }
}

fn deform_hash_signed(vertex_index: usize, salt: u32) -> f32 {
    let mut x = (vertex_index as u32)
        .wrapping_mul(0x9E37_79B9)
        .wrapping_add(salt.wrapping_mul(0x85EB_CA6B));
    x ^= x >> 13;
    x = x.wrapping_mul(0xC2B2_AE35);
    x ^= x >> 16;
    let unit = ((x >> 8) as f32) * (1.0 / 16_777_216.0);
    unit * 2.0 - 1.0
}

fn decode_dabing_dat_words(bytes: &[u8]) -> Option<Vec<u32>> {
    if bytes.len() < 12 {
        return None;
    }
    let mut words: Vec<u32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    // mafia-re 2a0d9f5 game/ui/g_dabing.h:47-54. Game RVA 0x1f5edb
    // (REA): the first payload starts at +8. The in-memory channel and
    // older compact fixtures have a one-word header.
    if bytes.len().is_multiple_of(8) {
        words.remove(1);
    }
    let available_frames = ((words.len().saturating_sub(1)) / 2) as u32;
    if available_frames == 0 {
        return None;
    }
    let header_count = words[0];
    let clamped_count = if header_count >= 2 {
        header_count.min(available_frames + 1)
    } else {
        available_frames + 1
    };
    words[0] = clamped_count;
    Some(words)
}

fn synthesize_lip_sync_dat_words(stem: &str) -> Vec<u32> {
    // 2.5 seconds at 40 ms/frame (`DABING_FRAME_TIME_MS`) = 63 frames + 1 header word.
    const SYNTH_FRAMES: u32 = 63;
    let mut seed = 0x51A7_1930u32;
    for b in stem.bytes() {
        seed = seed
            .wrapping_mul(1_664_525)
            .wrapping_add(u32::from(b) + 101);
    }
    let phase_offset = ((seed & 0xff) as f32) * (TAU / 256.0);
    let mut words = Vec::with_capacity(1 + (SYNTH_FRAMES as usize) * 2);
    words.push(SYNTH_FRAMES + 1);
    for frame in 0..SYNTH_FRAMES {
        let t = (frame as f32) * (DABING_FRAME_TIME_MS as f32 * 0.001);
        // Smooth syllable envelope (~4.2 Hz primary + ~7.1 Hz harmonic) fading at end.
        let fade_end = ((2.5 - t) / 0.25).clamp(0.0, 1.0);
        let syll_a = (t * TAU * 4.2 + phase_offset).sin().mul_add(0.5, 0.5);
        let syll_b = (t * TAU * 7.1 + phase_offset * 1.7).cos().mul_add(0.5, 0.5);
        let open = (0.25 + 0.75 * syll_a) * fade_end;
        let round = (0.20 + 0.80 * syll_b) * fade_end;
        let w1 = (open * 230.0).clamp(0.0, 255.0) as u8;
        let w0 = ((0.35 + 0.65 * round) * 220.0).clamp(0.0, 255.0) as u8;
        let w2 = ((1.0 - round) * 160.0 * fade_end).clamp(0.0, 255.0) as u8;
        let w4 = (open * 180.0).clamp(0.0, 255.0) as u8;
        let w3 = (round * 190.0).clamp(0.0, 255.0) as u8;
        let w5 = ((0.5 * (open + round)) * 150.0).clamp(0.0, 255.0) as u8;
        // File byte order per `dabing.rs`: `[w1, w0, w2, w4, w3, w5, 0, 0]`.
        let lo = u32::from_le_bytes([w1, w0, w2, w4]);
        let hi = u32::from_le_bytes([w3, w5, 0, 0]);
        words.push(lo);
        words.push(hi);
    }
    words
}

struct ArenaDabingFaceSink<'a> {
    arena: &'a mut ModelArena,
    allowed_faces: Vec<FrameKey>,
    jaw_frame: Option<FrameKey>,
    jaw_open: f32,
    wrote_weight: bool,
}

impl DabingFaceSink for ArenaDabingFaceSink<'_> {
    fn set_face_weight(&mut self, face: DabingFaceId, region: u32, level: u32, weight: f32) {
        let key = FrameKey(face.0);
        let is_face = self.allowed_faces.contains(&key);
        let is_jaw = self.jaw_frame == Some(key);
        if !is_face && !is_jaw {
            return;
        }
        let w = if weight.is_finite() {
            weight.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if is_jaw && level > 0 && w > self.jaw_open {
            self.jaw_open = w;
        }
        self.wrote_weight = true;
        if is_face {
            let _ = self
                .arena
                .set_morph_weight(key, region as i32, level as i32, w);
        }
    }
}

fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

fn resolve_frame_key_stable_name(arena: &ModelArena, frame: FrameKey) -> Option<String> {
    if arena.frame(frame).is_err() {
        return None;
    }
    let raw = actor_frame_name(arena, frame);
    let nul_trimmed = raw.split(|&b| b == 0).next().unwrap_or_default();
    let decoded = String::from_utf8_lossy(nul_trimmed);
    let trimmed = decoded.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bounded = truncate_utf8_bytes(trimmed, 256);
    (!bounded.trim().is_empty()).then_some(bounded)
}

fn resolve_frame_ref_stable_name(
    arena: &ModelArena,
    frame_ref: FrameReferenceId,
) -> Option<String> {
    let key = FrameKey(frame_ref.identity());
    if arena.frame(key).is_err() {
        return None;
    }
    resolve_frame_key_stable_name(arena, key)
}

fn resolve_actor_stable_name(
    world: &crate::actor_world::ActorWorld,
    arena: &ModelArena,
    actor: ActorReferenceId,
) -> Option<String> {
    let fref = world.state(actor).ok()?.frame_id()?;
    resolve_frame_ref_stable_name(arena, fref)
}

fn resolve_program_stable_name(program: &crate::original_program::CProgram) -> Option<String> {
    let raw = program.name()?.c_bytes()?;
    let nul_trimmed = raw.split(|&b| b == 0).next().unwrap_or_default();
    let decoded = String::from_utf8_lossy(nul_trimmed);
    let trimmed = decoded.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bounded = truncate_utf8_bytes(trimmed, 256);
    (!bounded.trim().is_empty()).then_some(bounded)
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

    /// Validate and apply a saved `(player_pos, player_yaw)` onto live gameplay
    /// state, `game_inline`, and the active player or car frame.
    pub fn apply_saved_player_pose(&mut self, pos: [f32; 3], yaw: f32) -> bool {
        let pos_valid = pos.iter().all(|v| v.is_finite());
        let yaw_valid = yaw.is_finite();
        if !pos_valid && !yaw_valid {
            return false;
        }
        // A restored pose has no matching published view yet. Do not
        // smooth a chase camera across the level or fire from its old pose.
        self.gameplay_tick.last_view = None;
        let clean_yaw = if yaw_valid {
            wrap_angle(yaw)
        } else {
            self.gameplay_tick.player_yaw
        };
        if yaw_valid {
            self.gameplay_tick.player_yaw = clean_yaw;
            self.gameplay_tick.camera_yaw_offset = 0.0;
        }
        let dir = direction_from_yaw(clean_yaw);
        let clean_pos = pos_valid.then(|| flush_vec3(pos));
        if let Some(p) = clean_pos {
            self.game_inline.set_player_pos(p);
            self.game_inline.set_player_speed(0.0);
        }

        if let Some(car_actor) = self.gameplay_tick.in_car {
            if let Some(car_frame) = self.resolve_live_actor_frame(car_actor) {
                if let Some(p) = clean_pos {
                    let local_pos = self.world_pos_to_frame_local(car_frame, p);
                    let _ = self.arena.set_frame_position(car_frame, local_pos);
                }
                if yaw_valid {
                    let _ = self.arena.set_frame_direction(car_frame, dir, 0.0);
                }
                let _ = self.arena.update_frame(car_frame);
            }
            if let Some(loader) = self.loader.as_mut() {
                if let Ok(base) = loader.content.actors.world.state_mut_inner(car_actor) {
                    if let Some(p) = clean_pos {
                        base.set_pos(p);
                    }
                    if yaw_valid {
                        base.set_dir(dir);
                    }
                }
            }
            if let Some(player_actor) = self.resolve_gameplay_player_actor() {
                if let Some(pframe) = self.resolve_gameplay_player_frame(Some(player_actor)) {
                    let _ = self.arena.update_frame(pframe);
                }
            }
        } else {
            let player_actor = self.resolve_gameplay_player_actor();
            let player_frame = self.resolve_gameplay_player_frame(player_actor);
            if let Some(pframe) = player_frame {
                if let Some(p) = clean_pos {
                    let local_pos = self.world_pos_to_frame_local(pframe, p);
                    let _ = self.arena.set_frame_position(pframe, local_pos);
                }
                if yaw_valid {
                    let _ = self.arena.set_frame_direction(pframe, dir, 0.0);
                }
                let _ = self.arena.update_frame(pframe);
            }
            if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
                if let Ok(base) = loader.content.actors.world.state_mut_inner(actor) {
                    if let Some(p) = clean_pos {
                        base.set_pos(p);
                    }
                    if yaw_valid {
                        base.set_dir(dir);
                    }
                }
            }
        }
        true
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

    /// Ground all newly registered `campaign_chapter` and `mise14_parnik` hostiles onto
    /// the real static terrain surface rather than copying `start_pos[1]`.
    fn ground_mission_hostiles(&mut self, hint_y: f32) {
        let base_y = finite_or_zero(hint_y);
        if self.gameplay_tick.campaign_chapter.active {
            let count = self.gameplay_tick.campaign_chapter.enemy_count;
            for idx in 0..count {
                let enemy = self.gameplay_tick.campaign_chapter.enemies[idx];
                if !enemy.alive || !enemy.pos_xz[0].is_finite() || !enemy.pos_xz[1].is_finite() {
                    continue;
                }
                let grounded_y =
                    self.query_ground_height([enemy.pos_xz[0], base_y, enemy.pos_xz[1]]);
                let shooter_id = (idx + 1) as u32;
                let hp = enemy.hp.ceil().max(1.0) as i32;
                let _ = self.gameplay_tick.hostile_ai.update_shooter_pos(
                    shooter_id,
                    [enemy.pos_xz[0], grounded_y, enemy.pos_xz[1]],
                    hp,
                );
                self.gameplay_tick
                    .combat_target_y
                    .insert(CHAPTER_ENEMY_TARGET_ID_BASE + idx as u32, grounded_y);
            }
        }
        if self.gameplay_tick.mise14_parnik.active
            && matches!(
                self.gameplay_tick.mise14_parnik.phase,
                crate::campaign_missions::ParnikPhase::FindCouncilman
                    | crate::campaign_missions::ParnikPhase::EliminateCouncilman
            )
        {
            let g = self.gameplay_tick.mise14_parnik.councilman_xz;
            if g[0].is_finite() && g[1].is_finite() {
                let grounded_y = self.query_ground_height([g[0], base_y, g[1]]);
                let _ = self
                    .gameplay_tick
                    .hostile_ai
                    .update_shooter_pos_only(PARNIK_GUARD_HOSTILE_ID, [g[0], grounded_y, g[1]]);
                self.gameplay_tick.combat_target_y.insert(
                    HOSTILE_AI_TARGET_ID_BASE + PARNIK_GUARD_HOSTILE_ID,
                    grounded_y,
                );
            }
        }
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
        if crate::campaign_missions::script_owns_chapter(&gt.active_mission_name) {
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

    // ========================================================================
    // Milestone 43: Lost Heaven Grand Prix Racing Championship
    // ========================================================================

    fn ensure_initialized_from_scene(&mut self) -> Result<(), String> {
        if self.gameplay_tick.initialized_from_scene {
            return Ok(());
        }
        let scene = self.scene().ok().flatten();
        let active_camera = scene.and_then(|s| self.arena.scene_active_camera(s).ok().flatten());
        let player_actor = self.resolve_gameplay_player_actor();
        let player_frame = self.resolve_gameplay_player_frame(player_actor);
        self.initialize_gameplay_from_scene(scene, active_camera, player_actor, player_frame)
    }

    /// Activate the 3-round Lost Heaven Grand Prix Racing Championship in
    /// [`crate::racing_championship::ChampionshipPhase::PreRaceSetup`] and
    /// initialize `autodrom_race` on the active track pose.
    pub fn enable_racing_championship(&mut self) -> Result<(), String> {
        self.ensure_initialized_from_scene()?;

        // Stop and release any story cutscene/dialog immediately so story scripts
        // (e.g. `mise06-autodrom` garage `RECLOADFULL`) never hijack Championship mode.
        crate::session_cutscene_host::release_session_cutscene_host(self);
        self.gameplay_tick
            .mission_scripts
            .pending_cutscene_commands
            .clear();
        self.gameplay_tick.mission_scripts.cutscene_playing_flag = false;

        self.release_police_roadblocks();
        self.gameplay_tick.police.reset();
        self.gameplay_tick.police_alert = PoliceAlertKind::None;
        self.gameplay_tick.police_progress = 0.0;

        let start_pos = self
            .gameplay_tick
            .in_car
            .and_then(|car| self.resolve_live_actor_frame(car))
            .and_then(|f| self.arena.frame_world_position(f).ok())
            .filter(|p| p.iter().all(|v| v.is_finite()))
            .or_else(|| {
                self.gameplay_tick
                    .initial_spawn_pos
                    .filter(|p| p.iter().all(|v| v.is_finite()))
            })
            .unwrap_or_else(|| flush_vec3(self.game_inline.player_pos()));
        let start_yaw = if self.gameplay_tick.player_yaw.is_finite() {
            wrap_angle(self.gameplay_tick.player_yaw)
        } else if self.gameplay_tick.initial_spawn_yaw.is_finite() {
            wrap_angle(self.gameplay_tick.initial_spawn_yaw)
        } else {
            0.0
        };

        if self.gameplay_tick.initial_spawn_pos.is_none() {
            self.gameplay_tick.initial_spawn_pos = Some(flush_vec3(start_pos));
            self.gameplay_tick.initial_spawn_yaw = start_yaw;
        }

        self.gameplay_tick.championship =
            crate::racing_championship::RacingChampionshipState::new(start_pos, start_yaw);
        self.gameplay_tick.autodrom_race = crate::campaign_missions::AutodromRaceState::for_mission(
            "mise06-autodrom",
            start_pos,
            start_yaw,
        );
        self.gameplay_tick.car_speed_mps = 0.0;
        self.gameplay_tick.prev_car_speed_mps = 0.0;
        self.gameplay_tick.vehicle_drive.speed_mps = 0.0;
        self.sync_autodrom_from_championship();
        if let Some(grid) = &mut self.gameplay_tick.race_grid {
            grid.reset = true;
        }
        self.reset_race_grid_if_requested()
    }

    /// Cycle Racing Championship AI difficulty (`Easy` / `Normal` / `Hard`) while in `PreRaceSetup`.
    pub fn championship_cycle_difficulty(&mut self, delta: i32) {
        if !self.gameplay_tick.championship.active
            || self.gameplay_tick.championship.phase
                != crate::racing_championship::ChampionshipPhase::PreRaceSetup
        {
            return;
        }
        let steps = delta.unsigned_abs().min(8);
        if delta > 0 {
            for _ in 0..steps {
                self.gameplay_tick.championship.cycle_difficulty();
            }
        } else if delta < 0 {
            for _ in 0..steps {
                self.gameplay_tick.championship.difficulty =
                    self.gameplay_tick.championship.difficulty.cycle_prev();
            }
        }
    }

    /// Cycle Racing Championship car class while in `PreRaceSetup`.
    pub fn championship_cycle_car(&mut self, delta: i32) -> Result<(), String> {
        if !self.gameplay_tick.championship.active
            || self.gameplay_tick.championship.phase
                != crate::racing_championship::ChampionshipPhase::PreRaceSetup
        {
            return Ok(());
        }
        let steps = delta.unsigned_abs().min(8);
        if delta > 0 {
            for _ in 0..steps {
                self.gameplay_tick.championship.cycle_car_class();
            }
        } else if delta < 0 {
            for _ in 0..steps {
                self.gameplay_tick.championship.car_class =
                    self.gameplay_tick.championship.car_class.cycle_prev();
            }
        }
        if let Some(grid) = &mut self.gameplay_tick.race_grid {
            grid.reset = true;
        }
        // A pause-menu save may be requested before the next simulation tick.
        self.reset_race_grid_if_requested()
    }

    /// Confirm pre-race setup (`PreRaceSetup -> Racing`), advance to Round 2/3
    /// from `RoundStandings` (configuring reversed checkpoints on Round 2 and 5
    /// laps on Round 3 and teleporting the player car back to the start grid),
    /// or restart the championship from `PodiumFinish`.
    pub fn championship_confirm_or_advance(&mut self) -> Result<(), String> {
        if !self.gameplay_tick.championship.active {
            return Ok(());
        }
        match self.gameplay_tick.championship.phase {
            crate::racing_championship::ChampionshipPhase::PreRaceSetup => {
                self.reset_player_to_championship_grid();
                self.gameplay_tick.championship.start_race();
                self.sync_autodrom_from_championship();
            }
            crate::racing_championship::ChampionshipPhase::RoundStandings => {
                if self.gameplay_tick.championship.advance_to_next_round() {
                    self.reset_player_to_championship_grid();
                }
                self.sync_autodrom_from_championship();
            }
            crate::racing_championship::ChampionshipPhase::PodiumFinish => {
                self.gameplay_tick.championship.restart_championship();
                self.reset_player_to_championship_grid();
                self.sync_autodrom_from_championship();
            }
            crate::racing_championship::ChampionshipPhase::Racing => {}
        }
        self.reset_race_grid_if_requested()
    }

    fn reset_player_to_championship_grid(&mut self) {
        if let Some(grid) = &mut self.gameplay_tick.race_grid {
            grid.reset = true;
            return;
        }
        let origin_xz = self.gameplay_tick.championship.track_origin_xz;
        let reversed = self
            .gameplay_tick
            .championship
            .current_round_spec()
            .reversed;
        let grid_yaw = if reversed {
            wrap_angle(self.gameplay_tick.championship.track_yaw + PI)
        } else {
            wrap_angle(self.gameplay_tick.championship.track_yaw)
        };
        let base_y = self
            .gameplay_tick
            .initial_spawn_pos
            .map_or_else(|| self.game_inline.player_pos()[1], |p| p[1]);
        let grid_y = self.query_ground_height([origin_xz[0], base_y, origin_xz[1]]);
        let grid_pos = [flush_pc24(origin_xz[0]), grid_y, flush_pc24(origin_xz[1])];

        self.gameplay_tick.car_speed_mps = 0.0;
        self.gameplay_tick.prev_car_speed_mps = 0.0;
        self.gameplay_tick.car_steer_rad = 0.0;
        self.gameplay_tick.car_gear = 1;
        self.gameplay_tick.car_rpm = 0.15;
        self.gameplay_tick.vehicle_drive = VehicleDriveState::default();
        let _ = self.apply_saved_player_pose(grid_pos, grid_yaw);
    }

    fn sync_autodrom_from_championship(&mut self) {
        if !self.gameplay_tick.championship.active {
            return;
        }
        let champ = &self.gameplay_tick.championship;
        let race = &mut self.gameplay_tick.autodrom_race;
        race.active = true;
        race.checkpoints_xz = champ.checkpoints_xz;
        race.course_target = champ.course_target;
        race.current_lap = champ.current_lap;
        race.checkpoint_index = champ.checkpoint_index;
        race.checkpoints_passed = champ.checkpoints_passed;
        race.race_elapsed_ms = champ.round_elapsed_ms;
        race.position = champ.live_position;
        race.rival_progress = champ.rival_progress;
        race.rival_xz = champ.rival_xz;
        race.distance_to_checkpoint_m = champ.distance_to_checkpoint_m;
        race.finished = matches!(
            champ.phase,
            crate::racing_championship::ChampionshipPhase::RoundStandings
                | crate::racing_championship::ChampionshipPhase::PodiumFinish
        );
        race.won = race.finished && champ.competitors[0].last_round_place == 1;
        race.banner_timer_ms = champ.banner_timer_ms;
        race.last_banner = champ.last_banner.clone();
    }

    // ========================================================================
    // Milestone 43: Full Binary Mid-Mission Save Capture & Restore
    // ========================================================================

    /// Capture a complete mid-mission [`crate::binary_savegame::BinarySaveSnapshot`]
    /// covering player pose/HP/weapons, vehicle state, economy, campaign chapter
    /// enemies, standalone hostiles, Extreme rotation, police pursuit, and
    /// Racing Championship progress.
    pub fn capture_binary_save_snapshot(
        &self,
        mission_name: &str,
        completed_missions: &[String],
    ) -> crate::binary_savegame::BinarySaveSnapshot {
        let gt = &self.gameplay_tick;
        let effective_mission = {
            let trimmed = mission_name.trim();
            if !trimmed.is_empty() {
                trimmed.to_string()
            } else if !gt.active_mission_name.trim().is_empty() {
                gt.active_mission_name.trim().to_string()
            } else {
                "freeride".to_string()
            }
        };

        let player_actor = self.resolve_gameplay_player_actor();
        let player_frame = self.resolve_gameplay_player_frame(player_actor);
        let live_player_pos = if let Some(car_actor) = gt.in_car {
            self.resolve_live_actor_frame(car_actor)
                .and_then(|f| self.frame_world_or_local_pos(f))
                .filter(|p| p.iter().all(|v| v.is_finite()))
                .unwrap_or_else(|| flush_vec3(self.game_inline.player_pos()))
        } else {
            player_frame
                .and_then(|f| self.frame_world_or_local_pos(f))
                .filter(|p| p.iter().all(|v| v.is_finite()))
                .unwrap_or_else(|| flush_vec3(self.game_inline.player_pos()))
        };
        let live_player_yaw = if gt.player_yaw.is_finite() {
            wrap_angle(gt.player_yaw)
        } else {
            0.0
        };

        let mut weapon_slots = [(0u32, 0u32); crate::binary_savegame::BINARY_WEAPON_SLOTS];
        for (dst, src) in weapon_slots.iter_mut().zip(gt.weapons.slots.iter()) {
            *dst = (u32::from(src.loaded), u32::from(src.reserve));
        }

        let player = crate::binary_savegame::BinaryPlayerState {
            pos: flush_vec3(live_player_pos),
            yaw: live_player_yaw,
            health: gt.combat.player_health,
            max_health: gt.combat.player_max_health,
            active_slot: (gt
                .weapons
                .active_slot
                .min(crate::binary_savegame::BINARY_WEAPON_SLOTS - 1))
                as u8,
            holstered: gt.weapons.holstered,
            in_car: gt.in_car.is_some(),
            weapon_slots,
        };

        let tracked_car_actor = self.tracked_vehicle_actor();
        let (car_pos, car_yaw) = if let Some(car_actor) = tracked_car_actor {
            if let Some(cframe) = self.resolve_live_actor_frame(car_actor) {
                let cpos = self
                    .frame_world_or_local_pos(cframe)
                    .filter(|p| p.iter().all(|v| v.is_finite()))
                    .map(flush_vec3)
                    .unwrap_or(player.pos);
                let cyaw = self
                    .loader
                    .as_ref()
                    .and_then(|l| l.content.actors.world.state(car_actor).ok())
                    .map(|st| yaw_from_direction(st.dir()))
                    .or_else(|| {
                        self.arena.state(cframe).ok().map(|st| {
                            yaw_from_direction([
                                st.world.elements[8],
                                st.world.elements[9],
                                st.world.elements[10],
                            ])
                        })
                    })
                    .filter(|v| v.is_finite())
                    .map(wrap_angle)
                    .unwrap_or(live_player_yaw);
                (cpos, cyaw)
            } else {
                (player.pos, live_player_yaw)
            }
        } else {
            (player.pos, live_player_yaw)
        };

        let (car_health, car_fuel) = self.tracked_vehicle_gauges(tracked_car_actor);
        let car = Some(crate::binary_savegame::BinaryCarState {
            pos: car_pos,
            yaw: car_yaw,
            car_health,
            car_fuel,
            speed_mps: finite_or_zero(gt.car_speed_mps),
            headlights_on: self.headlights_active(),
            speed_limiter_on: self.player_speed_limiter(),
        });

        let chapter_phase = match gt.campaign_chapter.phase {
            crate::campaign_missions::ChapterPhase::ActiveObjective => 0,
            crate::campaign_missions::ChapterPhase::EliminateHostiles => 1,
            crate::campaign_missions::ChapterPhase::ReachExit => 2,
            crate::campaign_missions::ChapterPhase::Complete => 3,
        };

        let mut enemies = Vec::new();
        if gt.campaign_chapter.active {
            for (idx, enemy) in gt.campaign_chapter.enemies_slice().iter().enumerate() {
                enemies.push(crate::binary_savegame::BinaryEnemyState {
                    index: idx as u32,
                    anchor_xz: [
                        finite_or_zero(enemy.anchor_xz[0]),
                        finite_or_zero(enemy.anchor_xz[1]),
                    ],
                    pos_xz: [
                        finite_or_zero(enemy.pos_xz[0]),
                        finite_or_zero(enemy.pos_xz[1]),
                    ],
                    hp: finite_or_zero(enemy.hp),
                    max_hp: finite_or_zero(enemy.max_hp),
                    alive: enemy.alive,
                });
            }
        }

        let chapter_count = if gt.campaign_chapter.active {
            gt.campaign_chapter.enemy_count as u32
        } else {
            0
        };
        let mut standalone_hostiles = Vec::new();
        for shooter in gt.hostile_ai.shooters() {
            if shooter.health <= 0
                || !shooter.pos.iter().all(|v| v.is_finite())
                || (chapter_count > 0 && shooter.id >= 1 && shooter.id <= chapter_count)
            {
                continue;
            }
            standalone_hostiles.push(crate::binary_savegame::BinaryStandaloneHostileState {
                hostile_id: shooter.id,
                pos: flush_vec3(shooter.pos),
                health: shooter.health as f32,
            });
        }

        crate::binary_savegame::BinarySaveSnapshot {
            mission_name: effective_mission,
            elapsed_ms: gt.elapsed_ms.min(u64::from(u32::MAX)) as u32,
            chapter_phase,
            cash_usd: gt.freeride_economy.cash_usd,
            fares_completed: gt.freeride_economy.fares_completed,
            fines_paid: gt.freeride_economy.fines_paid,
            extreme_current_index: gt.campaign_chapter.extreme.current_index as u32,
            extreme_completed_mask: gt.campaign_chapter.extreme.completed_mask,
            extreme_challenge_accepted: gt.campaign_chapter.extreme.challenge_accepted,
            police_tier: gt.police.tier().as_u8(),
            police_progress: clamp01(gt.police.progress()),
            championship_active: gt.championship.active,
            championship_round: gt.championship.round_index as u32,
            championship_points: gt.championship.points_array(),
            completed_missions: completed_missions.to_vec(),
            extensions: crate::binary_savegame::BinarySaveExtensions {
                vehicles: self.save_vehicle_damage(tracked_car_actor),
                race: self.gameplay_tick.saved_race(),
                garage_cars: gt.salieri_garage.stored_cars.clone(),
                unlocked_weapons_mask: gt.weapons.unlocked_weapons_mask,
                slot_weapon_ids: gt.weapons.slot_item_ids,
                item_ammo: gt.weapons.item_ammo,
                medkit_used: gt.campaign_chapter.medkit_used,
                parnik_phase: if gt.mise14_parnik.active {
                    gt.mise14_parnik.phase as u8
                } else {
                    0
                },
                vm_programs: self.capture_vm_program_states(),
                vm_programs_full: self.capture_vm_program_states_full(),
                world_state: self.capture_world_actor_state(),
            },
            player,
            car,
            enemies,
            standalone_hostiles,
        }
    }

    /// Capture live `Ready` `C_program` VM execution states for entity, detector,
    /// and global mission programs into `VMS1` records.
    pub fn capture_vm_program_states(&self) -> Vec<crate::binary_savegame::BinaryVmProgramState> {
        let Some(loader) = self.loader.as_ref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let capture_program =
            |kind: u8,
             owner_id: u32,
             program: &crate::original_program::CProgram,
             out: &mut Vec<crate::binary_savegame::BinaryVmProgramState>| {
                if out.len() >= 512 {
                    return;
                }
                let Some(rt) = program.runtime() else {
                    return;
                };
                if rt.stage != crate::original_program::RuntimeStage::Ready {
                    return;
                }
                let floats = rt
                    .fields
                    .floats
                    .as_deref()
                    .unwrap_or(&[])
                    .iter()
                    .take(1024)
                    .map(|&v| finite_or_zero(v))
                    .collect();
                out.push(crate::binary_savegame::BinaryVmProgramState {
                    kind,
                    owner_id,
                    program_counter: rt.fields.program_counter(),
                    elapsed: rt.fields.elapsed,
                    command_time: rt.fields.command_time,
                    continuation: u8::from(rt.fields.continuation()),
                    floats,
                });
            };

        let world = &loader.content.actors.world;
        let mut seen = BTreeSet::new();
        for source in [
            ActorSource::Primary,
            ActorSource::Static,
            ActorSource::Active,
        ] {
            for slot in world.source(source) {
                let Some(actor) = *slot else {
                    continue;
                };
                if !seen.insert(actor.identity()) {
                    continue;
                }
                if let Ok(entity) = world.entity(actor) {
                    if let Some(program) = entity.program() {
                        capture_program(0, actor.identity(), program, &mut out);
                    }
                }
                if let Ok(detector) = world.detector(actor) {
                    if let Some(program) = detector.program() {
                        capture_program(1, actor.identity(), program, &mut out);
                    }
                }
            }
        }
        for (idx, program) in loader.content.programs().iter().enumerate() {
            if let Ok(owner_id) = u32::try_from(idx) {
                capture_program(2, owner_id, program, &mut out);
            }
        }
        out
    }

    /// Capture full live `Ready` `C_program` VM execution states (`VMS2`) for
    /// entity, detector, and global mission programs, translating volatile
    /// actor/frame registers into stable names so saves survive scene reloads.
    pub fn capture_vm_program_states_full(
        &self,
    ) -> Vec<crate::binary_savegame::BinaryVmProgramFullState> {
        let Some(loader) = self.loader.as_ref() else {
            return Vec::new();
        };
        let world = &loader.content.actors.world;
        let arena = &self.arena;
        let mut out = Vec::new();
        let mut capture_one =
            |kind: u8,
             owner_name: String,
             owner_id: u32,
             program: &crate::original_program::CProgram| {
                if out.len() >= 512 {
                    return;
                }
                let Some(snap) = program.capture_full_vm_state(
                    |actor_id| resolve_actor_stable_name(world, arena, actor_id),
                    |frame_id| resolve_frame_ref_stable_name(arena, frame_id),
                ) else {
                    return;
                };
                out.push(
                    crate::binary_savegame::BinaryVmProgramFullState::from_snapshot(
                        kind, owner_name, owner_id, snap,
                    ),
                );
            };

        let mut seen = BTreeSet::new();
        for source in [
            ActorSource::Primary,
            ActorSource::Static,
            ActorSource::Active,
        ] {
            for slot in world.source(source) {
                let Some(actor) = *slot else {
                    continue;
                };
                if !seen.insert(actor.identity()) {
                    continue;
                }
                if let Ok(entity) = world.entity(actor) {
                    if let Some(program) = entity.program() {
                        let owner_name = resolve_actor_stable_name(world, arena, actor)
                            .or_else(|| resolve_program_stable_name(program))
                            .unwrap_or_default();
                        capture_one(0, owner_name, actor.identity(), program);
                    }
                }
                if let Ok(detector) = world.detector(actor) {
                    if let Some(program) = detector.program() {
                        let owner_name = resolve_actor_stable_name(world, arena, actor)
                            .or_else(|| resolve_program_stable_name(program))
                            .unwrap_or_default();
                        capture_one(1, owner_name, actor.identity(), program);
                    }
                }
            }
        }
        for (idx, program) in loader.content.programs().iter().enumerate() {
            if let Ok(owner_id) = u32::try_from(idx) {
                let owner_name = resolve_program_stable_name(program)
                    .unwrap_or_else(|| format!("global_{owner_id}"));
                capture_one(2, owner_name, owner_id, program);
            }
        }
        out
    }

    fn collect_named_scene_frames(
        &self,
    ) -> (BTreeMap<String, FrameKey>, BTreeMap<String, FrameKey>) {
        let mut by_name = BTreeMap::new();
        let mut by_name_lower = BTreeMap::new();
        let mut stack: Vec<FrameKey> = Vec::new();
        if let Ok(Some(scene_key)) = self.scene() {
            stack.push(scene_key.root());
            if let Ok(scene) = self.arena.scene(scene_key) {
                for &sector in &scene.sectors {
                    stack.push(sector.frame());
                }
            }
        }
        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            for source in [
                ActorSource::Primary,
                ActorSource::Static,
                ActorSource::Active,
            ] {
                for slot in world.source(source) {
                    if let Some(actor) = *slot {
                        if let Some(fk) = self.resolve_live_actor_frame(actor) {
                            stack.push(fk);
                        }
                    }
                }
            }
        }
        let mut visited: BTreeSet<u32> = BTreeSet::new();
        while let Some(fk) = stack.pop() {
            if !visited.insert(fk.0) {
                continue;
            }
            if let Some(name) = resolve_frame_key_stable_name(&self.arena, fk) {
                let lower = name.to_ascii_lowercase();
                by_name.entry(name).or_insert(fk);
                by_name_lower.entry(lower).or_insert(fk);
            }
            if let Ok(links) = self.arena.links(fk) {
                if let Some(child) = links.child {
                    stack.push(child);
                }
                if let Some(next) = links.next {
                    stack.push(next);
                }
            }
        }
        (by_name, by_name_lower)
    }

    /// Restore full live `Ready` `C_program` VM execution states (`VMS2`), matching
    /// stably by `(kind, owner_name)` with `owner_id` fallback and re-resolving
    /// saved actor/frame register names to current live handles.
    pub fn restore_vm_program_states_full(
        &mut self,
        states: &[crate::binary_savegame::BinaryVmProgramFullState],
    ) -> usize {
        if states.is_empty() {
            return 0;
        }
        let (frames_by_name, frames_by_name_lower) = self.collect_named_scene_frames();
        let frame_refs_by_name: BTreeMap<String, FrameReferenceId> = frames_by_name
            .iter()
            .map(|(k, &fk)| (k.clone(), self.arena.lookup_reference(fk)))
            .collect();
        let frame_refs_by_name_lower: BTreeMap<String, FrameReferenceId> = frames_by_name_lower
            .iter()
            .map(|(k, &fk)| (k.clone(), self.arena.lookup_reference(fk)))
            .collect();

        let Some(loader) = self.loader.as_mut() else {
            return 0;
        };
        let arena = &self.arena;
        let mut actors_by_identity: BTreeMap<u32, ActorReferenceId> = BTreeMap::new();
        let mut actors_by_name: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut actors_by_name_lower: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut entity_by_name: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut entity_by_name_lower: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut detector_by_name: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut detector_by_name_lower: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut global_by_name: BTreeMap<String, usize> = BTreeMap::new();
        let mut global_by_name_lower: BTreeMap<String, usize> = BTreeMap::new();

        {
            let world = &loader.content.actors.world;
            let mut seen = BTreeSet::new();
            for source in [
                ActorSource::Primary,
                ActorSource::Static,
                ActorSource::Active,
            ] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    if !seen.insert(actor.identity()) {
                        continue;
                    }
                    actors_by_identity.insert(actor.identity(), actor);
                    if let Some(name) = resolve_actor_stable_name(world, arena, actor) {
                        let lower = name.to_ascii_lowercase();
                        actors_by_name.entry(name.clone()).or_insert(actor);
                        actors_by_name_lower.entry(lower.clone()).or_insert(actor);
                        if world.entity(actor).is_ok() {
                            entity_by_name.entry(name.clone()).or_insert(actor);
                            entity_by_name_lower.entry(lower.clone()).or_insert(actor);
                        }
                        if world.detector(actor).is_ok() {
                            detector_by_name.entry(name).or_insert(actor);
                            detector_by_name_lower.entry(lower).or_insert(actor);
                        }
                    }
                    if let Ok(entity) = world.entity(actor) {
                        if let Some(pname) = entity.program().and_then(resolve_program_stable_name)
                        {
                            let lower = pname.to_ascii_lowercase();
                            entity_by_name.entry(pname).or_insert(actor);
                            entity_by_name_lower.entry(lower).or_insert(actor);
                        }
                    }
                    if let Ok(detector) = world.detector(actor) {
                        if let Some(pname) =
                            detector.program().and_then(resolve_program_stable_name)
                        {
                            let lower = pname.to_ascii_lowercase();
                            detector_by_name.entry(pname).or_insert(actor);
                            detector_by_name_lower.entry(lower).or_insert(actor);
                        }
                    }
                }
            }
            for (idx, program) in loader.content.programs().iter().enumerate() {
                if let Some(pname) = resolve_program_stable_name(program) {
                    let lower = pname.to_ascii_lowercase();
                    global_by_name.entry(pname).or_insert(idx);
                    global_by_name_lower.entry(lower).or_insert(idx);
                }
            }
        }

        let lookup_actor = |name: &str| -> Option<ActorReferenceId> {
            actors_by_name.get(name).copied().or_else(|| {
                actors_by_name_lower
                    .get(&name.to_ascii_lowercase())
                    .copied()
            })
        };
        let lookup_frame = |name: &str| -> Option<FrameReferenceId> {
            frame_refs_by_name.get(name).copied().or_else(|| {
                frame_refs_by_name_lower
                    .get(&name.to_ascii_lowercase())
                    .copied()
            })
        };

        let mut restored = 0usize;
        for state in states {
            let snap = state.to_snapshot();
            let owner_trimmed = state.owner_name.trim();
            match state.kind {
                0 => {
                    let actor = (!owner_trimmed.is_empty())
                        .then(|| {
                            entity_by_name.get(owner_trimmed).copied().or_else(|| {
                                entity_by_name_lower
                                    .get(&owner_trimmed.to_ascii_lowercase())
                                    .copied()
                            })
                        })
                        .flatten()
                        .or_else(|| actors_by_identity.get(&state.owner_id).copied());
                    let Some(actor) = actor else {
                        continue;
                    };
                    let world = &mut loader.content.actors.world;
                    if let Ok(Some(mut program)) = world.take_entity_program(actor) {
                        if program.restore_full_vm_state(&snap, lookup_actor, lookup_frame) {
                            restored += 1;
                        }
                        let _ = world.return_entity_program(actor, Some(program));
                    }
                }
                1 => {
                    let actor = (!owner_trimmed.is_empty())
                        .then(|| {
                            detector_by_name.get(owner_trimmed).copied().or_else(|| {
                                detector_by_name_lower
                                    .get(&owner_trimmed.to_ascii_lowercase())
                                    .copied()
                            })
                        })
                        .flatten()
                        .or_else(|| actors_by_identity.get(&state.owner_id).copied());
                    let Some(actor) = actor else {
                        continue;
                    };
                    let world = &mut loader.content.actors.world;
                    if let Ok(Some(mut program)) = world.take_detector_program(actor) {
                        if program.restore_full_vm_state(&snap, lookup_actor, lookup_frame) {
                            restored += 1;
                        }
                        let _ = world.return_detector_program(actor, Some(program));
                    }
                }
                2 => {
                    let idx = (!owner_trimmed.is_empty())
                        .then(|| {
                            global_by_name.get(owner_trimmed).copied().or_else(|| {
                                global_by_name_lower
                                    .get(&owner_trimmed.to_ascii_lowercase())
                                    .copied()
                            })
                        })
                        .flatten()
                        .unwrap_or(state.owner_id as usize);
                    if let Some(program) = loader.content.program_mut(idx) {
                        if program.restore_full_vm_state(&snap, lookup_actor, lookup_frame) {
                            restored += 1;
                        }
                    }
                }
                _ => {}
            }
        }
        restored
    }

    /// Capture live world door, entity/NPC, detector, broken glass, objective,
    /// countdown timer, and unbreakable car states (`WRL1`). Returns `None` when
    /// none of those world records exist on the session.
    pub fn capture_world_actor_state(
        &self,
    ) -> Option<crate::binary_savegame::BinaryWorldActorState> {
        use crate::binary_savegame::{
            BinaryDetectorState, BinaryDoorState, BinaryEntityActorState, BinaryWorldActorState,
            MAX_BROKEN_WORLD_GLASS, MAX_MISSION_OBJECTIVES, MAX_UNBREAKABLE_CARS,
            MAX_WORLD_DETECTORS, MAX_WORLD_DOORS, MAX_WORLD_ENTITIES,
        };

        let mut doors = Vec::new();
        let mut entities = Vec::new();
        let mut detectors = Vec::new();
        let mut unbreakable_cars = Vec::new();
        let mut unbreakable_seen = BTreeSet::new();

        let player_actor = self.resolve_gameplay_player_actor();
        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            let mut seen = BTreeSet::new();
            for source in [
                ActorSource::Primary,
                ActorSource::Static,
                ActorSource::Active,
            ] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    if !seen.insert(actor.identity()) {
                        continue;
                    }
                    let Ok(st) = world.state(actor) else {
                        continue;
                    };

                    if self
                        .gameplay_tick
                        .mission_scripts
                        .unbreakable_cars
                        .contains(&actor.identity())
                        && unbreakable_cars.len() < MAX_UNBREAKABLE_CARS
                    {
                        if let Some(car_name) = resolve_actor_stable_name(world, &self.arena, actor)
                        {
                            if unbreakable_seen.insert(car_name.to_ascii_lowercase()) {
                                unbreakable_cars.push(car_name);
                            }
                        }
                    }

                    match st.vtable {
                        ActorVtable::Door if doors.len() < MAX_WORLD_DOORS => {
                            let Some(frame_name) =
                                resolve_actor_stable_name(world, &self.arena, actor)
                            else {
                                continue;
                            };
                            let Ok(door) = world.door(actor) else {
                                continue;
                            };
                            let active = self
                                .gameplay_tick
                                .active_doors
                                .iter()
                                .find(|d| d.actor == actor);
                            let in_gameinit = (door.flags & DOORF_IN_GAMEINIT) != 0;
                            let open = if let Some(ad) = active {
                                matches!(
                                    ad.motion,
                                    DoorMotionState::Open | DoorMotionState::Opening
                                )
                            } else if in_gameinit {
                                matches!(
                                    door.motion_state(),
                                    Some(DoorMotionState::Open | DoorMotionState::Opening)
                                ) || door.open != 0
                            } else {
                                door.open != 0
                            };
                            let angle = if let Some(ad) = active {
                                finite_or_zero(ad.angle)
                            } else if in_gameinit {
                                finite_or_zero(door.angle)
                            } else if open {
                                finite_or_zero(door.max_angle)
                            } else {
                                0.0
                            };
                            let locked = door.is_locked() || (door.flags & DOORF_LOCKED) != 0;
                            let usable = (door.flags & DOORF_NO_USE) == 0
                                && (!in_gameinit || door.using_listed);
                            doors.push(BinaryDoorState {
                                frame_name,
                                open,
                                locked,
                                usable,
                                angle,
                            });
                        }
                        ActorVtable::Entity | ActorVtable::Human
                            if Some(actor) != player_actor
                                && entities.len() < MAX_WORLD_ENTITIES =>
                        {
                            let Some(frame_name) =
                                resolve_actor_stable_name(world, &self.arena, actor)
                            else {
                                continue;
                            };
                            let frame = self.resolve_live_actor_frame(actor);
                            let pos = frame
                                .and_then(|fk| self.frame_world_or_local_pos(fk))
                                .filter(|p| p.iter().all(|v| v.is_finite()))
                                .unwrap_or_else(|| flush_vec3(st.pos()));
                            let yaw = frame
                                .and_then(|fk| self.arena.state(fk).ok())
                                .map(|fst| {
                                    yaw_from_direction([
                                        fst.world.elements[8],
                                        fst.world.elements[9],
                                        fst.world.elements[10],
                                    ])
                                })
                                .filter(|v| v.is_finite())
                                .unwrap_or_else(|| yaw_from_direction(st.dir()));
                            let yaw = if yaw.is_finite() {
                                wrap_angle(yaw)
                            } else {
                                0.0
                            };
                            let (health, active_weapon_id, in_car_name) =
                                if let Ok(human) = world.human(actor) {
                                    let hp =
                                        finite_or_zero(human.current_properties.float_component(
                                            crate::human_actor::HUMAN_PROPERTY_ENERGY,
                                        ));
                                    let weapon = human.weapon_kind();
                                    let car_name = human.car().and_then(|car_actor| {
                                        resolve_actor_stable_name(world, &self.arena, car_actor)
                                    });
                                    (hp, weapon, car_name)
                                } else {
                                    (0.0, 0, None)
                                };
                            let (ai_state, ai_substate) = if let Ok(entity) = world.entity(actor) {
                                let gi = entity.game_init_state();
                                if gi.ai_state != 0 || gi.ai_substate != 0 {
                                    (gi.ai_state, gi.ai_substate.max(0) as u32)
                                } else if let Some(&(s, sub, _)) = self
                                    .gameplay_tick
                                    .mission_scripts
                                    .entity_ai_states
                                    .get(&actor.identity())
                                {
                                    (s, sub)
                                } else {
                                    (0, 0)
                                }
                            } else {
                                self.gameplay_tick
                                    .mission_scripts
                                    .entity_ai_states
                                    .get(&actor.identity())
                                    .map_or((0, 0), |&(s, sub, _)| (s, sub))
                            };
                            entities.push(BinaryEntityActorState {
                                frame_name,
                                pos: flush_vec3(pos),
                                yaw,
                                health,
                                ai_state,
                                ai_substate,
                                active_weapon_id,
                                dead: st.get_dead(),
                                in_car_name,
                            });
                        }
                        ActorVtable::Detector if detectors.len() < MAX_WORLD_DETECTORS => {
                            let Some(frame_name) =
                                resolve_actor_stable_name(world, &self.arena, actor)
                            else {
                                continue;
                            };
                            let Ok(det) = world.detector(actor) else {
                                continue;
                            };
                            let wait_for_use = det.wait_for_use
                                || self.gameplay_tick.mission_scripts.is_waiting_for_use(actor);
                            detectors.push(BinaryDetectorState {
                                frame_name,
                                signal: i32::from(det.get_signal()),
                                wait_for_use,
                                wait_for_hit: det.wait_for_hit,
                            });
                        }
                        _ => {}
                    }
                }
            }
        }

        let mut broken_world_glass = Vec::new();
        let mut glass_seen = BTreeSet::new();
        for &(frame, _) in &self.gameplay_tick.shattered_glass_frames {
            if broken_world_glass.len() >= MAX_BROKEN_WORLD_GLASS {
                break;
            }
            if let Some(name) = resolve_frame_key_stable_name(&self.arena, frame) {
                if glass_seen.insert(name.to_ascii_lowercase()) {
                    broken_world_glass.push(name);
                }
            }
        }

        let mission_objectives: Vec<i32> = self
            .game_inline
            .objectives()
            .iter()
            .take(MAX_MISSION_OBJECTIVES)
            .map(|&id| id as i32)
            .collect();

        let active_timer_ms = self.indicators.as_ref().and_then(|hud| {
            hud.is_shown(crate::indicators::INDF_TIMER)
                .then(|| hud.timer_get_interval())
        });

        if doors.is_empty()
            && entities.is_empty()
            && detectors.is_empty()
            && broken_world_glass.is_empty()
            && mission_objectives.is_empty()
            && active_timer_ms.is_none()
            && unbreakable_cars.is_empty()
        {
            return None;
        }

        Some(BinaryWorldActorState {
            doors,
            entities,
            detectors,
            broken_world_glass,
            mission_objectives,
            active_timer_ms,
            unbreakable_cars,
        })
    }

    /// Restore live world door, entity/NPC, detector, broken glass, objective,
    /// countdown timer, and unbreakable car states from a `WRL1` payload with
    /// zero frame/using-object leaks.
    pub fn restore_world_actor_state(
        &mut self,
        world_state: &crate::binary_savegame::BinaryWorldActorState,
    ) {
        let (frames_by_name, frames_by_name_lower) = self.collect_named_scene_frames();

        // Build deterministic name -> actor lookup tables from live ActorWorld.
        let mut doors_by_name: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut doors_by_name_lower: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut entities_by_name: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut entities_by_name_lower: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut detectors_by_name: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut detectors_by_name_lower: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut cars_by_name: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut cars_by_name_lower: BTreeMap<String, ActorReferenceId> = BTreeMap::new();

        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            let mut seen = BTreeSet::new();
            for source in [
                ActorSource::Primary,
                ActorSource::Static,
                ActorSource::Active,
            ] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    if !seen.insert(actor.identity()) {
                        continue;
                    }
                    let Ok(st) = world.state(actor) else {
                        continue;
                    };
                    let Some(name) = resolve_actor_stable_name(world, &self.arena, actor) else {
                        continue;
                    };
                    let lower = name.to_ascii_lowercase();
                    match st.vtable {
                        ActorVtable::Door => {
                            doors_by_name.entry(name).or_insert(actor);
                            doors_by_name_lower.entry(lower).or_insert(actor);
                        }
                        ActorVtable::Entity | ActorVtable::Human => {
                            entities_by_name.entry(name).or_insert(actor);
                            entities_by_name_lower.entry(lower).or_insert(actor);
                        }
                        ActorVtable::Detector => {
                            detectors_by_name.entry(name).or_insert(actor);
                            detectors_by_name_lower.entry(lower).or_insert(actor);
                        }
                        ActorVtable::Car | ActorVtable::CarEx | ActorVtable::TrafficCar => {
                            cars_by_name.entry(name).or_insert(actor);
                            cars_by_name_lower.entry(lower).or_insert(actor);
                        }
                        _ => {}
                    }
                }
            }
        }

        // 1. Restore C_door actors (locked, usable, open/closed, angle).
        for saved in &world_state.doors {
            let key = saved.frame_name.trim();
            let Some(actor) = doors_by_name
                .get(key)
                .copied()
                .or_else(|| doors_by_name_lower.get(&key.to_ascii_lowercase()).copied())
            else {
                continue;
            };
            let door_meta = self.loader.as_mut().and_then(|loader| {
                let world = &mut loader.content.actors.world;
                let _ = world.set_door_locked(actor, saved.locked);
                let door = world.door(actor).ok()?;
                let in_gameinit = (door.flags & DOORF_IN_GAMEINIT) != 0;
                let max_angle = if door.max_angle.is_finite() && door.max_angle.abs() > 0.05 {
                    door.max_angle.abs().clamp(0.1, 3.0)
                } else {
                    std::f32::consts::FRAC_PI_2
                };
                let open_speed = if door.open_speed.is_finite() && door.open_speed > 1e-5 {
                    door.open_speed.clamp(0.0005, 0.05)
                } else {
                    0.004
                };
                let close_speed = if door.close_speed.is_finite() && door.close_speed > 1e-5 {
                    door.close_speed.clamp(0.0005, 0.05)
                } else {
                    0.004
                };
                let reverse = door.reverse != 0;
                if in_gameinit {
                    let _ = world.door_enable_using(actor, saved.usable, &mut self.using_object);
                    let angle = finite_or_zero(saved.angle);
                    let percent = if saved.open || angle.abs() > 1e-4 {
                        if max_angle > 1e-4 {
                            (angle / max_angle * 100.0).clamp(0.0, 100.0)
                        } else if saved.open {
                            100.0
                        } else {
                            0.0
                        }
                    } else {
                        0.0
                    };
                    let _ = world.door_set_open_pose(
                        &mut self.arena,
                        &mut self.collision,
                        actor,
                        percent,
                    );
                }
                Some((in_gameinit, max_angle, open_speed, close_speed, reverse))
            });
            if let Some((false, max_angle, open_speed, close_speed, reverse)) = door_meta {
                let angle = if saved.angle.is_finite() && saved.angle.abs() > 1e-4 {
                    saved
                        .angle
                        .clamp(-std::f32::consts::PI, std::f32::consts::PI)
                } else if saved.open {
                    max_angle
                } else {
                    0.0
                };
                if saved.open || angle.abs() > 1e-4 {
                    if let Some(door_frame) = self.resolve_live_actor_frame(actor) {
                        let orig_rot =
                            self.arena
                                .graph
                                .frame_rotation(door_frame)
                                .unwrap_or(SQuat {
                                    wxyz: [1.0, 0.0, 0.0, 0.0],
                                });
                        self.gameplay_tick.active_doors.push(ActiveDoorState {
                            actor,
                            frame: door_frame,
                            orig_rot,
                            base_rot: orig_rot,
                            angle,
                            max_angle,
                            open_speed,
                            close_speed,
                            reverse,
                            motion: if saved.open {
                                DoorMotionState::Open
                            } else {
                                DoorMotionState::Closed
                            },
                        });
                        Self::apply_door_frame_rotation(
                            &mut self.arena,
                            door_frame,
                            orig_rot,
                            reverse,
                            angle,
                        );
                    }
                }
            }
        }

        // 2. Restore C_entity / mission human actors (pos, yaw, health, AI state, weapon, dead, car seat).
        for saved in &world_state.entities {
            let key = saved.frame_name.trim();
            let Some(actor) = entities_by_name.get(key).copied().or_else(|| {
                entities_by_name_lower
                    .get(&key.to_ascii_lowercase())
                    .copied()
            }) else {
                continue;
            };
            let clean_pos = flush_vec3(saved.pos);
            let dir = direction_from_yaw(wrap_angle(finite_or_zero(saved.yaw)));
            if let Some(frame) = self.resolve_live_actor_frame(actor) {
                let local_pos = self.world_pos_to_frame_local(frame, clean_pos);
                let _ = self.arena.set_frame_position(frame, local_pos);
                let _ = self.arena.set_frame_direction(frame, dir, 0.0);
                let _ = self.arena.update_frame(frame);
            }
            let car_actor = saved.in_car_name.as_deref().and_then(|car_name| {
                let ckey = car_name.trim();
                cars_by_name
                    .get(ckey)
                    .copied()
                    .or_else(|| cars_by_name_lower.get(&ckey.to_ascii_lowercase()).copied())
            });
            if let Some(loader) = self.loader.as_mut() {
                let world = &mut loader.content.actors.world;
                if let Ok(base) = world.state_mut_inner(actor) {
                    base.set_pos(clean_pos);
                    base.set_dir(dir);
                }
                let _ = world.set_actor_dead(actor, saved.dead);
                let _ = world.set_human_property(
                    actor,
                    crate::human_actor::HUMAN_PROPERTY_ENERGY,
                    finite_or_zero(saved.health).max(0.0),
                );
                if let Ok(human) = world.human_mut(actor) {
                    human.set_weapon_kind(saved.active_weapon_id);
                }
                let _ = world.set_human_car(actor, car_actor);
                if let Ok(entity) = world.entity_mut(actor) {
                    let gi = entity.game_init_state_mut();
                    gi.ai_state = saved.ai_state;
                    gi.ai_substate = saved.ai_substate as i32;
                }
            }
            if saved.ai_state != 0 || saved.ai_substate != 0 {
                self.gameplay_tick
                    .mission_scripts
                    .entity_ai_states
                    .insert(actor.identity(), (saved.ai_state, saved.ai_substate, 0));
            } else {
                self.gameplay_tick
                    .mission_scripts
                    .entity_ai_states
                    .remove(&actor.identity());
            }
        }

        // 3. Restore C_detector actors (signal, wait_for_hit, wait_for_use).
        for saved in &world_state.detectors {
            let key = saved.frame_name.trim();
            let Some(actor) = detectors_by_name.get(key).copied().or_else(|| {
                detectors_by_name_lower
                    .get(&key.to_ascii_lowercase())
                    .copied()
            }) else {
                continue;
            };
            if let Some(loader) = self.loader.as_mut() {
                let world = &mut loader.content.actors.world;
                let _ = world.set_detector_signal(actor, saved.signal != 0);
                if let Ok(mut flags) = world.detector_collision_flags(actor) {
                    flags.wait_for_hit = saved.wait_for_hit;
                    let _ = world.set_detector_collision_flags(actor, flags);
                }
                if saved.wait_for_use {
                    if !self.gameplay_tick.mission_scripts.is_waiting_for_use(actor) {
                        let entry = mission_script_tick::DetectorWaitForUseEntry {
                            actor,
                            action: 0,
                            in_sector: false,
                        };
                        let _ = entry.arm(
                            world,
                            &mut self.arena,
                            &mut self.using_object,
                            &mut self.gameplay_tick.mission_scripts.waiting_for_use,
                        );
                    }
                } else {
                    self.gameplay_tick
                        .mission_scripts
                        .waiting_for_use
                        .retain(|entry| entry.actor != actor);
                    let _ = self
                        .using_object
                        .del_object(crate::using_object::UsingObjectId::Detector(actor));
                }
            }
        }

        // 4. Re-hide broken world glass frames while saving original on-state for zero-leak teardown.
        for glass_name in &world_state.broken_world_glass {
            let key = glass_name.trim();
            let Some(frame) = frames_by_name
                .get(key)
                .copied()
                .or_else(|| frames_by_name_lower.get(&key.to_ascii_lowercase()).copied())
            else {
                continue;
            };
            if self.arena.frame(frame).is_err()
                || self
                    .gameplay_tick
                    .shattered_glass_frames
                    .iter()
                    .any(|&(f, _)| f == frame)
            {
                continue;
            }
            let orig_on = u32::from(self.arena.graph.frame_is_on(frame).unwrap_or(false));
            if orig_on != 0 {
                self.gameplay_tick
                    .shattered_glass_frames
                    .push((frame, orig_on));
                let _ = self.arena.set_frame_on(frame, 0);
            }
        }

        // 5. Restore active script objectives.
        self.game_inline.mission_objectives_clear();
        for &obj_id in &world_state.mission_objectives {
            if obj_id > 0 {
                self.game_inline.mission_objectives_add(obj_id as u32);
            }
        }

        // 6. Restore countdown timer state.
        if let Some(hud) = self.indicators.as_mut() {
            if let Some(timer_ms) = world_state.active_timer_ms {
                hud.add_flags(crate::indicators::INDF_TIMER);
                hud.timer_set_interval(timer_ms);
            } else {
                self.game_inline.timer_off();
                hud.remove_flags(crate::indicators::INDF_TIMER);
            }
        }

        // 7. Restore script-protected unbreakable cars.
        self.gameplay_tick.mission_scripts.unbreakable_cars.clear();
        for car_name in &world_state.unbreakable_cars {
            let key = car_name.trim();
            if let Some(car_actor) = cars_by_name
                .get(key)
                .copied()
                .or_else(|| cars_by_name_lower.get(&key.to_ascii_lowercase()).copied())
            {
                self.gameplay_tick
                    .mission_scripts
                    .unbreakable_cars
                    .insert(car_actor.identity());
            }
        }
    }

    /// Restore live `Ready` `C_program` VM execution states from `VMS1` binary
    /// save records, safely clamping each `program_counter` strictly below its
    /// active instruction count. Returns the number of restored VM programs.
    pub fn restore_vm_program_states(
        &mut self,
        states: &[crate::binary_savegame::BinaryVmProgramState],
    ) -> usize {
        if states.is_empty() {
            return 0;
        }
        let Some(loader) = self.loader.as_mut() else {
            return 0;
        };
        let needs_actor_map = states.iter().any(|s| s.kind == 0 || s.kind == 1);
        let mut actors_by_identity = BTreeMap::new();
        if needs_actor_map {
            let world = &loader.content.actors.world;
            for source in [
                ActorSource::Primary,
                ActorSource::Static,
                ActorSource::Active,
            ] {
                for slot in world.source(source) {
                    if let Some(actor) = *slot {
                        actors_by_identity.entry(actor.identity()).or_insert(actor);
                    }
                }
            }
        }

        let mut restored = 0usize;
        for state in states {
            match state.kind {
                0 => {
                    let Some(&actor) = actors_by_identity.get(&state.owner_id) else {
                        continue;
                    };
                    let world = &mut loader.content.actors.world;
                    if let Ok(Some(mut program)) = world.take_entity_program(actor) {
                        if program.restore_vm_state(
                            state.program_counter,
                            state.elapsed,
                            state.command_time,
                            state.continuation != 0,
                            &state.floats,
                        ) {
                            restored += 1;
                        }
                        let _ = world.return_entity_program(actor, Some(program));
                    }
                }
                1 => {
                    let Some(&actor) = actors_by_identity.get(&state.owner_id) else {
                        continue;
                    };
                    let world = &mut loader.content.actors.world;
                    if let Ok(Some(mut program)) = world.take_detector_program(actor) {
                        if program.restore_vm_state(
                            state.program_counter,
                            state.elapsed,
                            state.command_time,
                            state.continuation != 0,
                            &state.floats,
                        ) {
                            restored += 1;
                        }
                        let _ = world.return_detector_program(actor, Some(program));
                    }
                }
                2 => {
                    if let Some(program) = loader.content.program_mut(state.owner_id as usize) {
                        if program.restore_vm_state(
                            state.program_counter,
                            state.elapsed,
                            state.command_time,
                            state.continuation != 0,
                            &state.floats,
                        ) {
                            restored += 1;
                        }
                    }
                }
                _ => {}
            }
        }
        restored
    }

    fn find_any_live_car_actor(&self, near_pos: [f32; 3]) -> Option<(ActorReferenceId, FrameKey)> {
        let loader = self.loader.as_ref()?;
        let world = &loader.content.actors.world;
        let mut best: Option<(ActorReferenceId, FrameKey, f32)> = None;
        for source in [ActorSource::Primary, ActorSource::Static] {
            for slot in world.source(source) {
                let Some(actor) = *slot else {
                    continue;
                };
                let Ok(st) = world.state(actor) else {
                    continue;
                };
                if !matches!(
                    st.vtable,
                    ActorVtable::Car | ActorVtable::CarEx | ActorVtable::TrafficCar
                ) {
                    continue;
                }
                let Some(cframe) = self.resolve_live_actor_frame(actor) else {
                    continue;
                };
                let cpos = self.frame_world_or_local_pos(cframe).unwrap_or(st.pos());
                let dist_sq = if near_pos.iter().all(|v| v.is_finite())
                    && cpos.iter().all(|v| v.is_finite())
                {
                    let dx = cpos[0] - near_pos[0];
                    let dz = cpos[2] - near_pos[2];
                    dx * dx + dz * dz
                } else {
                    0.0
                };
                if best.is_none_or(|(_, _, bd)| dist_sq < bd) {
                    best = Some((actor, cframe, dist_sq));
                }
            }
        }
        best.map(|(a, f, _)| (a, f))
    }

    fn exit_car_for_restore(
        &mut self,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
        primary_sector: Option<FrameKey>,
    ) -> Result<(), String> {
        let passenger = self.player_is_passenger();
        let Some(car_actor) = self.gameplay_tick.in_car.take() else {
            return Ok(());
        };
        if self.resolve_live_actor_frame(car_actor).is_some()
            && !passenger
            && !self.gameplay_tick.unlocked_cars.contains(&car_actor)
        {
            self.gameplay_tick.unlocked_cars.push(car_actor);
        }
        if let Some(pframe) = player_frame {
            let restore_parent = self
                .gameplay_tick
                .player_pre_car_parent
                .take()
                .filter(|&parent| self.arena.frame(parent).is_ok())
                .or(primary_sector);
            let _ = self.arena.link_frame(pframe, restore_parent, 0);
            let _ = self.arena.set_frame_on(pframe, 1);
            let _ = self.arena.update_frame(pframe);
            let exit_key =
                self.desired_player_anim_key(&GameplayInputState::default(), false, false);
            self.apply_player_blended_animation(pframe, exit_key, 0, 0.0, true)?;
        } else {
            self.gameplay_tick.player_pre_car_parent = None;
        }
        let _ = self.leave_gameplay_seat(player_actor);
        self.restore_saved_brake_lights();
        self.gameplay_tick.punctured_wheel_spark_positions.clear();
        self.gameplay_tick.car_speed_mps = 0.0;
        self.gameplay_tick.prev_car_speed_mps = 0.0;
        self.gameplay_tick.car_steer_rad = 0.0;
        self.gameplay_tick.car_gear = 0;
        self.gameplay_tick.car_rpm = 0.0;
        self.gameplay_tick.engine_smoke_alpha = 0.0;
        self.gameplay_tick.vehicle_drive = VehicleDriveState::default();
        let mut settings = GameplayCameraSettings;
        let _ = self
            .camera_runtime
            .set_car(&mut self.arena, None, &mut settings);
        if let Some(indicators) = self.indicators.as_mut() {
            indicators.radar_set_player_car(None);
            indicators.remove_flags(INDF_TACHOMETR);
        }
        Ok(())
    }

    fn setup_extreme_challenge_for_restore(
        &mut self,
        index: usize,
        player_xz: [f32; 2],
        accepted: bool,
    ) {
        let clamped = index.min(crate::campaign_missions::EXTREME_CHALLENGE_COUNT - 1);
        let spec = &crate::campaign_missions::EXTREME_CHALLENGES[clamped];
        let chapter = &mut self.gameplay_tick.campaign_chapter;
        let yaw = finite_or_zero(chapter.extreme.start_yaw);
        let project = |origin: [f32; 2], local: [f32; 2]| -> [f32; 2] {
            let (sin_y, cos_y) = yaw.sin_cos();
            let fwd = [sin_y, cos_y];
            let right = [cos_y, -sin_y];
            [
                origin[0] + right[0] * local[0] + fwd[0] * local[1],
                origin[1] + right[1] * local[0] + fwd[1] * local[1],
            ]
        };

        let beacon_xz = project(chapter.spawn_xz, spec.beacon_offset_xz);
        let enemy_count =
            (spec.enemy_count as usize).min(crate::campaign_missions::CAMPAIGN_MAX_ENEMIES);
        let mut enemies = [crate::campaign_missions::ChapterEnemy::default();
            crate::campaign_missions::CAMPAIGN_MAX_ENEMIES];
        for (i, slot) in enemies.iter_mut().take(enemy_count).enumerate() {
            let spread = if enemy_count <= 1 {
                0.0
            } else {
                let frac = (i as f32) / ((enemy_count - 1) as f32);
                (frac - 0.5) * 2.2
            };
            let radius = 2.5 + ((i % 2) as f32) * 1.5;
            let (s, c) = spread.sin_cos();
            let local_offset = [
                spec.target_offset_xz[0] + s * radius,
                spec.target_offset_xz[1] + c * radius,
            ];
            let anchor_xz = project(beacon_xz, local_offset);
            *slot = crate::campaign_missions::ChapterEnemy {
                anchor_xz,
                pos_xz: anchor_xz,
                hp: 100.0,
                max_hp: 100.0,
                alive: true,
                patrol_phase: (i as f32) * 1.3,
            };
        }

        chapter.extreme.active = true;
        chapter.extreme.current_index = clamped;
        chapter.extreme.waving_man_beacon_xz = beacon_xz;
        chapter.extreme.challenge_accepted = accepted;
        chapter.extreme.active_banner = Some(spec.czech_banner);
        chapter.target_xz = if accepted {
            project(beacon_xz, spec.target_offset_xz)
        } else {
            beacon_xz
        };
        chapter.enemies = enemies;
        chapter.enemy_count = enemy_count;
        chapter.medkit_used = false;
        chapter.medkit_xz = Some(project(
            chapter.spawn_xz,
            [
                spec.beacon_offset_xz[0] * 0.5 + 2.5,
                spec.beacon_offset_xz[1] * 0.5,
            ],
        ));
        chapter.distance_to_target_m = dist_xz_finite(player_xz, chapter.target_xz).unwrap_or(0.0);
    }

    /// Restore a full mid-mission [`crate::binary_savegame::BinarySaveSnapshot`]
    /// onto live gameplay state, player/car transforms, weapons, economy,
    /// campaign enemies, standalone hostiles, Extreme rotation, police pursuit,
    /// and Racing Championship standings without leaking host visuals.
    pub fn apply_binary_save_snapshot(
        &mut self,
        snapshot: &crate::binary_savegame::BinarySaveSnapshot,
    ) -> Result<(), String> {
        let saved_race = self.validate_save_target(snapshot)?;
        // 1. Ensure scene initialization has completed BEFORE restoring saved state
        //    so Tick 1 (`initialized_from_scene == false`) never clobbers restored pose/state.
        self.ensure_initialized_from_scene()?;

        if let Some(settings) = saved_race {
            self.restore_script_race_owner(settings)?;
        }

        // 2. Tear down transient & M42 visual state cleanly before overwriting actor/hostile tables.
        self.release_garage_spawned_car();
        self.release_police_roadblocks();
        self.release_hostile_visuals();
        self.release_dropped_weapons();
        self.restore_active_doors();
        self.cancel_lockpick();
        self.restore_vehicle_damage()?;
        self.restore_vehicle_deform_backups();
        self.restore_punctured_wheels();
        self.restore_shattered_glass_frames();
        self.gameplay_tick.grenade_explosions.clear();
        self.reset_lip_sync_state();
        self.gameplay_tick.hostile_ai.clear();
        self.gameplay_tick.combat_targets.clear();
        self.gameplay_tick.combat_target_y.clear();
        self.gameplay_tick.last_shot_hit_zone = None;
        self.gameplay_tick.fuel_empty_toast_cooldown_ms = 0;

        // 3. Enable Racing Championship mode before restoring pose/speed/standings when saved.
        let restore_championship = snapshot.restores_championship();
        if restore_championship && !self.gameplay_tick.championship.active {
            self.enable_racing_championship()?;
        } else if !restore_championship && self.gameplay_tick.race_grid.is_some() {
            self.gameplay_tick.championship = Default::default();
        }

        if self.gameplay_tick.race_grid.is_some() {
            self.restore_race_grid(snapshot)?;
        }
        self.gameplay_tick.elapsed_ms = u64::from(snapshot.elapsed_ms);

        // Restore player health & game-over state.
        let max_hp = snapshot.player.max_health.max(1);
        let hp = snapshot.player.health.clamp(0, max_hp);
        self.restore_player_lives(hp, max_hp);

        // Restore all 6 weapon slots, active slot, and holster state.
        for (dst, &(loaded, reserve)) in self
            .gameplay_tick
            .weapons
            .slots
            .iter_mut()
            .zip(snapshot.player.weapon_slots.iter())
        {
            dst.loaded = loaded.min(u32::from(u16::MAX)) as u16;
            dst.reserve = reserve.min(u32::from(u16::MAX)) as u16;
        }
        self.gameplay_tick.weapons.active_slot = usize::from(snapshot.player.active_slot)
            .min(self.gameplay_tick.weapons.slots.len() - 1);
        self.gameplay_tick.weapons.holstered = snapshot.player.holstered;
        self.gameplay_tick.salieri_garage.stored_cars = snapshot.extensions.garage_cars.clone();
        self.gameplay_tick.salieri_garage.close();
        self.gameplay_tick.salieri_garage.selected_index = 0;
        self.gameplay_tick.yellow_pete_gunshop.close();
        self.gameplay_tick.yellow_pete_gunshop.selected_index = 0;
        self.gameplay_tick.weapons.item_ammo = [None; 15];
        if snapshot.extensions.unlocked_weapons_mask != 0 {
            self.gameplay_tick.weapons.unlocked_weapons_mask =
                snapshot.extensions.unlocked_weapons_mask;
            self.gameplay_tick.weapons.slot_item_ids = snapshot.extensions.slot_weapon_ids;
            for (idx, &item_id) in snapshot.extensions.slot_weapon_ids.iter().enumerate() {
                if let Some(spec) = crate::combat_gameplay::mafia_weapon_spec(item_id) {
                    let slot = &mut self.gameplay_tick.weapons.slots[idx];
                    slot.label = spec.hud_label;
                    slot.cooldown_ms = spec.cooldown_ms;
                    slot.is_throwable =
                        spec.kind == crate::combat_gameplay::MafiaWeaponKind::Thrown;
                    slot.mag_size = match spec.kind {
                        crate::combat_gameplay::MafiaWeaponKind::Melee => 0,
                        crate::combat_gameplay::MafiaWeaponKind::Thrown => {
                            if item_id == crate::combat_gameplay::GAMEITEM_MOLOTOV {
                                crate::combat_gameplay::MOLOTOV_MAX_AMMO as u16
                            } else {
                                crate::combat_gameplay::GRENADE_MAX_AMMO as u16
                            }
                        }
                        _ => spec.mag_size.min(u32::from(u16::MAX)) as u16,
                    };
                }
            }
        } else {
            let defaults = LiveWeaponInventory::default();
            self.gameplay_tick.weapons.unlocked_weapons_mask =
                crate::combat_gameplay::DEFAULT_UNLOCKED_WEAPONS_MASK;
            self.gameplay_tick.weapons.slot_item_ids =
                crate::combat_gameplay::DEFAULT_SLOT_ITEM_IDS;
            for (dst, def) in self
                .gameplay_tick
                .weapons
                .slots
                .iter_mut()
                .zip(defaults.slots.iter())
            {
                dst.label = def.label;
                dst.cooldown_ms = def.cooldown_ms;
                dst.is_throwable = def.is_throwable;
                dst.mag_size = def.mag_size;
            }
        }
        if snapshot.extensions.item_ammo.iter().any(Option::is_some) {
            self.gameplay_tick.weapons.item_ammo = snapshot.extensions.item_ammo;
        }
        for idx in 0..self.gameplay_tick.weapons.slots.len() {
            let item_id = self.gameplay_tick.weapons.slot_item_ids[idx];
            if let Some(spec_idx) = crate::combat_gameplay::mafia_weapon_spec_index(item_id) {
                let slot = self.gameplay_tick.weapons.slots[idx];
                self.gameplay_tick.weapons.item_ammo[spec_idx] = Some((slot.loaded, slot.reserve));
            }
        }
        self.restore_sniper_scope_fov();

        // Restore car telemetry. Headlights need the final seat owner below.
        if let Some(car) = snapshot.car {
            self.gameplay_tick.combat.car_health = finite_or_zero(car.car_health).clamp(0.0, 100.0);
            self.gameplay_tick.combat.car_fuel = finite_or_zero(car.car_fuel).clamp(0.0, 1.0);
        }

        // 4. Explicitly reconcile `snapshot.player.in_car` BEFORE applying pose & car speed.
        let primary_sector = self
            .scene()
            .ok()
            .flatten()
            .and_then(|s| self.arena.scene_primary_sector(s).ok())
            .map(|sector| sector.frame());
        let player_actor = self.resolve_gameplay_player_actor();
        let player_frame = self.resolve_gameplay_player_frame(player_actor);

        self.prepare_saved_traffic(&snapshot.extensions.vehicles, primary_sector)?;
        let saved_vehicle = snapshot.extensions.vehicles.iter().find(|car| car.tracked);
        let saved_actor = saved_vehicle.and_then(|car| self.saved_vehicle_actor(car));
        if saved_actor.is_some_and(|(actor, _)| !self.gameplay_tick.race_allows_car(actor)) {
            return Err("saved driver does not own the selected racer".into());
        }
        if saved_vehicle.is_some() && saved_actor.is_none() {
            // A stale model/slot must not transfer its legacy gauges to a different car.
            self.gameplay_tick.combat.car_health = crate::combat_gameplay::DEFAULT_CAR_HEALTH;
            self.gameplay_tick.combat.car_fuel = crate::combat_gameplay::DEFAULT_CAR_FUEL;
        }
        if self.gameplay_tick.in_car.is_some()
            && (!snapshot.player.in_car
                || (saved_vehicle.is_some()
                    && saved_actor.map(|(actor, _)| actor) != self.gameplay_tick.in_car))
        {
            self.exit_car_for_restore(player_actor, player_frame, primary_sector)?;
        }
        if snapshot.player.in_car && self.gameplay_tick.in_car.is_none() {
            if let Some(pframe) = player_frame {
                let search_pos = snapshot.car.map_or(snapshot.player.pos, |c| c.pos);
                let target_car = if saved_vehicle.is_some() {
                    saved_actor
                } else {
                    self.gameplay_tick
                        .unlocked_cars
                        .last()
                        .copied()
                        .and_then(|actor| {
                            self.resolve_live_actor_frame(actor)
                                .map(|frame| (actor, frame))
                        })
                        .or_else(|| self.find_nearest_boardable_car(search_pos))
                        .or_else(|| {
                            self.gameplay_tick
                                .initial_spawn_pos
                                .and_then(|sp| self.find_nearest_boardable_car(sp))
                        })
                        .or_else(|| self.find_any_live_car_actor(search_pos))
                };
                if let Some((car_actor, car_frame)) = target_car {
                    self.board_car_immediately(car_actor, car_frame, player_actor, pframe)?;
                }
            }
        }

        // Boarding installs the rider's current preference. Restore the saved
        // preference only once the final driver/passenger state is known.
        if let Some(car) = snapshot.car {
            self.set_player_speed_limiter(car.speed_limiter_on);
        }

        // 5. Apply saved player pose and vehicle pose/speed cleanly.
        if snapshot.player.in_car && self.gameplay_tick.in_car.is_some() {
            if let Some(car) = snapshot.car {
                let _ = self.apply_saved_player_pose(car.pos, car.yaw);
                let spd = finite_or_zero(car.speed_mps);
                self.gameplay_tick.car_speed_mps = spd;
                self.gameplay_tick.prev_car_speed_mps = spd;
                self.gameplay_tick.vehicle_drive.speed_mps = spd;
            } else {
                let _ = self.apply_saved_player_pose(snapshot.player.pos, snapshot.player.yaw);
            }
        } else {
            let _ = self.apply_saved_player_pose(snapshot.player.pos, snapshot.player.yaw);
            if let Some(car) = snapshot.car.filter(|_| saved_vehicle.is_none()) {
                let parked_car = self
                    .gameplay_tick
                    .unlocked_cars
                    .last()
                    .copied()
                    .and_then(|actor| {
                        self.resolve_live_actor_frame(actor)
                            .map(|frame| (actor, frame))
                    })
                    .or_else(|| self.find_any_live_car_actor(car.pos));
                if let Some((car_actor, cframe)) = parked_car {
                    if car.pos.iter().all(|v| v.is_finite()) {
                        let clean_pos = flush_vec3(car.pos);
                        let local_pos = self.world_pos_to_frame_local(cframe, clean_pos);
                        let _ = self.arena.set_frame_position(cframe, local_pos);
                        if let Some(loader) = self.loader.as_mut() {
                            if let Ok(base) = loader.content.actors.world.state_mut_inner(car_actor)
                            {
                                base.set_pos(clean_pos);
                            }
                        }
                    }
                    if car.yaw.is_finite() {
                        let dir = direction_from_yaw(wrap_angle(car.yaw));
                        let _ = self.arena.set_frame_direction(cframe, dir, 0.0);
                        if let Some(loader) = self.loader.as_mut() {
                            if let Ok(base) = loader.content.actors.world.state_mut_inner(car_actor)
                            {
                                base.set_dir(dir);
                            }
                        }
                    }
                    let _ = self.arena.update_frame(cframe);
                }
            }
        }

        self.apply_saved_vehicle_damage(snapshot)?;
        self.gameplay_tick.city_tick.headlights_override = snapshot
            .car
            .filter(|_| snapshot.player.in_car && !self.gameplay_tick.player_vehicle_disabled())
            .and_then(|saved| {
                self.player_driven_car()
                    .map(|car| (car, saved.headlights_on))
            });

        // Restore Freeride economy cash, completed fares, and fines paid.
        self.gameplay_tick.freeride_economy.cash_usd = snapshot.cash_usd.max(0);
        self.gameplay_tick.freeride_economy.fares_completed = snapshot.fares_completed;
        self.gameplay_tick.freeride_economy.fines_paid = snapshot.fines_paid;

        // 6. Restore campaign chapter phase, Extreme sub-mission targets/beacon, and enemy states.
        let is_extreme = self.gameplay_tick.campaign_chapter.extreme.active
            || snapshot.mission_name.eq_ignore_ascii_case("EXTREME");
        if !self.gameplay_tick.campaign_chapter.active && is_extreme {
            self.gameplay_tick.campaign_chapter =
                crate::campaign_missions::CampaignChapterState::for_mission(
                    "EXTREME",
                    snapshot.player.pos,
                    snapshot.player.yaw,
                );
        }
        let restored_phase = match snapshot.chapter_phase {
            1 => crate::campaign_missions::ChapterPhase::EliminateHostiles,
            2 => crate::campaign_missions::ChapterPhase::ReachExit,
            3 => crate::campaign_missions::ChapterPhase::Complete,
            _ => crate::campaign_missions::ChapterPhase::ActiveObjective,
        };
        if self.gameplay_tick.campaign_chapter.active || !snapshot.enemies.is_empty() {
            if is_extreme {
                let clamped_idx = (snapshot.extreme_current_index as usize)
                    .min(crate::campaign_missions::EXTREME_CHALLENGE_COUNT - 1);
                let player_xz = [
                    finite_or_zero(snapshot.player.pos[0]),
                    finite_or_zero(snapshot.player.pos[2]),
                ];
                self.setup_extreme_challenge_for_restore(
                    clamped_idx,
                    player_xz,
                    snapshot.extreme_challenge_accepted,
                );
                self.gameplay_tick.campaign_chapter.extreme.completed_mask =
                    snapshot.extreme_completed_mask;
                self.gameplay_tick.campaign_chapter.extreme.unlocked_count =
                    self.gameplay_tick
                        .campaign_chapter
                        .extreme
                        .completed_count() as u8;
            }
            self.gameplay_tick.campaign_chapter.phase = restored_phase;
            if !snapshot.enemies.is_empty() {
                let mut max_count = 0usize;
                for slot in &mut self.gameplay_tick.campaign_chapter.enemies {
                    slot.alive = false;
                    slot.hp = 0.0;
                }
                for saved_e in &snapshot.enemies {
                    let idx = saved_e.index as usize;
                    if idx < crate::campaign_missions::CAMPAIGN_MAX_ENEMIES {
                        let slot = &mut self.gameplay_tick.campaign_chapter.enemies[idx];
                        slot.anchor_xz = [
                            finite_or_zero(saved_e.anchor_xz[0]),
                            finite_or_zero(saved_e.anchor_xz[1]),
                        ];
                        slot.pos_xz = [
                            finite_or_zero(saved_e.pos_xz[0]),
                            finite_or_zero(saved_e.pos_xz[1]),
                        ];
                        slot.hp = finite_or_zero(saved_e.hp).max(0.0);
                        slot.max_hp = finite_or_zero(saved_e.max_hp).max(1.0);
                        slot.alive = saved_e.alive && slot.hp > 0.0;
                        max_count = max_count.max(idx + 1);
                    }
                }
                self.gameplay_tick.campaign_chapter.enemy_count = max_count;
            }
        }

        self.gameplay_tick.campaign_chapter.medkit_used = snapshot.extensions.medkit_used;
        if self.gameplay_tick.mise14_parnik.active {
            self.gameplay_tick.mise14_parnik.phase = match snapshot.extensions.parnik_phase {
                1 => crate::campaign_missions::ParnikPhase::EliminateCouncilman,
                2 => crate::campaign_missions::ParnikPhase::EscapeToBoat,
                3 => crate::campaign_missions::ParnikPhase::MissionComplete,
                _ => crate::campaign_missions::ParnikPhase::FindCouncilman,
            };
        }

        // Re-register living campaign chapter enemies into `hostile_ai`.
        let ground_y = finite_or_zero(snapshot.player.pos[1]);
        if self.gameplay_tick.campaign_chapter.active {
            for (idx, enemy) in self
                .gameplay_tick
                .campaign_chapter
                .enemies_slice()
                .iter()
                .enumerate()
            {
                if !enemy.alive {
                    continue;
                }
                let id = (idx + 1) as u32;
                let e_hp = enemy.hp.ceil().max(1.0) as i32;
                let ey = self.query_ground_height([enemy.pos_xz[0], ground_y, enemy.pos_xz[1]]);
                self.gameplay_tick.hostile_ai.register_shooter(
                    crate::combat_gameplay::HostileCombatant::new(
                        id,
                        [enemy.pos_xz[0], ey, enemy.pos_xz[1]],
                        e_hp,
                    ),
                );
            }
        }

        // The save carries the alert and living officers, never arena handles,
        // an old road route or a claim that a 3D roadblock has been rebuilt.
        if self.police_enabled() && !restore_championship {
            self.gameplay_tick
                .police
                .restore_from_save(snapshot.police_tier, snapshot.police_progress);
        } else {
            self.gameplay_tick.police.reset();
        }

        // Restore standalone hostile shooters (e.g. dedicated guards / armed police).
        for hostile in &snapshot.standalone_hostiles {
            if !self.restore_police_officer_allowed(hostile.hostile_id) {
                continue;
            }
            if hostile.health <= 0.0 || !hostile.pos.iter().all(|v| v.is_finite()) {
                continue;
            }
            let h_hp = hostile.health.ceil().max(1.0) as i32;
            self.gameplay_tick.hostile_ai.register_shooter(
                crate::combat_gameplay::HostileCombatant::new(
                    hostile.hostile_id,
                    flush_vec3(hostile.pos),
                    h_hp,
                ),
            );
        }
        self.hide_restored_patrol_seats();

        self.gameplay_tick.police_alert = self.gameplay_tick.police.alert_kind();
        self.gameplay_tick.police_progress = self.gameplay_tick.police.progress();

        // 7. Non-circuit hosts can still read legacy championship standings.
        if self.gameplay_tick.race_grid.is_none()
            && (restore_championship || self.gameplay_tick.championship.active)
        {
            self.gameplay_tick.championship.restore_progress(
                snapshot.championship_round as usize,
                snapshot.championship_points,
            );
            self.sync_autodrom_from_championship();
        }

        if let Some(indicators) = self.indicators.as_mut() {
            indicators.player_set_lives(hp.max(0) as u32);
        }
        self.sync_combat_targets();
        if !snapshot.extensions.vm_programs_full.is_empty() {
            self.restore_vm_program_states_full(&snapshot.extensions.vm_programs_full);
        } else {
            self.restore_vm_program_states(&snapshot.extensions.vm_programs);
        }
        if let Some(world_state) = &snapshot.extensions.world_state {
            self.restore_world_actor_state(world_state);
        }
        Ok(())
    }

    // ========================================================================
    // Milestone 43: Tier 3 Police Roadblock Spawning & Zero-Leak Teardown
    // ========================================================================

    /// Host Tier 3 roadblock. Prefer a clear stretch of road 45..80 m ahead.
    /// Link each dedicated cruiser directly under the primary sector.
    fn spawn_police_roadblock(&mut self, primary_sector: Option<FrameKey>, player_pos: [f32; 3]) {
        // Escalation can occur with a live arrest crew. A restored save can
        // also have wounded officers on foot but no owned cruiser models.
        self.release_roadblock_models();

        let Some((mut center, yaw)) = self.roadblock_pose(player_pos) else {
            self.gameplay_tick.police.set_roadblock_active(false);
            return;
        };
        center[1] = self.query_ground_height(center);
        let (sin_y, cos_y) = yaw.sin_cos();
        let right_x = cos_y;
        let right_z = -sin_y;

        // Spawn 2 transverse police cruisers rotated ±75° across the road.
        let angle_offset = 75.0_f32.to_radians();
        let car_placements: [(f32, f32); 2] =
            [(-2.6, yaw + angle_offset), (2.6, yaw - angle_offset)];
        for (lat_m, car_yaw) in car_placements {
            let cx = flush_pc24(center[0] + right_x * lat_m);
            let cz = flush_pc24(center[2] + right_z * lat_m);
            let cy = self.query_ground_height([cx, center[1], cz]);
            let car_pos = [cx, cy, cz];
            let car_dir = direction_from_yaw(wrap_angle(car_yaw));

            for candidate in POLICE_ROADBLOCK_CAR_CANDIDATES {
                if self
                    .installation
                    .read_optional(candidate)
                    .ok()
                    .flatten()
                    .is_none()
                {
                    continue;
                }
                let Ok(model) = self.arena.create_model() else {
                    break;
                };
                let input_name = weapon_open_input_name(candidate);
                match self
                    .arena
                    .open_original_static_model(model, &self.installation, &input_name)
                {
                    Ok(_content) => {
                        let root = model.root();
                        // CRITICAL ZERO-LEAK RULE: NEVER call `scene_add_frame`;
                        // linking under `primary_sector` keeps frame refcount = 1.
                        let _ = self.arena.link_frame(root, primary_sector, 0);
                        let _ = self.arena.set_frame_position(root, car_pos);
                        let _ = self.arena.set_frame_direction(root, car_dir, 0.0);
                        let _ = self.arena.set_frame_on(root, 1);
                        let _ = self.arena.update_frame(root);
                        self.gameplay_tick.police_roadblock_models.push(model);
                        break;
                    }
                    Err(mut failure) => {
                        let _ = self
                            .arena
                            .transfer_shared_model_content(&mut failure.partial);
                        let _ = self.arena.close(model);
                        let _ = self.arena.release(model.root());
                    }
                }
            }
        }

        if self.gameplay_tick.police_roadblock_models.is_empty() {
            self.gameplay_tick.police.set_roadblock_active(false);
            return;
        }
        self.gameplay_tick.police_roadblock_pos = Some(center);
        self.gameplay_tick.police.set_roadblock_active(true);

        // Register 2 armed police officers flanking the roadblock cruisers.
        let officer_offsets: [(f32, f32); 2] = [(-3.8, 2.0), (3.8, 2.0)];
        for (i, (lat_m, fwd_m)) in officer_offsets.into_iter().enumerate() {
            let ox = flush_pc24(center[0] + right_x * lat_m + sin_y * fwd_m);
            let oz = flush_pc24(center[2] + right_z * lat_m + cos_y * fwd_m);
            let oy = self.query_ground_height([ox, center[1], oz]);
            let officer_id = crate::police_pursuit::POLICE_HOSTILE_ID_BASE + i as u32;
            if self
                .gameplay_tick
                .hostile_ai
                .shooters()
                .iter()
                .any(|s| s.id == officer_id && s.health > 0)
            {
                continue;
            }
            self.gameplay_tick.hostile_ai.register_shooter(
                crate::combat_gameplay::HostileCombatant::new(officer_id, [ox, oy, oz], 85),
            );
        }
    }

    /// Cleanly exit (if seated), tear down any live `ActorVtable::Car` actor & GameInit
    /// state, unlink, close, and release any 3D vehicle spawned from Salieri's Garage (`F6`)
    /// with guaranteed `zero_leaks=true`.
    pub fn release_garage_spawned_car(&mut self) {
        let spawned_actor = self.gameplay_tick.garage_spawned_car_actor.take();
        let spawned_model = self.gameplay_tick.garage_spawned_car.take();
        let spawned_record = self.gameplay_tick.garage_spawned_car_record.take();
        self.gameplay_tick.garage_spawned_car_name = None;

        if spawned_actor.is_none() && spawned_model.is_none() && spawned_record.is_none() {
            return;
        }

        let primary_sector = self
            .scene()
            .ok()
            .flatten()
            .and_then(|s| self.arena.scene_primary_sector(s).ok())
            .map(|sector| sector.frame());
        let player_actor = self.resolve_gameplay_player_actor();
        let player_frame = self.resolve_gameplay_player_frame(player_actor);

        // If Tommy is currently driving/seated inside this garage car, exit cleanly first.
        if let Some(actor) = spawned_actor {
            if self.gameplay_tick.in_car == Some(actor) {
                let _ = self.exit_car_for_restore(player_actor, player_frame, primary_sector);
            }
        }
        if let Some(model) = spawned_model {
            let root = model.root();
            if let Some(pframe) = player_frame {
                let parent_is_garage_car = self
                    .arena
                    .graph
                    .frame_parent_key(pframe)
                    .ok()
                    .flatten()
                    .is_some_and(|parent| parent == root);
                if parent_is_garage_car {
                    let restore_parent = self
                        .gameplay_tick
                        .player_pre_car_parent
                        .take()
                        .filter(|&p| self.arena.frame(p).is_ok())
                        .or(primary_sector);
                    let _ = self.arena.link_frame(pframe, restore_parent, 0);
                    let _ = self.arena.set_frame_on(pframe, 1);
                    let _ = self.arena.update_frame(pframe);
                }
            }
        }

        if let Some(actor) = spawned_actor {
            let root = spawned_model
                .map(|m| m.root())
                .or_else(|| self.resolve_live_actor_frame(actor));
            let orig_root_ref = root
                .filter(|&f| self.arena.frame(f).is_ok())
                .map(|f| self.arena.lookup_reference(f));

            let _ = self.retire_script_drive(actor);
            let _ = self.car_deactivate_in_session(actor, 0);
            self.actor_lists.active_actors.retain(|&id| id != actor);
            self.actor_lists.inactive_actors.retain(|&id| id != actor);
            if let Some(hud) = &mut self.indicators {
                hud.radar_remove_car(actor);
            }
            if let Some(loader) = self.loader.as_mut() {
                let world = &mut loader.content.actors.world;
                let _ = world.invalidate_temporary_links(actor, None);
                if let Some(p_id) = player_actor {
                    if let Ok(player) = world.player_mut(p_id) {
                        if player.watched_car() == Some(actor) {
                            player.clear_watched_car();
                        }
                    }
                }
            }
            let _ = self.car_game_done_in_session(actor);
            if let Some(frame) = root {
                if self.arena.frame(frame).is_ok() {
                    let frame_ref = self.arena.lookup_reference(frame);
                    self.fires.remove_for_frame(frame_ref);
                    self.forget_removed_vehicle(actor, frame);
                    if let Ok(Some(record)) =
                        crate::actor_world::get_frame_actor(&self.arena, frame)
                    {
                        if self.arena.actor_data_record(record).ok().flatten() == Some(actor) {
                            let _ =
                                crate::actor_world::set_frame_actor(&mut self.arena, frame, None);
                            let _ = self.arena.set_actor_data_record(record, None);
                            let _ = self.arena.retire_actor_data_record(record);
                        }
                    }
                    let _ = self.arena.link_frame(frame, None, 0);
                }
            }
            if let Some(record) = spawned_record {
                let _ = self.arena.set_actor_data_record(record, None);
                let _ = self.arena.retire_actor_data_record(record);
            }
            self.sledovacka.invalidate_chase_links(actor);
            self.game_lists.diff_actors.retain(|&id| id != actor);
            self.gameplay_tick.unlocked_cars.retain(|&id| id != actor);
            if let Some(loader) = self.loader.as_mut() {
                loader.content.actors.world.unload_actor(Some(actor));
                let _ = loader.content.release_diff_actor(actor, &mut self.arena);
            }
            // Safety net: if the car actor did not own/release its frame, close & release it now.
            if let (Some(model), Some(frame_ref)) = (spawned_model, orig_root_ref) {
                let frame = model.root();
                if self.arena.lookup_reference(frame) == frame_ref
                    && self.arena.frame(frame).is_ok()
                {
                    let _ = self.arena.link_frame(frame, None, 0);
                    if self
                        .arena
                        .state(frame)
                        .is_ok_and(|st| st.kind == FrameKind::Model)
                    {
                        let _ = self.arena.close(model);
                    }
                    let _ = self.arena.release(frame);
                }
            }
            return;
        }

        if let Some(record) = spawned_record {
            let _ = self.arena.set_actor_data_record(record, None);
            let _ = self.arena.retire_actor_data_record(record);
        }
        if let Some(model) = spawned_model {
            let root = model.root();
            if self.arena.frame(root).is_ok() {
                let _ = self.arena.link_frame(root, None, 0);
                if self
                    .arena
                    .state(root)
                    .is_ok_and(|st| st.kind == FrameKind::Model)
                {
                    let _ = self.arena.close(model);
                }
                let _ = self.arena.release(root);
            }
        }
    }

    /// Spawn a real boardable, drivable `ActorVtable::Car` vehicle from Salieri's
    /// Garage (`F6`) `4.5 m` in front of Tommy, snapped to the ground and oriented
    /// along `player_yaw`, registered cleanly in `ActorSource::Primary` & `primary_sector`
    /// with guaranteed zero-leak teardown on re-spawn, save-load, retry, and `dispose()`.
    ///
    /// If actor creation/binding fails for an unusual model, falls back safely without
    /// leaking any frame, model, sound, actor, or actor-data record.
    ///
    /// Returns `Ok(true)` if a `.4ds` candidate opened and was placed, or `Ok(false)`
    /// cleanly with zero leaks if no candidate model exists in the active installation.
    pub fn spawn_garage_vehicle(&mut self, model_id: &str) -> Result<bool, String> {
        use crate::actor_world::{get_frame_actor, set_frame_actor};
        use crate::mission_content_loading::SetupActorKind;

        self.release_garage_spawned_car();
        let candidates = crate::city_services::spawn_model_candidates_for_garage_id(model_id);
        let scene = self.scene().ok().flatten();
        let primary_sector = scene
            .and_then(|s| self.arena.scene_primary_sector(s).ok())
            .map(|sector| sector.frame());
        let player_actor = self.resolve_gameplay_player_actor();
        let player_frame = self.resolve_gameplay_player_frame(player_actor);
        let player_pos = player_frame
            .and_then(|f| self.frame_world_or_local_pos(f))
            .filter(|p| p.iter().all(|v| v.is_finite()))
            .unwrap_or_else(|| flush_vec3(self.game_inline.player_pos()));
        let player_yaw = wrap_angle(finite_or_zero(self.gameplay_tick.player_yaw));
        let (sin_y, cos_y) = player_yaw.sin_cos();
        let cx = flush_pc24(player_pos[0] + sin_y * 4.5);
        let cz = flush_pc24(player_pos[2] + cos_y * 4.5);
        let cy = self.query_ground_height([cx, player_pos[1], cz]);
        let car_pos = [cx, cy, cz];
        let car_dir = direction_from_yaw(player_yaw);

        for cand in candidates {
            if self
                .installation
                .read_optional(&cand)
                .ok()
                .flatten()
                .is_none()
            {
                continue;
            }
            let model = if let Some(scene_key) = scene {
                self.driver
                    .create_model_frame(&mut self.arena, &self.resources, scene_key)
                    .map_err(|err| format!("failed to allocate garage vehicle model: {err:?}"))?
            } else {
                self.arena
                    .create_model()
                    .map_err(|err| format!("failed to allocate garage vehicle model: {err:?}"))?
            };
            let input_name = weapon_open_input_name(&cand);
            match self
                .arena
                .open_original_static_model(model, &self.installation, &input_name)
            {
                Ok(_content) => {
                    let root = model.root();
                    let _ = self
                        .arena
                        .load_plain_visual_resources(model, &self.installation);
                    let _ = self
                        .arena
                        .rename_original_model(model, Some(b"salieri_garage_car"));
                    // CRITICAL ZERO-LEAK RULE: NEVER call `scene_add_frame`;
                    // linking under `primary_sector` keeps frame refcount = 1.
                    let _ = self.arena.link_frame(root, primary_sector, 0);
                    let _ = self.arena.set_frame_position(root, car_pos);
                    let _ = self.arena.set_frame_direction(root, car_dir, 0.0);
                    let _ = self.arena.set_frame_on(root, 1);
                    let _ = self.arena.update_frame(root);
                    let _ = self.sanitize_missing_traffic_light_projector_properties(model);

                    // Upgrade to a real boardable, drivable `ActorVtable::Car` actor when
                    // the session actor factory is live.
                    let can_spawn_actor = self
                        .loader
                        .as_ref()
                        .is_some_and(|l| l.content.admits_game_actors());
                    if can_spawn_actor {
                        let reference = self.arena.lookup_reference(root);
                        let created_actor = self
                            .loader
                            .as_mut()
                            .and_then(|l| l.content.create_setup_actor(SetupActorKind::Car).ok())
                            .flatten();
                        if let Some(actor) = created_actor {
                            let mut attached = false;
                            let init_res = self.loader.as_mut().unwrap().content.init_setup_actor(
                                actor,
                                reference,
                                &mut self.arena,
                                &self.installation,
                            );
                            if let Ok(state) = self
                                .loader
                                .as_mut()
                                .unwrap()
                                .content
                                .actors
                                .world
                                .state_mut_inner(actor)
                            {
                                if state.frame == Some(reference) {
                                    state.set_own_frame(true);
                                    attached = true;
                                }
                            }
                            let actor_ready = init_res.is_ok() && attached;
                            if actor_ready {
                                // Run full retail `C_car::GameInit` when `C_car::Init` succeeded
                                // and a live scene is available; safely roll back GameInit if an
                                // unusual model lacks auxiliary tables while keeping the actor drivable.
                                if matches!(init_res, Ok(true)) {
                                    if let Some(scene_key) = scene {
                                        if self.car_game_init_in_session(scene_key, actor).is_err()
                                        {
                                            let _ = self.car_game_done_in_session(actor);
                                        }
                                    }
                                }
                                let mut created_record = None;
                                if get_frame_actor(&self.arena, root).ok().flatten().is_none() {
                                    if let Ok(record) =
                                        self.arena.create_actor_data_record(Some(actor))
                                    {
                                        if set_frame_actor(&mut self.arena, root, Some(record))
                                            .is_ok()
                                        {
                                            created_record = Some(record);
                                        } else {
                                            let _ = self.arena.set_actor_data_record(record, None);
                                            let _ = self.arena.retire_actor_data_record(record);
                                        }
                                    }
                                }
                                let registered = self
                                    .loader
                                    .as_mut()
                                    .unwrap()
                                    .content
                                    .add_setup_actor(actor)
                                    .is_ok();
                                if registered {
                                    // Keep pose synchronized after `GameInit` / registration.
                                    let _ = self.arena.link_frame(root, primary_sector, 0);
                                    let _ = self.arena.set_frame_position(root, car_pos);
                                    let _ = self.arena.set_frame_direction(root, car_dir, 0.0);
                                    let _ = self.arena.set_frame_on(root, 1);
                                    let _ = self.arena.update_frame(root);
                                    if let Ok(base) = self
                                        .loader
                                        .as_mut()
                                        .unwrap()
                                        .content
                                        .actors
                                        .world
                                        .state_mut_inner(actor)
                                    {
                                        base.set_pos(car_pos);
                                        base.set_dir(car_dir);
                                    }
                                    if !self.gameplay_tick.unlocked_cars.contains(&actor) {
                                        self.gameplay_tick.unlocked_cars.push(actor);
                                    }
                                    self.gameplay_tick.garage_spawned_car = Some(model);
                                    self.gameplay_tick.garage_spawned_car_actor = Some(actor);
                                    self.gameplay_tick.garage_spawned_car_record = created_record;
                                    self.gameplay_tick.garage_spawned_car_name =
                                        Some(model_id.to_string());
                                    return Ok(true);
                                }
                                // Registration failed: tear down actor + record cleanly.
                                let _ = self.car_game_done_in_session(actor);
                                if let Some(record) = created_record {
                                    let _ = set_frame_actor(&mut self.arena, root, None);
                                    let _ = self.arena.set_actor_data_record(record, None);
                                    let _ = self.arena.retire_actor_data_record(record);
                                }
                            }
                            // Actor binding failed: release actor without leaking its frame or memory.
                            let _ = self.arena.link_frame(root, None, 0);
                            if let Some(loader) = self.loader.as_mut() {
                                loader.content.actors.world.unload_actor(Some(actor));
                                let _ = loader.content.release_diff_actor(actor, &mut self.arena);
                            }
                            // If `attached == true`, `release_diff_actor` already released `root`.
                            // Re-open or try next candidate; if `!attached`, keep static fallback below.
                            if attached {
                                if self.arena.lookup_reference(root) == reference
                                    && self.arena.frame(root).is_ok()
                                {
                                    let _ = self.arena.close(model);
                                    let _ = self.arena.release(root);
                                }
                                continue;
                            }
                            let _ = self.arena.link_frame(root, primary_sector, 0);
                            let _ = self.arena.update_frame(root);
                        }
                    }

                    // Safe static-model fallback when no actor factory is available (zero leaks).
                    self.gameplay_tick.garage_spawned_car = Some(model);
                    self.gameplay_tick.garage_spawned_car_actor = None;
                    self.gameplay_tick.garage_spawned_car_record = None;
                    self.gameplay_tick.garage_spawned_car_name = Some(model_id.to_string());
                    return Ok(true);
                }
                Err(mut failure) => {
                    let _ = self
                        .arena
                        .transfer_shared_model_content(&mut failure.partial);
                    let _ = self.arena.close(model);
                    let _ = self.arena.release(model.root());
                }
            }
        }
        Ok(false)
    }

    /// Cleanly unlink, close, and release every host-spawned 3D police roadblock
    /// cruiser model and tear down roadblock officer visuals with zero leaks.
    pub(crate) fn release_police_roadblocks(&mut self) {
        self.release_police_officers(pursuit::is_police_officer);
        self.release_patrol_cars();
        self.release_roadblock_models();
        self.gameplay_tick.police.set_roadblock_active(false);
        self.gameplay_tick.audio_bridge.set_siren(false);
    }

    fn release_roadblock_models(&mut self) {
        let models = std::mem::take(&mut self.gameplay_tick.police_roadblock_models);
        for model in models {
            self.release_roadblock_damage(model);
            let root = model.root();
            if self.arena.frame(root).is_ok() {
                let _ = self.arena.link_frame(root, None, 0);
                if self
                    .arena
                    .state(root)
                    .is_ok_and(|st| st.kind == FrameKind::Model)
                {
                    let _ = self.arena.close(model);
                }
                let _ = self.arena.release(root);
            }
        }
        self.gameplay_tick.police_roadblock_pos = None;
    }

    fn release_police_officers(&mut self, release: impl Fn(u32) -> bool) {
        let police_ids: Vec<u32> = self
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .filter(|s| release(s.id))
            .map(|s| s.id)
            .collect();
        for id in police_ids {
            self.gameplay_tick.hostile_ai.remove_shooter(id);
        }
        self.gameplay_tick.combat_targets.retain(|target| {
            !target
                .id
                .checked_sub(HOSTILE_AI_TARGET_ID_BASE)
                .is_some_and(&release)
        });

        // Tear down any hostile visual bindings belonging to police officers cleanly
        // (without triggering defeat weapon drops).
        let mut idx = 0usize;
        while idx < self.gameplay_tick.hostile_visuals.len() {
            if release(self.gameplay_tick.hostile_visuals[idx].hostile_id) {
                let binding = self.gameplay_tick.hostile_visuals.remove(idx);
                if self
                    .arena
                    .state(binding.frame)
                    .is_ok_and(|st| st.kind == FrameKind::Model)
                    && self.arena.model(ModelKey(binding.frame)).is_ok()
                {
                    let model = ModelKey(binding.frame);
                    // Restore any masked callback bits on Tier-A / Tier-B police human children
                    // before stopping animations or closing/restoring the model.
                    if let Ok(model_frames) = self.arena.model(model).map(|m| m.frames.clone()) {
                        let mut cb_idx = 0usize;
                        while cb_idx < self.gameplay_tick.saved_hostile_callback_flags.len() {
                            let (child, bits) =
                                self.gameplay_tick.saved_hostile_callback_flags[cb_idx];
                            if child == binding.frame || model_frames.contains(&child) {
                                self.gameplay_tick
                                    .saved_hostile_callback_flags
                                    .remove(cb_idx);
                                if self.arena.frame(child).is_ok() {
                                    let _ = self.arena.graph.change_flags(child, 0, bits);
                                }
                            } else {
                                cb_idx += 1;
                            }
                        }
                    }
                    for slot in [0u32, 1u32] {
                        let _ = self.arena.stop_original_model_animation(model, slot);
                        let _ = self
                            .arena
                            .set_model_animation_set_host(model, None, slot, 0.0, 0);
                    }
                }
                if let Some(model) = binding.owned_model {
                    let root = model.root();
                    if self.arena.frame(root).is_ok() {
                        let _ = self.arena.link_frame(root, None, 0);
                        if self
                            .arena
                            .state(root)
                            .is_ok_and(|st| st.kind == FrameKind::Model)
                        {
                            let _ = self.arena.close(model);
                        }
                        let _ = self.arena.release(root);
                    }
                } else if self.arena.frame(binding.frame).is_ok() {
                    if let Some(saved) = binding.saved_frame {
                        let restore_parent = saved
                            .orig_parent
                            .filter(|&parent| self.arena.frame(parent).is_ok());
                        let current_parent =
                            self.arena.links(saved.frame).ok().and_then(|l| l.parent);
                        if current_parent != restore_parent {
                            let _ = self.arena.link_frame(saved.frame, restore_parent, 0);
                        }
                        let _ = self.arena.set_frame_on(saved.frame, saved.orig_on);
                    }
                    if let Some((orig_pos, orig_dir)) = binding.saved_orig_pos_dir {
                        let _ = self.arena.set_frame_position(binding.frame, orig_pos);
                        let _ = self.arena.set_frame_direction(
                            binding.frame,
                            sanitize_direction(orig_dir),
                            0.0,
                        );
                    }
                    let _ = self.arena.update_frame(binding.frame);
                }
            } else {
                idx += 1;
            }
        }
    }

    /// The occupied vehicle follows the mission lighting unless its driver
    /// has switched the lamps manually. Other vehicles keep their own lights.
    pub fn headlights_active(&self) -> bool {
        self.gameplay_tick.in_car.is_some()
            && !self.gameplay_tick.player_vehicle_disabled()
            && self
                .gameplay_tick
                .city_tick
                .driver_headlights(self)
                .or_else(|| {
                    self.gameplay_tick
                        .in_car
                        .and_then(|car| self.vehicle_main_lights(car))
                })
                .unwrap_or_else(|| self.game_inline.night_mission())
    }

    /// Borrow disjoint session owners for [`crate::session_cutscene_host`] without
    /// exposing private `MissionLoadSession` fields outside `mission_load_session`.
    pub(crate) fn cutscene_host_parts_mut(
        &mut self,
    ) -> crate::session_cutscene_host::CutsceneOwners<'_> {
        let scene_key = self.scene().ok().flatten();
        let world = self.loader.as_mut().map(|loader| super::EntityBlockWorld {
            actors: &mut loader.content.actors.world,
            recording: Some(super::recorded_animation::RecordedMotionOwners {
                game: &mut self.game_inline,
                index: &self.anim_index,
                caches: &mut self.caches,
                cache_memory: &mut self.cache_memory,
                tracks: &mut self.animation_tracks,
                options: &self.mission_options,
                definitions: &self.definition_tables,
                sound_arena: &mut self.sound_arena,
                sound_table: &mut self.sound_table,
                presentation: &mut self.script_presentation,
            }),
            lists: &self.actor_lists,
            game_lists: &mut self.game_lists,
            scene: self.scene,
            driver: &mut self.driver,
            resources: &self.resources,
            initialized: self.game_initialized,
            collision: &mut self.collision,
        });
        crate::session_cutscene_host::CutsceneOwners {
            scene_key,
            effects: &mut self.effects,
            arena: &mut self.arena,
            entities: world,
            installation: &self.installation,
            loading_anim: &mut self.ls3df_loading_anim,
            pump: &mut self.host_message_pump,
            host: &mut self.gameplay_tick.cutscene_host,
            mission: &mut self.mission_counters,
        }
    }

    /// Drain queued [`mission_script_tick::CutsceneScriptCommand`] entries from
    /// mission scripts and advance active `.rep` cutscene playback by `dt_ms`.
    pub fn drain_and_tick_cutscene_host(&mut self, dt_ms: u32) -> Result<(), String> {
        if self.gameplay_tick.championship.active {
            self.gameplay_tick
                .mission_scripts
                .pending_cutscene_commands
                .clear();
            if self.gameplay_tick.cutscene_host.is_playing()
                || self.gameplay_tick.cutscene_host.holds_entities()
                || self.gameplay_tick.cutscene_host.active_rep_name.is_some()
                || self
                    .gameplay_tick
                    .cutscene_host
                    .dialog_camera_pose
                    .is_some()
            {
                crate::session_cutscene_host::release_session_cutscene_host(self);
            }
            self.gameplay_tick.mission_scripts.cutscene_playing_flag = false;
            return self.gameplay_tick.cutscene_host.check_entity_block();
        }
        self.gameplay_tick.cutscene_host.check_recording()?;
        // ExecuteCredits runs outside the game loop. The audio device keeps
        // consuming the current song, but C_game::Tick's fade clock is paused.
        let host = &self.gameplay_tick.cutscene_host;
        if host.credits.is_none() && host.suspended_tracks_ms.is_none() {
            self.game_inline.stream_shows.tick_script_fades(dt_ms);
        }
        let commands =
            std::mem::take(&mut self.gameplay_tick.mission_scripts.pending_cutscene_commands);
        if let Err(error) = self
            .apply_cutscene_commands(commands)
            .and_then(|()| self.advance_recording(dt_ms))
        {
            let error = format!("{}: {error}", self.recording_location());
            return Err(self.gameplay_tick.cutscene_host.interrupt_recording(error));
        }
        self.gameplay_tick.mission_scripts.cutscene_playing_flag =
            self.gameplay_tick.cutscene_host.is_playing();
        Ok(())
    }

    pub(super) fn apply_cutscene_commands(
        &mut self,
        commands: impl IntoIterator<Item = mission_script_tick::CutsceneScriptCommand>,
    ) -> Result<(), String> {
        for cmd in commands {
            match cmd {
                mission_script_tick::CutsceneScriptCommand::Clear => {
                    self.gameplay_tick
                        .cutscene_host
                        .recorder
                        .recording
                        .rec_clear();
                }
                mission_script_tick::CutsceneScriptCommand::AddActor { actor, name } => {
                    if !self
                        .gameplay_tick
                        .cutscene_host
                        .recorder
                        .rec_add_actor(&name, Some(actor.identity()))
                    {
                        return Err(format!("RECADDACTOR {name:?}: actor binding unavailable"));
                    }
                }
                mission_script_tick::CutsceneScriptCommand::Load { name } => {
                    self.load_recording(&name, cutscene::Recording::Partial)
                        .map_err(|error| format!("RECLOAD {name:?}: {error}"))?;
                }
                mission_script_tick::CutsceneScriptCommand::LoadFull { name } => {
                    self.load_recording(&name, cutscene::Recording::Full)
                        .map_err(|error| format!("RECLOADFULL {name:?}: {error}"))?;
                }
                mission_script_tick::CutsceneScriptCommand::Unload => {
                    crate::session_cutscene_host::release_session_cutscene_host(self);
                    self.gameplay_tick.cutscene_host.check_entity_block()?;
                    self.script_presentation
                        .restore_recording_hud(self.indicators.as_mut());
                    self.sound_arena.init();
                    mission_script_tick::presentation::destroy_film_streams(
                        &mut self.game_inline,
                        &mut self.game_lists,
                    );
                }
                mission_script_tick::CutsceneScriptCommand::DialogBegin {
                    left_actor,
                    right_actor,
                    raw: _,
                } => {
                    let owners = self.cutscene_host_parts_mut();
                    owners.host.begin_dialog(
                        left_actor,
                        right_actor,
                        owners.entities.as_ref().map(|w| &*w.actors),
                        owners.arena,
                    );
                }
                mission_script_tick::CutsceneScriptCommand::DialogEnd => {
                    self.gameplay_tick.cutscene_host.end_dialog();
                }
                mission_script_tick::CutsceneScriptCommand::DialogCamSwitch { actor, mode } => {
                    let owners = self.cutscene_host_parts_mut();
                    owners.host.switch_dialog_camera(
                        actor,
                        mode,
                        owners.entities.as_ref().map(|w| &*w.actors),
                        owners.arena,
                    );
                }
            }
        }

        Ok(())
    }

    /// Retain the bool API for explicit host starts. Automatic scene discovery
    /// reports a failed start at the next frame, even if its caller ignores it.
    pub fn try_start_rep_cutscene(&mut self, rep_path: &str) -> bool {
        if self.gameplay_tick.championship.active {
            return false;
        }
        match self.load_recording(rep_path, cutscene::Recording::Full) {
            Ok(()) => {
                self.gameplay_tick.mission_scripts.cutscene_playing_flag = true;
                true
            }
            Err(error) => {
                self.gameplay_tick.cutscene_host.recording_error =
                    Some(format!("RECLOADFULL {rep_path:?}: {error}"));
                false
            }
        }
    }

    /// Skip the currently playing `.rep` cutscene, stopping playback and
    /// clearing active cutscene camera/fade overrides.
    pub fn skip_active_cutscene(&mut self) {
        if self.gameplay_tick.cutscene_host.credits.take().is_some() {
            // The input ends ExecuteCredits, then playback resumes.
            return;
        }
        self.stop_recording_speech();
        let host = &self.gameplay_tick.cutscene_host;
        if host.recorder.state == crate::cutscene_recorder::CUTSCENE_PLAY || host.holds_entities() {
            self.with_recorder(|recorder, adapter| adapter.finish_playback(recorder));
        }
        let host = &mut self.gameplay_tick.cutscene_host;
        host.active_camera_pose = None;
        host.overlay_fade_alpha = 0.0;
        host.active_subtitle_id = None;
        host.active_subtitle_remaining_ms = 0;
        self.gameplay_tick.mission_scripts.cutscene_playing_flag = false;
    }

    /// Pop the next queued cutscene dubbing voice WAV path (e.g. `"sounds/00001234.wav"`).
    pub fn pop_cutscene_voice_path(&mut self) -> Option<String> {
        self.gameplay_tick.cutscene_host.pop_voice_path()
    }

    /// Tick a cutscene-only scene (`intro`, `intermezzo*`, `fmv*`): runs live
    /// mission scripts, drains/ticks the `.rep` cutscene host, and animates
    /// standing scene humans so characters never freeze in T-pose.
    pub fn tick_cutscene_scene_frame(&mut self, dt_ms: u32) -> Result<usize, String> {
        self.begin_mission_tick()?;
        self.gameplay_tick.cutscene_host.check_recording()?;
        let clamped_ms = dt_ms.clamp(GAME_TICK_MIN_MS, GAME_TICK_MAX_MS);
        let host = &self.gameplay_tick.cutscene_host;
        if host.credits.is_some() || host.suspended_tracks_ms.is_some() {
            self.drain_and_tick_cutscene_host(clamped_ms)?;
            return Ok(0);
        }

        let mut script_state = std::mem::take(&mut self.gameplay_tick.mission_scripts);
        let script_res = mission_script_tick::tick_mission_scripts_in_gameplay(
            self,
            &mut script_state,
            clamped_ms,
        );
        self.gameplay_tick.mission_scripts = script_state;
        let _ = script_res?;

        self.check_cutscene_scripts()?;
        self.drain_and_tick_cutscene_host(clamped_ms)?;
        self.tick_vehicle_lights(clamped_ms)?;
        self.tick_lip_sync(clamped_ms);
        self.tick_cutscene_animations(clamped_ms)
    }

    /// Consume the one-shot glass-shatter audio trigger set when a vehicle
    /// windshield/window or scene glass frame shatters from a heavy crash or gunfire.
    pub fn take_glass_shatter_audio_trigger(&mut self) -> bool {
        std::mem::take(&mut self.gameplay_tick.pending_glass_shatter_sfx)
    }

    /// Start facial/jaw lip-sync speech morphing for `speech_stem` using
    /// `tables/dat/{speech_stem}.dat` via [`DabingOwner`] ->
    /// [`ModelArena::set_morph_weight`] (falling back to a deterministic
    /// 2.5-second phoneme envelope and/or jaw/head bone articulation when the
    /// `.dat` file or morph-capable face frame is absent).
    pub fn start_lip_sync_speech(&mut self, speech_stem: &str) {
        let speaker = self.resolve_gameplay_player_actor().map(Speaker::Human);
        self.start_speaker_lip_sync(speech_stem, speaker, None);
    }

    fn start_speaker_lip_sync(
        &mut self,
        speech_stem: &str,
        speaker: Option<Speaker>,
        playback: Option<SpeechPlayback>,
    ) {
        // Explicit soundless API replaces any prior single-speaker fallback.
        // Live audio lines join `active_speech` (`ActiveSpeechPool`, up to 4
        // concurrent speakers) without resetting or cancelling other speakers.
        if playback.is_none()
            && (self.gameplay_tick.active_speech.is_some()
                || self.gameplay_tick.lip_sync_face_frame.is_some()
                || self.gameplay_tick.lip_sync_fallback_jaw.is_some()
                || self.gameplay_tick.lip_sync_fallback_ms != 0)
        {
            self.reset_lip_sync_state();
        }

        let trimmed = speech_stem.trim();
        let cleaned = trimmed
            .trim_start_matches("tables/dat/")
            .trim_start_matches("tables\\dat\\")
            .trim_start_matches("sounds/")
            .trim_start_matches("sounds\\")
            .trim_end_matches(".dat")
            .trim_end_matches(".DAT")
            .trim_end_matches(".wav")
            .trim_end_matches(".WAV");
        let stem = if cleaned.is_empty() {
            "speech"
        } else {
            cleaned
        };

        let dat_path = format!("tables/dat/{stem}.dat");
        let raw_bytes = self
            .installation
            .read_optional_original_path(&dat_path)
            .ok()
            .flatten()
            .or_else(|| self.installation.read_optional(&dat_path).ok().flatten());

        let data_words = raw_bytes
            .as_deref()
            .and_then(decode_dabing_dat_words)
            .unwrap_or_else(|| synthesize_lip_sync_dat_words(stem));

        let total_frames = data_words.first().copied().unwrap_or(2).saturating_sub(1);
        let speech_duration_ms = playback.as_ref().map_or_else(
            || {
                total_frames
                    .saturating_mul(DABING_FRAME_TIME_MS)
                    .clamp(400, 10_000)
            },
            SpeechPlayback::duration_ms,
        );
        let root = speaker.and_then(|s| self.speaker_root(s));
        let (face, jaw) = speaker
            .zip(root)
            .map(|(speaker, root)| self.speech_targets(speaker, root))
            .unwrap_or_default();
        let target = face.or(jaw);
        let target_ref = target.map(|frame| self.arena.lookup_reference(frame));

        if playback.is_some() {
            // If this same speaker is already active in the pool, release ONLY
            // their prior channel/jaw so concurrent speakers stay undisturbed.
            if let Some(tref) = target_ref {
                let replaced = self
                    .gameplay_tick
                    .active_speech
                    .retain_and_collect_removed(|entry| entry.target != Some(tref));
                for old in replaced {
                    if let Some((jaw_frame, orig_pos, orig_rot)) =
                        self.gameplay_tick.lip_sync_fallback_jaw
                    {
                        if old.target.and_then(|r| self.speech_frame(r)) == Some(jaw_frame) {
                            self.gameplay_tick.lip_sync_fallback_jaw = None;
                            self.gameplay_tick.lip_sync_fallback_ms = 0;
                            if self.arena.frame(jaw_frame).is_ok() {
                                let _ = self.arena.set_frame_position(jaw_frame, orig_pos);
                                let _ = self.arena.graph.assign_rotation(jaw_frame, orig_rot);
                                let _ = self.arena.update_frame(jaw_frame);
                            }
                        }
                    }
                    self.release_active_speech_entry(old);
                }
            }
        }

        if let Some(face_frame) = face {
            self.gameplay_tick.lip_sync_face_frame = Some(face_frame);
            if playback.is_none() {
                self.gameplay_tick.lip_sync_fallback_jaw = None;
                self.gameplay_tick.lip_sync_fallback_ms = 0;
            }
        } else if let Some(jaw_frame) = jaw {
            if let Some((prev_jaw, prev_pos, prev_rot)) =
                self.gameplay_tick.lip_sync_fallback_jaw.take()
            {
                if prev_jaw != jaw_frame && self.arena.frame(prev_jaw).is_ok() {
                    let _ = self.arena.set_frame_position(prev_jaw, prev_pos);
                    let _ = self.arena.graph.assign_rotation(prev_jaw, prev_rot);
                    let _ = self.arena.update_frame(prev_jaw);
                }
            }
            let orig_pos = self
                .arena
                .frame_local_position(jaw_frame)
                .unwrap_or([0.0, 0.0, 0.0]);
            let orig_rot = self.arena.graph.frame_rotation(jaw_frame).unwrap_or(SQuat {
                wxyz: [1.0, 0.0, 0.0, 0.0],
            });
            self.gameplay_tick.lip_sync_face_frame = None;
            self.gameplay_tick.lip_sync_fallback_jaw = Some((jaw_frame, orig_pos, orig_rot));
            self.gameplay_tick.lip_sync_fallback_ms = speech_duration_ms;
        } else {
            self.gameplay_tick.lip_sync_face_frame = None;
            if playback.is_none() {
                self.gameplay_tick.lip_sync_fallback_jaw = None;
                self.gameplay_tick.lip_sync_fallback_ms = speech_duration_ms;
            }
        }

        let speech_id = stem.parse::<u32>().unwrap_or_else(|_| {
            let mut h = 2166136261u32;
            for b in stem.bytes() {
                h ^= u32::from(b);
                h = h.wrapping_mul(16777619);
            }
            h.max(1)
        });
        let owner = &mut self.gameplay_tick.dabing_owner;
        let (preferred, kind) = match playback.as_ref().map(|line| line.owner) {
            Some(SpeechOwner::Recording { channel, .. }) => {
                (channel, crate::cutscene_recorder::DABING_KIND_CUTSCENE)
            }
            _ => (None, 1),
        };
        // The bridge checks availability before popping a line. Only the
        // explicit soundless API retains the native full-channel fallback.
        let channel = owner
            .bridge_channel(preferred)
            .unwrap_or_else(|| owner.dabing_get_free_chanel());
        if let Some(Speaker::Human(actor)) = speaker {
            let _ =
                owner.set_human_marker(channel, crate::dabing::DabingSpeakerId(actor.identity()));
        }
        let _ = owner.speak_marker(channel, speech_id, playback.is_some(), kind);
        let _ = owner.attach_data(channel, data_words);
        if let Some(frame) = target {
            let _ = owner.attach_face(channel, DabingFaceId(frame.0));
        }
        if let Some(playback) = playback {
            let entry = speech::ActiveSpeech {
                playback,
                channel,
                root: root.map(|frame| self.arena.lookup_reference(frame)),
                target: target_ref,
            };
            if let Some(evicted) = self.gameplay_tick.active_speech.push(entry) {
                if let Some((jaw_frame, orig_pos, orig_rot)) =
                    self.gameplay_tick.lip_sync_fallback_jaw
                {
                    if evicted.target.and_then(|r| self.speech_frame(r)) == Some(jaw_frame) {
                        self.gameplay_tick.lip_sync_fallback_jaw = None;
                        self.gameplay_tick.lip_sync_fallback_ms = 0;
                        if self.arena.frame(jaw_frame).is_ok() {
                            let _ = self.arena.set_frame_position(jaw_frame, orig_pos);
                            let _ = self.arena.graph.assign_rotation(jaw_frame, orig_rot);
                            let _ = self.arena.update_frame(jaw_frame);
                        }
                    }
                }
                self.release_active_speech_entry(evicted);
            }
        }
    }

    /// Tick human breathing/idle animations during cutscenes so standing actors
    /// never freeze in T-pose while interactive gameplay is paused.
    pub fn tick_cutscene_animations(&mut self, dt_ms: u32) -> Result<usize, String> {
        self.open_terminal_guard()?;
        let mut city_state = std::mem::take(&mut self.gameplay_tick.city_tick);
        let result = city_tick::tick_cutscene_human_animations(self, &mut city_state, dt_ms);
        self.gameplay_tick.city_tick = city_state;
        result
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
                effective_input.reload_weapon = false;
                effective_input.use_medkit_pressed = false;
                effective_input.cycle_weapon_delta = 0;
                effective_input.toggle_sniper_scope_pressed = false;
            }
        }

        if self.script_menu.blocks_player_input() || self.player_controls_locked()? {
            effective_input = GameplayInputState::default();
        }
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
        let _freeride_out = self.gameplay_tick.freeride_economy.tick_taxi_only(
            clamped_ms,
            [core.player_pos[0], core.player_pos[2]],
            player_yaw,
            in_car,
        );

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

    // These are host-only reactions shared by projectiles and vehicle
    // blasts. The live actor pass, including traffic, has already run.
    fn apply_host_explosion_reactions(
        &mut self,
        ev: crate::grenade_explosions::ExplosionEvent,
        player_pos: [f32; 3],
    ) -> bool {
        // Apply explosive blast damage to nearby armed police shooters.
        let police_hits: Vec<(u32, [f32; 3], i32)> = self
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .filter(|s| s.health > 0 && pursuit::is_police_officer(s.id))
            .filter_map(|s| {
                let d = dist_xz_finite([ev.pos[0], ev.pos[2]], [s.pos[0], s.pos[2]])?;
                (d <= ev.radius).then(|| {
                    let dmg = (ev.power * (1.0 - (d / ev.radius.max(0.1)) * 0.5))
                        .round()
                        .max(1.0) as i32;
                    (s.id, s.pos, s.health.saturating_sub(dmg))
                })
            })
            .collect();
        for (pid, ppos, new_hp) in police_hits {
            if new_hp <= 0 {
                self.gameplay_tick.hostile_ai.remove_shooter(pid);
                self.gameplay_tick.combat.enemies_defeated =
                    self.gameplay_tick.combat.enemies_defeated.saturating_add(1);
            } else {
                self.gameplay_tick
                    .hostile_ai
                    .update_shooter_pos(pid, ppos, new_hp);
            }
        }
        if !ev.is_fire && self.gameplay_tick.campaign_chapter.active {
            let kills = self
                .gameplay_tick
                .campaign_chapter
                .apply_explosion_damage(ev.pos, ev.radius, ev.power);
            if kills > 0 {
                self.gameplay_tick.combat.enemies_defeated = self
                    .gameplay_tick
                    .combat
                    .enemies_defeated
                    .saturating_add(kills as u32);
            }
        }
        if self.gameplay_tick.mise14_parnik.active
            && matches!(
                self.gameplay_tick.mise14_parnik.phase,
                crate::campaign_missions::ParnikPhase::FindCouncilman
                    | crate::campaign_missions::ParnikPhase::EliminateCouncilman
            )
        {
            if let Some(d) = dist_xz_finite(
                [ev.pos[0], ev.pos[2]],
                self.gameplay_tick.mise14_parnik.councilman_xz,
            ) {
                if d <= ev.radius {
                    self.gameplay_tick.mise14_parnik.phase =
                        crate::campaign_missions::ParnikPhase::EscapeToBoat;
                    self.gameplay_tick.mise14_parnik.distance_to_target_m = dist_xz_finite(
                        [player_pos[0], player_pos[2]],
                        self.gameplay_tick.mise14_parnik.boat_xz,
                    )
                    .unwrap_or(0.0);
                    self.gameplay_tick.mise14_parnik.toast = Some((
                        "Radní zneškodněn! Rychle na záď k Paulieho člunu!".to_string(),
                        3200,
                    ));
                    self.gameplay_tick.combat.enemies_defeated =
                        self.gameplay_tick.combat.enemies_defeated.saturating_add(1);
                }
            }
        }
        self.gameplay_tick.crash_shake_ms = self.gameplay_tick.crash_shake_ms.max(280);
        self.gameplay_tick.crash_shake_intensity =
            self.gameplay_tick.crash_shake_intensity.max(0.65);
        let mut city_state = std::mem::take(&mut self.gameplay_tick.city_tick);
        city_tick::apply_ambient_impact(self, &mut city_state, ev.pos, ev.radius.max(2.5), 12.0);
        self.gameplay_tick.city_tick = city_state;
        dist_xz_finite([player_pos[0], player_pos[2]], [ev.pos[0], ev.pos[2]])
            .is_some_and(|d| d <= 60.0)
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

        if self.gameplay_tick.championship_results_open() {
            self.gameplay_tick.combat.tick_status_toast(dt_ms);
            return self.hold_race_results(active_camera, primary_sector, dt_sec);
        }

        // Ensure `in_car` still names a live car frame if one is stored.
        if let Some(car_actor) = self.gameplay_tick.in_car {
            if self.resolve_live_actor_frame(car_actor).is_none() {
                self.exit_car_for_restore(player_actor, player_frame, primary_sector)?;
            }
        }
        // Ensure `in_tram` still names a live tram/wagon frame if one is stored.
        if self.gameplay_tick.in_tram.is_some()
            && self
                .gameplay_tick
                .in_tram_frame
                .is_none_or(|tf| self.arena.frame(tf).is_err())
        {
            if let Some(pframe) = player_frame {
                let restore_parent = self
                    .gameplay_tick
                    .player_pre_tram_parent
                    .take()
                    .filter(|&p| self.arena.frame(p).is_ok())
                    .or(primary_sector);
                let _ = self.arena.link_frame(pframe, restore_parent, 0);
                let local = self.world_pos_to_frame_local(pframe, self.game_inline.player_pos());
                let _ = self.arena.set_frame_position(pframe, local);
                let _ = self.arena.set_frame_on(pframe, 1);
                let _ = self.arena.update_frame(pframe);
            }
            self.restore_tram_collisions()?;
            self.gameplay_tick.in_tram = None;
            self.gameplay_tick.in_tram_frame = None;
        }

        self.sync_driven_vehicle();
        let health_before_tick = self.gameplay_tick.combat.player_health;

        // Unified `E` interaction priority:
        // 1) Exit car/tram, 2) Pick up dropped weapon or use detector, 3) Toggle usable door,
        // 4) Board railway tram/wagon, 5) Board or lockpick nearest parked car.
        let mut car_transitioned = false;
        if input.enter_exit_car_pressed
            && (!self.gameplay_tick.race_driving()
                || self.gameplay_tick.vehicle_fire_warning_ms().is_some())
        {
            self.refresh_foot_sector()?;
            car_transitioned =
                self.handle_interact_pressed(player_actor, player_frame, primary_sector)?;
        }

        // Advance any active smooth door swings (`Opening` / `Closing`).
        self.tick_interactive_doors(dt_ms);
        self.clear_vehicle_contacts();
        self.finish_vehicle_hit_step()?;
        self.tick_watched_car(player_actor, dt_ms)?;

        // Handle authentic Mafia 1 speed limiter toggle (`F5`).
        if input.toggle_speed_limiter && self.player_controlled_car().is_some() {
            self.set_player_speed_limiter(!self.player_speed_limiter());
        }

        // Handle camera mode cycling and free-look orbit deltas before movement
        // so WASD moves relative to the updated camera heading.
        let camera_cycled = input.camera_cycle_pressed;
        if camera_cycled {
            self.gameplay_tick.camera_distance_mode =
                (self.gameplay_tick.camera_distance_mode + 1) % 3;
        }
        let look_yaw = finite_or_zero(input.look_yaw_delta);
        let look_pitch = finite_or_zero(input.look_pitch_delta);
        let orbit_moved = look_yaw.abs() > 1e-6 || look_pitch.abs() > 1e-6;
        if orbit_moved {
            self.gameplay_tick.camera_yaw_offset =
                wrap_angle(self.gameplay_tick.camera_yaw_offset + look_yaw);
            self.gameplay_tick.camera_pitch = (self.gameplay_tick.camera_pitch + look_pitch)
                .clamp(CAMERA_PITCH_MIN, CAMERA_PITCH_MAX);
        }

        // Handle weapon selection (`1`/`2`/`3`/`4`/`5`/`6`) and holster toggle (`Q`) before
        // locomotion so stance-specific orientation & animation select immediately.
        self.select_player_weapon(input)?;
        if input.cycle_weapon_delta != 0
            && self.gameplay_tick.in_car.is_none()
            && self.gameplay_tick.in_tram.is_none()
            && !self.gameplay_tick.combat.game_over
            && self.uses_host_weapons()
            && self
                .gameplay_tick
                .weapons
                .cycle_owned_weapon(input.cycle_weapon_delta)
                .is_some()
        {
            self.gameplay_tick.combat.reload_remaining_ms = 0;
            self.gameplay_tick.combat.fire_cooldown_ms = 0;
            if !self.gameplay_tick.weapons.active_has_scope() {
                self.gameplay_tick.sniper_scope_active = false;
            }
        }

        // Advance active vehicle lockpicking before locomotion (cancels on movement/jump/shoot).
        self.tick_lockpick(dt_ms, input, player_actor, player_frame, health_before_tick)?;

        // Locomotion & animation.
        let mut player_anim_ticked = false;
        let mut drive_step = None;
        let mut collision_impact = false;
        let mut car_collision_res = None;
        let player_pos = if let Some(car_actor) = self.gameplay_tick.in_car {
            self.gameplay_tick.crouching = false;
            self.gameplay_tick.airborne = false;
            self.gameplay_tick.vertical_vel_mps = 0.0;
            let (pos, step_out, coll_res) = self.tick_driving_in_car(
                car_actor,
                player_actor,
                player_frame,
                dt_ms,
                dt_sec,
                input,
                &mut player_anim_ticked,
            )?;
            drive_step = step_out;
            if let Some(res) = coll_res {
                collision_impact = res.hit_wall || res.hit_traffic || res.hit_curb;
                car_collision_res = Some(res);
            }
            pos
        } else if let Some(tram_frame) = self.gameplay_tick.in_tram_frame {
            self.gameplay_tick.punctured_wheel_spark_positions.clear();
            self.gameplay_tick.crouching = false;
            self.gameplay_tick.airborne = false;
            self.gameplay_tick.vertical_vel_mps = 0.0;
            self.tick_riding_in_tram(
                tram_frame,
                player_actor,
                player_frame,
                dt_ms,
                &mut player_anim_ticked,
            )?
        } else {
            self.gameplay_tick.punctured_wheel_spark_positions.clear();
            self.tick_on_foot_movement(
                player_actor,
                player_frame,
                dt_ms,
                dt_sec,
                input,
                &mut player_anim_ticked,
            )?
        };
        if self.gameplay_tick.lockpick.is_some() {
            self.gameplay_tick.crouching = false;
        }

        let in_car_now = self.gameplay_tick.in_car.is_some();
        // Classify the actual collision before its damage can disable the unit.
        let rammed_police = in_car_now && self.rammed_police(car_collision_res);
        if in_car_now {
            let prev_speed = finite_or_zero(self.gameplay_tick.prev_car_speed_mps).abs();
            let cur_speed = finite_or_zero(self.gameplay_tick.car_speed_mps).abs();
            let speed_drop = (prev_speed - cur_speed).max(0.0);
            let braking_only =
                clamp01(input.backward) >= 0.5 || input.sprint_or_handbrake || input.handbrake;
            if speed_drop > 3.5
                && (collision_impact || !braking_only)
                && !self.gameplay_tick.player_vehicle_disabled()
            {
                let damage = (speed_drop * 3.2).clamp(4.0, 28.0);
                self.gameplay_tick
                    .combat
                    .apply_car_damage(damage, crate::combat_gameplay::CombatVehicle::Live);
                self.gameplay_tick.crash_shake_ms = 280;
                self.gameplay_tick.crash_shake_intensity = (speed_drop / 12.0).clamp(0.15, 1.0);
                self.gameplay_tick.crash_audio_intensity = self
                    .gameplay_tick
                    .crash_audio_intensity
                    .max((speed_drop / 12.0).clamp(0.2, 1.0));
                if damage >= 10.0 {
                    self.gameplay_tick.combat.set_toast("NÁRAZ!", 1200);
                }
                if let Some(car_actor) = self.gameplay_tick.in_car {
                    if let Some(car_frame) = self.resolve_live_actor_frame(car_actor) {
                        self.handle_car_crash_m42(car_frame, speed_drop, car_collision_res);
                    }
                }
            }
            // Only a reported contact reaches Was_Collision. A host crash
            // effect can also result from a sudden speed change alone.
            if collision_impact && speed_drop > 0.0 && !self.gameplay_tick.player_vehicle_disabled()
            {
                self.damage_vehicles_on_contact(
                    speed_drop,
                    car_collision_res.and_then(|impact| impact.vehicle_contact),
                )?;
            }
            self.gameplay_tick.prev_car_speed_mps = cur_speed;
        } else {
            self.gameplay_tick.prev_car_speed_mps = 0.0;
        }

        let speed_kmh = if in_car_now && self.gameplay_tick.car_speed_mps.is_finite() {
            self.gameplay_tick.car_speed_mps.abs() * 3.6
        } else {
            0.0
        };

        let police_response = self.prepare_police_response(rammed_police);
        self.sync_combat_targets();
        let engine_running = in_car_now
            && !self.player_is_passenger()
            && !self.gameplay_tick.player_vehicle_disabled();
        self.gameplay_tick
            .combat
            .step_fuel(dt_ms, engine_running, speed_kmh);
        if let (Some(actor), Some(loader)) = (self.gameplay_tick.in_car, self.loader.as_mut()) {
            let (car, services) = loader
                .content
                .actors
                .world
                .car_and_services_mut(actor)
                .map_err(|e| format!("driven car condition: {e:?}"))?;
            if car.game_init_entered() {
                car.publish_host_fuel(self.gameplay_tick.combat.car_fuel)?;
                car.sample_host_wheels(services, &mut self.arena, |bottom| {
                    host_wheel_touches_road(&self.collision, bottom)
                })?;
            }
        }
        self.gameplay_tick.weather_particles.tick(
            dt_ms,
            in_car_now,
            speed_kmh,
            self.gameplay_tick.rain_effects_enabled,
        );
        let script_weather = self.gameplay_tick.mission_scripts.script_weather;
        if script_weather.active {
            self.gameplay_tick.weather_particles.rain_scene = script_weather.on;
            if let Some(override_rain) = script_weather.rain_intensity_override {
                self.gameplay_tick.weather_particles.rain_intensity =
                    if self.gameplay_tick.rain_effects_enabled {
                        override_rain.clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
            }
        }
        self.gameplay_tick
            .mission_scripts
            .tick_console_toasts(dt_ms);
        if self.gameplay_tick.mission_scripts.car_damage_visible && in_car_now {
            if let Some(hud) = self.indicators.as_mut() {
                let health = self.gameplay_tick.combat.car_health;
                let dmg = if health.is_finite() {
                    (1.0 - (health / 100.0)).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                hud.add_flags(crate::indicators::INDF_CAR_DAMAGE);
                hud.set_car_damage(dmg);
            }
        }
        self.gameplay_tick.ballistics_fx.tick(dt_ms);
        if self.gameplay_tick.race_grid.is_some() {
            self.tick_race_grid(dt_ms, player_pos)?;
        } else if self.gameplay_tick.championship.active {
            let race_speed_kmh = if self.gameplay_tick.championship.phase
                == crate::racing_championship::ChampionshipPhase::Racing
            {
                speed_kmh
            } else {
                0.0
            };
            self.gameplay_tick
                .championship
                .tick(dt_ms, player_pos, race_speed_kmh);
            self.sync_autodrom_from_championship();
        } else if self.gameplay_tick.autodrom_race.active {
            self.gameplay_tick
                .autodrom_race
                .tick(dt_ms, player_pos, speed_kmh);
        }
        // The finish tick itself can also be the last millisecond on a
        // vehicle's fuse. Results own the controls from this point onwards.
        if self.gameplay_tick.championship_results_open() {
            self.gameplay_tick.combat.tick_status_toast(dt_ms);
            return self.hold_race_results(active_camera, primary_sector, dt_sec);
        }
        let in_vehicle = in_car_now || self.gameplay_tick.in_tram.is_some();
        let player_inventory::WeaponInput {
            fire_requested,
            reload_requested,
            can_fire_weapon,
            can_reload_weapon,
        } = self.player_weapon_input(input, in_vehicle, dt_ms)?;
        let active_slot = self.gameplay_tick.weapons.active_slot;
        let firearm_ready = fire_requested
            && can_fire_weapon
            && !self.gameplay_tick.combat.game_over
            && self.gameplay_tick.combat.reload_remaining_ms <= dt_ms
            && !(reload_requested && can_reload_weapon)
            && self.gameplay_tick.combat.fire_cooldown_ms <= dt_ms
            && !crate::combat_gameplay::is_melee_slot(active_slot)
            && !crate::combat_gameplay::is_throwable_slot(active_slot);
        // A combined turn and trigger press is one command. Present its
        // new orbit immediately and keep that exact view through the shot.
        // A stationary trigger uses the last visible, possibly still
        // smoothing view. Kickback must never affect its own shot.
        let trigger_view = if firearm_ready && (orbit_moved || camera_cycled) {
            let pose = self.tick_chase_camera(
                active_camera,
                primary_sector,
                player_pos,
                dt_sec,
                true,
                orbit_moved,
            )?;
            self.gameplay_tick.last_view = destruction::PlayerView::new(pose.0, pose.1);
            Some(pose)
        } else {
            None
        };

        let aim_yaw = if self.gameplay_tick.weapons.holstered {
            self.gameplay_tick.player_yaw
        } else {
            let orbit =
                wrap_angle(self.gameplay_tick.player_yaw + self.gameplay_tick.camera_yaw_offset);
            if crate::combat_gameplay::is_melee_slot(active_slot)
                || crate::combat_gameplay::is_throwable_slot(active_slot)
            {
                orbit
            } else {
                self.gameplay_tick
                    .camera_ray()
                    .filter(|(_, dir)| dir[0].hypot(dir[2]) > 1e-4)
                    .map_or(orbit, |(_, dir)| dir[0].atan2(dir[2]))
            }
        };

        let police_officers_alive_before = self.gameplay_tick.police_officer_count();

        const CONE_HANDGUN_SMG_RAD: f32 = 18.0_f32 * (PI / 180.0);
        const CONE_MELEE_SHOTGUN_RAD: f32 = 32.0_f32 * (PI / 180.0);
        let active_item_id = self.gameplay_tick.weapons.active_item_id();
        let spec = crate::combat_gameplay::weapon_spec_for_item_id(active_item_id);
        let weapon_slot = spec.slot_index;
        let base_damage = spec.damage as f32;
        let range = spec.range_m;
        let cone_rad = match spec.kind {
            crate::combat_gameplay::MafiaWeaponKind::Shotgun
            | crate::combat_gameplay::MafiaWeaponKind::Melee => CONE_MELEE_SHOTGUN_RAD,
            _ => CONE_HANDGUN_SMG_RAD,
        };
        let host_close_range = spec.close_range;

        // The script hand can hold a different model in the same shortcut
        // family. Read its definition before committing a round or an event.
        let (range, base_damage, close_range) = if fire_requested && can_fire_weapon {
            self.player_hand_weapon()
                .filter(|weapon| weapon.is_firearm())
                .map_or((range, base_damage, host_close_range), |weapon| {
                    (weapon.range, weapon.power, weapon.is_close_range())
                })
        } else {
            (range, base_damage, false)
        };
        // step_combat immediately commits HP, kill credit and hit toasts.
        // With a live grid (or planned 3D multi-pellet firearm shot), leave its target
        // slice empty and apply exact 3D pellet hits cleanly after firing commits.
        let shot = firearm_ready
            .then(|| self.plan_player_gunshot(player_pos, aim_yaw, range, cone_rad))
            .transpose()?;
        // A stroke, like a shot, must select cover before combat can
        // commit a hit, a kill or an assisted hit on a chapter enemy.
        let strike = if fire_requested
            && self.gameplay_tick.combat.fire_cooldown_ms <= dt_ms
            && (self.gameplay_tick.weapons.holstered
                || crate::combat_gameplay::is_melee_slot(active_slot))
        {
            self.plan_player_strike(player_pos, aim_yaw, CONE_MELEE_SHOTGUN_RAD)?
        } else {
            None
        };
        let targets = &mut self.gameplay_tick.combat_targets;
        let candidates: &mut [_] = match &shot {
            Some(_) => &mut [],
            None if strike.is_some() => &mut [],
            None => targets.as_mut_slice(),
        };
        self.gameplay_tick
            .combat
            .set_active_weapon_item_id(active_item_id);
        let mut combat_out = self.gameplay_tick.combat.step_combat_for_item(
            dt_ms,
            [player_pos[0], player_pos[2]],
            aim_yaw,
            if in_car_now {
                crate::combat_gameplay::CombatVehicle::Live
            } else {
                crate::combat_gameplay::CombatVehicle::OnFoot
            },
            fire_requested,
            reload_requested,
            active_item_id,
            can_fire_weapon,
            can_reload_weapon,
            candidates,
            // Live shooters resolve aim, cover, ammunition and damage in their own actions.
            None,
        );
        if combat_out.reload_started {
            self.gameplay_tick.reload_started_this_tick = true;
        }
        self.apply_player_reload(&combat_out, input.fire_weapon)?;

        if combat_out.melee_swung && strike.is_none() {
            let _ = self.reconcile_standalone_hostile_hit(player_pos, &mut combat_out);
            let _ = self.reconcile_chapter_enemy_hit(
                player_pos,
                aim_yaw,
                weapon_slot,
                base_damage,
                range,
                cone_rad,
                &mut combat_out,
            );
        }
        let shot = shot.filter(|_| combat_out.shot_fired);
        let mut pending_shot = None;
        if let Some(shot) = shot {
            self.spend_player_round()?;
            if shot.pending.is_none() {
                self.apply_planned_gunshot_target_hits(
                    &shot,
                    active_item_id,
                    base_damage,
                    &mut combat_out,
                );
            }
            let round = gunshot::PlayerRound {
                shot,
                player_actor,
                player_pos,
                aim_yaw,
                active_slot,
                weapon_slot,
                base_damage,
                close_range,
            };
            if round.shot.pending.is_some() {
                pending_shot = Some(round);
            } else {
                self.finish_player_shot(round, None, &mut combat_out)?;
            }
        }
        let mut throw_triggered = false;
        if !in_vehicle {
            if let Some(throw_kind) = combat_out.throwable_thrown {
                let (sin_y, cos_y) = aim_yaw.sin_cos();
                let throw_origin = [
                    flush_pc24(player_pos[0] + cos_y * 0.25),
                    flush_pc24(player_pos[1] + 1.45),
                    flush_pc24(player_pos[2] - sin_y * 0.25),
                ];
                let throw_fwd = [sin_y, 0.0, cos_y];
                let throw_pitch = -finite_or_zero(self.gameplay_tick.camera_pitch);
                if self.gameplay_tick.grenade_explosions.throw_projectile(
                    throw_kind,
                    throw_origin,
                    throw_fwd,
                    throw_pitch,
                ) {
                    self.spend_player_throwable(throw_kind)?;
                    self.gameplay_tick.combat.melee_swing_ms = self
                        .gameplay_tick
                        .combat
                        .melee_swing_ms
                        .max(crate::combat_gameplay::MELEE_SWING_DURATION_MS);
                    throw_triggered = true;
                }
            }
        }
        self.present_combat_hit(&combat_out);
        let mut punch_swung = false;
        let mut melee_swung = combat_out.melee_swung || throw_triggered;
        if fire_requested
            && !throw_triggered
            && self.gameplay_tick.weapons.holstered
            && !self.gameplay_tick.combat.game_over
        {
            let mut punch_out = self.gameplay_tick.combat.step_unarmed_punch(
                [player_pos[0], player_pos[2]],
                aim_yaw,
                if strike.is_some() {
                    &mut []
                } else {
                    &mut self.gameplay_tick.combat_targets
                },
            );
            punch_swung = punch_out.melee_swung;
            melee_swung |= punch_swung;

            if punch_swung && strike.is_none() {
                let _ = self.reconcile_standalone_hostile_hit(player_pos, &mut punch_out);
                let _ = self.reconcile_chapter_enemy_hit(
                    player_pos,
                    aim_yaw,
                    crate::combat_gameplay::SLOT_BASEBALL_BAT,
                    crate::combat_gameplay::MELEE_FIST_DAMAGE as f32,
                    crate::combat_gameplay::MELEE_FIST_RANGE_M,
                    CONE_MELEE_SHOTGUN_RAD,
                    &mut punch_out,
                );
            }

            if let Some(target_id) = punch_out.hit_target_id {
                self.gameplay_tick.crosshair_hit_flash_ms = 220;
                if (PEDESTRIAN_TARGET_ID_BASE..CHAPTER_ENEMY_TARGET_ID_BASE).contains(&target_id) {
                    let mut city_state = std::mem::take(&mut self.gameplay_tick.city_tick);
                    city_tick::trigger_pedestrian_combat_reaction(
                        self,
                        &mut city_state,
                        target_id - PEDESTRIAN_TARGET_ID_BASE,
                        punch_out.enemy_defeated,
                    );
                    self.gameplay_tick.city_tick = city_state;
                }
            }
        }
        let attack_triggered = combat_out.shot_fired || combat_out.melee_swung || punch_swung;
        if combat_out.melee_swung || punch_swung {
            let mut dynamic_hit = false;
            match strike {
                Some(destruction::StrikeContact::Cover { hit, direction }) => {
                    if let Some(impact) = hit.dynamic {
                        let player = player_actor.ok_or("lost player during strike")?;
                        let power = self.player_strike_power(player)?;
                        self.deliver_dynamic_impact(
                            impact,
                            human_target::Attack::Strike,
                            direction,
                            hit.point,
                            power,
                        )?;
                        dynamic_hit = true;
                    } else if let Some(vehicle) = hit.vehicle {
                        self.strike_vehicle(player_actor, vehicle, hit.point, aim_yaw)?;
                    }
                }
                Some(destruction::StrikeContact::Human(contact)) => {
                    let player = player_actor.ok_or("lost player during strike")?;
                    let power = self.player_strike_power(player)?;
                    self.commit_player_hit(
                        player,
                        contact,
                        human_damage::MissionHumanHit::Stroke { power },
                    )?;
                }
                None => {}
            }
            if !dynamic_hit {
                let (sin_y, cos_y) = aim_yaw.sin_cos();
                let strike_pos = [
                    flush_pc24(player_pos[0] + sin_y * 1.4),
                    flush_pc24(player_pos[1] + 0.9),
                    flush_pc24(player_pos[2] + cos_y * 1.4),
                ];
                let mut city_state = std::mem::take(&mut self.gameplay_tick.city_tick);
                city_tick::apply_ambient_impact(self, &mut city_state, strike_pos, 2.2, 5.5);
                self.gameplay_tick.city_tick = city_state;
            }
        }

        // Tick thrown Molotovs, Frag Grenades, explosions, fire pools, and smoke trails.
        let mut explosion_events = self.tick_throwables(dt_ms, player_pos[1])?;
        // Vehicle damage appends wrecks whose player hit was already settled.
        let projectile_count = explosion_events.len();
        self.tick_vehicle_damage(dt_ms, player_pos, &mut explosion_events)?;
        let (projectiles, wrecks) = explosion_events.split_at(projectile_count);
        self.apply_gameplay_explosions(projectiles, wrecks, dt_ms)?;
        let mut explosion_near = self.take_script_blast_alert();
        for ev in explosion_events {
            self.gameplay_tick.recent_explosion_pos = Some(ev.pos);
            explosion_near |= self.apply_host_explosion_reactions(ev, player_pos);
        }

        // Apply ongoing Molotov fire-zone DPS each tick to mission targets & chapter hostiles.
        for fz in &self.gameplay_tick.grenade_explosions.fire_zones {
            if fz.remaining_ms == 0 || fz.damage_dps <= 0.0 || fz.radius_m <= 0.0 {
                continue;
            }
            let fire_dmg = fz.damage_dps * dt_sec;
            if self.gameplay_tick.campaign_chapter.active {
                let kills = self.gameplay_tick.campaign_chapter.apply_explosion_damage(
                    fz.pos,
                    fz.radius_m,
                    fire_dmg,
                );
                if kills > 0 {
                    self.gameplay_tick.combat.enemies_defeated = self
                        .gameplay_tick
                        .combat
                        .enemies_defeated
                        .saturating_add(kills as u32);
                }
            }
        }

        if self.gameplay_tick.mise14_parnik.active {
            self.gameplay_tick
                .mise14_parnik
                .tick(dt_ms, player_pos, attack_triggered);
            if matches!(
                self.gameplay_tick.mise14_parnik.phase,
                crate::campaign_missions::ParnikPhase::FindCouncilman
                    | crate::campaign_missions::ParnikPhase::EliminateCouncilman
            ) {
                let g = self.gameplay_tick.mise14_parnik.councilman_xz;
                let hint_y = self
                    .gameplay_tick
                    .combat_target_y
                    .get(&(HOSTILE_AI_TARGET_ID_BASE + PARNIK_GUARD_HOSTILE_ID))
                    .copied()
                    .unwrap_or_else(|| finite_or_zero(player_pos[1]));
                let grounded_y = self.query_ground_height([g[0], hint_y, g[1]]);
                let pos = [g[0], grounded_y, g[1]];
                let _ = self
                    .gameplay_tick
                    .hostile_ai
                    .update_shooter_pos_only(PARNIK_GUARD_HOSTILE_ID, pos);
                self.gameplay_tick.combat_target_y.insert(
                    HOSTILE_AI_TARGET_ID_BASE + PARNIK_GUARD_HOSTILE_ID,
                    grounded_y,
                );
            } else {
                self.gameplay_tick
                    .hostile_ai
                    .remove_shooter(PARNIK_GUARD_HOSTILE_ID);
            }
        }

        // Tick universal campaign chapter controller and sync alive hostiles into `hostile_ai`
        // grounded onto real terrain Y via collision raycast (never copying `player_pos[1]`).
        if self.gameplay_tick.campaign_chapter.active {
            self.gameplay_tick.campaign_chapter.tick(dt_ms, player_pos);
            let enemy_count = self.gameplay_tick.campaign_chapter.enemy_count;
            for idx in 0..enemy_count {
                let enemy = self.gameplay_tick.campaign_chapter.enemies[idx];
                let id = (idx + 1) as u32;
                let target_id = CHAPTER_ENEMY_TARGET_ID_BASE + idx as u32;
                if enemy.alive {
                    let hp = enemy.hp.ceil().max(1.0) as i32;
                    let hint_y = self
                        .gameplay_tick
                        .combat_target_y
                        .get(&target_id)
                        .copied()
                        .unwrap_or_else(|| finite_or_zero(player_pos[1]));
                    let grounded_y =
                        self.query_ground_height([enemy.pos_xz[0], hint_y, enemy.pos_xz[1]]);
                    let pos = [enemy.pos_xz[0], grounded_y, enemy.pos_xz[1]];
                    self.gameplay_tick
                        .combat_target_y
                        .insert(target_id, grounded_y);
                    if !self
                        .gameplay_tick
                        .hostile_ai
                        .update_shooter_pos(id, pos, hp)
                    {
                        self.gameplay_tick.hostile_ai.register_shooter(
                            crate::combat_gameplay::HostileCombatant::new(id, pos, hp),
                        );
                    }
                } else {
                    self.gameplay_tick.hostile_ai.remove_shooter(id);
                    self.gameplay_tick.combat_target_y.remove(&target_id);
                }
            }
        }

        // Tick hostile return-fire AI: spawn incoming enemy tracers and apply player hit damage.
        let police_may_fire = police_response == pursuit::PoliceResponse::Automatic
            && self.gameplay_tick.police.tier() == crate::police_pursuit::PoliceTier::Shootout;
        let visuals = &self.gameplay_tick.hostile_visuals;
        // The AI rolls accuracy and starts its HUD splash before the host
        // can test the actual segment. Keep any older splash decaying when
        // every would-be hit is stopped by cover.
        let ai = &self.gameplay_tick.hostile_ai;
        let previous_splash = (
            ai.blood_splash_ms.saturating_sub(dt_ms),
            ai.blood_splash_screen_xy,
        );
        let hostile_events = self.gameplay_tick.hostile_ai.tick_filtered(
            dt_ms,
            player_pos,
            !self.gameplay_tick.combat.game_over,
            |shooter| {
                !pursuit::is_police_officer(shooter.id)
                    || (police_may_fire
                        && pursuit::officer_present(&self.arena, visuals, shooter.id)
                        && pursuit::visible(&self.collision, shooter.pos, player_pos))
            },
        );
        let mut cover_cars = None;
        let mut player_hit = false;
        for ev in hostile_events {
            let shooter_muzzle = [
                flush_pc24(ev.shooter_pos[0]),
                flush_pc24(ev.shooter_pos[1] + 1.35),
                flush_pc24(ev.shooter_pos[2]),
            ];
            let target_torso = [
                flush_pc24(ev.target_pos[0]),
                flush_pc24(ev.target_pos[1] + 1.35),
                flush_pc24(ev.target_pos[2]),
            ];
            let cars = cover_cars.get_or_insert_with(|| self.live_vehicle_frames());
            let cover = self.checked_shot_obstruction(cars, shooter_muzzle, target_torso)?;
            let end = cover.map_or(target_torso, |hit| hit.point);
            self.gameplay_tick
                .ballistics_fx
                .spawn_enemy_tracer(shooter_muzzle, end);
            if ev.hit_player && ev.damage.is_finite() && ev.damage > 0.0 {
                if let Some(hit) = cover {
                    if let Some(impact) = hit.dynamic {
                        self.deliver_dynamic_impact(
                            impact,
                            human_target::Attack::Bullet,
                            crate::native_transform::vector_sub(target_torso, shooter_muzzle),
                            end,
                            ev.damage,
                        )?;
                    } else if let Some(frame) = hit.vehicle {
                        self.damage_vehicle_on_shot(frame, shooter_muzzle, end, ev.damage)?;
                    }
                    continue;
                }
                let dmg = ev.damage.round().max(1.0) as i32;
                if !self.damage_host_player(dmg)? {
                    continue;
                }
                player_hit = true;
                self.gameplay_tick.combat.blood_splash_ms =
                    self.gameplay_tick.combat.blood_splash_ms.max(360);
                self.gameplay_tick.combat.damage_flash_ms =
                    self.gameplay_tick.combat.damage_flash_ms.max(220);
                if self.gameplay_tick.lockpick.is_some() {
                    self.cancel_lockpick();
                }
            }
        }

        if !player_hit {
            let ai = &mut self.gameplay_tick.hostile_ai;
            (ai.blood_splash_ms, ai.blood_splash_screen_xy) = previous_splash;
        }

        // Cancel active lockpick whenever any combat/hostile source damaged Tommy this tick.
        if self.gameplay_tick.lockpick.is_some()
            && self.gameplay_tick.combat.player_health < health_before_tick
        {
            self.cancel_lockpick();
        }

        // Contact from an occupied cruiser affects evasion. Arrest requires
        // a living officer with a clear line of approach on the same level.
        let killed_officer =
            self.gameplay_tick.police_officer_count() < police_officers_alive_before;
        let nearest_officer_dist_m = self.nearest_police_officer(player_pos);
        let patrol_distance_m = self.nearest_patrol_car(player_pos);
        let police_ev = police_response.tick(
            &mut self.gameplay_tick.police,
            crate::police_pursuit::PolicePursuitInput {
                dt_ms,
                enabled: !self.gameplay_tick.combat.game_over,
                in_car: in_car_now,
                speed_kmh: if in_car_now {
                    speed_kmh
                } else {
                    self.game_inline.player_speed().abs() * 3.6
                },
                player_pos,
                fired_weapon: combat_out.shot_fired,
                explosion_near,
                rammed_police,
                killed_officer,
                nearest_officer_dist_m,
                cash_usd: self.gameplay_tick.freeride_economy.cash_usd,
            },
            patrol_distance_m,
        );
        if police_ev.fine_paid {
            self.gameplay_tick
                .freeride_economy
                .record_police_fine(police_ev.fine_deducted_usd, police_ev.toast);
        } else if let Some(toast) = police_ev.toast {
            // Suppress redundant status_toast when `police_prompt` already displays
            // the active police escalation banner; evasion/clear messages still surface.
            if police_ev.escalated_to.is_none() && self.gameplay_tick.police.prompt() != Some(toast)
            {
                self.gameplay_tick.freeride_economy.set_toast(toast, 2800);
            }
        }
        if police_ev.busted {
            self.gameplay_tick.combat.game_over = true;
            self.gameplay_tick
                .combat
                .set_toast("ZATČEN! Stiskni R pro opakování.", 4000);
        }
        if police_ev.spawn_roadblock_requested {
            self.spawn_police_roadblock(primary_sector, player_pos);
        }
        self.update_police_response(player_pos, dt_ms);
        self.gameplay_tick.police_alert = self.gameplay_tick.police.alert_kind();
        self.gameplay_tick.police_progress = self.gameplay_tick.police.progress();

        // Sync and animate real 3D skinned hostile NPCs & spawn dropped weapons on defeat.
        self.sync_and_tick_hostile_visuals(
            primary_sector,
            player_actor,
            player_frame,
            player_pos,
            dt_ms,
        )?;

        // Rotate and auto-collect dropped 3D weapon pickups on walk-over.
        self.tick_dropped_weapons(player_pos, dt_sec);

        // Gas station refueling (`C_pumper` + retail Lost Heaven gas stations).
        if in_car_now
            && speed_kmh < 6.0
            && self.gameplay_tick.combat.car_fuel < 0.99
            && !self.gameplay_tick.combat.game_over
        {
            let extra_pumps = self.collect_live_pumper_positions();
            if let Some(prox) = crate::city_services::nearest_gas_station(player_pos, &extra_pumps)
            {
                if input.use_medkit_pressed {
                    let outcome = crate::city_services::try_refuel_vehicle(
                        &mut self.gameplay_tick.combat.car_fuel,
                        &mut self.gameplay_tick.freeride_economy.cash_usd,
                        self.gameplay_tick.freeride_economy.active,
                    );
                    self.gameplay_tick
                        .freeride_economy
                        .set_toast(outcome.toast, 2800);
                    if outcome.refueled {
                        if let (Some(actor), Some(loader)) =
                            (self.gameplay_tick.in_car, self.loader.as_mut())
                        {
                            if let Ok((car, _)) =
                                loader.content.actors.world.car_and_services_mut(actor)
                            {
                                if car.game_init_entered() {
                                    let _ =
                                        car.publish_host_fuel(self.gameplay_tick.combat.car_fuel);
                                }
                            }
                        }
                    } else {
                        let price_tag = if self.gameplay_tick.freeride_economy.active {
                            format!("${}", crate::city_services::GAS_REFUEL_COST_USD)
                        } else {
                            "ZDARMA".to_string()
                        };
                        self.gameplay_tick.city_service_prompt = Some(format!(
                            "[G] Natankovat plnou nádrž ({price_tag}) — {}",
                            prox.name
                        ));
                    }
                } else {
                    let price_tag = if self.gameplay_tick.freeride_economy.active {
                        format!("${}", crate::city_services::GAS_REFUEL_COST_USD)
                    } else {
                        "ZDARMA".to_string()
                    };
                    self.gameplay_tick.city_service_prompt = Some(format!(
                        "[G] Natankovat plnou nádrž ({price_tag}) — {}",
                        prox.name
                    ));
                }
            }
        }
        if self.gameplay_tick.city_service_prompt.is_none() && !self.gameplay_tick.combat.game_over
        {
            if let Some(prox) = crate::city_services::nearest_city_service_prompt(player_pos) {
                self.gameplay_tick.city_service_prompt = Some(prox.prompt_text.to_string());
            }
        }

        // Handle wall Medkit heal (`G`). Only consume a one-use Medkit when Tommy
        // actually needs healing (`player_health < player_max_health`).
        if !in_car_now
            && input.use_medkit_pressed
            && !self.gameplay_tick.combat.game_over
            && self.gameplay_tick.combat.player_health < self.gameplay_tick.combat.player_max_health
            && self
                .gameplay_tick
                .campaign_chapter
                .try_use_medkit(player_pos)
        {
            let healed = self.heal_host_player(50)?;
            if healed > 0 {
                self.gameplay_tick.hostile_ai.blood_splash_ms = 0;
                self.gameplay_tick
                    .combat
                    .set_toast(format!("LÉKÁRNIČKA (+{healed} HP)"), 2200);
            }
        }

        // Optical sniper scope (`ITEMF_SCOPE` / Mosin-Nagant `id=14`):
        // Toggle with `Z` while on foot with a scoped rifle drawn; auto-disable
        // when entering a vehicle, holstering, switching away, during cutscenes,
        // when controls are locked, or on game over.
        let controls_locked = self.player_controls_locked().unwrap_or(false);
        let scope_eligible = !in_vehicle
            && !self.gameplay_tick.weapons.holstered
            && self.gameplay_tick.weapons.active_has_scope()
            && !self.gameplay_tick.combat.game_over
            && !self.gameplay_tick.cutscene_host.is_playing()
            && !self.gameplay_tick.mission_scripts.cutscene_playing_flag
            && !controls_locked;
        if input.toggle_sniper_scope_pressed && scope_eligible {
            self.gameplay_tick.sniper_scope_active = !self.gameplay_tick.sniper_scope_active;
        }
        if !scope_eligible {
            self.gameplay_tick.sniper_scope_active = false;
        }
        if self.gameplay_tick.sniper_scope_active {
            if let Some(cam) = active_camera {
                if let Some((saved_cam, saved_fov)) = self.gameplay_tick.sniper_saved_fov {
                    if saved_cam != cam {
                        let _ = self.arena.camera_set_fov(saved_cam, saved_fov);
                        self.gameplay_tick.sniper_saved_fov = None;
                    }
                }
                if self.gameplay_tick.sniper_saved_fov.is_none() {
                    let prev_fov = self
                        .arena
                        .camera_fov(cam)
                        .ok()
                        .flatten()
                        .filter(|v| v.is_finite() && *v > 0.0)
                        .unwrap_or(60.0_f32.to_radians());
                    self.gameplay_tick.sniper_saved_fov = Some((cam, prev_fov));
                }
                let _ = self
                    .arena
                    .camera_set_fov(cam, crate::player_actor::SNIPER_CAMERA_FOV);
            } else if let Some((saved_cam, saved_fov)) = self.gameplay_tick.sniper_saved_fov.take()
            {
                let _ = self.arena.camera_set_fov(saved_cam, saved_fov);
            }
        } else if let Some((saved_cam, saved_fov)) = self.gameplay_tick.sniper_saved_fov.take() {
            let _ = self.arena.camera_set_fov(saved_cam, saved_fov);
        }
        if melee_swung && !in_vehicle {
            if let Some(pframe) = player_frame {
                let swing_key =
                    HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::MeleeSwing);
                if self.apply_player_blended_animation(pframe, swing_key, 0, 0.0, false)? {
                    player_anim_ticked = true;
                }
            }
        }
        let colt_shot_fired =
            combat_out.shot_fired && active_slot == crate::combat_gameplay::SLOT_COLT_1911;
        self.sync_equipped_weapon_mesh(player_frame, dt_ms, colt_shot_fired)?;

        // Smoothly update engine damage smoke telemetry when vehicle hull drops below 45%.
        let target_smoke = if in_car_now
            && !self.gameplay_tick.player_vehicle_disabled()
            && self.gameplay_tick.combat.car_health.is_finite()
            && self.gameplay_tick.combat.car_health < 45.0
        {
            ((45.0 - self.gameplay_tick.combat.car_health) / 45.0).clamp(0.20, 0.85)
        } else {
            0.0
        };
        let cur_smoke = clamp01(self.gameplay_tick.engine_smoke_alpha);
        let smoke_blend = (1.0 - (-6.0 * dt_sec).exp()).clamp(0.0, 1.0);
        let next_smoke = cur_smoke + (target_smoke - cur_smoke) * smoke_blend;
        self.gameplay_tick.engine_smoke_alpha = if next_smoke.is_finite() && next_smoke >= 1e-4 {
            next_smoke.clamp(0.0, 0.85)
        } else {
            0.0
        };

        // Live chase / orbit camera placement.
        let snap_camera = is_first_tick
            || self.gameplay_tick.last_view.is_none()
            || self.gameplay_tick.tick_count == 1
            || car_transitioned
            || camera_cycled;
        let (camera_pos, camera_target) = match trigger_view {
            Some(pose) => pose,
            None => self.tick_chase_camera(
                active_camera,
                primary_sector,
                player_pos,
                dt_sec,
                snap_camera,
                orbit_moved,
            )?,
        };

        // Drain script-queued cutscene/dialog commands and advance active .rep playback.
        self.drain_and_tick_cutscene_host(dt_ms)?;

        // Advance 3D tumbling glass shards (zero-alloc) and facial/jaw lip-sync morphs.
        self.tick_glass_shards(dt_ms, dt_sec, player_pos[1]);
        self.tick_lip_sync(dt_ms);

        // Subsystem ticks: rmorf and debris.
        let rmorf_entries = self.rmorf.len();
        if !self.rmorf.is_empty() {
            let mut rng = self.game_inline.random_source();
            let mut backend = GameplayRmorfBackend {
                arena: &mut self.arena,
                scene,
            };
            self.rmorf.tick(dt_ms as i32, &mut rng, &mut backend);
        }

        let _ = self.debris.tick_in_arena(&mut self.arena, dt_ms);
        let debris_active = self.debris.debris().len() + self.debris.flashes().len();

        // Update live HUD telemetry.
        self.update_gameplay_hud();

        Ok(CoreTickOutput {
            player_pos,
            camera_pos,
            camera_target,
            player_anim_ticked,
            rmorf_entries,
            debris_active,
            drive_step,
            shot_fired: combat_out.shot_fired,
            pending_shot,
        })
    }

    /// Compute nearest XZ distances (meters) from `player_pos` to active living-city
    /// traffic cars, active railway trams/wagons and scripted chase cars for 3D
    /// spatial ambient audio attenuation.
    fn compute_spatial_audio_distances(
        &mut self,
        player_pos: [f32; 3],
    ) -> (Option<f32>, Option<f32>, Option<f32>) {
        let player_xz = [player_pos[0], player_pos[2]];

        let mut nearest_traffic: Option<(f32, [f32; 3])> = None;
        if self.city_traffic_visible() {
            for car in &self.gameplay_tick.city_tick.traffic_cars {
                let pos = self
                    .arena
                    .frame_world_position(car.frame)
                    .unwrap_or(car.pos);
                if let Some(d) = dist_xz_finite(player_xz, [pos[0], pos[2]]) {
                    if nearest_traffic.is_none_or(|(cur, _)| d < cur) {
                        nearest_traffic = Some((d, pos));
                    }
                }
            }
        }

        let mut tram_frames: Vec<FrameKey> = Vec::new();
        let mut tram_fallback_positions: Vec<[f32; 3]> = Vec::new();
        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            for source in [ActorSource::Primary, ActorSource::Static] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    let Ok(st) = world.state(actor) else {
                        continue;
                    };
                    if st.vtable != ActorVtable::Railway {
                        continue;
                    }
                    let Some(rt) = world
                        .railway(actor)
                        .ok()
                        .and_then(|r| r.runtime())
                        .filter(|rt| !rt.back_nodes.is_empty())
                    else {
                        continue;
                    };
                    if let Some(frame_ref) = st.frame {
                        let key = FrameKey(frame_ref.identity());
                        if self.arena.lookup_reference(key) == frame_ref
                            && self.arena.frame(key).is_ok()
                        {
                            tram_frames.push(key);
                        } else {
                            tram_fallback_positions.push(rt.pos);
                        }
                    } else {
                        tram_fallback_positions.push(rt.pos);
                    }
                    for wf in rt.wagon_frames.iter().flatten() {
                        tram_frames.push(*wf);
                    }
                }
            }
        }

        let mut nearest_tram: Option<(f32, [f32; 3])> = None;
        for frame in tram_frames {
            if let Ok(pos) = self.arena.frame_world_position(frame) {
                if let Some(d) = dist_xz_finite(player_xz, [pos[0], pos[2]]) {
                    if nearest_tram.is_none_or(|(cur, _)| d < cur) {
                        nearest_tram = Some((d, pos));
                    }
                }
            }
        }
        for pos in tram_fallback_positions {
            if let Some(d) = dist_xz_finite(player_xz, [pos[0], pos[2]]) {
                if nearest_tram.is_none_or(|(cur, _)| d < cur) {
                    nearest_tram = Some((d, pos));
                }
            }
        }

        let nearest_pursuer = self.nearest_script_pursuer_pos(player_xz);
        self.gameplay_tick.nearest_traffic_pos = nearest_traffic.map(|(_, pos)| pos);
        self.gameplay_tick.nearest_tram_pos = nearest_tram.map(|(_, pos)| pos);
        self.gameplay_tick.pursuer_pos = nearest_pursuer.map(|(_, pos)| pos);
        (
            nearest_traffic.map(|(d, _)| d),
            nearest_tram.map(|(d, _)| d),
            nearest_pursuer.map(|(d, _)| d),
        )
    }

    /// Sync a hit to the standalone shooter and advance the councilman
    /// objective on a lethal hit. Gunshots have already tested cover.
    /// Punches and melee swings still need the static visibility check.
    fn reconcile_standalone_hostile_hit(
        &mut self,
        player_pos: [f32; 3],
        out: &mut crate::combat_gameplay::CombatTickOutput,
    ) -> Option<()> {
        let hit_id = out.hit_target_id?;
        if !(HOSTILE_AI_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_END).contains(&hit_id) {
            return None;
        }
        let shooter_id = hit_id - HOSTILE_AI_TARGET_ID_BASE;
        let shooter = self
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .find(|s| s.id == shooter_id)
            .copied()?;

        let dist = dist_xz_finite(
            [player_pos[0], player_pos[2]],
            [shooter.pos[0], shooter.pos[2]],
        )
        .unwrap_or(f32::INFINITY);
        // A firearm already tested the exact muzzle-to-torso segment.
        // Keep the older body-height visibility check for melee only.
        let visible = out.shot_fired
            || dist <= 2.5
            || self.has_static_line_of_sight(player_pos, [shooter.pos[0], shooter.pos[2]]);
        if !visible {
            if let Some(t) = self
                .gameplay_tick
                .combat_targets
                .iter_mut()
                .find(|t| t.id == hit_id)
            {
                t.health = shooter.health;
            }
            self.gameplay_tick.combat.hits_landed =
                self.gameplay_tick.combat.hits_landed.saturating_sub(1);
            if out.enemy_defeated {
                self.gameplay_tick.combat.enemies_defeated =
                    self.gameplay_tick.combat.enemies_defeated.saturating_sub(1);
                out.enemy_defeated = false;
            }
            out.hit_target_id = None;
            return None;
        }

        let new_hp = self
            .gameplay_tick
            .combat_targets
            .iter()
            .find(|t| t.id == hit_id)
            .map(|t| t.health)?;

        if new_hp <= 0 {
            self.gameplay_tick.hostile_ai.remove_shooter(shooter_id);
            if shooter_id == PARNIK_GUARD_HOSTILE_ID
                && self.gameplay_tick.mise14_parnik.active
                && matches!(
                    self.gameplay_tick.mise14_parnik.phase,
                    crate::campaign_missions::ParnikPhase::FindCouncilman
                        | crate::campaign_missions::ParnikPhase::EliminateCouncilman
                )
            {
                self.gameplay_tick.mise14_parnik.phase =
                    crate::campaign_missions::ParnikPhase::EscapeToBoat;
                self.gameplay_tick.mise14_parnik.distance_to_target_m = dist_xz_finite(
                    [player_pos[0], player_pos[2]],
                    self.gameplay_tick.mise14_parnik.boat_xz,
                )
                .unwrap_or(0.0);
                self.gameplay_tick.mise14_parnik.toast = Some((
                    "Radní zneškodněn! Rychle na záď k Paulieho člunu!".to_string(),
                    3200,
                ));
            }
        } else {
            self.gameplay_tick
                .hostile_ai
                .update_shooter_pos(shooter_id, shooter.pos, new_hp);
        }

        Some(())
    }

    /// Reconcile a player weapon/melee/punch hit against `campaign_chapter`
    /// enemies using static-wall line-of-sight and authentic body-part damage.
    ///
    /// Gated so a single attack cannot hit both a pedestrian / standalone hostile
    /// and a chapter enemy, and restores mirrored target health + kill credits
    /// whenever `step_combat` / `step_unarmed_punch` hit an occluded chapter enemy.
    fn reconcile_chapter_enemy_hit(
        &mut self,
        player_pos: [f32; 3],
        aim_yaw: f32,
        weapon_slot: usize,
        base_damage: f32,
        range: f32,
        cone_rad: f32,
        out: &mut crate::combat_gameplay::CombatTickOutput,
    ) -> Option<[f32; 3]> {
        let aimed_enemy = self.aimed_chapter_enemy(player_pos, aim_yaw, cone_rad, range);
        self.apply_aimed_chapter_hit(player_pos, weapon_slot, base_damage, aimed_enemy, out)
    }

    fn aimed_chapter_enemy(
        &self,
        player_pos: [f32; 3],
        aim_yaw: f32,
        cone_rad: f32,
        range: f32,
    ) -> Option<(usize, [f32; 2], f32)> {
        self.gameplay_tick.campaign_chapter.find_aimed_enemy(
            player_pos,
            aim_yaw,
            cone_rad,
            range,
            |enemy_xz, _| {
                has_static_line_of_sight_in_collision(&self.collision, player_pos, enemy_xz)
            },
        )
    }

    /// Resolve a `CombatTarget`'s real 3D feet position `[x, y, z]`, preferring
    /// stored grounded Y coordinates in `combat_target_y`, then live `hostile_ai`
    /// shooter / pedestrian positions, then terrain raycast fallback.
    pub(super) fn combat_target_feet_pos(
        &self,
        target: &crate::combat_gameplay::CombatTarget,
        fallback_y: f32,
    ) -> [f32; 3] {
        let [x, z] = target.pos_xz;
        let y = self
            .gameplay_tick
            .combat_target_y
            .get(&target.id)
            .copied()
            .filter(|v| v.is_finite())
            .or_else(|| {
                if (HOSTILE_AI_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_END).contains(&target.id) {
                    let sid = target.id - HOSTILE_AI_TARGET_ID_BASE;
                    self.gameplay_tick
                        .hostile_ai
                        .shooters()
                        .iter()
                        .find(|s| s.id == sid)
                        .map(|s| s.pos[1])
                        .filter(|v| v.is_finite())
                } else if (PEDESTRIAN_TARGET_ID_BASE..CHAPTER_ENEMY_TARGET_ID_BASE)
                    .contains(&target.id)
                {
                    let fid = target.id - PEDESTRIAN_TARGET_ID_BASE;
                    self.gameplay_tick
                        .city_tick
                        .pedestrians
                        .iter()
                        .find(|p| p.frame.0 == fid)
                        .map(|p| p.pos[1])
                        .filter(|v| v.is_finite())
                } else {
                    None
                }
            })
            .unwrap_or_else(|| self.query_ground_height([x, finite_or_zero(fallback_y), z]));
        [x, y, z]
    }

    /// Commit exact 3D multi-pellet hits resolved by `plan_player_gunshot` directly
    /// onto `combat_targets`, applying real 3D `HitZone` multipliers for precision
    /// single-projectile weapons and proportional per-pellet damage for shotguns.
    fn apply_planned_gunshot_target_hits(
        &mut self,
        shot: &destruction::PlayerGunshot,
        active_item_id: u16,
        base_damage: f32,
        out: &mut crate::combat_gameplay::CombatTickOutput,
    ) {
        if shot.pellet_target_hits.is_empty() {
            return;
        }
        let spec = crate::combat_gameplay::weapon_spec_for_item_id(active_item_id);
        let base_dmg_i32 = if base_damage.is_finite() && base_damage > 0.0 {
            base_damage.round() as i32
        } else {
            spec.damage
        };
        let total_pellets = shot.total_pellets.max(1);
        let primary_id = shot
            .target_index
            .and_then(|idx| self.gameplay_tick.combat_targets.get(idx))
            .map(|t| t.id);

        let mut hit_id: Option<u32> = None;
        let mut any_defeated = false;
        let mut primary_defeated = false;

        for &(tid, pellets_hit, zone) in &shot.pellet_target_hits {
            let Some(target) = self
                .gameplay_tick
                .combat_targets
                .iter_mut()
                .find(|t| t.id == tid && t.health > 0)
            else {
                continue;
            };
            let is_chapter = (CHAPTER_ENEMY_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_BASE)
                .contains(&tid)
                && self.gameplay_tick.campaign_chapter.active;
            let dmg = if total_pellets > 1 {
                crate::combat_gameplay::pellet_damage_share(
                    base_dmg_i32,
                    pellets_hit,
                    total_pellets,
                )
            } else if is_chapter {
                // `apply_aimed_chapter_hit` applies authentic scaled damage & syncs lockstep HP.
                (base_dmg_i32 as f32 * zone.damage_multiplier()).round() as i32
            } else {
                (base_dmg_i32 as f32 * zone.damage_multiplier()).round() as i32
            };
            target.health = target.health.saturating_sub(dmg.max(1)).max(0);
            if hit_id.is_none() || Some(tid) == primary_id {
                hit_id = Some(tid);
            }
            if target.health == 0 {
                self.gameplay_tick.combat.enemies_defeated =
                    self.gameplay_tick.combat.enemies_defeated.saturating_add(1);
                any_defeated = true;
                if Some(tid) == primary_id || primary_id.is_none() {
                    primary_defeated = true;
                }
            }
        }

        if let Some(tid) = hit_id {
            self.gameplay_tick.combat.hits_landed =
                self.gameplay_tick.combat.hits_landed.saturating_add(1);
            out.hit_target_id = Some(tid);
            if primary_defeated || any_defeated {
                out.enemy_defeated = true;
                self.gameplay_tick
                    .combat
                    .set_toast("NEPŘÍTEL ZNEŠKODNĚN", 2000);
            } else {
                self.gameplay_tick.combat.set_toast("ZÁSAH!", 1200);
            }
        }
    }

    fn apply_aimed_chapter_hit(
        &mut self,
        player_pos: [f32; 3],
        weapon_slot: usize,
        base_damage: f32,
        aimed_enemy: Option<(usize, [f32; 2], f32)>,
        out: &mut crate::combat_gameplay::CombatTickOutput,
    ) -> Option<[f32; 3]> {
        if !self.gameplay_tick.campaign_chapter.active {
            return None;
        }
        let step_hit_chapter_idx = out.hit_target_id.and_then(|id| {
            (CHAPTER_ENEMY_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_BASE)
                .contains(&id)
                .then(|| (id - CHAPTER_ENEMY_TARGET_ID_BASE) as usize)
        });
        // Gate chapter damage so a single shot/punch cannot hit both a
        // pedestrian / standalone hostile AND a campaign chapter enemy.
        if out.hit_target_id.is_some() && step_hit_chapter_idx.is_none() {
            return None;
        }

        if let Some((enemy_idx, enemy_xz, hit_dist)) = aimed_enemy {
            // If `step_combat` / `step_unarmed_punch` hit a different (e.g. occluded)
            // chapter enemy `prev_idx`, restore its mirrored target health and undo
            // any kill credit attributed to `prev_idx`.
            if let Some(prev_idx) = step_hit_chapter_idx {
                if prev_idx != enemy_idx {
                    let prev_target_id = CHAPTER_ENEMY_TARGET_ID_BASE + prev_idx as u32;
                    let orig_hp = self
                        .gameplay_tick
                        .campaign_chapter
                        .enemies_slice()
                        .get(prev_idx)
                        .map_or(0, |e| {
                            if e.alive {
                                e.hp.ceil().max(1.0) as i32
                            } else {
                                0
                            }
                        });
                    if let Some(t) = self
                        .gameplay_tick
                        .combat_targets
                        .iter_mut()
                        .find(|t| t.id == prev_target_id)
                    {
                        t.health = orig_hp;
                    }
                    if out.enemy_defeated {
                        self.gameplay_tick.combat.enemies_defeated =
                            self.gameplay_tick.combat.enemies_defeated.saturating_sub(1);
                        out.enemy_defeated = false;
                    }
                }
            }

            let target_id = CHAPTER_ENEMY_TARGET_ID_BASE + enemy_idx as u32;
            let gy = self
                .gameplay_tick
                .combat_target_y
                .get(&target_id)
                .copied()
                .filter(|v| v.is_finite())
                .unwrap_or_else(|| {
                    self.query_ground_height([enemy_xz[0], player_pos[1], enemy_xz[1]])
                });
            // Derive hit body part from the actual 3D ray-vs-cylinder intersection height
            // (`last_shot_hit_zone`), falling back to 3D ray elevation for non-gunshot calls.
            let hit_part = if let Some(zone) = self.gameplay_tick.last_shot_hit_zone.take() {
                zone.to_body_part()
            } else {
                let aim_eye_y = 1.35
                    + if self.gameplay_tick.crouching {
                        CROUCH_CAMERA_Y_OFFSET_M
                    } else {
                        0.0
                    };
                let aim_pitch = finite_or_zero(self.gameplay_tick.camera_pitch)
                    .clamp(CAMERA_PITCH_MIN, CAMERA_PITCH_MAX);
                let dir = crate::combat_gameplay::cam_dir_from_yaw_pitch(0.0, aim_pitch);
                let horiz = dir[2].abs().max(1e-4);
                let ray_y = player_pos[1] + aim_eye_y + dir[1] * (hit_dist / horiz);
                crate::combat_gameplay::classify_hit_zone_3d(
                    ray_y,
                    gy,
                    crate::combat_gameplay::DEFAULT_TARGET_HEIGHT_M,
                )
                .map_or(crate::combat_gameplay::HitBodyPart::Body, |z| {
                    z.to_body_part()
                })
            };
            let active_item_id = self.gameplay_tick.weapons.active_item_id();
            let (authentic_dmg, _knockdown) =
                if crate::combat_gameplay::weapon_spec_for_item_id(active_item_id).slot_index
                    == weapon_slot
                {
                    crate::combat_gameplay::compute_authentic_shot_damage_for_item(
                        active_item_id,
                        base_damage,
                        hit_part,
                        hit_dist,
                    )
                } else {
                    crate::combat_gameplay::compute_authentic_shot_damage(
                        weapon_slot,
                        base_damage,
                        hit_part,
                        hit_dist,
                    )
                };
            let kills = self
                .gameplay_tick
                .campaign_chapter
                .apply_player_attack_to_enemy(enemy_idx, player_pos, authentic_dmg);

            // Keep the mirrored CombatTarget health in lockstep.
            let remaining_hp = self
                .gameplay_tick
                .campaign_chapter
                .enemies_slice()
                .get(enemy_idx)
                .map_or(0, |e| {
                    if e.alive {
                        e.hp.ceil().max(1.0) as i32
                    } else {
                        0
                    }
                });
            if let Some(t) = self
                .gameplay_tick
                .combat_targets
                .iter_mut()
                .find(|t| t.id == target_id)
            {
                t.health = remaining_hp;
            }

            if out.hit_target_id.is_none() {
                self.gameplay_tick.combat.hits_landed =
                    self.gameplay_tick.combat.hits_landed.saturating_add(1);
            }
            out.hit_target_id = Some(target_id);
            self.gameplay_tick.crosshair_hit_flash_ms = 220;

            let step_already_killed_same =
                step_hit_chapter_idx == Some(enemy_idx) && out.enemy_defeated;
            if kills > 0 {
                if !step_already_killed_same {
                    self.gameplay_tick.combat.enemies_defeated = self
                        .gameplay_tick
                        .combat
                        .enemies_defeated
                        .saturating_add(kills as u32);
                }
                out.enemy_defeated = true;
            } else if step_already_killed_same {
                self.gameplay_tick.combat.enemies_defeated =
                    self.gameplay_tick.combat.enemies_defeated.saturating_sub(1);
                out.enemy_defeated = false;
            }

            Some([
                flush_pc24(enemy_xz[0]),
                flush_pc24(gy + 1.25),
                flush_pc24(enemy_xz[1]),
            ])
        } else if let Some(idx) = step_hit_chapter_idx {
            // `step_combat` / `step_unarmed_punch` hit a chapter enemy that was occluded
            // by a static wall: revert it.
            let target_id = CHAPTER_ENEMY_TARGET_ID_BASE + idx as u32;
            let orig_hp = self
                .gameplay_tick
                .campaign_chapter
                .enemies_slice()
                .get(idx)
                .map_or(0, |e| {
                    if e.alive {
                        e.hp.ceil().max(1.0) as i32
                    } else {
                        0
                    }
                });
            if let Some(t) = self
                .gameplay_tick
                .combat_targets
                .iter_mut()
                .find(|t| t.id == target_id)
            {
                t.health = orig_hp;
            }
            self.gameplay_tick.combat.hits_landed =
                self.gameplay_tick.combat.hits_landed.saturating_sub(1);
            if out.enemy_defeated {
                self.gameplay_tick.combat.enemies_defeated =
                    self.gameplay_tick.combat.enemies_defeated.saturating_sub(1);
                out.enemy_defeated = false;
            }
            out.hit_target_id = None;
            None
        } else {
            None
        }
    }

    // A direct pedestrian hit must not refresh unrelated campaign or AI health.
    pub(super) fn sync_pedestrian_combat_target(
        &mut self,
        index: usize,
    ) -> Option<&mut crate::combat_gameplay::CombatTarget> {
        let ped = self.gameplay_tick.city_tick.pedestrians.get(index)?;
        let pos_xz = [ped.pos[0], ped.pos[2]];
        let ped_y = ped.pos[1];
        if !pos_xz[0].is_finite() || !pos_xz[1].is_finite() {
            return None;
        }
        let id = PEDESTRIAN_TARGET_ID_BASE.saturating_add(ped.frame.0);
        if ped_y.is_finite() {
            self.gameplay_tick.combat_target_y.insert(id, ped_y);
        }
        let targets = &mut self.gameplay_tick.combat_targets;
        if let Some(slot) = targets.iter().position(|t| t.id == id) {
            targets[slot].pos_xz = pos_xz;
            return Some(&mut targets[slot]);
        }
        targets.push(crate::combat_gameplay::CombatTarget {
            id,
            pos_xz,
            radius_m: if self.traffic_generator.tick().all_visible() {
                PEDESTRIAN_TARGET_RADIUS_M
            } else {
                0.0
            },
            health: 100,
        });
        targets.last_mut()
    }

    /// Synchronize `combat_targets` with active city pedestrians, alive
    /// `campaign_chapter` and `hostile_ai` enemies while
    /// preserving per-target remaining `health` by `id`.
    fn sync_combat_targets(&mut self) {
        for index in 0..self.gameplay_tick.city_tick.pedestrians.len() {
            let _ = self.sync_pedestrian_combat_target(index);
        }

        // Sync alive `campaign_chapter` enemies (`100..200`).
        let mut alive_chapter_ids: Vec<u32> = Vec::new();
        if self.gameplay_tick.campaign_chapter.active {
            for (idx, enemy) in self
                .gameplay_tick
                .campaign_chapter
                .enemies_slice()
                .iter()
                .enumerate()
            {
                if !enemy.alive || !enemy.pos_xz[0].is_finite() || !enemy.pos_xz[1].is_finite() {
                    continue;
                }
                let id = CHAPTER_ENEMY_TARGET_ID_BASE.saturating_add(idx as u32);
                let hp = enemy.hp.ceil().max(1.0) as i32;
                alive_chapter_ids.push(id);
                if let Some(shooter) = self
                    .gameplay_tick
                    .hostile_ai
                    .shooters()
                    .iter()
                    .find(|s| s.id == (idx + 1) as u32)
                {
                    if shooter.pos[1].is_finite() {
                        self.gameplay_tick
                            .combat_target_y
                            .insert(id, shooter.pos[1]);
                    }
                }
                if let Some(existing) = self
                    .gameplay_tick
                    .combat_targets
                    .iter_mut()
                    .find(|t| t.id == id)
                {
                    existing.pos_xz = enemy.pos_xz;
                    existing.health = hp;
                } else {
                    self.gameplay_tick
                        .combat_targets
                        .push(crate::combat_gameplay::CombatTarget {
                            id,
                            pos_xz: enemy.pos_xz,
                            radius_m: 1.0,
                            health: hp,
                        });
                }
            }
        }
        self.gameplay_tick.combat_targets.retain(|t| {
            !(CHAPTER_ENEMY_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_BASE).contains(&t.id)
                || alive_chapter_ids.contains(&t.id)
        });

        // Sync alive standalone `hostile_ai` shooters (`200..1000`) not mirrored by `campaign_chapter`.
        let chapter_count = if self.gameplay_tick.campaign_chapter.active {
            self.gameplay_tick.campaign_chapter.enemy_count as u32
        } else {
            0
        };
        let mut alive_hostile_ids: Vec<u32> = Vec::new();
        for shooter in self.gameplay_tick.hostile_ai.shooters() {
            if shooter.health <= 0
                || !shooter.pos[0].is_finite()
                || !shooter.pos[2].is_finite()
                || (chapter_count > 0 && shooter.id >= 1 && shooter.id <= chapter_count)
            {
                continue;
            }
            let id = HOSTILE_AI_TARGET_ID_BASE.saturating_add(shooter.id);
            if id >= HOSTILE_AI_TARGET_ID_END {
                continue;
            }
            let pos_xz = [shooter.pos[0], shooter.pos[2]];
            alive_hostile_ids.push(id);
            if shooter.pos[1].is_finite() {
                self.gameplay_tick
                    .combat_target_y
                    .insert(id, shooter.pos[1]);
            }
            if let Some(existing) = self
                .gameplay_tick
                .combat_targets
                .iter_mut()
                .find(|t| t.id == id)
            {
                existing.pos_xz = pos_xz;
                existing.health = shooter.health;
            } else {
                self.gameplay_tick
                    .combat_targets
                    .push(crate::combat_gameplay::CombatTarget {
                        id,
                        pos_xz,
                        radius_m: 1.0,
                        health: shooter.health,
                    });
            }
        }
        self.gameplay_tick.combat_targets.retain(|t| {
            !(HOSTILE_AI_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_END).contains(&t.id)
                || alive_hostile_ids.contains(&t.id)
        });
    }

    fn resolve_gameplay_player_actor(&self) -> Option<ActorReferenceId> {
        if let Some(player) = self.game_inline.get_player() {
            return Some(player);
        }
        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            for slot in world.source(ActorSource::Primary).iter().rev() {
                let Some(actor) = *slot else {
                    continue;
                };
                if let Ok(state) = world.state(actor) {
                    if state.vtable == ActorVtable::Player || state.actor_type() == ACTOR_PLAYER {
                        return Some(actor);
                    }
                }
            }
        }
        self.freeride_setup.player()
    }

    pub(in crate::mission_load_session) fn resolve_live_actor_frame(
        &self,
        actor: ActorReferenceId,
    ) -> Option<FrameKey> {
        let loader = self.loader.as_ref()?;
        let frame_ref = loader.content.actors.world.state(actor).ok()?.frame?;
        let key = FrameKey(frame_ref.identity());
        if self.arena.lookup_reference(key) == frame_ref && self.arena.frame(key).is_ok() {
            Some(key)
        } else {
            None
        }
    }

    fn resolve_gameplay_player_frame(
        &self,
        player_actor: Option<ActorReferenceId>,
    ) -> Option<FrameKey> {
        if let Some(actor) = player_actor {
            if let Some(frame) = self.resolve_live_actor_frame(actor) {
                return Some(frame);
            }
        }
        if let Some(frame) = self.camera_runtime.player_frame() {
            if self.arena.frame(frame).is_ok() {
                return Some(frame);
            }
        }
        None
    }

    fn detect_initial_car(
        &self,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
    ) -> Option<ActorReferenceId> {
        let loader = self.loader.as_ref()?;
        let world = &loader.content.actors.world;
        if let Some(actor) = player_actor {
            if let Ok(human) = world.human(actor) {
                if let Some(car_actor) = human.car() {
                    if self.resolve_live_actor_frame(car_actor).is_some() {
                        return Some(car_actor);
                    }
                }
            }
        }
        // Also detect if Tommy's frame is already parented to a car actor's frame.
        if let Some(pframe) = player_frame {
            if let Ok(links) = self.arena.links(pframe) {
                if let Some(parent) = links.parent {
                    for source in [ActorSource::Primary, ActorSource::Static] {
                        for slot in world.source(source) {
                            let Some(actor) = *slot else {
                                continue;
                            };
                            let Ok(state) = world.state(actor) else {
                                continue;
                            };
                            if !matches!(state.vtable, ActorVtable::Car | ActorVtable::CarEx) {
                                continue;
                            }
                            if self.resolve_live_actor_frame(actor) == Some(parent) {
                                return Some(actor);
                            }
                        }
                    }
                }
            }
        }
        None
    }

    fn horizontal_clearance_m(&self, eye_pos: [f32; 3], yaw: f32) -> f32 {
        let (sin_y, cos_y) = yaw.sin_cos();
        let probe_to = [
            flush_pc24(eye_pos[0] + sin_y * FALLBACK_SIGHTLINE_PROBE_DIST_M),
            flush_pc24(eye_pos[1]),
            flush_pc24(eye_pos[2] + cos_y * FALLBACK_SIGHTLINE_PROBE_DIST_M),
        ];
        match self.raycast_static_fraction(eye_pos, probe_to) {
            Some(frac) => (frac.clamp(0.0, 1.0)) * FALLBACK_SIGHTLINE_PROBE_DIST_M,
            None => FALLBACK_SIGHTLINE_PROBE_DIST_M,
        }
    }

    /// Keeps `preferred_yaw` when it has at least `3.0 m` of horizontal static
    /// collision clearance; otherwise (or when `preferred_yaw` is `None`),
    /// picks the compass direction (`0..8`) with the longest clearance.
    fn pick_open_sightline_yaw(&self, eye_pos: [f32; 3], preferred_yaw: Option<f32>) -> f32 {
        let mut best_yaw = 0.0_f32;
        let mut best_clearance = -1.0_f32;
        if let Some(pref) = preferred_yaw {
            let wrapped = wrap_angle(pref);
            let clearance = self.horizontal_clearance_m(eye_pos, wrapped);
            if clearance >= FALLBACK_SIGHTLINE_MIN_CLEARANCE_M {
                return wrapped;
            }
            best_yaw = wrapped;
            best_clearance = clearance;
        }
        for i in 0..8 {
            let candidate = wrap_angle((i as f32) * (TAU / 8.0));
            let clearance = self.horizontal_clearance_m(eye_pos, candidate);
            if clearance > best_clearance {
                best_clearance = clearance;
                best_yaw = candidate;
            }
        }
        best_yaw
    }

    /// Deterministic, original-scene-grounded spawn fallback priority chain for
    /// scenes where `player_actor` is `None`:
    /// 1. `Tommy*` / `Player*` human or entity actor frame with finite non-origin position
    ///    (preferring interior sectors when present).
    /// 2. Scene's active camera or named `"camera"` / `"cam"` / `"intro"` camera frame
    ///    (gated to non-retained interior sectors when the scene has prepared interior sectors).
    /// 3. Interior `poloha playera*` dummy frames or live human/entity, car, named interior
    ///    gameplay detector, or other non-`EnergyMeter` actor inside an interior sector.
    /// 4. Densest prepared interior sector centroid (component-wise median of direct
    ///    child frames & lights) with ground snap and open-sightline yaw.
    /// 5. Exterior live actor/detector fallback (or all actors when 0 interior sectors).
    /// 6. Last-resort default `[10.0, 5.0, 10.0]`.
    fn resolve_fallback_spawn_pose(
        &mut self,
        scene: Option<SceneKey>,
        active_camera: Option<CameraKey>,
    ) -> FallbackSpawnPose {
        let interior_sectors = scene
            .map(|scene_key| collect_prepared_interior_sectors(&self.arena, scene_key))
            .unwrap_or_default();
        let has_road_network = self
            .roads
            .network()
            .is_some_and(|net| !net.nodes.is_empty() || !net.links.is_empty());
        let prefer_interior_sectors = !interior_sectors.is_empty() && !has_road_network;

        // Collect live mission actors deterministically across Primary / Active / Static.
        let mut live_actors: Vec<(ActorVtable, FrameKey)> = Vec::new();
        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            for source in [
                ActorSource::Primary,
                ActorSource::Active,
                ActorSource::Static,
            ] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    let Ok(state) = world.state(actor) else {
                        continue;
                    };
                    let Some(frame) = self.resolve_live_actor_frame(actor) else {
                        continue;
                    };
                    live_actors.push((state.vtable, frame));
                }
            }
        }

        // Tier 1: `Tommy*` / `Player*` human/entity actor frame with finite non-origin position.
        let mut best_tommy: Option<(u8, [f32; 3], [f32; 3])> = None;
        for &(vtable, frame) in &live_actors {
            if !matches!(
                vtable,
                ActorVtable::Human | ActorVtable::Entity | ActorVtable::Player
            ) {
                continue;
            }
            if !frame_name_is_tommy_or_player(actor_frame_name(&self.arena, frame)) {
                continue;
            }
            let Ok(pos) = self.arena.frame_world_position(frame) else {
                continue;
            };
            if !is_valid_non_origin_pos(pos) {
                continue;
            }
            let in_interior = if prefer_interior_sectors {
                scene.is_some_and(|scene_key| {
                    is_frame_inside_interior_sector(&mut self.arena, scene_key, frame, pos)
                })
            } else {
                true
            };
            let dir = self
                .arena
                .frame_world_direction(frame)
                .map(sanitize_direction)
                .unwrap_or([0.0, 0.0, 1.0]);
            let is_on = self.arena.graph.frame_is_on(frame).unwrap_or(false);
            let prio = (u8::from(!in_interior) << 1) | u8::from(!is_on);
            if best_tommy.is_none_or(|(best_prio, _, _)| prio < best_prio) {
                best_tommy = Some((prio, pos, dir));
                if prio == 0 {
                    break;
                }
            }
        }
        if let Some((_, pos, dir)) = best_tommy {
            let ground_y = self.query_ground_height(pos);
            let anchor_pos = [flush_pc24(pos[0]), ground_y, flush_pc24(pos[2])];
            let eye_pos = [
                anchor_pos[0],
                flush_pc24(anchor_pos[1] + FREE_CAM_EYE_HEIGHT_M),
                anchor_pos[2],
            ];
            let yaw = self.pick_open_sightline_yaw(eye_pos, Some(yaw_from_direction(dir)));
            return FallbackSpawnPose {
                anchor_pos,
                yaw,
                pitch: 0.0,
                eye_height: FREE_CAM_EYE_HEIGHT_M,
                forward_offset: FREE_CAM_HUMAN_FWD_OFFSET_M,
            };
        }

        // Tier 2a: scene's active camera if finite, non-origin, not the LS3D
        // default editor camera sentinel `[10.0, 5.0, 10.0]`, and (when the
        // scene has prepared interior sectors) located inside an interior sector.
        let mut best_camera: Option<([f32; 3], [f32; 3])> = None;
        if let Some(cam) = active_camera {
            let cam_frame = cam.frame();
            if !frame_name_is_energy_meter(actor_frame_name(&self.arena, cam_frame)) {
                if let Ok(pos) = self.arena.frame_world_position(cam_frame) {
                    if is_valid_non_origin_pos(pos)
                        && !is_default_editor_camera_pos(pos)
                        && (!prefer_interior_sectors
                            || scene.is_some_and(|scene_key| {
                                is_inside_interior_sector(&mut self.arena, scene_key, pos)
                            }))
                    {
                        let dir = self
                            .arena
                            .frame_world_direction(cam_frame)
                            .map(sanitize_direction)
                            .unwrap_or([0.0, 0.0, 1.0]);
                        best_camera = Some((pos, dir));
                    }
                }
            }
        }

        // Tier 2b: named `"camera"` / `"kamera"` / `"cam"` / `"intro"` camera frame
        // or other `FrameKind::Camera` in the scene graph (gated to interior
        // sectors when `prefer_interior_sectors` is `true`).
        if best_camera.is_none() {
            if let Some(scene_key) = scene {
                let mut stack = vec![scene_key.root()];
                if let Ok(scene_obj) = self.arena.scene(scene_key) {
                    for &sector in &scene_obj.sectors {
                        stack.push(sector.frame());
                    }
                }
                for &sector in &interior_sectors {
                    stack.push(sector.frame());
                }
                let mut visited = std::collections::HashSet::<u32>::new();
                let mut visits = 0usize;
                let mut best_scene_cam: Option<(u8, [f32; 3], [f32; 3])> = None;

                while let Some(key) = stack.pop() {
                    if visits >= MAX_LOOKUP_VISITS {
                        break;
                    }
                    if !visited.insert(key.0) {
                        continue;
                    }
                    visits += 1;

                    if let Ok(links) = self.arena.links(key) {
                        if let Some(next) = links.next {
                            stack.push(next);
                        }
                        if let Some(child) = links.child {
                            stack.push(child);
                        }
                    }

                    let Ok(kind) = self.arena.state(key).map(|st| st.kind) else {
                        continue;
                    };
                    let is_camera_kind = kind == FrameKind::Camera;
                    let name = actor_frame_name(&self.arena, key);
                    if frame_name_is_energy_meter(name) {
                        continue;
                    }
                    let is_named_cam = frame_name_is_camera_or_intro(name, is_camera_kind);
                    if !is_camera_kind && !is_named_cam {
                        continue;
                    }

                    let Ok(pos) = self.arena.frame_world_position(key) else {
                        continue;
                    };
                    if !is_valid_non_origin_pos(pos) || is_default_editor_camera_pos(pos) {
                        continue;
                    }
                    if prefer_interior_sectors
                        && !is_inside_interior_sector(&mut self.arena, scene_key, pos)
                    {
                        continue;
                    }
                    let dir = self
                        .arena
                        .frame_world_direction(key)
                        .map(sanitize_direction)
                        .unwrap_or([0.0, 0.0, 1.0]);
                    let prio: u8 = match (is_camera_kind, is_named_cam) {
                        (true, true) => 0,
                        (false, true) => 1,
                        (true, false) => 2,
                        (false, false) => continue,
                    };
                    if best_scene_cam.is_none_or(|(best_prio, _, _)| prio < best_prio) {
                        best_scene_cam = Some((prio, pos, dir));
                        if prio == 0 {
                            break;
                        }
                    }
                }
                if let Some((_, pos, dir)) = best_scene_cam {
                    best_camera = Some((pos, dir));
                }
            }
        }

        if let Some((cam_pos, cam_dir)) = best_camera {
            let (anchor_pos, eye_height) = match self.query_ground_hit_y(cam_pos) {
                Some(hit_y) if (0.3..=2.8).contains(&(cam_pos[1] - hit_y)) => (
                    [flush_pc24(cam_pos[0]), hit_y, flush_pc24(cam_pos[2])],
                    flush_pc24(cam_pos[1] - hit_y),
                ),
                _ => (flush_vec3(cam_pos), 0.0),
            };
            return FallbackSpawnPose {
                anchor_pos,
                yaw: yaw_from_direction(cam_dir),
                pitch: pitch_from_direction(cam_dir),
                eye_height,
                forward_offset: 0.0,
            };
        }

        // Tier 3a (interior scenes): check `poloha playera*` dummy frames inside
        // prepared interior sectors before generic interior actors/detectors.
        if prefer_interior_sectors {
            if let Some(scene_key) = scene {
                let mut stack = vec![scene_key.root()];
                if let Ok(scene_obj) = self.arena.scene(scene_key) {
                    for &sector in &scene_obj.sectors {
                        stack.push(sector.frame());
                    }
                }
                for &sector in &interior_sectors {
                    stack.push(sector.frame());
                }
                let mut visited = std::collections::HashSet::<u32>::new();
                let mut visits = 0usize;
                let mut best_dummy: Option<(u8, [f32; 3], [f32; 3])> = None;

                while let Some(key) = stack.pop() {
                    if visits >= MAX_LOOKUP_VISITS {
                        break;
                    }
                    if !visited.insert(key.0) {
                        continue;
                    }
                    visits += 1;

                    if let Ok(links) = self.arena.links(key) {
                        if let Some(next) = links.next {
                            stack.push(next);
                        }
                        if let Some(child) = links.child {
                            stack.push(child);
                        }
                    }

                    let Ok(kind) = self.arena.state(key).map(|st| st.kind) else {
                        continue;
                    };
                    if matches!(kind, FrameKind::Sector | FrameKind::Camera) {
                        continue;
                    }
                    let name = actor_frame_name(&self.arena, key);
                    if !frame_name_is_player_spawn_dummy(name) {
                        continue;
                    }
                    let Ok(pos) = self.arena.frame_world_position(key) else {
                        continue;
                    };
                    if !is_valid_non_origin_pos(pos)
                        || !is_frame_inside_interior_sector(&mut self.arena, scene_key, key, pos)
                    {
                        continue;
                    }
                    let dir = self
                        .arena
                        .frame_world_direction(key)
                        .map(sanitize_direction)
                        .unwrap_or([0.0, 0.0, 1.0]);
                    let is_on = self.arena.graph.frame_is_on(key).unwrap_or(false);
                    let prio = u8::from(!is_on);
                    if best_dummy.is_none_or(|(best_prio, _, _)| prio < best_prio) {
                        best_dummy = Some((prio, pos, dir));
                        if prio == 0 {
                            break;
                        }
                    }
                }

                if let Some((_, pos, dir)) = best_dummy {
                    let ground_y = self.query_ground_height(pos);
                    let anchor_pos = [flush_pc24(pos[0]), ground_y, flush_pc24(pos[2])];
                    let eye_pos = [
                        anchor_pos[0],
                        flush_pc24(anchor_pos[1] + FREE_CAM_EYE_HEIGHT_M),
                        anchor_pos[2],
                    ];
                    let yaw = self.pick_open_sightline_yaw(eye_pos, Some(yaw_from_direction(dir)));
                    return FallbackSpawnPose {
                        anchor_pos,
                        yaw,
                        pitch: 0.0,
                        eye_height: FREE_CAM_EYE_HEIGHT_M,
                        forward_offset: 0.0,
                    };
                }
            }
        }

        // Tier 3b: live human/entity, car, named interior gameplay detector, or
        // first finite non-origin detector/actor not named `"EnergyMeter"`.
        // When `prefer_interior_sectors` is `true`, actors inside a non-retained
        // interior sector strictly take precedence over `Primary sector` actors.
        let mut best_interior: Option<(u8, ActorVtable, [f32; 3], [f32; 3])> = None;
        let mut best_exterior: Option<(u8, ActorVtable, [f32; 3], [f32; 3])> = None;
        for &(vtable, frame) in &live_actors {
            let name = actor_frame_name(&self.arena, frame);
            if frame_name_is_energy_meter(name) {
                continue;
            }
            let is_interior_det =
                vtable == ActorVtable::Detector && frame_name_is_interior_detector(name);
            let is_on = self.arena.graph.frame_is_on(frame).unwrap_or(false);
            let prio: u8 = match vtable {
                ActorVtable::Human | ActorVtable::Entity => {
                    if is_on {
                        0
                    } else {
                        1
                    }
                }
                ActorVtable::Car | ActorVtable::CarEx => {
                    if is_on {
                        2
                    } else {
                        3
                    }
                }
                ActorVtable::Detector if is_interior_det => 4,
                ActorVtable::Detector => 5,
                _ => 6,
            };
            let Ok(pos) = self.arena.frame_world_position(frame) else {
                continue;
            };
            if !is_valid_non_origin_pos(pos) {
                continue;
            }
            let in_interior = prefer_interior_sectors
                && scene.is_some_and(|scene_key| {
                    is_frame_inside_interior_sector(&mut self.arena, scene_key, frame, pos)
                });
            let slot = if in_interior {
                &mut best_interior
            } else {
                &mut best_exterior
            };
            if slot.is_some_and(|(best_prio, _, _, _)| prio >= best_prio) {
                continue;
            }
            let dir = self
                .arena
                .frame_world_direction(frame)
                .map(sanitize_direction)
                .unwrap_or([0.0, 0.0, 1.0]);
            *slot = Some((prio, vtable, pos, dir));
            if prio == 0 && (in_interior || !prefer_interior_sectors) {
                break;
            }
        }
        if let Some((_, vtable, pos, dir)) = best_interior {
            let ground_y = self.query_ground_height(pos);
            let anchor_pos = [flush_pc24(pos[0]), ground_y, flush_pc24(pos[2])];
            let eye_pos = [
                anchor_pos[0],
                flush_pc24(anchor_pos[1] + FREE_CAM_EYE_HEIGHT_M),
                anchor_pos[2],
            ];
            let yaw = self.pick_open_sightline_yaw(eye_pos, Some(yaw_from_direction(dir)));
            let forward_offset = if matches!(vtable, ActorVtable::Human | ActorVtable::Entity) {
                FREE_CAM_HUMAN_FWD_OFFSET_M
            } else {
                0.0
            };
            return FallbackSpawnPose {
                anchor_pos,
                yaw,
                pitch: 0.0,
                eye_height: FREE_CAM_EYE_HEIGHT_M,
                forward_offset,
            };
        }

        // Tier 3.5: Densest prepared interior sector centroid (component-wise
        // median of direct child frames & lights), snapped to floor height with
        // an open-sightline yaw among 8 compass directions.
        if prefer_interior_sectors {
            let mut scored_sectors: Vec<(usize, usize, usize, SectorKey)> =
                Vec::with_capacity(interior_sectors.len());
            for &sector in &interior_sectors {
                let mut direct_children = 0usize;
                let mut child = self.arena.links(sector.frame()).ok().and_then(|l| l.child);
                let mut guard = 0usize;
                while let Some(c) = child {
                    if guard >= MAX_LOOKUP_VISITS {
                        break;
                    }
                    guard += 1;
                    direct_children += 1;
                    child = self.arena.links(c).ok().and_then(|l| l.next);
                }
                let light_count = self.arena.sector_light_count(sector).unwrap_or(0);
                let score = direct_children.saturating_add(light_count);
                scored_sectors.push((score, direct_children, light_count, sector));
            }
            scored_sectors.sort_by_key(|a| std::cmp::Reverse((a.0, a.1, a.2)));

            for &(_, _, _, sector) in &scored_sectors {
                let mut member_frames: Vec<FrameKey> = Vec::new();
                let mut child = self.arena.links(sector.frame()).ok().and_then(|l| l.child);
                let mut guard = 0usize;
                while let Some(c) = child {
                    if guard >= MAX_LOOKUP_VISITS {
                        break;
                    }
                    guard += 1;
                    member_frames.push(c);
                    child = self.arena.links(c).ok().and_then(|l| l.next);
                }
                if let Ok(lights) = self.arena.sector_lights_of(sector) {
                    member_frames.extend_from_slice(lights);
                }

                let mut xs = Vec::new();
                let mut ys = Vec::new();
                let mut zs = Vec::new();
                for frame in member_frames {
                    if frame_name_is_energy_meter(actor_frame_name(&self.arena, frame)) {
                        continue;
                    }
                    if let Ok(pos) = self.arena.frame_world_position(frame) {
                        if is_valid_non_origin_pos(pos) {
                            xs.push(pos[0]);
                            ys.push(pos[1]);
                            zs.push(pos[2]);
                        }
                    }
                }
                if !xs.is_empty() {
                    let med = [
                        median_f32(&mut xs),
                        median_f32(&mut ys),
                        median_f32(&mut zs),
                    ];
                    if is_valid_non_origin_pos(med) {
                        let ground_y = self.query_ground_height(med);
                        let anchor_pos = [med[0], ground_y, med[2]];
                        let eye_pos = [
                            anchor_pos[0],
                            flush_pc24(anchor_pos[1] + FREE_CAM_EYE_HEIGHT_M),
                            anchor_pos[2],
                        ];
                        let yaw = self.pick_open_sightline_yaw(eye_pos, None);
                        return FallbackSpawnPose {
                            anchor_pos,
                            yaw,
                            pitch: 0.0,
                            eye_height: FREE_CAM_EYE_HEIGHT_M,
                            forward_offset: 0.0,
                        };
                    }
                }
            }

            // Secondary Tier 3.5 fallback: highest-scoring sector's bounding-box center.
            for &(_, _, _, sector) in &scored_sectors {
                if let Ok(Some([min, max])) = self.arena.sector_bounds_of(sector) {
                    let center = [
                        flush_pc24((min[0] + max[0]) * 0.5),
                        flush_pc24((min[1] + max[1]) * 0.5),
                        flush_pc24((min[2] + max[2]) * 0.5),
                    ];
                    if is_valid_non_origin_pos(center) {
                        let ground_y = self.query_ground_height(center);
                        let anchor_pos = [center[0], ground_y, center[2]];
                        let eye_pos = [
                            anchor_pos[0],
                            flush_pc24(anchor_pos[1] + FREE_CAM_EYE_HEIGHT_M),
                            anchor_pos[2],
                        ];
                        let yaw = self.pick_open_sightline_yaw(eye_pos, None);
                        return FallbackSpawnPose {
                            anchor_pos,
                            yaw,
                            pitch: 0.0,
                            eye_height: FREE_CAM_EYE_HEIGHT_M,
                            forward_offset: 0.0,
                        };
                    }
                }
            }
        }

        // Exterior Tier 3 fallback (used directly when 0 interior sectors exist,
        // or after Tier 3.5 finds no interior anchor).
        if let Some((_, vtable, pos, dir)) = best_exterior {
            let ground_y = self.query_ground_height(pos);
            let anchor_pos = [flush_pc24(pos[0]), ground_y, flush_pc24(pos[2])];
            let eye_pos = [
                anchor_pos[0],
                flush_pc24(anchor_pos[1] + FREE_CAM_EYE_HEIGHT_M),
                anchor_pos[2],
            ];
            let yaw = self.pick_open_sightline_yaw(eye_pos, Some(yaw_from_direction(dir)));
            let forward_offset = if matches!(vtable, ActorVtable::Human | ActorVtable::Entity) {
                FREE_CAM_HUMAN_FWD_OFFSET_M
            } else {
                0.0
            };
            return FallbackSpawnPose {
                anchor_pos,
                yaw,
                pitch: 0.0,
                eye_height: FREE_CAM_EYE_HEIGHT_M,
                forward_offset,
            };
        }

        // Tier 4: last-resort fallback when the scene has no valid non-origin anchor.
        FallbackSpawnPose {
            anchor_pos: FALLBACK_DEFAULT_SPAWN_POS,
            yaw: 0.0,
            pitch: 0.0,
            eye_height: FREE_CAM_EYE_HEIGHT_M,
            forward_offset: 0.0,
        }
    }

    fn initialize_gameplay_from_scene(
        &mut self,
        scene: Option<SceneKey>,
        active_camera: Option<CameraKey>,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
    ) -> Result<(), String> {
        let use_fallback_spawn = player_actor.is_none()
            && player_frame.is_none_or(|frame| {
                !self
                    .arena
                    .frame_world_position(frame)
                    .ok()
                    .is_some_and(|p| is_valid_non_origin_pos(p) && !is_default_editor_camera_pos(p))
            });

        if use_fallback_spawn {
            let fallback = self.resolve_fallback_spawn_pose(scene, active_camera);
            self.gameplay_tick.free_camera_anchor_active = true;
            self.gameplay_tick.free_camera_eye_height = fallback.eye_height;
            self.gameplay_tick.free_camera_forward_offset = fallback.forward_offset;
            self.gameplay_tick.player_yaw = fallback.yaw;
            self.gameplay_tick.camera_yaw_offset = 0.0;
            self.gameplay_tick.camera_pitch = fallback.pitch;
            self.gameplay_tick.camera_distance_mode = 2;
            self.gameplay_tick.in_car = None;
            self.gameplay_tick.initial_spawn_pos = Some(fallback.anchor_pos);
            self.gameplay_tick.initial_spawn_yaw = fallback.yaw;
            self.gameplay_tick.initialized_from_scene = true;
            self.game_inline.set_player_pos(fallback.anchor_pos);
            self.game_inline.set_player_speed(0.0);

            // Re-anchor universal chapter waypoints & hostiles around the real
            // interior fallback spawn when booted before `initialize_gameplay_from_scene`
            // (including scenes whose default editor camera placed initial spawn at `[10, 5, 10]`).
            let chapter_spawn_is_sentinel = self.gameplay_tick.campaign_chapter.spawn_xz
                == [0.0, 0.0]
                || ((self.gameplay_tick.campaign_chapter.spawn_xz[0]
                    - FALLBACK_DEFAULT_SPAWN_POS[0])
                    .abs()
                    < 0.05
                    && (self.gameplay_tick.campaign_chapter.spawn_xz[1]
                        - FALLBACK_DEFAULT_SPAWN_POS[2])
                        .abs()
                        < 0.05);
            if self.gameplay_tick.campaign_chapter.active
                && !self.gameplay_tick.active_mission_name.is_empty()
                && chapter_spawn_is_sentinel
            {
                let mission_name = self.gameplay_tick.active_mission_name.clone();
                self.gameplay_tick.campaign_chapter =
                    crate::campaign_missions::CampaignChapterState::for_mission(
                        &mission_name,
                        fallback.anchor_pos,
                        fallback.yaw,
                    );
                self.gameplay_tick
                    .register_mission_hostiles(fallback.anchor_pos[1]);
            }

            if self.camera_runtime.scene_key().is_none() && scene.is_some() {
                self.camera_runtime.set_scene(scene);
            }
            if self.camera_runtime.camera_key().is_none() && active_camera.is_some() {
                let _ = self
                    .camera_runtime
                    .set_camera(&mut self.arena, active_camera);
            }
            return Ok(());
        }

        self.gameplay_tick.free_camera_anchor_active = false;
        let initial_car = self.detect_initial_car(player_actor, player_frame);
        let focus_frame = initial_car
            .and_then(|car| self.resolve_live_actor_frame(car))
            .or(player_frame)
            .or_else(|| active_camera.map(CameraKey::frame));

        let initial_yaw = if let Some(frame) = focus_frame {
            self.arena
                .frame_world_direction(frame)
                .map(yaw_from_direction)
                .unwrap_or(0.0)
        } else {
            0.0
        };

        self.gameplay_tick.player_yaw = initial_yaw;
        self.gameplay_tick.in_car = initial_car;
        let passenger = self.player_is_passenger();
        self.sync_driver_limiter();
        if self.gameplay_tick.initial_spawn_pos.is_none() {
            let spawn_pos = focus_frame
                .and_then(|frame| self.arena.frame_world_position(frame).ok())
                .filter(|p| p.iter().all(|v| v.is_finite()))
                .map(flush_vec3)
                .unwrap_or_else(|| flush_vec3(self.game_inline.player_pos()));
            self.gameplay_tick.initial_spawn_pos = Some(spawn_pos);
            self.gameplay_tick.initial_spawn_yaw = initial_yaw;
        }
        self.gameplay_tick.initialized_from_scene = true;

        // Keep the driven car for host save restoration. Nearby cars have
        // their own entry state, even when parked beside the spawn point.
        if let Some(car_actor) = initial_car {
            if !passenger && !self.gameplay_tick.unlocked_cars.contains(&car_actor) {
                self.gameplay_tick.unlocked_cars.push(car_actor);
            }
        }

        // Ensure `G_Camera` runtime knows about the scene, active camera, and player.
        if self.camera_runtime.scene_key().is_none() && scene.is_some() {
            self.camera_runtime.set_scene(scene);
        }
        if self.camera_runtime.camera_key().is_none() && active_camera.is_some() {
            let _ = self
                .camera_runtime
                .set_camera(&mut self.arena, active_camera);
        }
        if self.camera_runtime.player_frame().is_none() && player_frame.is_some() {
            let _ = self
                .camera_runtime
                .set_player(&mut self.arena, player_frame);
        }
        if let Some(car_actor) = initial_car {
            let car_frame = self.resolve_live_actor_frame(car_actor);
            let mut settings = GameplayCameraSettings;
            let _ = self
                .camera_runtime
                .set_car(&mut self.arena, car_frame, &mut settings);
            self.gameplay_tick.car_gear = i32::from(!passenger);
            self.gameplay_tick.car_rpm = if passenger { 0.0 } else { 0.15 };
            if let Some(indicators) = self.indicators.as_mut() {
                indicators.radar_set_player_car((!passenger).then_some(car_actor));
            }
        }

        // Pre-resolve Tommy's standing idle & walk `.5ds` animation sets via the
        // player animation cache so Tommy drops out of T-pose immediately on tick 1.
        let idle_set = self
            .resolve_player_anim_code(ANIM_PLAYER_IDLE_PRIMARY)
            .or_else(|| self.resolve_player_anim_code(ANIM_PLAYER_IDLE_FALLBACK));
        let walk_set = self
            .resolve_player_anim_code(ANIM_PLAYER_WALK_PRIMARY)
            .or_else(|| self.resolve_player_anim_code(ANIM_PLAYER_WALK_FALLBACK));

        if let Some(key) = idle_set {
            if let Ok(owner) = self.arena.animation_sets_mut().get_mut(key) {
                owner.set_options(I3DANIMOP_LOOP);
            }
        }
        if let Some(key) = walk_set {
            if let Ok(owner) = self.arena.animation_sets_mut().get_mut(key) {
                owner.set_options(I3DANIMOP_LOOP);
            }
        }

        self.gameplay_tick.player_idle_anim_set = idle_set;
        self.gameplay_tick.player_walk_anim_set = walk_set;

        if let Some(car_actor) = initial_car {
            if let (Some(pframe), Some(cframe)) =
                (player_frame, self.resolve_live_actor_frame(car_actor))
            {
                if self.gameplay_tick.player_pre_car_parent.is_none() {
                    if let Ok(links) = self.arena.links(pframe) {
                        if links.parent != Some(cframe) {
                            self.gameplay_tick.player_pre_car_parent = links.parent;
                        }
                    }
                }
                let seat_pos = self.player_seat_offset(car_actor);
                let _ = self.arena.link_frame(pframe, Some(cframe), 0);
                let _ = self.arena.set_frame_position(pframe, seat_pos);
                let _ = self.arena.set_frame_direction(pframe, [0.0, 0.0, 1.0], 0.0);
                let _ = self.arena.set_frame_on(pframe, 1);
                let _ = self.arena.update_frame(pframe);
                self.apply_player_blended_animation(
                    pframe,
                    self.desired_player_anim_key(&GameplayInputState::default(), true, false),
                    0,
                    0.0,
                    true,
                )?;
            }
        } else if let Some(pframe) = player_frame {
            self.apply_player_blended_animation(
                pframe,
                HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Idle),
                0,
                0.0,
                true,
            )?;
        }
        Ok(())
    }

    fn load_gameplay_anim_set(&mut self, anim_code: u32) -> Option<AnimationSetKey> {
        self.host_message_pump.mode()?;
        let idx = self.anim_index.get_anim_index(anim_code);
        if idx <= -1 {
            return None;
        }
        let name = original_anim_info_name(idx)?;
        let installation = &self.installation;
        let loading_anim = &mut self.ls3df_loading_anim;
        let pump = &mut self.host_message_pump;
        match self.caches.create_animation_set(
            &mut self.arena,
            name,
            &mut self.cache_memory,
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

    fn resolve_player_anim_code(&mut self, code: u32) -> Option<AnimationSetKey> {
        if let Some(cached) = self.gameplay_tick.player_anim_cache.get(code) {
            return cached;
        }
        let loaded = self.load_gameplay_anim_set(code);
        self.gameplay_tick.player_anim_cache.insert(code, loaded);
        loaded
    }

    fn resolve_player_anim_set(&mut self, key: HumanAnimKey) -> Option<AnimationSetKey> {
        let (primary, fallback) = catalog_codes_for(key);
        if let Some(set) = self.resolve_player_anim_code(primary) {
            return Some(set);
        }
        if fallback != primary {
            if let Some(set) = self.resolve_player_anim_code(fallback) {
                return Some(set);
            }
        }
        if primary != ANIM_PLAYER_IDLE_PRIMARY && fallback != ANIM_PLAYER_IDLE_PRIMARY {
            if let Some(set) = self.resolve_player_anim_code(ANIM_PLAYER_IDLE_PRIMARY) {
                return Some(set);
            }
        }
        if primary != ANIM_PLAYER_IDLE_FALLBACK && fallback != ANIM_PLAYER_IDLE_FALLBACK {
            if let Some(set) = self.resolve_player_anim_code(ANIM_PLAYER_IDLE_FALLBACK) {
                return Some(set);
            }
        }
        None
    }

    fn desired_player_anim_key(
        &self,
        input: &GameplayInputState,
        in_car: bool,
        moving: bool,
    ) -> HumanAnimKey {
        if self.gameplay_tick.combat.game_over {
            return HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Death);
        }
        if in_car {
            let kind = if self.player_is_passenger() {
                HumanLocomotionKind::CarPassenger
            } else if self.gameplay_tick.autodrom_race.active {
                HumanLocomotionKind::FormulaDriver
            } else {
                HumanLocomotionKind::CarDriver
            };
            return HumanAnimKey::new(HumanWeaponStance::Unarmed, kind);
        }
        if self.gameplay_tick.lockpick.is_some() {
            return HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Lockpick);
        }
        if self.gameplay_tick.combat.is_melee_swinging() {
            return HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::MeleeSwing);
        }
        // mafia-re 2a0d9f5 game/actors/C_human.cpp:5419-5427,5441-5462,
        // 8579-8614. The carry overrides are on the ordinary walking clips.
        let carrying = self.player_carry_action().is_some();
        let stance = if carrying || self.gameplay_tick.weapons.holstered {
            HumanWeaponStance::Unarmed
        } else if self.gameplay_tick.weapons.active_is_rifle() {
            HumanWeaponStance::Rifle
        } else {
            match self.gameplay_tick.weapons.active_slot {
                0 => HumanWeaponStance::Pistol,
                1 | 2 => HumanWeaponStance::Smg,
                _ => HumanWeaponStance::Unarmed,
            }
        };
        if self.gameplay_tick.airborne {
            return HumanAnimKey::new(stance, HumanLocomotionKind::Jump);
        }
        let loco = if !moving {
            HumanLocomotionKind::Idle
        } else if !carrying && input.sprint_or_handbrake && input.forward > 0.1 {
            HumanLocomotionKind::Run
        } else if input.backward > 0.1 && input.forward <= 0.1 {
            HumanLocomotionKind::Back
        } else if input.left > 0.1 && input.forward <= 0.1 && input.backward <= 0.1 {
            HumanLocomotionKind::StrafeLeft
        } else if input.right > 0.1 && input.forward <= 0.1 && input.backward <= 0.1 {
            HumanLocomotionKind::StrafeRight
        } else {
            HumanLocomotionKind::Walk
        };
        HumanAnimKey::new_crouched(stance, loco, self.gameplay_tick.crouching)
    }

    fn apply_player_blended_animation(
        &mut self,
        player_frame: FrameKey,
        key: HumanAnimKey,
        dt_ms: u32,
        actual_speed_mps: f32,
        instant: bool,
    ) -> Result<bool, String> {
        if self.script_controls_animation(player_frame)
            || self
                .gameplay_tick
                .cutscene_host
                .advances_model_clock(&self.arena, player_frame)
        {
            // The script or recorder advances its own model slots.
            // Resume locomotion with a fresh binding after it releases them.
            self.gameplay_tick.player_anim_blender = HumanAnimBlender::new();
            return Ok(false);
        }
        if !self
            .arena
            .state(player_frame)
            .is_ok_and(|st| st.kind == FrameKind::Model)
        {
            return Ok(false);
        }
        let model = ModelKey(player_frame);
        let Ok(model_frames) = self.arena.model(model).map(|m| m.frames.clone()) else {
            return Ok(false);
        };
        let player = self.resolve_gameplay_player_actor();
        let Some((key, set_key)) = self
            .gameplay_human_clip(player, player_frame, key)?
            .map(|set| (key, set))
            .or_else(|| self.running_human_clip(model, &self.gameplay_tick.player_anim_blender))
        else {
            return Ok(false);
        };

        if self.gameplay_tick.saved_player_callback_flags.is_empty() {
            const UNOWNED_ANIM_CALLBACK_FLAGS: u32 = 0x1200 | 0x800;
            for child in model_frames {
                if let Ok(state) = self.arena.state(child) {
                    let bits = state.flags & UNOWNED_ANIM_CALLBACK_FLAGS;
                    if bits != 0 && self.arena.graph.change_flags(child, bits, 0).is_ok() {
                        self.gameplay_tick
                            .saved_player_callback_flags
                            .push((child, bits));
                    }
                }
            }
        }

        let trans_cmd = self
            .gameplay_tick
            .player_anim_blender
            .request_transition(key, set_key, instant);
        if let Some(stop_slot) = trans_cmd.stop_inactive_slot {
            let _ = self.arena.stop_original_model_animation(model, stop_slot);
            let _ = self
                .arena
                .set_model_animation_set_host(model, None, stop_slot, 0.0, 0);
        }
        if let Some((slot, set, weight, op)) = trans_cmd.bind_slot {
            let _ = self
                .arena
                .set_model_animation_set_host(model, Some(set), slot, weight, op);
        }

        let adv_cmd = self.gameplay_tick.player_anim_blender.advance_blend(dt_ms);
        if let Some(stop_slot) = adv_cmd.stop_inactive_slot {
            let _ = self.arena.stop_original_model_animation(model, stop_slot);
            let _ = self
                .arena
                .set_model_animation_set_host(model, None, stop_slot, 0.0, 0);
        }
        for (slot, weight) in adv_cmd.set_blends {
            if self.gameplay_tick.player_anim_blender.slot_sets[slot as usize].is_some() {
                let _ = self
                    .arena
                    .set_original_model_animation_blend(model, slot, weight);
            }
        }

        self.gameplay_tick.active_player_anim_kind = match key.loco {
            HumanLocomotionKind::Walk
            | HumanLocomotionKind::Run
            | HumanLocomotionKind::Back
            | HumanLocomotionKind::StrafeLeft
            | HumanLocomotionKind::StrafeRight => ANIM_KIND_WALK,
            _ => ANIM_KIND_IDLE,
        };

        let scaled_dt = stride_synced_delta_ms(dt_ms, actual_speed_mps, key.loco);
        self.arena
            .tick_blended_model_animation(model, scaled_dt)
            .map_err(|error| format!("player animation tick: {error:?}"))
    }

    fn handle_interact_pressed(
        &mut self,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
        primary_sector: Option<FrameKey>,
    ) -> Result<bool, String> {
        let Some(pframe) = player_frame else {
            return Ok(false);
        };

        // Priority 1a: Exit current car.
        if let Some(car_actor) = self.gameplay_tick.in_car {
            // Exit the car: place Tommy 2.0m to the left of the car at ground height.
            let car_frame = self.resolve_live_actor_frame(car_actor);
            let (car_pos, car_dir) = if let Some(cframe) = car_frame {
                let pos = self
                    .arena
                    .frame_world_position(cframe)
                    .unwrap_or_else(|_| self.game_inline.player_pos());
                let dir = self
                    .arena
                    .frame_world_direction(cframe)
                    .unwrap_or_else(|_| direction_from_yaw(self.gameplay_tick.player_yaw));
                (pos, dir)
            } else {
                (
                    self.game_inline.player_pos(),
                    direction_from_yaw(self.gameplay_tick.player_yaw),
                )
            };

            let horiz_dir = sanitize_direction([car_dir[0], 0.0, car_dir[2]]);
            let left = sanitize_direction([-horiz_dir[2], 0.0, horiz_dir[0]]);
            let exit_x = flush_pc24(car_pos[0] + left[0] * CAR_EXIT_LEFT_OFFSET_M);
            let exit_z = flush_pc24(car_pos[2] + left[2] * CAR_EXIT_LEFT_OFFSET_M);
            let exit_y = self.query_ground_height([exit_x, car_pos[1], exit_z]);
            let exit_pos = [exit_x, exit_y, exit_z];

            let restore_parent = self
                .gameplay_tick
                .player_pre_car_parent
                .take()
                .filter(|&parent| self.arena.frame(parent).is_ok())
                .or(primary_sector);

            self.arena
                .link_frame(pframe, restore_parent, 0)
                .map_err(|error| format!("exit car LinkTo: {error:?}"))?;
            self.arena
                .set_frame_position(pframe, exit_pos)
                .map_err(|error| format!("exit car SetPos: {error:?}"))?;
            self.arena
                .set_frame_direction(pframe, horiz_dir, 0.0)
                .map_err(|error| format!("exit car SetDir: {error:?}"))?;
            self.arena
                .set_frame_on(pframe, 1)
                .map_err(|error| format!("exit car SetOn(1): {error:?}"))?;
            self.arena
                .update_frame(pframe)
                .map_err(|error| format!("exit car Update: {error:?}"))?;

            self.leave_gameplay_seat(player_actor)?;
            if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
                let world = &mut loader.content.actors.world;
                if let Ok(human) = world.human_mut(actor) {
                    human.runtime.pos = exit_pos;
                    human.set_dir(horiz_dir);
                }
                if let Ok(base) = world.state_mut_inner(actor) {
                    base.set_pos(exit_pos);
                    base.set_dir(horiz_dir);
                }
            }

            self.restore_saved_brake_lights();
            self.gameplay_tick.punctured_wheel_spark_positions.clear();
            self.gameplay_tick.in_car = None;
            self.sync_driven_vehicle();
            self.gameplay_tick.player_yaw = yaw_from_direction(horiz_dir);
            self.gameplay_tick.car_speed_mps = 0.0;
            self.gameplay_tick.prev_car_speed_mps = 0.0;
            self.gameplay_tick.car_steer_rad = 0.0;
            self.gameplay_tick.car_gear = 0;
            self.gameplay_tick.car_rpm = 0.0;
            self.gameplay_tick.engine_smoke_alpha = 0.0;
            self.gameplay_tick.vehicle_drive = VehicleDriveState::default();
            self.game_inline.set_player_pos(exit_pos);
            self.game_inline.set_player_speed(0.0);

            let mut settings = GameplayCameraSettings;
            let _ = self
                .camera_runtime
                .set_car(&mut self.arena, None, &mut settings);

            if let Some(indicators) = self.indicators.as_mut() {
                indicators.radar_set_player_car(None);
                indicators.remove_flags(INDF_TACHOMETR);
            }

            let exit_key =
                self.desired_player_anim_key(&GameplayInputState::default(), false, false);
            self.apply_player_blended_animation(pframe, exit_key, 0, 0.0, true)?;

            return Ok(true);
        }

        // Priority 1b: Exit current tram/railway wagon.
        if self.gameplay_tick.in_tram.is_some() {
            return self.exit_tram(player_actor, pframe, primary_sector);
        }

        let player_pos = self
            .arena
            .frame_world_position(pframe)
            .unwrap_or_else(|_| self.game_inline.player_pos());

        // Priority 2: Collect nearest dropped weapon within 2.2m.
        if self.collect_nearest_dropped_weapon(player_pos, DROPPED_WEAPON_USE_DIST_M) {
            return Ok(false);
        }

        if let Some(target) = self.registered_use_target() {
            match target {
                detector::RegisteredUse::Detector(actor, _) => {
                    self.gameplay_tick
                        .mission_scripts
                        .trigger_detector_use(actor);
                }
                detector::RegisteredUse::Entity(actor, _) => self.use_entity_button(actor)?,
                detector::RegisteredUse::Item(player, id) => self.pick_up_world_item(player, id)?,
                detector::RegisteredUse::Body(choice) => self.take_body_weapon(choice)?,
                detector::RegisteredUse::Box(player, id) => self.use_box_action(player, id)?,
            }
            return Ok(false);
        }

        // Priority 3: Toggle nearest usable `C_door` within 2.4m.
        if let Some((door_actor, door_frame)) = self.find_nearest_usable_door(player_pos) {
            if !self.use_initialized_door(door_actor, player_actor)? {
                // Legacy host interaction for scenes without ActorsGameInit.
                self.toggle_door_actor(door_actor, door_frame, player_pos);
            }
            return Ok(false);
        }

        // Priority 4: Board nearest `C_railway` tram/wagon within 4.5m.
        if let Some((tram_actor, tram_frame)) = self.find_nearest_boardable_tram(player_pos) {
            return self.board_tram(player_actor, tram_actor, tram_frame, pframe);
        }

        // Priority 5: Board or lockpick nearest parked/traffic car within 6.0m.
        let Some((car_actor, car_frame)) = self.find_nearest_boardable_car(player_pos) else {
            return Ok(false);
        };

        self.interact_with_car(car_actor, car_frame, player_actor, pframe)
    }

    fn board_car_immediately(
        &mut self,
        car_actor: ActorReferenceId,
        car_frame: FrameKey,
        player_actor: Option<ActorReferenceId>,
        pframe: FrameKey,
    ) -> Result<(), String> {
        self.board_driver_with_fallback(
            car_actor,
            car_frame,
            player_actor,
            pframe,
            self.gameplay_tick.driver_seat(car_actor),
        )
    }

    /// Freeride and interactive entry share the live seat transfer. Only a
    /// legacy host model without a seat table needs a caller-provided offset.
    pub(super) fn board_driver_with_fallback(
        &mut self,
        car_actor: ActorReferenceId,
        car_frame: FrameKey,
        player_actor: Option<ActorReferenceId>,
        pframe: FrameKey,
        fallback_pos: [f32; 3],
    ) -> Result<(), String> {
        if !self.gameplay_tick.race_allows_car(car_actor) {
            return Err("a rival occupies this racer".into());
        }
        if self.board_live_driver(player_actor, car_actor)? {
            return Ok(());
        }
        self.gameplay_tick
            .commandeer_traffic_car(car_actor, car_frame);

        self.gameplay_tick.player_pre_car_parent =
            self.arena.links(pframe).ok().and_then(|links| links.parent);

        self.arena
            .link_frame(pframe, Some(car_frame), 0)
            .map_err(|error| format!("board car LinkTo: {error:?}"))?;
        self.arena
            .set_frame_position(pframe, fallback_pos)
            .map_err(|error| format!("board car SetPos: {error:?}"))?;
        self.arena
            .set_frame_direction(pframe, [0.0, 0.0, 1.0], 0.0)
            .map_err(|error| format!("board car SetDir: {error:?}"))?;
        self.arena
            .set_frame_on(pframe, 1)
            .map_err(|error| format!("board car SetOn(1): {error:?}"))?;
        self.arena
            .update_frame(pframe)
            .map_err(|error| format!("board car Update: {error:?}"))?;
        self.apply_player_blended_animation(
            pframe,
            self.desired_player_anim_key(&GameplayInputState::default(), true, false),
            0,
            0.0,
            true,
        )?;

        if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
            let world = &mut loader.content.actors.world;
            if let Ok(human) = world.human_mut(actor) {
                // Legacy host entry for models without a parsed seat table.
                human.apply_do_aimed(false);
                script_vehicle::rider_collisions(
                    human,
                    &mut self.collision,
                    &mut self.arena,
                    false,
                )?;
                human.apply_intern_use_car(car_actor, 0, 1);
                human
                    .inventory_mut()
                    .system_mut()
                    .set_in_car(true, None, &[]);
                human.runtime.last_car = Some(car_actor);
                human.runtime.pos = fallback_pos;
                human.set_dir([0.0, 0.0, 1.0]);
                if let Ok(base) = world.state_mut_inner(actor) {
                    base.set_pos(fallback_pos);
                    base.set_dir([0.0, 0.0, 1.0]);
                }
                if let Ok(player) = world.player_mut(actor) {
                    player.apply_fade_reset();
                }
                if let Ok(car) = world.car_mut(car_actor) {
                    car.set_dynamic_colls_on(true, car.dynamic_colls_unknown());
                }
            }
        }

        let car_dir = self
            .arena
            .frame_world_direction(car_frame)
            .unwrap_or_else(|_| direction_from_yaw(self.gameplay_tick.player_yaw));
        self.gameplay_tick.in_car = Some(car_actor);
        self.sync_driver_limiter();
        if !self.gameplay_tick.unlocked_cars.contains(&car_actor) {
            self.gameplay_tick.unlocked_cars.push(car_actor);
        }
        self.sync_driven_vehicle();
        self.gameplay_tick.crouching = false;
        self.gameplay_tick.airborne = false;
        self.gameplay_tick.vertical_vel_mps = 0.0;
        self.gameplay_tick.player_yaw = yaw_from_direction(car_dir);
        self.gameplay_tick.car_speed_mps = 0.0;
        self.gameplay_tick.prev_car_speed_mps = 0.0;
        self.gameplay_tick.car_steer_rad = 0.0;
        self.gameplay_tick.car_gear = 1;
        self.gameplay_tick.car_rpm = 0.15;
        self.gameplay_tick.vehicle_drive = VehicleDriveState::default();

        let mut settings = GameplayCameraSettings;
        let _ = self
            .camera_runtime
            .set_car(&mut self.arena, Some(car_frame), &mut settings);

        if let Some(indicators) = self.indicators.as_mut() {
            indicators.radar_set_player_car(Some(car_actor));
            indicators.add_flags(INDF_TACHOMETR);
        }

        Ok(())
    }

    fn find_nearest_usable_door(
        &mut self,
        player_pos: [f32; 3],
    ) -> Option<(ActorReferenceId, FrameKey)> {
        let max_d2 = DOOR_INTERACT_MAX_DIST_M * DOOR_INTERACT_MAX_DIST_M;
        let mut candidates: Vec<(ActorReferenceId, FrameKey)> = Vec::new();
        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            for source in [
                ActorSource::Primary,
                ActorSource::Static,
                ActorSource::Active,
            ] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    if candidates.iter().any(|&(a, _)| a == actor) {
                        continue;
                    }
                    let Ok(st) = world.state(actor) else {
                        continue;
                    };
                    if st.vtable != ActorVtable::Door {
                        continue;
                    }
                    let Ok(door) = world.door(actor) else {
                        continue;
                    };
                    if (door.flags & DOORF_NO_USE) != 0
                        || (door.flags & DOORF_IN_GAMEINIT != 0 && !door.using_listed)
                    {
                        continue;
                    }
                    let Some(frame) = self.resolve_live_actor_frame(actor) else {
                        continue;
                    };
                    candidates.push((actor, frame));
                }
            }
        }
        let mut best: Option<(ActorReferenceId, FrameKey, f32)> = None;
        for (actor, frame) in candidates {
            let Ok(pos) = self.arena.frame_world_position(frame) else {
                continue;
            };
            let dx = pos[0] - player_pos[0];
            let dy = pos[1] - player_pos[1];
            let dz = pos[2] - player_pos[2];
            let d2 = dx * dx + dy * dy + dz * dz;
            if d2 <= max_d2 && best.is_none_or(|(_, _, bd)| d2 < bd) {
                best = Some((actor, frame, d2));
            }
        }
        best.map(|(a, f, _)| (a, f))
    }

    fn door_current_motion(&self, door_actor: ActorReferenceId) -> DoorMotionState {
        if let Some(active) = self
            .gameplay_tick
            .active_doors
            .iter()
            .find(|d| d.actor == door_actor)
        {
            return active.motion;
        }
        if let Some(loader) = self.loader.as_ref() {
            if let Ok(door) = loader.content.actors.world.door(door_actor) {
                if (door.flags & DOORF_IN_GAMEINIT) != 0 {
                    if let Some(m) = door.motion_state() {
                        return m;
                    }
                    if door.open != 0 {
                        return DoorMotionState::Open;
                    }
                }
            }
        }
        DoorMotionState::Closed
    }

    fn apply_door_frame_rotation(
        arena: &mut ModelArena,
        frame: FrameKey,
        base_rot: SQuat,
        reverse: bool,
        angle: f32,
    ) {
        let axis = if reverse {
            [0.0, -1.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let clamped_angle = if angle.is_finite() {
            angle.clamp(-std::f32::consts::PI, std::f32::consts::PI)
        } else {
            0.0
        };
        if let Ok(turn) = SQuat::try_make_axis_angle_reduced(axis, clamped_angle) {
            let _ = arena.graph.assign_rotation(frame, base_rot.compose(turn));
            let _ = arena.update_frame(frame);
        }
    }

    fn toggle_single_door_leaf(
        &mut self,
        door_actor: ActorReferenceId,
        door_frame: FrameKey,
        player_pos: [f32; 3],
        target_motion: DoorMotionState,
    ) {
        let door_meta = self.loader.as_ref().and_then(|l| {
            let d = l.content.actors.world.door(door_actor).ok()?;
            let max_angle = if d.max_angle.is_finite() && d.max_angle.abs() > 0.05 {
                d.max_angle.abs().clamp(0.1, 3.0)
            } else {
                std::f32::consts::FRAC_PI_2
            };
            let open_speed = if d.open_speed.is_finite() && d.open_speed > 1e-5 {
                d.open_speed.clamp(0.0005, 0.05)
            } else {
                0.004
            };
            let close_speed = if d.close_speed.is_finite() && d.close_speed > 1e-5 {
                d.close_speed.clamp(0.0005, 0.05)
            } else {
                0.004
            };
            let init_open = (d.flags & DOORF_IN_GAMEINIT) != 0
                && (d.open != 0
                    || matches!(
                        d.motion_state(),
                        Some(DoorMotionState::Open | DoorMotionState::Opening)
                    ));
            let rot_valid = (d.flags & DOORF_IN_GAMEINIT) != 0
                && d.rot.wxyz.iter().all(|c| c.is_finite())
                && d.rot.wxyz.iter().map(|c| c * c).sum::<f32>() > 0.1;
            Some((
                max_angle,
                open_speed,
                close_speed,
                init_open,
                d.reverse != 0,
                d.open_away != 0 && d.normal_known,
                d.normal,
                rot_valid.then_some(d.rot),
            ))
        });
        let Some((
            max_angle,
            open_speed,
            close_speed,
            init_open,
            default_reverse,
            use_open_away,
            normal,
            door_rot,
        )) = door_meta
        else {
            return;
        };

        let mut chosen_reverse = default_reverse;
        if target_motion == DoorMotionState::Opening && use_open_away {
            if let Ok(door_pos) = self.arena.frame_world_position(door_frame) {
                let away = [
                    door_pos[0] - player_pos[0],
                    door_pos[1] - player_pos[1],
                    door_pos[2] - player_pos[2],
                ];
                let dot = normal[0] * away[0] + normal[1] * away[1] + normal[2] * away[2];
                if dot.is_finite() {
                    chosen_reverse = dot < 0.0;
                }
            }
        }

        if let Some(existing) = self
            .gameplay_tick
            .active_doors
            .iter_mut()
            .find(|d| d.actor == door_actor)
        {
            if target_motion == DoorMotionState::Opening
                && existing.motion == DoorMotionState::Closed
            {
                existing.reverse = chosen_reverse;
            }
            existing.motion = target_motion;
            return;
        }

        let orig_rot = self
            .arena
            .graph
            .frame_rotation(door_frame)
            .unwrap_or(SQuat {
                wxyz: [1.0, 0.0, 0.0, 0.0],
            });
        let base_rot = door_rot.unwrap_or(orig_rot);
        let init_angle = if init_open { max_angle } else { 0.0 };
        self.gameplay_tick.active_doors.push(ActiveDoorState {
            actor: door_actor,
            frame: door_frame,
            orig_rot,
            base_rot,
            angle: init_angle,
            max_angle,
            open_speed,
            close_speed,
            reverse: chosen_reverse,
            motion: target_motion,
        });
    }

    fn toggle_door_actor(
        &mut self,
        door_actor: ActorReferenceId,
        door_frame: FrameKey,
        player_pos: [f32; 3],
    ) {
        let (is_locked, linked_actor) = match self
            .loader
            .as_ref()
            .and_then(|l| l.content.actors.world.door(door_actor).ok())
        {
            Some(door) => (
                door.locked != 0 || (door.flags & DOORF_LOCKED) != 0,
                door.linked.door().ok().flatten(),
            ),
            None => return,
        };
        if is_locked {
            self.gameplay_tick
                .combat
                .set_toast("Dveře jsou zamčené", 2000);
            return;
        }
        let target_motion = match self.door_current_motion(door_actor) {
            DoorMotionState::Open | DoorMotionState::Opening => DoorMotionState::Closing,
            DoorMotionState::Closed | DoorMotionState::Closing => DoorMotionState::Opening,
        };
        self.toggle_single_door_leaf(door_actor, door_frame, player_pos, target_motion);
        if let Some(linked) = linked_actor {
            if let Some(linked_frame) = self.resolve_live_actor_frame(linked) {
                self.toggle_single_door_leaf(linked, linked_frame, player_pos, target_motion);
            }
        }
    }

    fn tick_interactive_doors(&mut self, dt_ms: u32) {
        self.gameplay_tick
            .active_doors
            .retain(|d| self.arena.frame(d.frame).is_ok());
        for door in &mut self.gameplay_tick.active_doors {
            match door.motion {
                DoorMotionState::Opening => {
                    door.angle = flush_pc24(
                        (door.angle + door.open_speed * dt_ms as f32).min(door.max_angle),
                    );
                    if door.angle >= door.max_angle - 1e-4 {
                        door.angle = door.max_angle;
                        door.motion = DoorMotionState::Open;
                    }
                    Self::apply_door_frame_rotation(
                        &mut self.arena,
                        door.frame,
                        door.base_rot,
                        door.reverse,
                        door.angle,
                    );
                }
                DoorMotionState::Closing => {
                    door.angle =
                        flush_pc24((door.angle - door.close_speed * dt_ms as f32).max(0.0));
                    if door.angle <= 1e-4 {
                        door.angle = 0.0;
                        door.motion = DoorMotionState::Closed;
                    }
                    Self::apply_door_frame_rotation(
                        &mut self.arena,
                        door.frame,
                        door.base_rot,
                        door.reverse,
                        door.angle,
                    );
                }
                DoorMotionState::Open | DoorMotionState::Closed => {}
            }
        }
    }

    fn restore_active_doors(&mut self) {
        for door in self.gameplay_tick.active_doors.drain(..) {
            if self.arena.frame(door.frame).is_ok() {
                let _ = self.arena.graph.assign_rotation(door.frame, door.orig_rot);
                let _ = self.arena.update_frame(door.frame);
            }
        }
    }

    fn find_nearest_boardable_tram(
        &mut self,
        player_pos: [f32; 3],
    ) -> Option<(ActorReferenceId, FrameKey)> {
        // The prompt and E must observe the same BoardTrain restriction.
        // mafia-re 2a0d9f5 game/actors/C_human.cpp:8628-8638.
        if self
            .using_object
            .invalid_items()
            .contains(&crate::human_actor::USING_ACTION_BOARD_TRAIN)
            || self.player_carry_action().is_some()
        {
            return None;
        }
        let max_d2 = TRAM_BOARD_MAX_DIST_M * TRAM_BOARD_MAX_DIST_M;
        let mut candidates: Vec<(ActorReferenceId, FrameKey)> = Vec::new();
        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            for source in [
                ActorSource::Primary,
                ActorSource::Static,
                ActorSource::Active,
            ] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    let Ok(st) = world.state(actor) else {
                        continue;
                    };
                    if st.vtable != ActorVtable::Railway {
                        continue;
                    }
                    if let Some(main_frame) = self.resolve_live_actor_frame(actor) {
                        if self.arena.graph.frame_is_on(main_frame).unwrap_or(true)
                            && !candidates.iter().any(|&(_, f)| f == main_frame)
                        {
                            candidates.push((actor, main_frame));
                        }
                    }
                    if let Some(rt) = world.railway(actor).ok().and_then(|r| r.runtime()) {
                        for wf in rt.wagon_frames.iter().flatten() {
                            if self.arena.frame(*wf).is_ok()
                                && self.arena.graph.frame_is_on(*wf).unwrap_or(true)
                                && !candidates.iter().any(|&(_, f)| f == *wf)
                            {
                                candidates.push((actor, *wf));
                            }
                        }
                    }
                }
            }
        }
        let mut best: Option<(ActorReferenceId, FrameKey, f32)> = None;
        for (actor, frame) in candidates {
            let Ok(pos) = self.arena.frame_world_position(frame) else {
                continue;
            };
            let dx = pos[0] - player_pos[0];
            let dy = pos[1] - player_pos[1];
            let dz = pos[2] - player_pos[2];
            let d2 = dx * dx + dy * dy + dz * dz;
            if d2 <= max_d2 && best.is_none_or(|(_, _, bd)| d2 < bd) {
                best = Some((actor, frame, d2));
            }
        }
        best.map(|(a, f, _)| (a, f))
    }

    fn board_tram(
        &mut self,
        player_actor: Option<ActorReferenceId>,
        tram_actor: ActorReferenceId,
        tram_frame: FrameKey,
        pframe: FrameKey,
    ) -> Result<bool, String> {
        self.cancel_lockpick();
        self.gameplay_tick.player_pre_tram_parent =
            self.arena.links(pframe).ok().and_then(|l| l.parent);
        self.arena
            .link_frame(pframe, Some(tram_frame), 0)
            .map_err(|error| format!("board tram LinkTo: {error:?}"))?;
        self.arena
            .set_frame_position(pframe, [0.0, 0.35, 0.0])
            .map_err(|error| format!("board tram SetPos: {error:?}"))?;
        self.arena
            .set_frame_direction(pframe, [0.0, 0.0, 1.0], 0.0)
            .map_err(|error| format!("board tram SetDir: {error:?}"))?;
        self.arena
            .set_frame_on(pframe, 1)
            .map_err(|error| format!("board tram SetOn: {error:?}"))?;
        self.arena
            .update_frame(pframe)
            .map_err(|error| format!("board tram Update: {error:?}"))?;
        self.board_tram_collisions(player_actor, tram_actor, tram_frame)?;

        let tram_dir = self
            .arena
            .frame_world_direction(tram_frame)
            .unwrap_or_else(|_| direction_from_yaw(self.gameplay_tick.player_yaw));
        self.gameplay_tick.in_tram = Some(tram_actor);
        self.gameplay_tick.in_tram_frame = Some(tram_frame);
        self.gameplay_tick.crouching = false;
        self.gameplay_tick.airborne = false;
        self.gameplay_tick.vertical_vel_mps = 0.0;
        self.gameplay_tick.player_yaw = yaw_from_direction(tram_dir);
        Ok(true)
    }

    fn exit_tram(
        &mut self,
        player_actor: Option<ActorReferenceId>,
        pframe: FrameKey,
        primary_sector: Option<FrameKey>,
    ) -> Result<bool, String> {
        let tram_frame = self.gameplay_tick.in_tram_frame;
        let (tram_pos, tram_dir) = if let Some(tf) = tram_frame {
            let pos = self
                .arena
                .frame_world_position(tf)
                .unwrap_or_else(|_| self.game_inline.player_pos());
            let dir = self
                .arena
                .frame_world_direction(tf)
                .unwrap_or_else(|_| direction_from_yaw(self.gameplay_tick.player_yaw));
            (pos, dir)
        } else {
            (
                self.game_inline.player_pos(),
                direction_from_yaw(self.gameplay_tick.player_yaw),
            )
        };

        // Exit onto the right sidewalk (`+2.2m` right of tram heading).
        let horiz_dir = sanitize_direction([tram_dir[0], 0.0, tram_dir[2]]);
        let right = sanitize_direction([horiz_dir[2], 0.0, -horiz_dir[0]]);
        let exit_x = flush_pc24(tram_pos[0] + right[0] * TRAM_EXIT_RIGHT_OFFSET_M);
        let exit_z = flush_pc24(tram_pos[2] + right[2] * TRAM_EXIT_RIGHT_OFFSET_M);
        let exit_y = self.query_ground_height([exit_x, tram_pos[1], exit_z]);
        let exit_pos = [exit_x, exit_y, exit_z];

        let restore_parent = self
            .gameplay_tick
            .player_pre_tram_parent
            .take()
            .filter(|&p| self.arena.frame(p).is_ok())
            .or(primary_sector);

        self.arena
            .link_frame(pframe, restore_parent, 0)
            .map_err(|error| format!("exit tram LinkTo: {error:?}"))?;
        let local = self.world_pos_to_frame_local(pframe, exit_pos);
        self.arena
            .set_frame_position(pframe, local)
            .map_err(|error| format!("exit tram SetPos: {error:?}"))?;
        self.arena
            .set_frame_direction(pframe, horiz_dir, 0.0)
            .map_err(|error| format!("exit tram SetDir: {error:?}"))?;
        self.arena
            .set_frame_on(pframe, 1)
            .map_err(|error| format!("exit tram SetOn: {error:?}"))?;
        self.arena
            .update_frame(pframe)
            .map_err(|error| format!("exit tram Update: {error:?}"))?;

        if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
            if let Ok(base) = loader.content.actors.world.state_mut_inner(actor) {
                base.set_pos(exit_pos);
                base.set_dir(horiz_dir);
            }
        }

        self.gameplay_tick.player_yaw = yaw_from_direction(horiz_dir);
        self.game_inline.set_player_pos(exit_pos);
        self.game_inline.set_player_speed(0.0);
        let exit_key = self.desired_player_anim_key(&GameplayInputState::default(), false, false);
        self.apply_player_blended_animation(pframe, exit_key, 0, 0.0, true)?;
        self.restore_tram_collisions()?;
        self.gameplay_tick.in_tram = None;
        self.gameplay_tick.in_tram_frame = None;
        Ok(true)
    }

    fn tick_riding_in_tram(
        &mut self,
        tram_frame: FrameKey,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
        dt_ms: u32,
        player_anim_ticked: &mut bool,
    ) -> Result<[f32; 3], String> {
        self.gameplay_tick.player_moving = false;
        let tram_dir = self
            .arena
            .frame_world_direction(tram_frame)
            .map(sanitize_direction)
            .unwrap_or_else(|_| direction_from_yaw(self.gameplay_tick.player_yaw));
        self.gameplay_tick.player_yaw = yaw_from_direction(tram_dir);

        let pos = if let Some(pframe) = player_frame {
            let _ = self.arena.update_frame(pframe);
            let idle_key = HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Idle);
            *player_anim_ticked =
                self.apply_player_blended_animation(pframe, idle_key, dt_ms, 0.0, false)?;
            self.arena
                .frame_world_position(pframe)
                .or_else(|_| self.arena.frame_world_position(tram_frame))
                .unwrap_or_else(|_| self.game_inline.player_pos())
        } else {
            self.arena
                .frame_world_position(tram_frame)
                .unwrap_or_else(|_| self.game_inline.player_pos())
        };
        let clean_pos = flush_vec3(pos);
        if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
            if let Ok(base) = loader.content.actors.world.state_mut_inner(actor) {
                base.set_pos(clean_pos);
                base.set_dir(tram_dir);
            }
        }
        self.update_tram_collisions(tram_frame)?;
        self.game_inline.set_player_pos(clean_pos);
        self.game_inline.set_player_speed(0.0);
        Ok(clean_pos)
    }

    fn spawn_dropped_weapon(
        &mut self,
        primary_sector: Option<FrameKey>,
        pos: [f32; 3],
        weapon_slot: usize,
        ammo: u16,
    ) {
        // Enforce fixed cap (16) by cleanly releasing the oldest pickup first.
        while self.gameplay_tick.dropped_weapons.len() >= MAX_DROPPED_WEAPONS {
            let oldest = self.gameplay_tick.dropped_weapons.remove(0);
            if let Some(wf) = oldest.model_frame {
                if self.arena.frame(wf).is_ok() {
                    let _ = self.arena.link_frame(wf, None, 0);
                    if self
                        .arena
                        .state(wf)
                        .is_ok_and(|st| st.kind == FrameKind::Model)
                    {
                        let _ = self.arena.close(ModelKey(wf));
                    }
                    let _ = self.arena.release(wf);
                }
            }
        }

        if !self.gameplay_tick.weapon_visual.items_loaded {
            self.gameplay_tick.weapon_visual.items_loaded = true;
            if let Ok(Some(bytes)) = self.installation.read_optional("tables/predmety.def") {
                self.gameplay_tick.weapon_visual.items = weapon_models::parse_predmety_def(&bytes);
            }
        }

        let ground_y = self.query_ground_height(pos);
        let drop_pos = [flush_pc24(pos[0]), ground_y, flush_pc24(pos[2])];

        let candidates = weapon_models::resolve_weapon_model_candidates(
            &self.gameplay_tick.weapon_visual.items,
            weapon_slot,
        );
        let mut model_frame: Option<FrameKey> = None;
        for candidate in &candidates {
            if self
                .installation
                .read_optional(candidate)
                .ok()
                .flatten()
                .is_none()
            {
                continue;
            }
            let Ok(model) = self.arena.create_model() else {
                break;
            };
            let input_name = weapon_open_input_name(candidate);
            match self
                .arena
                .open_original_static_model(model, &self.installation, &input_name)
            {
                Ok(_content) => {
                    let root = model.root();
                    // NEVER call `scene_add_frame` — linking to `primary_sector` keeps refcount = 1.
                    let _ = self.arena.link_frame(root, primary_sector, 0);
                    let _ = self.arena.set_frame_position(
                        root,
                        [drop_pos[0], flush_pc24(drop_pos[1] + 0.18), drop_pos[2]],
                    );
                    let _ = self.arena.set_frame_direction(root, [0.0, 0.0, 1.0], 0.0);
                    let _ = self.arena.set_frame_on(root, 1);
                    let _ = self.arena.update_frame(root);
                    model_frame = Some(root);
                    break;
                }
                Err(mut failure) => {
                    let _ = self
                        .arena
                        .transfer_shared_model_content(&mut failure.partial);
                    let _ = self.arena.close(model);
                    let _ = self.arena.release(model.root());
                }
            }
        }

        self.gameplay_tick
            .dropped_weapons
            .push(DroppedWeaponPickup {
                pos: drop_pos,
                weapon_slot,
                ammo,
                model_frame,
                phase: 0.0,
            });
    }

    fn collect_dropped_weapon_at_index(&mut self, idx: usize) {
        if idx >= self.gameplay_tick.dropped_weapons.len() {
            return;
        }
        let pickup = self.gameplay_tick.dropped_weapons.remove(idx);
        if let Some(wf) = pickup.model_frame {
            if self.arena.frame(wf).is_ok() {
                let _ = self.arena.link_frame(wf, None, 0);
                if self
                    .arena
                    .state(wf)
                    .is_ok_and(|st| st.kind == FrameKind::Model)
                {
                    let _ = self.arena.close(ModelKey(wf));
                }
                let _ = self.arena.release(wf);
            }
        }
        let slot_idx = pickup
            .weapon_slot
            .min(self.gameplay_tick.weapons.slots.len() - 1);
        let slot = &mut self.gameplay_tick.weapons.slots[slot_idx];
        let label = slot.label;
        if slot.is_throwable {
            slot.loaded = slot.loaded.saturating_add(pickup.ammo);
        } else if !crate::combat_gameplay::is_melee_slot(slot_idx) {
            slot.reserve = slot.reserve.saturating_add(pickup.ammo);
        }
        self.gameplay_tick
            .combat
            .set_toast(format!("SEBRÁNA ZBRAŇ: {label} (+{})", pickup.ammo), 2000);
    }

    fn find_nearest_dropped_weapon(&self, player_pos: [f32; 3], max_dist_m: f32) -> Option<usize> {
        // Host drops carry a shortcut and an amount, not an inventory item.
        // Keep them in the world when only real player items can be collected.
        if !self.uses_host_weapons() {
            return None;
        }
        let mut best: Option<(usize, f32)> = None;
        for (idx, pickup) in self.gameplay_tick.dropped_weapons.iter().enumerate() {
            if let Some(d) = dist_xz_finite(
                [player_pos[0], player_pos[2]],
                [pickup.pos[0], pickup.pos[2]],
            ) {
                if d <= max_dist_m && best.is_none_or(|(_, bd)| d < bd) {
                    best = Some((idx, d));
                }
            }
        }
        best.map(|(idx, _)| idx)
    }

    fn collect_nearest_dropped_weapon(&mut self, player_pos: [f32; 3], max_dist_m: f32) -> bool {
        if let Some(idx) = self.find_nearest_dropped_weapon(player_pos, max_dist_m) {
            self.collect_dropped_weapon_at_index(idx);
            true
        } else {
            false
        }
    }

    fn tick_dropped_weapons(&mut self, player_pos: [f32; 3], dt_sec: f32) {
        let on_foot = self.gameplay_tick.in_car.is_none()
            && self.gameplay_tick.in_tram.is_none()
            && self.uses_host_weapons();
        let mut auto_collect_idx: Option<usize> = None;

        for (idx, pickup) in self.gameplay_tick.dropped_weapons.iter_mut().enumerate() {
            pickup.phase = wrap_angle(pickup.phase + dt_sec * 1.8);
            if let Some(wf) = pickup.model_frame {
                if self.arena.frame(wf).is_ok() {
                    let bob_y = flush_pc24(pickup.pos[1] + 0.18 + 0.05 * pickup.phase.sin());
                    let _ = self
                        .arena
                        .set_frame_position(wf, [pickup.pos[0], bob_y, pickup.pos[2]]);
                    let _ =
                        self.arena
                            .set_frame_direction(wf, direction_from_yaw(pickup.phase), 0.0);
                    let _ = self.arena.update_frame(wf);
                }
            }
            if on_foot && auto_collect_idx.is_none() {
                if let Some(d) = dist_xz_finite(
                    [player_pos[0], player_pos[2]],
                    [pickup.pos[0], pickup.pos[2]],
                ) {
                    if d <= DROPPED_WEAPON_AUTO_PICKUP_DIST_M {
                        auto_collect_idx = Some(idx);
                    }
                }
            }
        }

        if let Some(idx) = auto_collect_idx {
            self.collect_dropped_weapon_at_index(idx);
        }
    }

    fn release_dropped_weapons(&mut self) {
        for pickup in self.gameplay_tick.dropped_weapons.drain(..) {
            if let Some(wf) = pickup.model_frame {
                if self.arena.frame(wf).is_ok() {
                    let _ = self.arena.link_frame(wf, None, 0);
                    if self
                        .arena
                        .state(wf)
                        .is_ok_and(|st| st.kind == FrameKind::Model)
                    {
                        let _ = self.arena.close(ModelKey(wf));
                    }
                    let _ = self.arena.release(wf);
                }
            }
        }
    }

    #[allow(clippy::type_complexity)]
    fn claim_scene_hostile_actor(
        &mut self,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
        primary_sector: Option<FrameKey>,
    ) -> Option<(ActorReferenceId, SavedFrameState, ([f32; 3], [f32; 3]))> {
        let mut best: Option<(u8, ActorReferenceId, FrameKey)> = None;

        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            for source in [
                ActorSource::Primary,
                ActorSource::Static,
                ActorSource::Active,
            ] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    if player_actor == Some(actor) {
                        continue;
                    }
                    let Ok(st) = world.state(actor) else {
                        continue;
                    };
                    if !matches!(st.vtable, ActorVtable::Human | ActorVtable::Entity)
                        || st.actor_type() == ACTOR_PLAYER
                        || st.get_dead()
                        || self.reserved_for_mission_actor(actor)
                    {
                        continue;
                    }
                    let Some(frame) = self.resolve_live_actor_frame(actor) else {
                        continue;
                    };
                    if player_frame == Some(frame)
                        || self
                            .gameplay_tick
                            .city_tick
                            .pedestrians
                            .iter()
                            .any(|p| p.frame == frame)
                        || self
                            .gameplay_tick
                            .city_tick
                            .mission_humans
                            .iter()
                            .any(|h| h.frame == frame && h.is_player)
                        || self
                            .gameplay_tick
                            .hostile_visuals
                            .iter()
                            .any(|h| h.frame == frame)
                    {
                        continue;
                    }
                    let is_model = self
                        .arena
                        .state(frame)
                        .is_ok_and(|s| s.kind == FrameKind::Model)
                        && self.arena.model(ModelKey(frame)).is_ok();
                    let name = actor_frame_name(&self.arena, frame);
                    let keyword_match = HOSTILE_ACTOR_NAME_KEYWORDS
                        .iter()
                        .any(|kw| bytes_contain_ascii_ci(name, kw));
                    let prio: u8 = match (keyword_match, is_model) {
                        (true, true) => 0,
                        (false, true) => 1,
                        (true, false) => 2,
                        (false, false) => 3,
                    };
                    if best.is_none_or(|(bp, ..)| prio < bp) {
                        best = Some((prio, actor, frame));
                        if prio == 0 {
                            break;
                        }
                    }
                }
            }
        }

        let (_, actor, frame) = best?;
        let orig_on = u32::from(self.arena.graph.frame_is_on(frame).unwrap_or(false));
        let orig_parent = self.arena.links(frame).ok().and_then(|l| l.parent);
        let orig_pos = self
            .arena
            .graph
            .frame_local_position(frame)
            .ok()
            .filter(|p| p.iter().all(|v| v.is_finite()))
            .map(flush_vec3)
            .unwrap_or([0.0, 0.0, 0.0]);
        let orig_dir = self
            .arena
            .frame_world_direction(frame)
            .map(sanitize_direction)
            .unwrap_or([0.0, 0.0, 1.0]);

        if orig_parent.is_none() {
            if let Some(primary) = primary_sector {
                let _ = self.arena.link_frame(frame, Some(primary), 0);
            }
        }
        let _ = self.arena.set_frame_on(frame, 1);

        Some((
            actor,
            SavedFrameState {
                frame,
                orig_on,
                orig_parent,
            },
            (orig_pos, orig_dir),
        ))
    }

    fn spawn_owned_hostile_model(
        &mut self,
        hostile_id: u32,
        primary_sector: Option<FrameKey>,
        pos: [f32; 3],
    ) -> Option<ModelKey> {
        let candidates = if pursuit::is_police_officer(hostile_id) {
            POLICE_HOSTILE_MODEL_CANDIDATES
        } else {
            HOSTILE_MODEL_CANDIDATES
        };
        for &candidate in candidates {
            if self
                .installation
                .read_optional(candidate)
                .ok()
                .flatten()
                .is_none()
            {
                continue;
            }
            let Ok(model) = self.arena.create_model() else {
                break;
            };
            let input_name = weapon_open_input_name(candidate);
            match self
                .arena
                .open_original_static_model(model, &self.installation, &input_name)
            {
                Ok(_content) => {
                    let root = model.root();
                    // NEVER call `scene_add_frame` — linking to `primary_sector` keeps refcount = 1.
                    let _ = self.arena.link_frame(root, primary_sector, 0);
                    let _ = self.arena.set_frame_position(root, pos);
                    let _ = self.arena.set_frame_direction(root, [0.0, 0.0, 1.0], 0.0);
                    let _ = self.arena.set_frame_on(root, 1);
                    let _ = self.arena.update_frame(root);
                    return Some(model);
                }
                Err(mut failure) => {
                    let _ = self
                        .arena
                        .transfer_shared_model_content(&mut failure.partial);
                    let _ = self.arena.close(model);
                    let _ = self.arena.release(model.root());
                }
            }
        }
        None
    }

    fn apply_hostile_blended_animation(
        &mut self,
        binding_idx: usize,
        key: HumanAnimKey,
        dt_ms: u32,
        instant: bool,
    ) -> Result<(), String> {
        let Some((actor, frame)) = self
            .gameplay_tick
            .hostile_visuals
            .get(binding_idx)
            .map(|b| (b.actor, b.frame))
        else {
            return Ok(());
        };
        if self.script_controls_animation(frame)
            || self
                .gameplay_tick
                .cutscene_host
                .advances_model_clock(&self.arena, frame)
        {
            self.gameplay_tick.hostile_visuals[binding_idx].blender = HumanAnimBlender::new();
            return Ok(());
        }
        if !self
            .arena
            .state(frame)
            .is_ok_and(|st| st.kind == FrameKind::Model)
        {
            return Ok(());
        }
        let model = ModelKey(frame);
        let Ok(model_frames) = self.arena.model(model).map(|m| m.frames.clone()) else {
            return Ok(());
        };
        let Some((key, set_key)) = self
            .gameplay_human_clip(actor, frame, key)?
            .map(|set| (key, set))
            .or_else(|| {
                self.running_human_clip(
                    model,
                    &self.gameplay_tick.hostile_visuals[binding_idx].blender,
                )
            })
        else {
            return Ok(());
        };

        for child in model_frames {
            if let Ok(state) = self.arena.state(child) {
                let bits = state.flags & UNOWNED_ANIM_CALLBACK_FLAGS;
                if bits != 0
                    && !self
                        .gameplay_tick
                        .saved_hostile_callback_flags
                        .iter()
                        .any(|&(f, _)| f == child)
                    && self.arena.graph.change_flags(child, bits, 0).is_ok()
                {
                    self.gameplay_tick
                        .saved_hostile_callback_flags
                        .push((child, bits));
                }
            }
        }

        let Some(binding) = self.gameplay_tick.hostile_visuals.get_mut(binding_idx) else {
            return Ok(());
        };
        let trans_cmd = binding.blender.request_transition(key, set_key, instant);
        if let Some(stop_slot) = trans_cmd.stop_inactive_slot {
            let _ = self.arena.stop_original_model_animation(model, stop_slot);
            let _ = self
                .arena
                .set_model_animation_set_host(model, None, stop_slot, 0.0, 0);
        }
        if let Some((slot, set, weight, op)) = trans_cmd.bind_slot {
            let _ = self
                .arena
                .set_model_animation_set_host(model, Some(set), slot, weight, op);
        }

        let adv_cmd = binding.blender.advance_blend(dt_ms);
        if let Some(stop_slot) = adv_cmd.stop_inactive_slot {
            let _ = self.arena.stop_original_model_animation(model, stop_slot);
            let _ = self
                .arena
                .set_model_animation_set_host(model, None, stop_slot, 0.0, 0);
        }
        for (slot, weight) in adv_cmd.set_blends {
            if binding.blender.slot_sets[slot as usize].is_some() {
                let _ = self
                    .arena
                    .set_original_model_animation_blend(model, slot, weight);
            }
        }

        let _ = self
            .arena
            .tick_blended_model_animation(model, dt_ms.max(1) as i32);
        Ok(())
    }

    fn sync_and_tick_hostile_visuals(
        &mut self,
        primary_sector: Option<FrameKey>,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
        player_pos: [f32; 3],
        dt_ms: u32,
    ) -> Result<(), String> {
        // Snapshot current hostile combatants so we can bind/update without borrow conflicts.
        let shooters: Vec<(u32, [f32; 3], i32, bool, u32)> = self
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .filter(|c| c.health > 0)
            .map(|c| (c.id, c.pos, c.health, c.alerted, c.shots_fired))
            .collect();

        // Lazily bind any newly registered hostile combatant (capped at MAX_HOSTILE_SHOOTERS = 16).
        for &(id, pos, health, _, shots_fired) in &shooters {
            if self
                .gameplay_tick
                .hostile_visuals
                .iter()
                .any(|b| b.hostile_id == id)
            {
                continue;
            }
            if self.gameplay_tick.hostile_visuals.len() >= MAX_HOSTILE_SHOOTERS {
                break;
            }
            let ground_y = self.query_ground_height(pos);
            let world_pos = [flush_pc24(pos[0]), ground_y, flush_pc24(pos[2])];

            let is_police_officer = pursuit::is_police_officer(id);
            if let Some((actor, saved_frame, saved_orig_pos_dir)) = (!is_police_officer)
                .then(|| self.claim_scene_hostile_actor(player_actor, player_frame, primary_sector))
                .flatten()
            {
                let frame = saved_frame.frame;
                let local_pos = self.world_pos_to_frame_local(frame, world_pos);
                let _ = self.arena.set_frame_position(frame, local_pos);
                let _ = self.arena.update_frame(frame);
                self.gameplay_tick
                    .hostile_visuals
                    .push(HostileVisualBinding {
                        hostile_id: id,
                        actor: Some(actor),
                        frame,
                        owned_model: None,
                        blender: HumanAnimBlender::new(),
                        saved_frame: Some(saved_frame),
                        saved_orig_pos_dir: Some(saved_orig_pos_dir),
                        hit_anim_ms: 0,
                        fire_anim_ms: 0,
                        defeated: false,
                        last_health: health,
                        last_shots_fired: shots_fired,
                        last_pos: world_pos,
                        weapon_drop_spawned: false,
                    });
            } else if let Some(model) =
                self.spawn_owned_hostile_model(id, primary_sector, world_pos)
            {
                self.gameplay_tick
                    .hostile_visuals
                    .push(HostileVisualBinding {
                        hostile_id: id,
                        actor: None,
                        frame: model.root(),
                        owned_model: Some(model),
                        blender: HumanAnimBlender::new(),
                        saved_frame: None,
                        saved_orig_pos_dir: None,
                        hit_anim_ms: 0,
                        fire_anim_ms: 0,
                        defeated: false,
                        last_health: health,
                        last_shots_fired: shots_fired,
                        last_pos: world_pos,
                        weapon_drop_spawned: false,
                    });
            }
        }

        // Sync transforms, combat reaction timers, dropped weapon spawns, and 2-channel animations.
        let mut drops_to_spawn: Vec<([f32; 3], usize, u16)> = Vec::new();
        let binding_len = self.gameplay_tick.hostile_visuals.len();
        for idx in 0..binding_len {
            let (hostile_id, frame, was_defeated) = {
                let b = &self.gameplay_tick.hostile_visuals[idx];
                (b.hostile_id, b.frame, b.defeated)
            };
            if self.arena.frame(frame).is_err() {
                continue;
            }

            if let Some(&(_, pos, health, alerted, shots_fired)) =
                shooters.iter().find(|&&(id, _, _, _, _)| id == hostile_id)
            {
                let ground_y = self.query_ground_height(pos);
                let world_pos = [flush_pc24(pos[0]), ground_y, flush_pc24(pos[2])];
                let (anim_key, instant, run_direction) = {
                    let b = &mut self.gameplay_tick.hostile_visuals[idx];
                    if was_defeated {
                        b.weapon_drop_spawned = false;
                        b.last_shots_fired = shots_fired;
                        b.last_health = health;
                        b.hit_anim_ms = 0;
                        b.fire_anim_ms = 0;
                    }
                    b.defeated = false;
                    b.hit_anim_ms = b.hit_anim_ms.saturating_sub(dt_ms);
                    b.fire_anim_ms = b.fire_anim_ms.saturating_sub(dt_ms);
                    if shots_fired > b.last_shots_fired {
                        b.fire_anim_ms = HOSTILE_FIRE_ANIM_DURATION_MS;
                        b.last_shots_fired = shots_fired;
                    } else if shots_fired < b.last_shots_fired {
                        b.last_shots_fired = shots_fired;
                    }
                    if health < b.last_health {
                        b.hit_anim_ms = HOSTILE_HIT_ANIM_DURATION_MS;
                    }
                    b.last_health = health;
                    let motion = [
                        world_pos[0] - b.last_pos[0],
                        0.0,
                        world_pos[2] - b.last_pos[2],
                    ];
                    let run_direction = (pursuit::is_patrol_officer(hostile_id)
                        && motion[0].hypot(motion[2]) > 0.001
                        && b.fire_anim_ms == 0)
                        .then_some(motion);
                    b.last_pos = world_pos;

                    let key = if b.hit_anim_ms > 0 {
                        HumanAnimKey::new(
                            HumanWeaponStance::Pistol,
                            HumanLocomotionKind::HitReaction,
                        )
                    } else if b.fire_anim_ms > 0 {
                        HumanAnimKey::new(HumanWeaponStance::Pistol, HumanLocomotionKind::Firing)
                    } else if run_direction.is_some() {
                        HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Run)
                    } else if pursuit::is_patrol_officer(hostile_id) && !alerted {
                        HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Idle)
                    } else if alerted {
                        HumanAnimKey::new(HumanWeaponStance::Pistol, HumanLocomotionKind::AlertAim)
                    } else {
                        HumanAnimKey::new(HumanWeaponStance::Pistol, HumanLocomotionKind::Idle)
                    };
                    (key, was_defeated, run_direction)
                };

                if was_defeated {
                    let _ = self.arena.set_frame_on(frame, 1);
                }
                let local_pos = self.world_pos_to_frame_local(frame, world_pos);
                let _ = self.arena.set_frame_position(frame, local_pos);
                if alerted || pursuit::is_patrol_officer(hostile_id) {
                    let dir = sanitize_direction(run_direction.unwrap_or([
                        player_pos[0] - world_pos[0],
                        0.0,
                        player_pos[2] - world_pos[2],
                    ]));
                    let _ = self.arena.set_frame_direction(frame, dir, 0.0);
                }
                let _ = self.arena.update_frame(frame);
                self.apply_hostile_blended_animation(idx, anim_key, dt_ms, instant)?;
            } else {
                // Hostile has been defeated: play one-shot Death collapse and spawn dropped weapon once.
                let just_defeated = {
                    let b = &mut self.gameplay_tick.hostile_visuals[idx];
                    b.defeated = true;
                    b.fire_anim_ms = 0;
                    b.hit_anim_ms = 0;
                    if !b.weapon_drop_spawned {
                        b.weapon_drop_spawned = true;
                        let drop_slot = (hostile_id as usize) % 3;
                        let drop_ammo: u16 = match drop_slot {
                            0 => 14, // Colt 1911
                            1 => 30, // Thompson 1928
                            _ => 8,  // Pump Shotgun
                        };
                        drops_to_spawn.push((b.last_pos, drop_slot, drop_ammo));
                    }
                    !was_defeated
                };
                let death_key =
                    HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Death);
                self.apply_hostile_blended_animation(idx, death_key, dt_ms, just_defeated)?;
            }
        }

        for (drop_pos, slot, ammo) in drops_to_spawn {
            self.spawn_dropped_weapon(primary_sector, drop_pos, slot, ammo);
        }
        Ok(())
    }

    fn release_hostile_visuals(&mut self) {
        let bindings = std::mem::take(&mut self.gameplay_tick.hostile_visuals);

        // 1. Stop & unbind BOTH animation slots (0 and 1) on every hostile model FIRST.
        for binding in &bindings {
            if self
                .arena
                .state(binding.frame)
                .is_ok_and(|st| st.kind == FrameKind::Model)
                && self.arena.model(ModelKey(binding.frame)).is_ok()
            {
                let model = ModelKey(binding.frame);
                for slot in [0u32, 1u32] {
                    let _ = self.arena.stop_original_model_animation(model, slot);
                    let _ = self
                        .arena
                        .set_model_animation_set_host(model, None, slot, 0.0, 0);
                }
            }
        }

        // 2. Restore masked `0x1200 | 0x800` callback bits BEFORE closing/releasing models.
        for (child, bits) in self.gameplay_tick.saved_hostile_callback_flags.drain(..) {
            if self.arena.frame(child).is_ok() {
                let _ = self.arena.graph.change_flags(child, 0, bits);
            }
        }

        // 3. Unlink+close+release owned `.4ds` models or restore Tier-A reused scene frames.
        for binding in bindings {
            if let Some(model) = binding.owned_model {
                let root = model.root();
                if self.arena.frame(root).is_ok() {
                    let _ = self.arena.link_frame(root, None, 0);
                    if self
                        .arena
                        .state(root)
                        .is_ok_and(|st| st.kind == FrameKind::Model)
                    {
                        let _ = self.arena.close(model);
                    }
                    let _ = self.arena.release(root);
                }
            } else if self.arena.frame(binding.frame).is_ok() {
                if let Some(saved) = binding.saved_frame {
                    let restore_parent = saved
                        .orig_parent
                        .filter(|&parent| self.arena.frame(parent).is_ok());
                    let current_parent = self.arena.links(saved.frame).ok().and_then(|l| l.parent);
                    if current_parent != restore_parent {
                        let _ = self.arena.link_frame(saved.frame, restore_parent, 0);
                    }
                    let _ = self.arena.set_frame_on(saved.frame, saved.orig_on);
                }
                if let Some((orig_pos, orig_dir)) = binding.saved_orig_pos_dir {
                    let _ = self.arena.set_frame_position(binding.frame, orig_pos);
                    let _ = self.arena.set_frame_direction(
                        binding.frame,
                        sanitize_direction(orig_dir),
                        0.0,
                    );
                }
                let _ = self.arena.update_frame(binding.frame);
            }
        }
    }

    fn update_interaction_prompt(&mut self, player_pos: [f32; 3]) {
        self.gameplay_tick.detector_prompt = None;
        self.gameplay_tick.pickup_prompt = None;
        if self.gameplay_tick.in_car.is_some() {
            self.gameplay_tick.interaction_prompt_text = None;
            return;
        }
        if self.gameplay_tick.in_tram.is_some() {
            self.gameplay_tick.interaction_prompt_text =
                Some("[E] Vystoupit z tramvaje".to_string());
            return;
        }
        if self.gameplay_tick.lockpick.is_some() {
            self.gameplay_tick.interaction_prompt_text = Some("[E] Vypáčit zámek auta".to_string());
            return;
        }
        if self
            .find_nearest_dropped_weapon(player_pos, DROPPED_WEAPON_USE_DIST_M)
            .is_some()
        {
            self.gameplay_tick.interaction_prompt_text = Some("[E] Sebrat zbraň".to_string());
            return;
        }
        if let Some(target) = self.registered_use_target() {
            match target {
                detector::RegisteredUse::Detector(actor, action)
                | detector::RegisteredUse::Entity(actor, action) => {
                    self.gameplay_tick.detector_prompt = Some((actor, action));
                    self.gameplay_tick.interaction_prompt_text = None;
                }
                detector::RegisteredUse::Item(player, id) => {
                    self.gameplay_tick.pickup_prompt =
                        Some(dead_body::PickupPrompt::World(player, id));
                    self.gameplay_tick.interaction_prompt_text = self
                        .weapon_pickup_prompt(None)
                        .or_else(|| Some("[E] Sebrat předmět".to_string()));
                }
                detector::RegisteredUse::Body(choice) => {
                    self.gameplay_tick.pickup_prompt = Some(dead_body::PickupPrompt::Body(choice));
                    self.gameplay_tick.interaction_prompt_text = self.weapon_pickup_prompt(None);
                }
                detector::RegisteredUse::Box(_, id) => {
                    let text = if matches!(id, crate::using_object::UsingObjectId::BoxPlacement(_))
                    {
                        "[E] Zvednout bednu"
                    } else {
                        "[E] Položit bednu"
                    };
                    self.gameplay_tick.interaction_prompt_text = Some(text.to_string());
                }
            }
            return;
        }
        if let Some((door_actor, _)) = self.find_nearest_usable_door(player_pos) {
            let prompt = match self.door_current_motion(door_actor) {
                DoorMotionState::Open | DoorMotionState::Opening => "[E] Zavřít dveře",
                DoorMotionState::Closed | DoorMotionState::Closing => "[E] Otevřít dveře",
            };
            self.gameplay_tick.interaction_prompt_text = Some(prompt.to_string());
            return;
        }
        if self.find_nearest_boardable_tram(player_pos).is_some() {
            self.gameplay_tick.interaction_prompt_text =
                Some("[E] Nastoupit do tramvaje".to_string());
            return;
        }
        if let Some((car_actor, _)) = self.find_nearest_boardable_car(player_pos) {
            self.gameplay_tick.interaction_prompt_text =
                self.car_entry_prompt(car_actor).map(str::to_owned);
            return;
        }
        self.gameplay_tick.interaction_prompt_text = None;
    }

    fn find_nearest_boardable_car(
        &mut self,
        player_pos: [f32; 3],
    ) -> Option<(ActorReferenceId, FrameKey)> {
        let mut candidates: Vec<(ActorReferenceId, FrameKey)> = Vec::new();
        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            for source in [
                ActorSource::Primary,
                ActorSource::Static,
                ActorSource::Active,
            ] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    if candidates.iter().any(|(existing, _)| *existing == actor) {
                        continue;
                    }
                    let Ok(state) = world.state(actor) else {
                        continue;
                    };
                    if !matches!(state.vtable, ActorVtable::Car | ActorVtable::CarEx) {
                        continue;
                    }
                    let Some(frame) = self.resolve_live_actor_frame(actor) else {
                        continue;
                    };
                    if !self.arena.graph.frame_is_on(frame).unwrap_or(false) {
                        continue;
                    }
                    candidates.push((actor, frame));
                }
            }
        }

        // Also admit active pooled city traffic cars and previously commandeered
        // traffic cars that carry a live `C_car` actor.
        for traffic in &self.gameplay_tick.city_tick.traffic_cars {
            let Some(actor) = traffic.car_actor else {
                continue;
            };
            if candidates
                .iter()
                .any(|(existing, frame)| *existing == actor || *frame == traffic.frame)
            {
                continue;
            }
            if self.arena.frame(traffic.frame).is_ok()
                && self.arena.graph.frame_is_on(traffic.frame).unwrap_or(false)
            {
                candidates.push((actor, traffic.frame));
            }
        }
        for &(_, actor, frame) in &self.gameplay_tick.city_tick.commandeered_traffic_cars {
            if candidates
                .iter()
                .any(|(existing, existing_frame)| *existing == actor || *existing_frame == frame)
            {
                continue;
            }
            if self.arena.frame(frame).is_ok()
                && self.arena.graph.frame_is_on(frame).unwrap_or(false)
            {
                candidates.push((actor, frame));
            }
        }

        let mut best: Option<(ActorReferenceId, FrameKey, f32)> = None;
        for (actor, frame) in candidates {
            if !self.gameplay_tick.race_allows_car(actor) {
                continue;
            }
            if self.resolve_live_actor_frame(actor) != Some(frame)
                || self.gameplay_tick.vehicle_disabled(frame)
                || !self.script_allows_boarding(actor)
            {
                continue;
            }
            let Ok(pos) = self.arena.frame_world_position(frame) else {
                continue;
            };
            let dx = pos[0] - player_pos[0];
            let dy = pos[1] - player_pos[1];
            let dz = pos[2] - player_pos[2];
            let dist_sq = dx * dx + dy * dy + dz * dz;
            if dist_sq <= CAR_BOARD_MAX_DIST_SQ {
                let is_better = match best {
                    Some((_, _, best_dist)) => dist_sq < best_dist,
                    None => true,
                };
                if is_better {
                    best = Some((actor, frame, dist_sq));
                }
            }
        }
        best.map(|(actor, frame, _)| (actor, frame))
    }

    fn sync_player_car_brake_lights(&mut self, car_frame: FrameKey, braking: bool) {
        let frames = match self.gameplay_tick.active_car_brake_lights.as_ref() {
            Some((cached_root, cached_frames)) if *cached_root == car_frame => {
                cached_frames.clone()
            }
            _ => {
                let discovered = collect_car_brake_light_frames(&self.arena, car_frame);
                self.gameplay_tick.active_car_brake_lights = Some((car_frame, discovered.clone()));
                discovered
            }
        };
        let target_on = u32::from(braking);
        for frame in frames {
            if self.arena.frame(frame).is_err() {
                continue;
            }
            let current_on = u32::from(self.arena.graph.frame_is_on(frame).unwrap_or(false));
            if !self
                .gameplay_tick
                .saved_brake_light_states
                .iter()
                .any(|(saved, _)| *saved == frame)
            {
                self.gameplay_tick
                    .saved_brake_light_states
                    .push((frame, current_on));
            }
            if current_on != target_on {
                let _ = self.arena.set_frame_on(frame, target_on);
            }
        }
    }

    fn restore_saved_brake_lights(&mut self) {
        Self::restore_brake_lights_in_arena(&mut self.gameplay_tick, &mut self.arena);
    }

    fn restore_brake_lights_in_arena(gt: &mut GameplaySessionState, arena: &mut ModelArena) {
        for (frame, orig_on) in gt.saved_brake_light_states.drain(..) {
            if arena.frame(frame).is_ok() {
                let _ = arena.set_frame_on(frame, orig_on);
            }
        }
        gt.active_car_brake_lights = None;
    }

    fn tick_free_camera_on_foot_movement(
        &mut self,
        dt_sec: f32,
        input: &GameplayInputState,
    ) -> [f32; 3] {
        let cur_pos = flush_vec3(self.game_inline.player_pos());

        if self.gameplay_tick.lockpick.is_some() {
            self.gameplay_tick.crouching = false;
        } else if input.jump_pressed
            && !self.gameplay_tick.airborne
            && self.gameplay_tick.in_car.is_none()
            && self.gameplay_tick.in_tram.is_none()
        {
            self.gameplay_tick.vertical_vel_mps = JUMP_INITIAL_VEL_MPS;
            self.gameplay_tick.airborne = true;
            self.gameplay_tick.crouching = false;
            self.gameplay_tick.jump_ground_y = cur_pos[1];
        } else if !self.gameplay_tick.airborne {
            self.gameplay_tick.crouching = input.crouch;
        }

        let cam_yaw =
            wrap_angle(self.gameplay_tick.player_yaw + self.gameplay_tick.camera_yaw_offset);
        self.gameplay_tick.player_yaw = cam_yaw;
        self.gameplay_tick.camera_yaw_offset = 0.0;

        let move_fwd = clamp01(input.forward) - clamp01(input.backward);
        let move_right = clamp01(input.right) - clamp01(input.left);

        let (cam_sin, cam_cos) = cam_yaw.sin_cos();
        let wish_x = cam_sin * move_fwd + cam_cos * move_right;
        let wish_z = cam_cos * move_fwd - cam_sin * move_right;
        let wish_len = (wish_x * wish_x + wish_z * wish_z).sqrt();

        let moving = wish_len > 1e-4;
        self.gameplay_tick.player_moving = moving;

        let grounded_mode = self.gameplay_tick.free_camera_eye_height > 0.1;

        let (mut next_pos, actual_speed) = if moving {
            let dir_x = wish_x / wish_len;
            let dir_z = wish_z / wish_len;
            let base_speed = if input.sprint_or_handbrake && input.forward > 0.1 {
                FOOT_SPRINT_SPEED_MPS
            } else if input.backward > 0.1 && input.forward <= 0.1 {
                FOOT_BACK_SPEED_MPS
            } else if move_fwd.abs() <= 0.1 {
                FOOT_STRAFE_SPEED_MPS
            } else {
                FOOT_WALK_SPEED_MPS
            };
            let speed = if self.gameplay_tick.crouching {
                base_speed * CROUCH_SPEED_MULTIPLIER
            } else {
                base_speed
            };

            let desired_pos = [
                flush_pc24(cur_pos[0] + dir_x * speed * dt_sec),
                cur_pos[1],
                flush_pc24(cur_pos[2] + dir_z * speed * dt_sec),
            ];
            let resolved_pos = if grounded_mode {
                self.resolve_session_on_foot_move(cur_pos, desired_pos).pos
            } else if let Some(hit_frac) = self.raycast_static_fraction(cur_pos, desired_pos) {
                let safe_frac = (hit_frac - 0.15).clamp(0.0, 1.0);
                [
                    flush_pc24(cur_pos[0] + (desired_pos[0] - cur_pos[0]) * safe_frac),
                    cur_pos[1],
                    flush_pc24(cur_pos[2] + (desired_pos[2] - cur_pos[2]) * safe_frac),
                ]
            } else {
                desired_pos
            };

            let actual_dx = resolved_pos[0] - cur_pos[0];
            let actual_dz = resolved_pos[2] - cur_pos[2];
            let actual_speed = if dt_sec > 1e-5 {
                ((actual_dx * actual_dx + actual_dz * actual_dz).sqrt() / dt_sec).min(speed)
            } else {
                speed
            };
            (resolved_pos, actual_speed)
        } else if grounded_mode && !self.gameplay_tick.airborne {
            let grounded_y = self.query_ground_height(cur_pos);
            ([cur_pos[0], grounded_y, cur_pos[2]], 0.0)
        } else {
            (cur_pos, 0.0)
        };

        if self.gameplay_tick.airborne {
            let ground_y = self
                .query_ground_hit_y([next_pos[0], cur_pos[1], next_pos[2]])
                .unwrap_or(self.gameplay_tick.jump_ground_y);
            let mut next_y = flush_pc24(cur_pos[1] + self.gameplay_tick.vertical_vel_mps * dt_sec);
            self.gameplay_tick.vertical_vel_mps =
                flush_pc24(self.gameplay_tick.vertical_vel_mps - JUMP_GRAVITY_MPS2 * dt_sec);
            if next_y <= ground_y && self.gameplay_tick.vertical_vel_mps <= 0.0 {
                next_y = ground_y;
                self.gameplay_tick.vertical_vel_mps = 0.0;
                self.gameplay_tick.airborne = false;
            }
            next_pos[1] = next_y;
        }

        self.game_inline.set_player_pos(next_pos);
        self.game_inline.set_player_speed(actual_speed);
        next_pos
    }

    fn tick_on_foot_movement(
        &mut self,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
        dt_ms: u32,
        dt_sec: f32,
        input: &GameplayInputState,
        player_anim_ticked: &mut bool,
    ) -> Result<[f32; 3], String> {
        if self.gameplay_tick.free_camera_anchor_active || player_frame.is_none() {
            return Ok(self.tick_free_camera_on_foot_movement(dt_sec, input));
        }
        let Some(pframe) = player_frame else {
            self.gameplay_tick.player_moving = false;
            return Ok(self.game_inline.player_pos());
        };
        let cur_pos = self
            .arena
            .frame_world_position(pframe)
            .map_err(|error| format!("on-foot GetWorldPos: {error:?}"))?;

        // mafia-re 2a0d9f5 game/actors/C_human.cpp:6133-6139,7691-7695.
        let carrying = self.player_carry_action().is_some();
        if carrying || self.gameplay_tick.lockpick.is_some() {
            self.gameplay_tick.crouching = false;
        } else if input.jump_pressed
            && !self.gameplay_tick.airborne
            && self.gameplay_tick.in_car.is_none()
            && self.gameplay_tick.in_tram.is_none()
        {
            self.gameplay_tick.vertical_vel_mps = JUMP_INITIAL_VEL_MPS;
            self.gameplay_tick.airborne = true;
            self.gameplay_tick.crouching = false;
            self.gameplay_tick.jump_ground_y = cur_pos[1];
        } else if !self.gameplay_tick.airborne {
            self.gameplay_tick.crouching = input.crouch;
        }

        let move_fwd = clamp01(input.forward) - clamp01(input.backward);
        let move_right = clamp01(input.right) - clamp01(input.left);

        let cam_yaw =
            wrap_angle(self.gameplay_tick.player_yaw + self.gameplay_tick.camera_yaw_offset);
        let (cam_sin, cam_cos) = cam_yaw.sin_cos();
        let wish_x = cam_sin * move_fwd + cam_cos * move_right;
        let wish_z = cam_cos * move_fwd - cam_sin * move_right;
        let wish_len = (wish_x * wish_x + wish_z * wish_z).sqrt();

        let moving = wish_len > 1e-4;
        self.gameplay_tick.player_moving = moving;
        let anim_key = self.desired_player_anim_key(input, false, moving);
        let weapon_drawn = !carrying && !self.gameplay_tick.weapons.holstered;

        let (new_pos, actual_speed_mps) = if moving {
            let dir_x = wish_x / wish_len;
            let dir_z = wish_z / wish_len;
            let base_speed = match anim_key.loco {
                HumanLocomotionKind::Run => FOOT_SPRINT_SPEED_MPS,
                HumanLocomotionKind::Back => FOOT_BACK_SPEED_MPS,
                HumanLocomotionKind::StrafeLeft | HumanLocomotionKind::StrafeRight => {
                    FOOT_STRAFE_SPEED_MPS
                }
                _ => FOOT_WALK_SPEED_MPS,
            };
            let speed = if self.gameplay_tick.crouching {
                base_speed * CROUCH_SPEED_MULTIPLIER
            } else {
                base_speed
            };

            let target_yaw = if weapon_drawn
                || matches!(
                    anim_key.loco,
                    HumanLocomotionKind::Back
                        | HumanLocomotionKind::StrafeLeft
                        | HumanLocomotionKind::StrafeRight
                ) {
                cam_yaw
            } else {
                wrap_angle(dir_x.atan2(dir_z))
            };
            let yaw_diff = wrap_angle(target_yaw - self.gameplay_tick.player_yaw);
            let turn_alpha = (FOOT_TURN_RATE * dt_sec).min(1.0);
            let yaw_step = yaw_diff * turn_alpha;
            self.gameplay_tick.player_yaw = wrap_angle(self.gameplay_tick.player_yaw + yaw_step);
            // Keep camera world heading steady during on-foot turns so strafing
            // moves cleanly in screen space instead of spinning in circles.
            self.gameplay_tick.camera_yaw_offset =
                wrap_angle(self.gameplay_tick.camera_yaw_offset - yaw_step);

            let desired_pos = [
                flush_pc24(cur_pos[0] + dir_x * speed * dt_sec),
                cur_pos[1],
                flush_pc24(cur_pos[2] + dir_z * speed * dt_sec),
            ];
            let mut next_pos = self.resolve_session_on_foot_move(cur_pos, desired_pos).pos;
            let jumping = self.gameplay_tick.airborne;
            if jumping {
                let ground_y = self
                    .query_ground_hit_y([next_pos[0], cur_pos[1], next_pos[2]])
                    .unwrap_or(self.gameplay_tick.jump_ground_y);
                let mut next_y =
                    flush_pc24(cur_pos[1] + self.gameplay_tick.vertical_vel_mps * dt_sec);
                self.gameplay_tick.vertical_vel_mps =
                    flush_pc24(self.gameplay_tick.vertical_vel_mps - JUMP_GRAVITY_MPS2 * dt_sec);
                if next_y <= ground_y && self.gameplay_tick.vertical_vel_mps <= 0.0 {
                    next_y = ground_y;
                    self.gameplay_tick.vertical_vel_mps = 0.0;
                    self.gameplay_tick.airborne = false;
                }
                next_pos[1] = next_y;
            }
            next_pos = self.player_dynamic_step(player_actor, cur_pos, next_pos, jumping)?;
            let facing = direction_from_yaw(self.gameplay_tick.player_yaw);

            self.arena
                .set_frame_position(pframe, next_pos)
                .map_err(|error| format!("on-foot SetPos: {error:?}"))?;
            self.arena
                .set_frame_direction(pframe, facing, 0.0)
                .map_err(|error| format!("on-foot SetDir: {error:?}"))?;
            self.arena
                .update_frame(pframe)
                .map_err(|error| format!("on-foot Update: {error:?}"))?;

            if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
                if let Ok(base) = loader.content.actors.world.state_mut_inner(actor) {
                    base.set_pos(next_pos);
                    base.set_dir(facing);
                }
            }
            let actual_dx = next_pos[0] - cur_pos[0];
            let actual_dz = next_pos[2] - cur_pos[2];
            let actual_speed = if dt_sec > 1e-5 {
                ((actual_dx * actual_dx + actual_dz * actual_dz).sqrt() / dt_sec).min(speed)
            } else {
                speed
            };
            self.game_inline.set_player_pos(next_pos);
            self.game_inline.set_player_speed(actual_speed);
            (next_pos, actual_speed)
        } else {
            let next_y = if self.gameplay_tick.airborne {
                let ground_y = self
                    .query_ground_hit_y([cur_pos[0], cur_pos[1], cur_pos[2]])
                    .unwrap_or(self.gameplay_tick.jump_ground_y);
                let mut y = flush_pc24(cur_pos[1] + self.gameplay_tick.vertical_vel_mps * dt_sec);
                self.gameplay_tick.vertical_vel_mps =
                    flush_pc24(self.gameplay_tick.vertical_vel_mps - JUMP_GRAVITY_MPS2 * dt_sec);
                if y <= ground_y && self.gameplay_tick.vertical_vel_mps <= 0.0 {
                    y = ground_y;
                    self.gameplay_tick.vertical_vel_mps = 0.0;
                    self.gameplay_tick.airborne = false;
                }
                y
            } else {
                self.query_ground_height(cur_pos)
            };
            let next_pos = [flush_pc24(cur_pos[0]), next_y, flush_pc24(cur_pos[2])];
            let next_pos = self.player_dynamic_step(player_actor, cur_pos, next_pos, false)?;
            let mut needs_update = false;
            if (next_pos[1] - cur_pos[1]).abs() > 1e-4 {
                self.arena
                    .set_frame_position(pframe, next_pos)
                    .map_err(|error| format!("on-foot idle ground SetPos: {error:?}"))?;
                if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
                    if let Ok(base) = loader.content.actors.world.state_mut_inner(actor) {
                        base.set_pos(next_pos);
                    }
                }
                needs_update = true;
            }
            if weapon_drawn
                && !self.gameplay_tick.combat.game_over
                && self.gameplay_tick.camera_yaw_offset.abs() > 1e-4
            {
                let yaw_diff = wrap_angle(cam_yaw - self.gameplay_tick.player_yaw);
                let turn_alpha = (FOOT_TURN_RATE * dt_sec).min(1.0);
                let yaw_step = yaw_diff * turn_alpha;
                self.gameplay_tick.player_yaw =
                    wrap_angle(self.gameplay_tick.player_yaw + yaw_step);
                self.gameplay_tick.camera_yaw_offset =
                    wrap_angle(self.gameplay_tick.camera_yaw_offset - yaw_step);
                let facing = direction_from_yaw(self.gameplay_tick.player_yaw);
                self.arena
                    .set_frame_direction(pframe, facing, 0.0)
                    .map_err(|error| format!("on-foot aim SetDir: {error:?}"))?;
                if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
                    if let Ok(base) = loader.content.actors.world.state_mut_inner(actor) {
                        base.set_dir(facing);
                    }
                }
                needs_update = true;
            }
            if needs_update {
                self.arena
                    .update_frame(pframe)
                    .map_err(|error| format!("on-foot idle Update: {error:?}"))?;
            }
            self.game_inline.set_player_pos(next_pos);
            self.game_inline.set_player_speed(0.0);
            (next_pos, 0.0)
        };

        *player_anim_ticked =
            self.apply_player_blended_animation(pframe, anim_key, dt_ms, actual_speed_mps, false)?;
        // mafia-re 2a0d9f5 game/actors/C_human.cpp:2667-2699. REA
        // ev_63ab4eb84220a7711aa33850b94bd3a756dc4cf7f1ea493f70e0ad9705dce678
        // and LLVM confirm the UpdateDynColl call at GAME 0x573c0a after
        // frame placement and idle animation. Use the host's final pose here.
        if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
            loader.content.actors.world.sync_on_foot_collisions(
                &mut self.arena,
                &mut self.collision,
                actor,
            )?;
        }

        Ok(new_pos)
    }

    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::type_complexity)]
    fn tick_driving_in_car(
        &mut self,
        car_actor: ActorReferenceId,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
        dt_ms: u32,
        dt_sec: f32,
        input: &GameplayInputState,
        player_anim_ticked: &mut bool,
    ) -> Result<
        (
            [f32; 3],
            Option<VehicleDriveStepOutput>,
            Option<super::VehicleCollisionResolution>,
        ),
        String,
    > {
        self.gameplay_tick.player_moving = false;
        self.gameplay_tick.punctured_wheel_spark_positions.clear();
        let Some(car_frame) = self.resolve_live_actor_frame(car_actor) else {
            return Ok((self.game_inline.player_pos(), None, None));
        };
        let cur_pos = self
            .arena
            .frame_world_position(car_frame)
            .map_err(|error| format!("car GetWorldPos: {error:?}"))?;

        if self.gameplay_tick.vehicle_disabled(car_frame) {
            self.stop_disabled_vehicle(car_actor);
            self.game_inline.set_player_pos(cur_pos);
            return Ok((cur_pos, None, None));
        }
        if self.follow_script_car(
            car_actor,
            car_frame,
            cur_pos,
            player_frame,
            dt_ms,
            player_anim_ticked,
        )? {
            return Ok((cur_pos, None, None));
        }

        let pw = self.gameplay_tick.punctured_wheels_for_car(car_frame);
        let any_punctured = pw.iter().any(|&p| p);
        let left_flats = u8::from(pw[0]) + u8::from(pw[2]);
        let right_flats = u8::from(pw[1]) + u8::from(pw[3]);
        let front_flats = u8::from(pw[0]) + u8::from(pw[1]);
        let rear_flats = u8::from(pw[2]) + u8::from(pw[3]);
        let flat_lateral_bias = (right_flats as f32 - left_flats as f32).clamp(-1.0, 1.0);

        let championship_hold_grid = self.gameplay_tick.championship.active
            && self.gameplay_tick.championship.phase
                != crate::racing_championship::ChampionshipPhase::Racing;
        let (throttle, brake_or_rev) = if championship_hold_grid {
            (0.0, 0.0)
        } else {
            self.script_drive_pedals(car_actor, clamp01(input.forward), clamp01(input.backward))?
        };
        let raw_steer_input = if championship_hold_grid {
            0.0
        } else {
            clamp01(input.right) - clamp01(input.left)
        };
        let roll_factor = (self.gameplay_tick.car_speed_mps.abs() / 6.0).clamp(0.0, 1.0);
        let steer_input =
            if any_punctured && flat_lateral_bias.abs() > 0.01 && !championship_hold_grid {
                (raw_steer_input + flat_lateral_bias * 0.16 * roll_factor).clamp(-1.0, 1.0)
            } else {
                raw_steer_input
            };

        // Extract per-vehicle `C_Vehicle` drivetrain/suspension parameters and
        // advance authentic gear-ratio torque, clutch, aero drag, suspension
        // squat/dive/roll, and 4-wheel spin + steering lock.
        let mut params = VehicleDriveParams::from_session_car(self, car_actor);
        // Only synthetic harnesses lack the selected class's own tuning.
        if self.gameplay_tick.race_grid.is_none()
            && self.gameplay_tick.championship.active
            && self.gameplay_tick.championship.phase
                == crate::racing_championship::ChampionshipPhase::Racing
        {
            let speed_mult = self
                .gameplay_tick
                .championship
                .car_class
                .top_speed_multiplier();
            let accel_mult = self
                .gameplay_tick
                .championship
                .car_class
                .acceleration_multiplier();
            params.max_forward_speed_mps *= speed_mult;
            params.max_reverse_speed_mps *= speed_mult;
            params.torque_idle_nm *= accel_mult;
            params.torque_peak_nm *= accel_mult;
            params.torque_power_nm *= accel_mult;
            params.torque_redline_nm *= accel_mult;
        }
        if any_punctured {
            params.max_forward_speed_mps *= PUNCTURED_WHEEL_SPEED_CAP_FACTOR;
            params.max_reverse_speed_mps *= PUNCTURED_WHEEL_SPEED_CAP_FACTOR;
        }
        self.apply_missing_wheel_penalty(car_frame, &mut params);
        let handbrake = championship_hold_grid || input.sprint_or_handbrake || input.handbrake;
        if championship_hold_grid {
            // The results screen stops the simulation without an impact.
            self.gameplay_tick.prev_car_speed_mps = 0.0;
            self.gameplay_tick.vehicle_drive.speed_mps = 0.0;
        }
        self.gameplay_tick.fuel_empty_toast_cooldown_ms = self
            .gameplay_tick
            .fuel_empty_toast_cooldown_ms
            .saturating_sub(dt_ms);
        let fuel_empty = !self.gameplay_tick.combat.car_fuel.is_finite()
            || self.gameplay_tick.combat.car_fuel <= 0.0001;
        if fuel_empty
            && !championship_hold_grid
            && throttle > 0.05
            && self.gameplay_tick.fuel_empty_toast_cooldown_ms == 0
        {
            self.gameplay_tick
                .combat
                .set_toast("Došlo palivo! Natankuj u čerpací stanice [G].", 3000);
            self.gameplay_tick.fuel_empty_toast_cooldown_ms = 3500;
        }
        let drive = step_vehicle_drive_with_input(
            &mut self.gameplay_tick.vehicle_drive,
            &params,
            VehicleDriveInput {
                throttle,
                brake: brake_or_rev,
                handbrake,
                steer: steer_input,
                manual_transmission: input.manual_transmission,
                manual_shift_delta: input.manual_shift_delta,
                fuel_empty,
            },
            dt_sec,
        );
        let mut speed = if championship_hold_grid {
            self.gameplay_tick.vehicle_drive.speed_mps = 0.0;
            0.0
        } else {
            flush_pc24(drive.speed_mps)
        };
        if any_punctured {
            let max_fwd = params.max_forward_speed_mps.max(0.5);
            let max_rev = params.max_reverse_speed_mps.max(0.5);
            if speed > max_fwd || speed < -max_rev {
                speed = flush_pc24(speed.clamp(-max_rev, max_fwd));
                self.gameplay_tick.vehicle_drive.speed_mps = speed;
            }
        }
        let mut applied_throttle = drive.applied_throttle;
        if self.gameplay_tick.speed_limiter_enabled && speed > SPEED_LIMITER_MAX_MPS {
            applied_throttle = 0.0;
            let prev_speed = self.gameplay_tick.car_speed_mps;
            speed = if prev_speed <= SPEED_LIMITER_MAX_MPS + 1e-3 {
                SPEED_LIMITER_MAX_MPS
            } else {
                (prev_speed - SPEED_LIMITER_DECEL_MPS2 * dt_sec).max(SPEED_LIMITER_MAX_MPS)
            };
            speed = flush_pc24(speed);
            self.gameplay_tick.vehicle_drive.speed_mps = speed;
        }
        let steer = flush_pc24(drive.front_steer_rad);
        self.gameplay_tick.car_steer_rad = steer;

        self.gameplay_tick.player_yaw =
            wrap_angle(self.gameplay_tick.player_yaw + drive.yaw_rate_rad_s * dt_sec);

        let (fwd_x, fwd_z) = self.gameplay_tick.player_yaw.sin_cos();
        let desired_pos = [
            flush_pc24(cur_pos[0] + fwd_x * speed * dt_sec),
            cur_pos[1],
            flush_pc24(cur_pos[2] + fwd_z * speed * dt_sec),
        ];
        let coll = self.resolve_session_vehicle_move(
            cur_pos,
            desired_pos,
            self.gameplay_tick.player_yaw,
            speed,
            car_actor,
            car_frame,
        );
        let (next_x, center_y, next_z) = (coll.pos[0], coll.pos[1], coll.pos[2]);
        let speed = flush_pc24(coll.adjusted_speed_mps);
        self.gameplay_tick.vehicle_drive.speed_mps = speed;

        // Ground height raycast at front/rear samples for slope pitch.
        let front_y = self.query_ground_height([
            next_x + fwd_x * CAR_SLOPE_HALF_SPAN_M,
            center_y,
            next_z + fwd_z * CAR_SLOPE_HALF_SPAN_M,
        ]);
        let rear_y = self.query_ground_height([
            next_x - fwd_x * CAR_SLOPE_HALF_SPAN_M,
            center_y,
            next_z - fwd_z * CAR_SLOPE_HALF_SPAN_M,
        ]);
        let slope_dy = ((front_y - rear_y) / (CAR_SLOPE_HALF_SPAN_M * 2.0)).clamp(-0.45, 0.45);
        let droop_pitch = if any_punctured {
            (rear_flats as f32 - front_flats as f32).clamp(-1.0, 1.0) * 0.035
        } else {
            0.0
        };
        let droop_roll = if any_punctured {
            (left_flats as f32 - right_flats as f32).clamp(-1.0, 1.0) * 0.055
        } else {
            0.0
        };
        let (car_dir, body_roll) = chassis_direction_and_roll(
            self.gameplay_tick.player_yaw,
            slope_dy,
            drive.body_pitch_rad + droop_pitch,
            drive.body_roll_rad + droop_roll,
        );
        let next_pos = [next_x, center_y, next_z];

        self.arena
            .set_frame_position(car_frame, next_pos)
            .map_err(|error| format!("car SetPos: {error:?}"))?;
        self.arena
            .set_frame_direction(car_frame, car_dir, flush_pc24(body_roll))
            .map_err(|error| format!("car SetDir: {error:?}"))?;
        self.arena
            .update_frame(car_frame)
            .map_err(|error| format!("car Update: {error:?}"))?;

        // Spin & steer all four wheel frames (`WHL0`/`WHR0` front, `WHL1`/`WHR1` rear),
        // applying local +Y droop tuck, sinusoidal camber wobble, and rim-spark contact
        // points for any punctured wheels.
        let wheels = collect_car_wheel_frames(&self.arena, car_frame);
        self.update_wheel_travel(
            car_frame,
            &wheels,
            slope_dy,
            drive.body_pitch_rad,
            drive.body_roll_rad,
        );
        let mut sparked_slots = [false; 4];
        let emit_rim_sparks = speed.abs() > PUNCTURED_WHEEL_SPARK_MIN_SPEED_MPS;
        if !wheels.front.is_empty() {
            let base_front_rot = wheel_local_rotation_quat(steer, drive.wheel_spin_rad);
            for wheel in wheels.front {
                let slot = classify_wheel_slot_for_frame(&self.arena, wheel, Some(true));
                let is_flat = slot.is_some_and(|s| pw[s]);
                let rot = if is_flat {
                    apply_wheel_camber_wobble(base_front_rot, drive.wheel_spin_rad)
                } else {
                    base_front_rot
                };
                let _ = self.arena.graph.assign_rotation(wheel, rot);
                let _ = self.arena.update_frame(wheel);
                if is_flat && emit_rim_sparks {
                    if let Some(s) = slot {
                        sparked_slots[s] = true;
                    }
                    if let Ok(wpos) = self.arena.frame_world_position(wheel) {
                        let contact_y = flush_pc24(
                            (wpos[1] - params.wheel_radius_m.min(0.42)).max(center_y + 0.02),
                        );
                        self.gameplay_tick.punctured_wheel_spark_positions.push([
                            flush_pc24(wpos[0]),
                            contact_y,
                            flush_pc24(wpos[2]),
                        ]);
                    }
                }
            }
        }
        if !wheels.rear.is_empty() {
            let base_rear_rot = wheel_local_rotation_quat(0.0, drive.rear_wheel_spin_rad);
            for wheel in wheels.rear {
                let slot = classify_wheel_slot_for_frame(&self.arena, wheel, Some(false));
                let is_flat = slot.is_some_and(|s| pw[s]);
                let rot = if is_flat {
                    apply_wheel_camber_wobble(base_rear_rot, drive.rear_wheel_spin_rad)
                } else {
                    base_rear_rot
                };
                let _ = self.arena.graph.assign_rotation(wheel, rot);
                let _ = self.arena.update_frame(wheel);
                if is_flat && emit_rim_sparks {
                    if let Some(s) = slot {
                        sparked_slots[s] = true;
                    }
                    if let Ok(wpos) = self.arena.frame_world_position(wheel) {
                        let contact_y = flush_pc24(
                            (wpos[1] - params.wheel_radius_m.min(0.42)).max(center_y + 0.02),
                        );
                        self.gameplay_tick.punctured_wheel_spark_positions.push([
                            flush_pc24(wpos[0]),
                            contact_y,
                            flush_pc24(wpos[2]),
                        ]);
                    }
                }
            }
        }
        // Fallback rim-spark world contact positions when a punctured wheel slot
        // has no explicit `WHL*`/`WHR*` child frame (e.g. simplified test vehicles).
        if any_punctured && emit_rim_sparks {
            let right_x = fwd_z;
            let right_z = -fwd_x;
            for (slot, &is_flat) in pw.iter().enumerate() {
                if is_flat && !sparked_slots[slot] {
                    let lat = if slot % 2 == 0 { -0.78 } else { 0.78 };
                    let lon = if slot < 2 { 1.35 } else { -1.35 };
                    self.gameplay_tick.punctured_wheel_spark_positions.push([
                        flush_pc24(next_x + right_x * lat + fwd_x * lon),
                        flush_pc24(center_y + 0.04),
                        flush_pc24(next_z + right_z * lat + fwd_z * lon),
                    ]);
                }
            }
        }

        // Toggle player car brake lights (`STOP` / `LIGHTBR*`) while braking or
        // holding handbrake, saving original frame state for clean exit/teardown.
        let braking = brake_or_rev > 0.05 || handbrake;
        if self.vehicle_main_lights(car_actor).is_some() {
            self.loader
                .as_mut()
                .ok_or("missing driver vehicle owner")?
                .content
                .actors
                .world
                .car_mut(car_actor)
                .map_err(|e| format!("driver lights: {e:?}"))?
                .set_driver_light_inputs(braking, steer)?;
        } else {
            self.sync_player_car_brake_lights(car_frame, braking);
        }

        // Keep Tommy's seated frame world transform synchronized with the car
        // and play his live seated driver animation inside the cab.
        if let Some(pframe) = player_frame {
            let _ = self.arena.update_frame(pframe);
            let driver_key = self.desired_player_anim_key(input, true, false);
            *player_anim_ticked =
                self.apply_player_blended_animation(pframe, driver_key, dt_ms, 0.0, false)?;
        }

        let gear = drive.gear;
        let rpm = drive.rpm_norm;
        self.gameplay_tick.car_speed_mps = speed;
        self.gameplay_tick.car_gear = gear;
        self.gameplay_tick.car_rpm = rpm;

        if let Some(loader) = self.loader.as_mut() {
            let world = &mut loader.content.actors.world;
            if let Ok(car) = world.car_mut(car_actor) {
                let _ = car.set_gear(gear);
                car.set_script_speed_mps(speed);
                car.publish_drive_power(applied_throttle)?;
            }
            if let Ok(base) = world.state_mut_inner(car_actor) {
                base.set_pos(next_pos);
                base.set_dir(car_dir);
            }
            if let Some(pactor) = player_actor {
                if let Ok(base) = world.state_mut_inner(pactor) {
                    base.set_pos(next_pos);
                    base.set_dir(car_dir);
                }
            }
        }
        self.game_inline.set_player_pos(next_pos);
        self.game_inline.set_player_speed(speed.abs());

        Ok((next_pos, Some(drive), Some(coll)))
    }

    fn tick_chase_camera(
        &mut self,
        active_camera: Option<CameraKey>,
        primary_sector: Option<FrameKey>,
        anchor_pos: [f32; 3],
        dt_sec: f32,
        snap: bool,
        orbit_moved: bool,
    ) -> Result<([f32; 3], [f32; 3]), String> {
        if let Some(pose) = self.locked_camera_pose(active_camera)? {
            return Ok(pose);
        }
        let orbit_yaw =
            wrap_angle(self.gameplay_tick.player_yaw + self.gameplay_tick.camera_yaw_offset);
        let recoil_pitch = if self.gameplay_tick.combat.recoil_pitch_rad.is_finite() {
            self.gameplay_tick.combat.recoil_pitch_rad
        } else {
            0.0
        };
        let pitch = (self.gameplay_tick.camera_pitch - recoil_pitch)
            .clamp(CAMERA_PITCH_MIN, CAMERA_PITCH_MAX);
        let in_car = self.gameplay_tick.in_car.is_some();
        let mode = self.gameplay_tick.camera_distance_mode;

        let (sin_y, cos_y) = orbit_yaw.sin_cos();
        let (sin_p, cos_p) = pitch.sin_cos();
        let crouch_y_offset =
            if !in_car && self.gameplay_tick.in_tram.is_none() && self.gameplay_tick.crouching {
                CROUCH_CAMERA_Y_OFFSET_M
            } else {
                0.0
            };

        let (desired_pos, target) = if mode == 2 {
            // Mode 2: hood / first-person close camera.
            let (fwd_offset, eye_height) = if in_car {
                (0.45, 1.45)
            } else if self.gameplay_tick.free_camera_anchor_active {
                (
                    flush_pc24(self.gameplay_tick.free_camera_forward_offset),
                    flush_pc24(self.gameplay_tick.free_camera_eye_height + crouch_y_offset),
                )
            } else {
                (0.15, flush_pc24(1.65 + crouch_y_offset))
            };
            let mut cam_pos = [
                flush_pc24(anchor_pos[0] + sin_y * fwd_offset),
                flush_pc24(anchor_pos[1] + eye_height),
                flush_pc24(anchor_pos[2] + cos_y * fwd_offset),
            ];
            if self.gameplay_tick.free_camera_anchor_active && fwd_offset > 1e-4 {
                let eye_origin = [
                    flush_pc24(anchor_pos[0]),
                    flush_pc24(anchor_pos[1] + eye_height),
                    flush_pc24(anchor_pos[2]),
                ];
                if let Some(hit_frac) = self.raycast_static_fraction(eye_origin, cam_pos) {
                    let safe_frac = (hit_frac - 0.1).clamp(0.0, 1.0);
                    cam_pos = [
                        flush_pc24(eye_origin[0] + (cam_pos[0] - eye_origin[0]) * safe_frac),
                        flush_pc24(eye_origin[1] + (cam_pos[1] - eye_origin[1]) * safe_frac),
                        flush_pc24(eye_origin[2] + (cam_pos[2] - eye_origin[2]) * safe_frac),
                    ];
                }
            }
            let look_dir = sanitize_direction([sin_y * cos_p, -sin_p, cos_y * cos_p]);
            let cam_target = [
                flush_pc24(cam_pos[0] + look_dir[0] * 10.0),
                flush_pc24(cam_pos[1] + look_dir[1] * 10.0),
                flush_pc24(cam_pos[2] + look_dir[2] * 10.0),
            ];
            (cam_pos, cam_target)
        } else {
            // Mode 0 = normal behind, Mode 1 = far behind.
            let (dist, height, target_height) = match (in_car, mode) {
                (true, 1) => (7.8_f32, 2.8_f32, 1.35_f32),
                (true, _) => (5.8_f32, 2.15_f32, 1.25_f32),
                (false, 1) => (5.2_f32, 2.2_f32, 1.50_f32),
                (false, _) => (3.6_f32, 1.85_f32, 1.45_f32),
            };
            let free_cam_y_adj = if !in_car && self.gameplay_tick.free_camera_anchor_active {
                flush_pc24(self.gameplay_tick.free_camera_eye_height - FREE_CAM_EYE_HEIGHT_M)
            } else {
                0.0
            };
            let cam_target = [
                flush_pc24(anchor_pos[0]),
                flush_pc24(anchor_pos[1] + target_height + free_cam_y_adj + crouch_y_offset),
                flush_pc24(anchor_pos[2]),
            ];
            let horiz = dist * cos_p.max(0.25);
            let extra_y = dist * sin_p;
            let mut cam_pos = [
                flush_pc24(anchor_pos[0] - sin_y * horiz),
                flush_pc24(anchor_pos[1] + height + free_cam_y_adj + crouch_y_offset + extra_y),
                flush_pc24(anchor_pos[2] - cos_y * horiz),
            ];

            // Pull camera forward if static level geometry blocks the line of sight.
            if let Some(hit_frac) = self.raycast_static_fraction(cam_target, cam_pos) {
                let safe_frac = (hit_frac - 0.12).clamp(0.2, 1.0);
                cam_pos = [
                    flush_pc24(cam_target[0] + (cam_pos[0] - cam_target[0]) * safe_frac),
                    flush_pc24(cam_target[1] + (cam_pos[1] - cam_target[1]) * safe_frac),
                    flush_pc24(cam_target[2] + (cam_pos[2] - cam_target[2]) * safe_frac),
                ];
            }
            (cam_pos, cam_target)
        };

        let shake_offset = if self.gameplay_tick.crash_shake_ms > 0 {
            let intensity = clamp01(self.gameplay_tick.crash_shake_intensity);
            let decay = (self.gameplay_tick.crash_shake_ms as f32 / 280.0).clamp(0.0, 1.0);
            let amp = 0.14 * intensity * decay;
            let phase = (self.gameplay_tick.elapsed_ms as f32) * 0.045 + 0.7;
            let sx = flush_pc24(amp * phase.sin());
            let sy = flush_pc24(amp * (phase * 1.7 + 1.1).cos());
            let sz = flush_pc24(amp * (phase * 1.3 + 2.3).sin());
            if sx.is_finite() && sy.is_finite() && sz.is_finite() {
                [sx, sy, sz]
            } else {
                [0.0; 3]
            }
        } else {
            [0.0; 3]
        };

        let shaken_target = [
            flush_pc24(target[0] + shake_offset[0] * 0.5),
            flush_pc24(target[1] - shake_offset[1] * 0.5),
            flush_pc24(target[2] + shake_offset[2] * 0.5),
        ];

        let Some(cam) = active_camera else {
            let shaken_desired = [
                flush_pc24(desired_pos[0] + shake_offset[0]),
                flush_pc24(desired_pos[1] + shake_offset[1]),
                flush_pc24(desired_pos[2] + shake_offset[2]),
            ];
            return Ok((shaken_desired, shaken_target));
        };

        let smoothed_pos = if snap || mode == 2 {
            desired_pos
        } else {
            let cur_pos = self
                .arena
                .frame_world_position(cam.frame())
                .unwrap_or(desired_pos);
            let rate = if orbit_moved { 18.0 } else { 10.0 };
            let alpha = (1.0 - (-rate * dt_sec).exp()).clamp(0.0, 1.0);
            [
                flush_pc24(cur_pos[0] + (desired_pos[0] - cur_pos[0]) * alpha),
                flush_pc24(cur_pos[1] + (desired_pos[1] - cur_pos[1]) * alpha),
                flush_pc24(cur_pos[2] + (desired_pos[2] - cur_pos[2]) * alpha),
            ]
        };

        let final_pos = [
            flush_pc24(smoothed_pos[0] + shake_offset[0]),
            flush_pc24(smoothed_pos[1] + shake_offset[1]),
            flush_pc24(smoothed_pos[2] + shake_offset[2]),
        ];

        let look_dir = sanitize_direction([
            shaken_target[0] - final_pos[0],
            shaken_target[1] - final_pos[1],
            shaken_target[2] - final_pos[2],
        ]);

        // Ensure the camera frame is parented to the primary sector when unlinked.
        if let Some(primary) = primary_sector {
            if self
                .arena
                .links(cam.frame())
                .is_ok_and(|links| links.parent.is_none())
            {
                let _ = self.arena.link_frame(cam.frame(), Some(primary), 0);
            }
        }

        self.arena
            .set_frame_position(cam.frame(), final_pos)
            .map_err(|error| format!("chase camera SetPos: {error:?}"))?;
        self.arena
            .set_frame_direction(cam.frame(), look_dir, 0.0)
            .map_err(|error| format!("chase camera SetDir: {error:?}"))?;
        self.arena
            .update_frame(cam.frame())
            .map_err(|error| format!("chase camera Update: {error:?}"))?;

        Ok((final_pos, shaken_target))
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

    fn update_gameplay_hud(&mut self) {
        let driver_car = self
            .gameplay_tick
            .in_car
            .filter(|_| !self.player_is_passenger());
        let Some(indicators) = self.indicators.as_mut() else {
            return;
        };
        indicators.add_flags(INDF_PLAYER);
        let clamped_health =
            self.gameplay_tick
                .combat
                .player_health
                .clamp(0, self.gameplay_tick.combat.player_max_health) as u32;
        indicators.player_set_lives(clamped_health);
        if let Some(car_actor) = driver_car {
            indicators.add_flags(INDF_TACHOMETR);
            indicators.radar_set_player_car(Some(car_actor));
            indicators.tachometr_set_gear(self.gameplay_tick.car_gear, true);
            indicators.tachometr_set_values(
                self.gameplay_tick.car_speed_mps.abs(),
                self.gameplay_tick.car_rpm,
                self.gameplay_tick.combat.car_fuel,
                0.0,
            );
        } else {
            indicators.remove_flags(INDF_TACHOMETR);
            indicators.radar_set_player_car(None);
            indicators.tachometr_set_gear(0, true);
            indicators.tachometr_set_values(0.0, 0.0, 1.0, 0.0);
        }
    }

    /// Drain and return the next non-zero native `HUMAN_TALK` speech ID staged
    /// by mission scripts (`staged_speech_ids`), skipping any `0` entries.
    pub fn pop_staged_speech_id(&mut self) -> Option<u32> {
        self.pop_staged_speech().map(|(_, speech_id)| speech_id)
    }

    fn pop_staged_speech(&mut self) -> Option<(Option<ActorReferenceId>, u32)> {
        let queue = &mut self.gameplay_tick.mission_scripts.staged_speech_ids;
        while !queue.is_empty() {
            let (actor, speech_id) = queue.remove(0);
            if speech_id != 0 {
                return Some((actor, speech_id));
            }
        }
        None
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

    /// Return `("NGon02" turntable world pos, "autosalon2"/"autosalon" camera world pos)`
    /// in PC LH space for anchoring the Carcyclopedia showroom orbit camera.
    pub fn carcyclopedia_showroom_anchors(&self) -> (Option<[f32; 3]>, Option<[f32; 3]>) {
        let turntable_pos = self
            .find_scene_frame_ci("NGon02")
            .and_then(|key| self.frame_world_or_local_pos(key));
        let camera_pos = self
            .find_scene_frame_ci("autosalon2")
            .or_else(|| self.find_scene_frame_ci("autosalon"))
            .and_then(|key| self.frame_world_or_local_pos(key));
        (turntable_pos, camera_pos)
    }

    /// Cleanly unlink, close, and release any currently attached Carcyclopedia
    /// 3D `.4ds` car model and restore `"NGon02"` turntable state with zero leaks.
    pub fn detach_carcyclopedia_car_model(&mut self) {
        let model = self.gameplay_tick.carcyclopedia_car_model.take();
        self.gameplay_tick.carcyclopedia_car_key = None;

        if let Some(model) = model {
            let root = model.root();
            if self.arena.frame(root).is_ok() {
                let _ = self.arena.link_frame(root, None, 0);
                if self
                    .arena
                    .state(root)
                    .is_ok_and(|st| st.kind == FrameKind::Model)
                {
                    let _ = self.arena.close(model);
                }
                let _ = self.arena.release(root);
            }
        }

        if let Some((turntable_frame, saved, orig_rot)) =
            self.gameplay_tick.carcyclopedia_turntable_saved.take()
        {
            if self.arena.frame(turntable_frame).is_ok() {
                let _ = self.arena.graph.assign_rotation(turntable_frame, orig_rot);
                let _ = self.arena.set_frame_on(turntable_frame, saved.orig_on);
                let _ = self.arena.update_frame(turntable_frame);
            }
        }
    }

    /// Load (on selection change) and rotate the real 3D `.4ds` car model on
    /// the Carcyclopedia `"NGon02"` turntable without calling `scene_add_frame`
    /// so frame refcount remains 1 and `release_gameplay_tick_host` guarantees
    /// zero leaks.
    pub fn sync_carcyclopedia_car_model(
        &mut self,
        model_id: &str,
        color: u32,
        yaw_rad: f32,
    ) -> bool {
        let trimmed = model_id.trim();
        if trimmed.is_empty() {
            self.detach_carcyclopedia_car_model();
            return false;
        }

        let desired_key = (trimmed.to_ascii_lowercase(), color);
        if self.gameplay_tick.carcyclopedia_car_key.as_ref() != Some(&desired_key) {
            self.detach_carcyclopedia_car_model();

            let ngon_frame = self.find_scene_frame_ci("NGon02");
            let primary_sector = self
                .scene()
                .ok()
                .flatten()
                .and_then(|s| self.arena.scene_primary_sector(s).ok())
                .map(|sector| sector.frame());
            let parent_frame = ngon_frame.or(primary_sector);

            let mut candidates = Vec::with_capacity(3);
            let with_color = format!("models/{trimmed}{color:02}.4ds");
            candidates.push(with_color);
            let with_zero = format!("models/{trimmed}00.4ds");
            if !candidates
                .iter()
                .any(|c| c.eq_ignore_ascii_case(&with_zero))
            {
                candidates.push(with_zero);
            }
            let plain = format!("models/{trimmed}.4ds");
            if !candidates.iter().any(|c| c.eq_ignore_ascii_case(&plain)) {
                candidates.push(plain);
            }

            let mut opened_model: Option<ModelKey> = None;
            for candidate in &candidates {
                if self
                    .installation
                    .read_optional(candidate)
                    .ok()
                    .flatten()
                    .is_none()
                {
                    continue;
                }
                let Ok(model) = self.arena.create_model() else {
                    break;
                };
                let input_name = weapon_open_input_name(candidate);
                match self
                    .arena
                    .open_original_static_model(model, &self.installation, &input_name)
                {
                    Ok(_content) => {
                        opened_model = Some(model);
                        break;
                    }
                    Err(mut failure) => {
                        let _ = self
                            .arena
                            .transfer_shared_model_content(&mut failure.partial);
                        let _ = self.arena.close(model);
                        let _ = self.arena.release(model.root());
                    }
                }
            }

            self.gameplay_tick.carcyclopedia_car_key = Some(desired_key);
            if let Some(model) = opened_model {
                if let Some(tf) = ngon_frame {
                    if self.gameplay_tick.carcyclopedia_turntable_saved.is_none()
                        && self.arena.frame(tf).is_ok()
                    {
                        let orig_on = u32::from(self.arena.graph.frame_is_on(tf).unwrap_or(true));
                        let orig_parent = self.arena.links(tf).ok().and_then(|links| links.parent);
                        let orig_rot = self.arena.graph.frame_rotation(tf).unwrap_or(SQuat {
                            wxyz: [1.0, 0.0, 0.0, 0.0],
                        });
                        self.gameplay_tick.carcyclopedia_turntable_saved = Some((
                            tf,
                            SavedFrameState {
                                frame: tf,
                                orig_on,
                                orig_parent,
                            },
                            orig_rot,
                        ));
                        let _ = self.arena.set_frame_on(tf, 1);
                        let _ = self.arena.update_frame(tf);
                    }
                }

                let root = model.root();
                let _ = self.arena.link_frame(root, parent_frame, 0);
                let _ = self.arena.set_frame_position(root, [0.0, -0.01, 0.0]);
                let _ = self.arena.set_frame_on(root, 1);
                self.gameplay_tick.carcyclopedia_car_model = Some(model);
            }
        }

        let Some(model) = self.gameplay_tick.carcyclopedia_car_model else {
            return false;
        };
        let root = model.root();
        if self.arena.frame(root).is_err() {
            self.detach_carcyclopedia_car_model();
            return false;
        }
        let yaw = if yaw_rad.is_finite() { yaw_rad } else { 0.0 };
        let _ = self.arena.set_frame_position(root, [0.0, -0.01, 0.0]);
        if let Ok(rot) = SQuat::try_make_axis_angle_reduced([0.0, 1.0, 0.0], yaw) {
            let _ = self.arena.graph.assign_rotation(root, rot);
        }
        let _ = self.arena.set_frame_on(root, 1);
        let _ = self.arena.update_frame(root);
        true
    }

    // ========================================================================
    // Milestone 42 Part B2: 3D Car Deformation, Punctured Tires, Glass Shatter
    // & Facial/Jaw Lip-Sync Morphing (strict zero-leak restoration)
    // ========================================================================

    fn handle_car_crash_m42(
        &mut self,
        car_frame: FrameKey,
        speed_drop: f32,
        coll_res: Option<super::VehicleCollisionResolution>,
    ) {
        let intensity = (speed_drop / 12.0).clamp(0.15, 1.0);
        self.gameplay_tick.crash_audio_intensity = self
            .gameplay_tick
            .crash_audio_intensity
            .max((speed_drop / 12.0).clamp(0.2, 1.0));
        let yaw = self.gameplay_tick.player_yaw;
        let (sin_y, cos_y) = yaw.sin_cos();
        let fwd_xz = [sin_y, cos_y];
        let right_xz = [cos_y, -sin_y];
        let car_pos = self
            .arena
            .frame_world_position(car_frame)
            .unwrap_or_else(|_| self.game_inline.player_pos());
        let reversing = self.gameplay_tick.car_gear < 0 || self.gameplay_tick.car_speed_mps < -0.25;

        let (car_local_impact, car_local_inward, world_impact, world_inward, has_explicit_hit) =
            if let Some(normal_xz) = coll_res.and_then(|c| c.impact_normal_xz) {
                let w_in = sanitize_direction([normal_xz[0], 0.0, normal_xz[1]]);
                let loc_x = normal_xz[0] * right_xz[0] + normal_xz[1] * right_xz[1];
                let loc_z = normal_xz[0] * fwd_xz[0] + normal_xz[1] * fwd_xz[1];
                let l_in = sanitize_direction([loc_x, 0.0, loc_z]);
                let has_pt = coll_res
                    .and_then(|c| c.impact_point)
                    .is_some_and(|p| p.iter().all(|v| v.is_finite()));
                let w_pt = coll_res.and_then(|c| c.impact_point).unwrap_or_else(|| {
                    let reach = (l_in[2].abs() * 1.95 + l_in[0].abs() * 0.85).max(0.85);
                    flush_vec3([
                        car_pos[0] - w_in[0] * reach,
                        car_pos[1] + 0.55,
                        car_pos[2] - w_in[2] * reach,
                    ])
                });
                let l_pt = self
                    .arena
                    .world_matrix(car_frame)
                    .map(|m| world_point_to_matrix_local(&m, w_pt))
                    .unwrap_or([
                        flush_pc24(-l_in[0] * 0.85),
                        0.55,
                        flush_pc24(-l_in[2] * 1.95),
                    ]);
                (l_pt, l_in, w_pt, w_in, has_pt)
            } else if reversing {
                let l_pt = [0.0, 0.55, -1.95];
                let l_in = [0.0, 0.0, 1.0];
                let w_in = sanitize_direction([fwd_xz[0], 0.0, fwd_xz[1]]);
                let w_pt = flush_vec3([
                    car_pos[0] - fwd_xz[0] * 1.95,
                    car_pos[1] + 0.55,
                    car_pos[2] - fwd_xz[1] * 1.95,
                ]);
                (l_pt, l_in, w_pt, w_in, false)
            } else {
                let l_pt = [0.0, 0.55, 1.95];
                let l_in = [0.0, 0.0, -1.0];
                let w_in = sanitize_direction([-fwd_xz[0], 0.0, -fwd_xz[1]]);
                let w_pt = flush_vec3([
                    car_pos[0] + fwd_xz[0] * 1.95,
                    car_pos[1] + 0.55,
                    car_pos[2] + fwd_xz[1] * 1.95,
                ]);
                (l_pt, l_in, w_pt, w_in, false)
            };

        // 1. Real 3D car body vertex deformation + metal-scrape sparks.
        self.deform_car_body_meshes(
            car_frame,
            car_local_impact,
            car_local_inward,
            world_impact,
            world_inward,
            has_explicit_hit,
            intensity,
            None,
        );
        let world_outward = sanitize_direction([-world_inward[0], 0.25, -world_inward[2]]);
        self.emit_crash_metal_sparks(world_impact, world_outward, 7);

        // 2. Heavy crash tire puncture (`speed_drop > 9.5` or `car_health < 35.0`).
        if speed_drop > 9.5 || self.gameplay_tick.combat.car_health < 35.0 {
            let car_pw = self.gameplay_tick.punctured_wheels_for_car(car_frame);
            let flat_slot = if car_local_impact[0] > 0.08 || car_local_inward[0] < -0.15 {
                1 // FR
            } else if car_local_impact[0] < -0.08 || car_local_inward[0] > 0.15 || !car_pw[0] {
                0 // FL
            } else {
                1 // FR
            };
            self.gameplay_tick.set_wheel_punctured(car_frame, flat_slot);
            self.tuck_punctured_wheel_slot_under_car(car_frame, flat_slot);
        }

        // 3. Heavy crash windshield / nearest intact glass frame shatter (`speed_drop > 6.5`).
        if speed_drop > 6.5 {
            self.shatter_car_windshield_or_nearest_glass(car_frame, world_impact, world_outward);
        }
        self.detach_crash_parts(car_frame, world_impact, speed_drop);
    }

    #[allow(clippy::too_many_arguments)]
    fn deform_car_body_meshes(
        &mut self,
        car_frame: FrameKey,
        car_local_impact: [f32; 3],
        car_local_inward: [f32; 3],
        world_impact: [f32; 3],
        world_inward: [f32; 3],
        has_explicit_hit_point: bool,
        intensity: f32,
        saved_seed: Option<u32>,
    ) {
        let radius = (0.70 + intensity * 0.75).clamp(0.70, 1.45);
        let mut body_meshes: Vec<FrameKey> = Vec::new();
        let player = self.resolve_gameplay_player_frame(self.resolve_gameplay_player_actor());
        let mut stack: Vec<FrameKey> = vec![car_frame];
        let mut visited = 0usize;
        while let Some(key) = stack.pop() {
            if visited >= MAX_LOOKUP_VISITS {
                break;
            }
            visited += 1;
            let name = actor_frame_name(&self.arena, key);
            if key != car_frame
                && (Some(key) == player || is_wheel_frame_name(name) || self.is_vehicle_glass(key))
            {
                continue;
            }
            if self
                .arena
                .state(key)
                .is_ok_and(|st| st.kind == FrameKind::Mesh)
            {
                body_meshes.push(key);
            }
            if let Ok(links) = self.arena.links(key) {
                let mut child = links.child;
                while let Some(c) = child {
                    stack.push(c);
                    child = self.arena.links(c).ok().and_then(|l| l.next);
                }
            }
        }
        if body_meshes.is_empty() {
            return;
        }

        // Pre-resolve `(mesh_frame, level_key, num_vertices, mesh_world_matrix)` so we
        // can lock/deform cleanly without overlapping arena borrows.
        let mut targets: Vec<(
            FrameKey,
            MeshLevelKey,
            usize,
            crate::native_transform::SMatrix,
        )> = Vec::new();
        let mut seen_levels: Vec<MeshLevelKey> = Vec::new();
        for mesh_frame in body_meshes {
            let Some(object) = self.arena.frame_object_resources(mesh_frame).ok().flatten() else {
                continue;
            };
            let level_info = {
                let Some(res) = self.arena.loaded_visual_resources() else {
                    break;
                };
                let Ok(obj) = res.objects().object(object) else {
                    continue;
                };
                let Some(mesh_key) = obj.mesh else {
                    continue;
                };
                let Ok(mesh_obj) = res.objects().managed().resources().mesh_object(mesh_key) else {
                    continue;
                };
                let Some(level_key) = mesh_obj.levels[0] else {
                    continue;
                };
                let Ok(level) = res.objects().managed().resources().mesh_level(level_key) else {
                    continue;
                };
                // Never dent a level owned by a different instance too.
                if level.num_vertices == 0
                    || mesh_obj.references > 1
                    || level.references.saturating_sub(level.external_references()) > 1
                {
                    continue;
                }
                Some((level_key, level.num_vertices as usize))
            };
            let Some((level_key, num_vertices)) = level_info else {
                continue;
            };
            if seen_levels.contains(&level_key) {
                continue;
            }
            seen_levels.push(level_key);
            let Ok(world_mat) = self.arena.world_matrix(mesh_frame) else {
                continue;
            };
            targets.push((mesh_frame, level_key, num_vertices, world_mat));
        }
        if targets.is_empty() {
            return;
        }

        let car_world = self.arena.world_matrix(car_frame).ok();
        let Some(res) = self.arena.loaded_visual_resources_mut() else {
            return;
        };

        // Ensure pristine vertex backups exist for every target level and compute an
        // aggregate car-local AABB when no explicit static/traffic contact point exists.
        let mut car_min = [f32::INFINITY; 3];
        let mut car_max = [f32::NEG_INFINITY; 3];
        let mut locked_any = false;
        for &(_mesh_frame, level_key, num_vertices, ref mesh_world) in &targets {
            if !res.game_lock_level_vertices(level_key, 0).unwrap_or(false) {
                continue;
            }
            locked_any = true;
            let Ok(window) = res.game_level_vertex_window(level_key) else {
                continue;
            };
            let orig_verts =
                self.gameplay_tick
                    .vehicle_deform_backup
                    .get_or_insert_with(level_key, || {
                        let mut snap = Vec::with_capacity(num_vertices);
                        for i in 0..num_vertices {
                            let pos = res
                                .game_vertex_position_normal(window, i)
                                .map(|[p, _]| p)
                                .unwrap_or([0.0, 0.0, 0.0]);
                            snap.push(pos);
                        }
                        snap
                    });
            if !has_explicit_hit_point {
                for &v in orig_verts.iter() {
                    let w = mesh_world.transform_point(v);
                    let cl = car_world
                        .as_ref()
                        .map(|cm| world_point_to_matrix_local(cm, w))
                        .unwrap_or(v);
                    for a in 0..3 {
                        if cl[a].is_finite() {
                            if cl[a] < car_min[a] {
                                car_min[a] = cl[a];
                            }
                            if cl[a] > car_max[a] {
                                car_max[a] = cl[a];
                            }
                        }
                    }
                }
            }
        }

        // Resolve the effective world impact point (clamping to the car body's real
        // extent when no explicit static/traffic contact point was reported).
        let effective_world_impact = if !has_explicit_hit_point
            && car_min.iter().all(|v| v.is_finite())
            && car_max.iter().all(|v| v.is_finite())
        {
            let mid = [
                (car_min[0] + car_max[0]) * 0.5,
                (car_min[1] + car_max[1]) * 0.5,
                (car_min[2] + car_max[2]) * 0.5,
            ];
            let local_pt = if car_local_inward[2] < -0.5 {
                [mid[0], mid[1], car_max[2]]
            } else if car_local_inward[2] > 0.5 {
                [mid[0], mid[1], car_min[2]]
            } else if car_local_inward[0] < -0.5 {
                [car_max[0], mid[1], mid[2]]
            } else if car_local_inward[0] > 0.5 {
                [car_min[0], mid[1], mid[2]]
            } else {
                car_local_impact
            };
            car_world
                .as_ref()
                .map(|cm| cm.transform_point(local_pt))
                .unwrap_or(world_impact)
        } else {
            world_impact
        };

        let crash_salt =
            saved_seed.unwrap_or_else(|| (self.gameplay_tick.tick_count as u32).wrapping_add(1));
        for &(_mesh_frame, level_key, num_vertices, ref mesh_world) in &targets {
            let Some(orig_verts) = self.gameplay_tick.vehicle_deform_backup.get(level_key) else {
                continue;
            };
            if orig_verts.len() < num_vertices {
                continue;
            }
            let Ok(window) = res.game_level_vertex_window(level_key) else {
                continue;
            };
            let local_impact = world_point_to_matrix_local(mesh_world, effective_world_impact);
            let local_inward = world_dir_to_matrix_local(mesh_world, world_inward);

            for (i, &orig) in orig_verts.iter().take(num_vertices).enumerate() {
                let Ok([cur, _]) = res.game_vertex_position_normal(window, i) else {
                    continue;
                };
                let dx = cur[0] - local_impact[0];
                let dy = cur[1] - local_impact[1];
                let dz = cur[2] - local_impact[2];
                let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                if !dist.is_finite() || dist >= radius {
                    continue;
                }
                let t = (1.0 - dist / radius).clamp(0.0, 1.0);
                let falloff = t * t;
                let base_push = (0.07 + intensity * 0.16) * falloff;
                let crease_scale = 1.0 + 0.25 * deform_hash_signed(i, crash_salt);
                let push = base_push * crease_scale;
                let jitter_amp = 0.025 * intensity * falloff;
                let cand = [
                    cur[0]
                        + local_inward[0] * push
                        + deform_hash_signed(i, crash_salt.wrapping_add(1)) * jitter_amp,
                    cur[1]
                        + local_inward[1] * push
                        + deform_hash_signed(i, crash_salt.wrapping_add(2)) * jitter_amp,
                    cur[2]
                        + local_inward[2] * push
                        + deform_hash_signed(i, crash_salt.wrapping_add(3)) * jitter_amp,
                ];
                let ox = cand[0] - orig[0];
                let oy = cand[1] - orig[1];
                let oz = cand[2] - orig[2];
                let total_disp = (ox * ox + oy * oy + oz * oz).sqrt();
                let next = if total_disp.is_finite() && total_disp > VEHICLE_DEFORM_MAX_DISP_M {
                    let s = VEHICLE_DEFORM_MAX_DISP_M / total_disp;
                    [
                        flush_pc24(orig[0] + ox * s),
                        flush_pc24(orig[1] + oy * s),
                        flush_pc24(orig[2] + oz * s),
                    ]
                } else {
                    flush_vec3(cand)
                };
                let _ = res.game_write_vertex_word(window, i, 0, next[0]);
                let _ = res.game_write_vertex_word(window, i, 1, next[1]);
                let _ = res.game_write_vertex_word(window, i, 2, next[2]);
            }
        }

        if locked_any {
            let _ = res.game_unlock_frame_buffers();
            if saved_seed.is_none() {
                if let Some(matrix) = car_world {
                    self.record_vehicle_dent(
                        car_frame,
                        crate::binary_savegame::BinaryVehicleDent {
                            local_point: world_point_to_matrix_local(
                                &matrix,
                                effective_world_impact,
                            ),
                            local_inward: world_dir_to_matrix_local(&matrix, world_inward),
                            intensity,
                            seed: crash_salt,
                        },
                    );
                }
            }
        }
    }

    fn emit_crash_metal_sparks(
        &mut self,
        world_point: [f32; 3],
        world_outward: [f32; 3],
        count: usize,
    ) {
        if !world_point.iter().all(|v| v.is_finite()) {
            return;
        }
        let out = sanitize_direction(world_outward);
        let right = sanitize_direction([out[2], 0.0, -out[0]]);
        let seed_base = (self.gameplay_tick.tick_count as u32).wrapping_add(17);
        for i in 0..count {
            let h0 = deform_hash_signed(i, seed_base);
            let h1 = deform_hash_signed(i, seed_base.wrapping_add(3));
            let h2 = deform_hash_signed(i, seed_base.wrapping_add(7));
            let speed_out = 2.2 + (h0 * 0.5 + 0.5) * 3.8;
            let speed_lat = h1 * 2.6;
            let speed_up = 1.4 + (h2 * 0.5 + 0.5) * 2.8;
            let vel = flush_vec3([
                out[0] * speed_out + right[0] * speed_lat,
                out[1] * speed_out + speed_up,
                out[2] * speed_out + right[2] * speed_lat,
            ]);
            let life_ms = 240 + ((i as u32 * 37 + seed_base) % 180);
            let sparks = &mut self.gameplay_tick.ballistics_fx.sparks;
            while sparks.len() >= MAX_IMPACT_SPARKS {
                sparks.remove(0);
            }
            sparks.push(ImpactSpark {
                x_norm: 0.5,
                y_norm: 0.5,
                vx_norm: flush_pc24(h1 * 0.25),
                vy_norm: flush_pc24(-0.12 - (h2 * 0.5 + 0.5) * 0.18),
                age_ms: 0,
                life_ms,
                world_pos: Some(flush_vec3(world_point)),
                world_vel: Some(vel),
            });
        }
    }

    fn restore_vehicle_deform_backups(&mut self) {
        let mut backups = std::mem::take(&mut self.gameplay_tick.vehicle_deform_backup);
        if backups.is_empty() {
            return;
        }
        let Some(res) = self.arena.loaded_visual_resources_mut() else {
            return;
        };
        let mut locked_any = false;
        for (level_key, orig_positions) in backups.drain_all() {
            if !res.game_lock_level_vertices(level_key, 0).unwrap_or(false) {
                continue;
            }
            locked_any = true;
            let Ok(window) = res.game_level_vertex_window(level_key) else {
                continue;
            };
            for (i, pos) in orig_positions.into_iter().enumerate() {
                let _ = res.game_write_vertex_word(window, i, 0, pos[0]);
                let _ = res.game_write_vertex_word(window, i, 1, pos[1]);
                let _ = res.game_write_vertex_word(window, i, 2, pos[2]);
            }
        }
        if locked_any {
            let _ = res.game_unlock_frame_buffers();
        }
    }

    fn tuck_punctured_wheel_frame(&mut self, wheel: FrameKey) {
        if self.arena.frame(wheel).is_err() {
            return;
        }
        let orig_local = if let Some(&(_, saved)) = self
            .gameplay_tick
            .saved_wheel_local_positions
            .iter()
            .find(|&&(f, _)| f == wheel)
        {
            saved
        } else {
            let cur = self.resting_wheel_position(wheel).unwrap_or_default();
            self.gameplay_tick
                .saved_wheel_local_positions
                .push((wheel, cur));
            cur
        };
        let tucked = [
            orig_local[0],
            flush_pc24(orig_local[1] + PUNCTURED_WHEEL_TUCK_Y_M),
            orig_local[2],
        ];
        let _ = self.arena.set_frame_position(wheel, tucked);
        let _ = self.arena.update_frame(wheel);
    }

    fn tuck_punctured_wheel_slot_under_car(&mut self, car_frame: FrameKey, slot: usize) {
        let wheels = collect_car_wheel_frames(&self.arena, car_frame);
        let candidates: Vec<(FrameKey, bool)> = wheels
            .front
            .into_iter()
            .map(|f| (f, true))
            .chain(wheels.rear.into_iter().map(|f| (f, false)))
            .collect();
        for (wheel, is_front) in candidates {
            if classify_wheel_slot_for_frame(&self.arena, wheel, Some(is_front)) == Some(slot) {
                self.tuck_punctured_wheel_frame(wheel);
            }
        }
    }

    fn restore_punctured_wheels(&mut self) {
        let saved = std::mem::take(&mut self.gameplay_tick.saved_wheel_local_positions);
        for (frame, orig_pos) in saved {
            if self.arena.frame(frame).is_ok() {
                let _ = self.arena.set_frame_position(frame, orig_pos);
                let _ = self.arena.update_frame(frame);
            }
        }
        self.gameplay_tick.punctured_wheels_by_car.clear();
        self.gameplay_tick.punctured_wheel_spark_positions.clear();
    }

    fn shatter_car_windshield_or_nearest_glass(
        &mut self,
        car_frame: FrameKey,
        world_impact: [f32; 3],
        world_outward: [f32; 3],
    ) {
        let mut glass_frames: Vec<FrameKey> = Vec::new();
        let mut stack: Vec<FrameKey> = Vec::new();
        if let Ok(links) = self.arena.links(car_frame) {
            let mut child = links.child;
            while let Some(c) = child {
                stack.push(c);
                child = self.arena.links(c).ok().and_then(|l| l.next);
            }
        }
        let mut visited = 0usize;
        while let Some(key) = stack.pop() {
            if visited >= MAX_LOOKUP_VISITS {
                break;
            }
            visited += 1;
            if self.is_vehicle_glass(key)
                && self.arena.graph.frame_is_on(key).unwrap_or(false)
                && !self
                    .gameplay_tick
                    .shattered_glass_frames
                    .iter()
                    .any(|&(f, _)| f == key)
            {
                glass_frames.push(key);
            }
            if let Ok(links) = self.arena.links(key) {
                let mut child = links.child;
                while let Some(c) = child {
                    stack.push(c);
                    child = self.arena.links(c).ok().and_then(|l| l.next);
                }
            }
        }
        if glass_frames.is_empty() {
            return;
        }
        // Prefer front windshield (`WINDOW_F` / `WINDS*`), otherwise nearest intact glass child.
        let chosen = glass_frames
            .iter()
            .copied()
            .find(|&f| is_windshield_frame_name(actor_frame_name(&self.arena, f)))
            .or_else(|| {
                let mut best: Option<(FrameKey, f32)> = None;
                for &f in &glass_frames {
                    let pos = self.arena.frame_world_position(f).unwrap_or(world_impact);
                    let dx = pos[0] - world_impact[0];
                    let dy = pos[1] - world_impact[1];
                    let dz = pos[2] - world_impact[2];
                    let d_sq = dx * dx + dy * dy + dz * dz;
                    if best.is_none_or(|(_, bd)| d_sq < bd) {
                        best = Some((f, d_sq));
                    }
                }
                best.map(|(f, _)| f)
            });
        if let Some(target) = chosen {
            let _ = self.shatter_glass_frame(target, world_outward);
        }
    }

    fn shatter_glass_frame(&mut self, frame: FrameKey, burst_dir: [f32; 3]) -> bool {
        let shattered = self.shatter_glass_visual(frame, burst_dir);
        if shattered {
            self.gameplay_tick.pending_glass_shatter_sfx = true;
        }
        shattered
    }

    fn shatter_glass_visual(&mut self, frame: FrameKey, burst_dir: [f32; 3]) -> bool {
        if self.arena.frame(frame).is_err() {
            return false;
        }
        if self
            .gameplay_tick
            .shattered_glass_frames
            .iter()
            .any(|&(f, _)| f == frame)
        {
            return false;
        }
        let orig_on = u32::from(self.arena.graph.frame_is_on(frame).unwrap_or(false));
        if orig_on == 0 {
            return false;
        }
        self.gameplay_tick
            .shattered_glass_frames
            .push((frame, orig_on));
        let _ = self.arena.set_frame_on(frame, 0);

        let origin = self
            .arena
            .frame_world_position(frame)
            .ok()
            .filter(|p| p.iter().all(|v| v.is_finite()))
            .unwrap_or_else(|| self.game_inline.player_pos());
        let dir = sanitize_direction(burst_dir);
        let right = sanitize_direction([dir[2], 0.0, -dir[0]]);
        let seed_base = (self.gameplay_tick.tick_count as u32)
            .wrapping_mul(31)
            .wrapping_add(frame.0);

        for i in 0..GLASS_SHATTER_SHARD_COUNT {
            let h0 = deform_hash_signed(i, seed_base);
            let h1 = deform_hash_signed(i, seed_base.wrapping_add(5));
            let h2 = deform_hash_signed(i, seed_base.wrapping_add(11));
            let h3 = deform_hash_signed(i, seed_base.wrapping_add(19));

            let pos = flush_vec3([
                origin[0] + right[0] * (h0 * 0.22) + dir[0] * 0.05,
                origin[1] + h1 * 0.16,
                origin[2] + right[2] * (h0 * 0.22) + dir[2] * 0.05,
            ]);
            let fwd_spd = 1.4 + (h2 * 0.5 + 0.5) * 3.2;
            let lat_spd = h0 * 2.4;
            let up_spd = 0.8 + (h1 * 0.5 + 0.5) * 2.6;
            let vel = flush_vec3([
                dir[0] * fwd_spd + right[0] * lat_spd,
                dir[1] * fwd_spd + up_spd,
                dir[2] * fwd_spd + right[2] * lat_spd,
            ]);
            let rot_angle = wrap_angle((h0 + 1.0) * PI);
            let rot_vel = flush_pc24(if h3 >= 0.0 {
                4.5 + h3 * 9.0
            } else {
                -4.5 + h3 * 9.0
            });
            let half_size = flush_pc24(0.03 + (h2 * 0.5 + 0.5) * 0.06);
            let lifetime_ms = 1200 + ((i as u32 * 53 + seed_base) % 1001);

            let shards = &mut self.gameplay_tick.glass_shards;
            while shards.len() >= MAX_GLASS_SHARDS {
                shards.remove(0);
            }
            shards.push(GlassShardParticle {
                pos,
                vel,
                rot_angle,
                rot_vel,
                half_size,
                age_ms: 0,
                lifetime_ms,
            });
        }
        true
    }

    fn tick_glass_shards(&mut self, dt_ms: u32, dt_sec: f32, fallback_ground_y: f32) {
        if self.gameplay_tick.glass_shards.is_empty() {
            return;
        }
        let collision = &self.collision;
        let fallback_y = finite_or_zero(fallback_ground_y);
        self.gameplay_tick.glass_shards.retain_mut(|shard| {
            shard.age_ms = shard.age_ms.saturating_add(dt_ms);
            if shard.age_ms >= shard.lifetime_ms {
                return false;
            }
            shard.vel[1] = flush_pc24(shard.vel[1] + GLASS_SHARD_GRAVITY_MPS2 * dt_sec);
            shard.pos[0] = flush_pc24(shard.pos[0] + shard.vel[0] * dt_sec);
            shard.pos[1] = flush_pc24(shard.pos[1] + shard.vel[1] * dt_sec);
            shard.pos[2] = flush_pc24(shard.pos[2] + shard.vel[2] * dt_sec);
            shard.rot_angle = wrap_angle(shard.rot_angle + shard.rot_vel * dt_sec);

            if shard.vel[1] < 0.0 {
                let ground_y =
                    query_ground_hit_y_in_collision(collision, shard.pos).unwrap_or(fallback_y);
                let floor_y = flush_pc24(ground_y + 0.02);
                if shard.pos[1] < floor_y {
                    shard.pos[1] = floor_y;
                    if shard.vel[1] < -0.35 {
                        shard.vel[1] = flush_pc24(-shard.vel[1] * 0.35);
                        shard.vel[0] = flush_pc24(shard.vel[0] * 0.65);
                        shard.vel[2] = flush_pc24(shard.vel[2] * 0.65);
                        shard.rot_vel = flush_pc24(shard.rot_vel * 0.60);
                    } else {
                        shard.vel = [
                            flush_pc24(shard.vel[0] * 0.50),
                            0.0,
                            flush_pc24(shard.vel[2] * 0.50),
                        ];
                        shard.rot_vel = flush_pc24(shard.rot_vel * 0.40);
                    }
                }
            }
            true
        });
    }

    fn restore_shattered_glass_frames(&mut self) {
        let frames = std::mem::take(&mut self.gameplay_tick.shattered_glass_frames);
        for (frame, orig_on) in frames {
            if self.arena.frame(frame).is_ok() {
                let _ = self.arena.set_frame_on(frame, orig_on);
            }
        }
        self.gameplay_tick.glass_shards.clear();
        self.gameplay_tick.pending_glass_shatter_sfx = false;
    }

    pub(super) fn live_vehicle_frames(&self) -> Vec<FrameKey> {
        // Some live vehicles (in particular dedicated roadblocks) have no
        // scene car actor. The blast and projectile passes use this same set.
        let mut car_frames: Vec<FrameKey> = Vec::new();
        if let Some(car_actor) = self.gameplay_tick.in_car {
            if let Some(cf) = self.resolve_live_actor_frame(car_actor) {
                car_frames.push(cf);
            }
        }
        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            for source in [
                ActorSource::Primary,
                ActorSource::Static,
                ActorSource::Active,
            ] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    let Ok(st) = world.state(actor) else {
                        continue;
                    };
                    if !matches!(
                        st.vtable,
                        ActorVtable::Car | ActorVtable::CarEx | ActorVtable::TrafficCar
                    ) {
                        continue;
                    }
                    if let Some(frame_ref) = st.frame {
                        let key = FrameKey(frame_ref.identity());
                        // A pooled car can also be present in an actor source.
                        // A hidden slot must not stop projectiles or a blast.
                        if !self.city_traffic_visible()
                            && self
                                .gameplay_tick
                                .city_tick
                                .traffic_cars
                                .iter()
                                .any(|c| c.car_actor == Some(actor) && c.frame == key)
                            && !self.arena.graph.frame_is_on(key).unwrap_or(false)
                        {
                            continue;
                        }
                        if self.arena.lookup_reference(key) == frame_ref
                            && self.arena.frame(key).is_ok()
                            && !car_frames.contains(&key)
                        {
                            car_frames.push(key);
                        }
                    }
                }
            }
        }
        for frame in self
            .visible_traffic_cars()
            .iter()
            .map(|car| car.frame)
            .chain(self.gameplay_tick.race_opponents().map(|car| car.frame))
            .chain(self.parked_collision_cars().map(|car| car.frame))
            .chain(self.gameplay_tick.police_roadblock_frames())
        {
            if self.arena.frame(frame).is_ok() && !car_frames.contains(&frame) {
                car_frames.push(frame);
            }
        }
        for &(_, actor, frame) in &self.gameplay_tick.city_tick.commandeered_traffic_cars {
            if self.resolve_live_actor_frame(actor) == Some(frame) && !car_frames.contains(&frame) {
                car_frames.push(frame);
            }
        }

        car_frames.retain(|&frame| self.arena.graph.frame_is_on(frame).unwrap_or(false));
        car_frames
    }

    fn handle_gunfire_vehicle_and_glass_hits(
        &mut self,
        shot: &destruction::PlayerGunshot,
        active_slot: usize,
    ) -> Result<(), String> {
        let muzzle_pos = shot.muzzle;
        let impact_pos = shot.end;
        let aim_dir = shot.aim_dir;
        let wheel_dist_sq_max = GUNFIRE_WHEEL_PUNCTURE_DIST_M * GUNFIRE_WHEEL_PUNCTURE_DIST_M;
        let glass_dist_sq_max = GUNFIRE_GLASS_SHATTER_DIST_M * GUNFIRE_GLASS_SHATTER_DIST_M;
        if let Some(frame) = shot.vehicle {
            let damage = match active_slot {
                crate::combat_gameplay::SLOT_PUMP_SHOTGUN => 22.0,
                crate::combat_gameplay::SLOT_THOMPSON_1928 => 8.0,
                _ => 12.0,
            };
            self.damage_vehicle_on_shot(frame, muzzle_pos, impact_pos, damage)?;
        }
        let mut hit_wheels: Vec<(FrameKey, FrameKey, usize, [f32; 3])> = Vec::new();
        let mut best_glass: Option<(FrameKey, f32)> = None;

        for &car_frame in &shot.cars {
            if shot.vehicle.is_some_and(|hit| hit.root() != car_frame) {
                continue;
            }
            // Quick coarse check against car root before walking child hierarchy.
            if let Ok(cpos) = self.arena.frame_world_position(car_frame) {
                if point_to_segment_dist_sq(cpos, muzzle_pos, impact_pos) > 25.0 {
                    continue;
                }
            }
            let mut stack: Vec<FrameKey> = Vec::new();
            if let Ok(links) = self.arena.links(car_frame) {
                let mut child = links.child;
                while let Some(c) = child {
                    stack.push(c);
                    child = self.arena.links(c).ok().and_then(|l| l.next);
                }
            }
            let mut visited = 0usize;
            while let Some(key) = stack.pop() {
                if visited >= MAX_LOOKUP_VISITS {
                    break;
                }
                visited += 1;
                if let Some(slot) = classify_wheel_slot_for_frame(&self.arena, key, None) {
                    if let Ok(wpos) = self.arena.frame_world_position(key) {
                        if point_to_segment_dist_sq(wpos, muzzle_pos, impact_pos)
                            <= wheel_dist_sq_max
                        {
                            hit_wheels.push((car_frame, key, slot, wpos));
                        }
                    }
                } else {
                    if self.is_vehicle_glass(key)
                        && self.arena.graph.frame_is_on(key).unwrap_or(false)
                        && !self
                            .gameplay_tick
                            .shattered_glass_frames
                            .iter()
                            .any(|&(f, _)| f == key)
                    {
                        if let Ok(gpos) = self.arena.frame_world_position(key) {
                            let d_sq = point_to_segment_dist_sq(gpos, muzzle_pos, impact_pos);
                            if d_sq <= glass_dist_sq_max
                                && best_glass.is_none_or(|(_, bd)| d_sq < bd)
                            {
                                best_glass = Some((key, d_sq));
                            }
                        }
                    }
                }
                if let Ok(links) = self.arena.links(key) {
                    let mut child = links.child;
                    while let Some(c) = child {
                        stack.push(c);
                        child = self.arena.links(c).ok().and_then(|l| l.next);
                    }
                }
            }
        }

        // Skip car subtrees here. Otherwise a window on a second car could
        // be selected again as scene glass despite the nearer car blocking it.
        if let Ok(Some(scene_key)) = self.scene() {
            let mut stack: Vec<FrameKey> = vec![scene_key.root()];
            if let Ok(scene) = self.arena.scene(scene_key) {
                for &sector in &scene.sectors {
                    stack.push(sector.frame());
                }
            }
            let mut visited = 0usize;
            while let Some(key) = stack.pop() {
                if visited >= MAX_LOOKUP_VISITS {
                    break;
                }
                visited += 1;
                if shot.cars.contains(&key) {
                    continue;
                }
                let name = actor_frame_name(&self.arena, key);
                if is_glass_frame_name(name)
                    && self.arena.graph.frame_is_on(key).unwrap_or(false)
                    && !self
                        .gameplay_tick
                        .shattered_glass_frames
                        .iter()
                        .any(|&(f, _)| f == key)
                {
                    if let Ok(gpos) = self.arena.frame_world_position(key) {
                        let d_sq = point_to_segment_dist_sq(gpos, muzzle_pos, impact_pos);
                        if d_sq <= glass_dist_sq_max && best_glass.is_none_or(|(_, bd)| d_sq < bd) {
                            best_glass = Some((key, d_sq));
                        }
                    }
                }
                if let Ok(links) = self.arena.links(key) {
                    let mut child = links.child;
                    while let Some(c) = child {
                        stack.push(c);
                        child = self.arena.links(c).ok().and_then(|l| l.next);
                    }
                }
            }
        }

        for (car_frame, wheel_frame, slot, wpos) in hit_wheels {
            self.gameplay_tick.set_wheel_punctured(car_frame, slot);
            self.tuck_punctured_wheel_frame(wheel_frame);
            let spark_out = sanitize_direction([-aim_dir[0], 0.35, -aim_dir[2]]);
            self.emit_crash_metal_sparks(wpos, spark_out, 4);
        }

        if let Some((glass_frame, _)) = best_glass {
            let _ = self.shatter_glass_frame(glass_frame, aim_dir);
        }
        Ok(())
    }

    fn tick_lip_sync(&mut self, dt_ms: u32) {
        self.reconcile_speech();
        let jaw_frame = self.gameplay_tick.lip_sync_fallback_jaw.map(|jaw| jaw.0);
        let mut allowed_faces: Vec<FrameKey> = self
            .gameplay_tick
            .active_speech
            .iter()
            .filter_map(|entry| entry.target.and_then(|r| self.speech_frame(r)))
            .filter(|&frame| {
                Some(frame) != jaw_frame
                    && self.arena.morph_level_count(frame).unwrap_or(0) > 0
                    && self.arena.morph_region_count(frame).unwrap_or(0) > 0
            })
            .collect();
        if let Some(primary_face) = self.gameplay_tick.lip_sync_face_frame {
            if !allowed_faces.contains(&primary_face) {
                allowed_faces.push(primary_face);
            }
        }

        let primary_channel = self
            .gameplay_tick
            .active_speech
            .primary()
            .map(|entry| entry.channel);
        let ended_secondary: Vec<crate::dabing::SpeechClock> = self
            .gameplay_tick
            .active_speech
            .iter()
            .filter(|entry| Some(entry.channel) != primary_channel)
            .filter(|entry| {
                entry.playback.position_ms().is_none()
                    && self
                        .gameplay_tick
                        .dabing_owner
                        .channel(entry.channel)
                        .is_ok_and(|ch| ch.state == crate::dabing::DABING_STATE_SPEAKING)
            })
            .map(speech::ActiveSpeech::clock)
            .collect();
        for sec_clock in ended_secondary {
            let mut sec_sink = ArenaDabingFaceSink {
                arena: &mut self.arena,
                allowed_faces: allowed_faces.clone(),
                jaw_frame,
                jaw_open: 0.0,
                wrote_weight: false,
            };
            self.gameplay_tick.dabing_owner.tick_with_speech(
                &self.audio,
                &mut sec_sink,
                0,
                Some(sec_clock),
            );
        }

        let clock = self.gameplay_tick.active_speech.primary_clock();
        let mut sink = ArenaDabingFaceSink {
            arena: &mut self.arena,
            allowed_faces,
            jaw_frame,
            jaw_open: 0.0,
            wrote_weight: false,
        };
        self.gameplay_tick
            .dabing_owner
            .tick_with_speech(&self.audio, &mut sink, dt_ms, clock);
        let jaw_open = sink.jaw_open;
        let wrote_weight = sink.wrote_weight;

        if let Some((jaw_frame, orig_pos, orig_rot)) = self.gameplay_tick.lip_sync_fallback_jaw {
            if self.gameplay_tick.lip_sync_fallback_ms > 0 {
                let jaw_owner = self.gameplay_tick.active_speech.iter().find(|entry| {
                    entry.target.and_then(|r| self.speech_frame(r)) == Some(jaw_frame)
                });
                self.gameplay_tick.lip_sync_fallback_ms = if let Some(active) = jaw_owner {
                    active.playback.position_ms().map_or(0, |position| {
                        active.playback.duration_ms().saturating_sub(position)
                    })
                } else if self.gameplay_tick.active_speech.is_empty() {
                    self.gameplay_tick
                        .lip_sync_fallback_ms
                        .saturating_sub(dt_ms)
                } else {
                    0
                };
                if self.gameplay_tick.lip_sync_fallback_ms == 0 {
                    if self.arena.frame(jaw_frame).is_ok() {
                        let _ = self.arena.set_frame_position(jaw_frame, orig_pos);
                        let _ = self.arena.graph.assign_rotation(jaw_frame, orig_rot);
                        let _ = self.arena.update_frame(jaw_frame);
                    }
                } else if self.arena.frame(jaw_frame).is_ok() {
                    let open = if wrote_weight {
                        jaw_open
                    } else {
                        let phase = (self.gameplay_tick.lip_sync_fallback_ms as f32) * 0.025;
                        phase.sin().mul_add(0.5, 0.5)
                    }
                    .clamp(0.0, 1.0);
                    let pos = [
                        orig_pos[0],
                        flush_pc24(orig_pos[1] - open * 0.015),
                        orig_pos[2],
                    ];
                    let rot = SQuat::try_make_axis_angle_reduced([1.0, 0.0, 0.0], open * 0.14)
                        .map(|q| orig_rot.compose(q))
                        .unwrap_or(orig_rot);
                    let _ = self.arena.set_frame_position(jaw_frame, pos);
                    let _ = self.arena.graph.assign_rotation(jaw_frame, rot);
                    let _ = self.arena.update_frame(jaw_frame);
                }
            }
        } else if self.gameplay_tick.lip_sync_fallback_ms > 0 {
            self.gameplay_tick.lip_sync_fallback_ms = self
                .gameplay_tick
                .lip_sync_fallback_ms
                .saturating_sub(dt_ms);
        }

        self.reconcile_speech();
    }

    fn reset_lip_sync_state(&mut self) {
        let active_entries = self.gameplay_tick.active_speech.drain_all();
        let face_frame = self.gameplay_tick.lip_sync_face_frame.take();
        let jaw = self.gameplay_tick.lip_sync_fallback_jaw.take();
        if !active_entries.is_empty() {
            for line in active_entries {
                self.release_active_speech_entry(line);
            }
        } else {
            let allowed_faces = face_frame.into_iter().collect();
            let mut sink = ArenaDabingFaceSink {
                arena: &mut self.arena,
                allowed_faces,
                jaw_frame: jaw.map(|jaw| jaw.0),
                jaw_open: 0.0,
                wrote_weight: false,
            };
            self.gameplay_tick
                .dabing_owner
                .recorder_close_reset(&mut sink, &self.audio);
            if let Some(frame) = face_frame {
                let regions = self.arena.morph_region_count(frame).unwrap_or(0);
                let levels = self.arena.morph_level_count(frame).unwrap_or(0);
                for r in 0..regions {
                    for l in 0..levels {
                        let _ = self.arena.set_morph_weight(frame, r as i32, l as i32, 0.0);
                    }
                }
            }
        }
        if let Some((jaw_frame, orig_pos, orig_rot)) = jaw {
            if self.arena.frame(jaw_frame).is_ok() {
                let _ = self.arena.set_frame_position(jaw_frame, orig_pos);
                let _ = self.arena.graph.assign_rotation(jaw_frame, orig_rot);
                let _ = self.arena.update_frame(jaw_frame);
            }
        }
        self.gameplay_tick.lip_sync_fallback_ms = 0;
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

    /// Synchronizes a Yellow Pete's Gunshop (`F7`) purchase into the live VM actor's
    /// [`crate::inventory_system::InventorySystem`] and re-projects the HUD inventory
    /// when a VM-owned chapter controls the player's inventory.
    pub fn sync_gunshop_purchase_to_inventory(&mut self, item_id: u16) -> Result<(), String> {
        let Some(player) = self.gameplay_tick.weapon_visual.inventory_owner else {
            return Ok(());
        };
        if self.game_inline.get_player() != Some(player) {
            return Ok(());
        }
        let Ok(catalog) = self.definition_tables.weapon_catalog() else {
            return Ok(());
        };
        let defs = catalog.inventory_defs();
        let Some(def) = defs.get(usize::from(item_id)) else {
            return Ok(());
        };
        let spec = crate::combat_gameplay::mafia_weapon_spec(item_id);
        let (loaded, spare) = match spec.map(|s| s.kind) {
            Some(
                crate::combat_gameplay::MafiaWeaponKind::Melee
                | crate::combat_gameplay::MafiaWeaponKind::Thrown,
            ) => (0i32, 0i32),
            _ => (
                if def.ammo_max > 0 {
                    def.ammo_max as i32
                } else {
                    spec.map_or(0, |s| s.mag_size as i32)
                },
                if def.spare_max > 0 {
                    def.spare_max as i32
                } else {
                    spec.map_or(0, |s| s.max_reserve as i32)
                },
            ),
        };
        let Some(loader) = self.loader.as_mut() else {
            return Ok(());
        };
        let Ok(human) = loader.content.actors.world.human_mut(player) else {
            return Ok(());
        };
        let (inventory, drops) = human.inventory_mut().script_slots_and_drops();
        let mut item = crate::inventory_system::GameItem::new(item_id, loaded, spare);
        inventory.insert_new(&mut item, Some(drops), defs);
        inventory.select_by_id(u32::from(item_id), Some(drops), defs);
        if inventory.right_hand().id == item_id && loaded > 0 {
            let hand = inventory.right_hand_mut();
            hand.ammo_loaded = hand.ammo_loaded.max(loaded);
            hand.ammo_spare = hand.ammo_spare.max(spare);
        }
        self.project_player_inventory()?;
        let _ = self.refresh_gun_shop_weapon_model(player);
        Ok(())
    }

    /// Returns the scene frame/model name of the player's currently occupied vehicle.
    pub fn active_car_model_name(&self) -> Option<String> {
        let car_actor = self.gameplay_tick.in_car?;
        let car_frame = self.resolve_live_actor_frame(car_actor)?;
        let raw = actor_frame_name(&self.arena, car_frame);
        let text = std::str::from_utf8(raw).ok()?.trim();
        if text.is_empty() {
            return None;
        }
        Some(text.to_string())
    }

    /// Returns `true` when the currently occupied vehicle has hull damage, burning
    /// status, or any punctured tires.
    pub fn active_car_needs_repair(&self) -> bool {
        if self.gameplay_tick.combat.car_health < 99.9 {
            return true;
        }
        if self.gameplay_tick.vehicle_fire_warning_ms().is_some() {
            return true;
        }
        if let Some(car_actor) = self.gameplay_tick.in_car {
            if let Some(car_frame) = self.resolve_live_actor_frame(car_actor) {
                if self
                    .gameplay_tick
                    .punctured_wheels_for_car(car_frame)
                    .iter()
                    .any(|&p| p)
                {
                    return true;
                }
            }
        }
        false
    }

    /// Repairs the player's currently occupied vehicle cleanly: restores full hull
    /// health, clears smoke/burning/detached damage state, and restores punctured
    /// wheels while preserving the current fuel level.
    pub fn repair_active_car(&mut self) {
        let prev_fuel = self.gameplay_tick.combat.car_fuel;
        let _ = self.restore_vehicle_damage();
        self.restore_punctured_wheels();
        self.gameplay_tick.combat.car_health = 100.0;
        self.gameplay_tick.combat.car_fuel = prev_fuel;
        self.gameplay_tick.engine_smoke_alpha = 0.0;
    }

    /// Collects world-space positions of any live `C_pumper` actors in the scene
    /// for gas station refueling proximity checks.
    fn collect_live_pumper_positions(&self) -> Vec<[f32; 3]> {
        let Some(loader) = self.loader.as_ref() else {
            return Vec::new();
        };
        let world = &loader.content.actors.world;
        let mut out = Vec::new();
        for source in [ActorSource::Primary, ActorSource::Static] {
            for slot in world.source(source) {
                let Some(actor) = *slot else {
                    continue;
                };
                let Ok(st) = world.state(actor) else {
                    continue;
                };
                if st.vtable != ActorVtable::Pumper {
                    continue;
                }
                let pos = self
                    .resolve_live_actor_frame(actor)
                    .and_then(|f| self.frame_world_or_local_pos(f))
                    .unwrap_or_else(|| st.pos());
                if pos.iter().all(|v| v.is_finite()) {
                    out.push(pos);
                }
            }
        }
        out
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
pub(super) mod tests {
    use super::*;
    use crate::animation_set_keys::ANIMF_ROT;
    use crate::game_camera_projection::GameCameraProjection;
    use crate::host_message_pump::HostMessagePumpMode;
    use crate::host_scene_adapters::InspectionScreen;
    use crate::indicators::{IndicatorsState, TimerClock};
    use crate::load_scene_callback::{LoadingScreenDevice, LoadingScreenFrame};
    use crate::mission_load_session::MissionOwnedCounts;
    use crate::mission_open_order::{OpenAttempt, OpenResult};
    use crate::model_loading::ModelError;
    use crate::scene_projection::SceneRenderBackend;
    use std::f32::consts::FRAC_PI_2;

    pub(super) struct TestFixture(pub(super) std::path::PathBuf);

    impl TestFixture {
        pub(super) fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "lhr-game-tick-{tag}-{}-{}",
                std::process::id(),
                crate::frame_lookup::incarnation()
            ));
            std::fs::create_dir_all(path.join("missions/mise01")).unwrap();
            std::fs::create_dir_all(path.join("Models")).unwrap();
            std::fs::create_dir_all(path.join("Anims")).unwrap();
            Self(path)
        }

        pub(super) fn write(&self, rel: &str, bytes: &[u8]) {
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
        bytes.push(0); // culling
        bytes.push(u8::try_from(name.len()).unwrap());
        bytes.extend(name);
        bytes.push(0); // properties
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
        bytes.extend(0u16.to_le_bytes()); // materials
        bytes.extend(u16::try_from(frames.len()).unwrap().to_le_bytes());
        for frame in frames {
            bytes.extend(frame);
        }
        bytes.push(0); // LoadAnimCount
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

    pub(in crate::mission_load_session) fn synthetic_5ds(bone_name: &[u8]) -> Vec<u8> {
        let mut key_words: Vec<u16> = vec![ANIMF_ROT as u16, 0, 1, 0];
        for bits in [1.0f32.to_bits(), 0u32, 0u32, 0u32] {
            key_words.push((bits & 0xffff) as u16);
            key_words.push((bits >> 16) as u16);
        }
        let mut payload = Vec::new();
        payload.extend_from_slice(&1u16.to_le_bytes()); // num_anims
        payload.extend_from_slice(&10u16.to_le_bytes()); // end_time (400 ms)
        let table = payload.len();
        payload.resize(table + 8, 0);
        let name_at = payload.len() as u32;
        payload.extend_from_slice(bone_name);
        payload.push(0);
        if !payload.len().is_multiple_of(2) {
            payload.push(0);
        }
        let keys_at = payload.len() as u32;
        for word in key_words {
            payload.extend_from_slice(&word.to_le_bytes());
        }
        payload[table..table + 4].copy_from_slice(&name_at.to_le_bytes());
        payload[table + 4..table + 8].copy_from_slice(&keys_at.to_le_bytes());

        let mut bytes = b"5DS\0".to_vec();
        bytes.extend_from_slice(&20u16.to_le_bytes());
        bytes.extend_from_slice(&[0u8; 8]);
        bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&payload);
        bytes
    }

    pub(super) fn open_gameplay_test_session(
        fixture: &TestFixture,
    ) -> (MissionLoadSession, SceneKey, CameraKey) {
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

    pub(in crate::mission_load_session) fn spawn_dummy_actor(
        session: &mut MissionLoadSession,
        scene: SceneKey,
        actor_kind: u32,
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
        session.arena.link_frame(frame, Some(primary), 0).unwrap();
        session.arena.set_frame_position(frame, pos).unwrap();
        session.arena.set_frame_direction(frame, dir, 0.0).unwrap();
        session.arena.update_frame(frame).unwrap();
        session.arena.scene_add_frame(scene, frame).unwrap();
        session.arena.release(frame).unwrap();
        let frame_ref = session.arena.lookup_reference(frame);
        session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .base_state_mut_for_test(actor)
            .frame = Some(frame_ref);
        (actor, frame)
    }

    #[test]
    fn on_foot_wasd_movement_yaw_and_camera_chase_follow() {
        let fixture = TestFixture::new("on-foot");
        let (mut session, scene, cam) = open_gameplay_test_session(&fixture);
        let (player, player_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [10.0, 0.0, 20.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        // Tick 1 with zero input snaps chase camera behind Tommy.
        let r1 = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert_eq!(r1.tick_count, 1);
        assert_eq!(r1.dt_ms, 16);
        assert!(!r1.in_car);
        assert!((r1.player_pos[0] - 10.0).abs() < 1e-4);
        assert!((r1.player_pos[2] - 20.0).abs() < 1e-4);
        assert!(r1.camera_pos[2] < 20.0, "cam_pos={:?}", r1.camera_pos);
        assert!(r1.camera_pos[1] > 1.5, "cam_pos={:?}", r1.camera_pos);

        // dt_ms clamping: 500 -> 83ms, 0 -> 1ms.
        let r_clamp_hi = session
            .tick_gameplay(500, &GameplayInputState::default())
            .unwrap();
        assert_eq!(r_clamp_hi.dt_ms, 83);
        let r_clamp_lo = session
            .tick_gameplay(0, &GameplayInputState::default())
            .unwrap();
        assert_eq!(r_clamp_lo.dt_ms, 1);

        // Walk forward (+Z) for 10 ticks @ 50ms (= 0.5s @ 1.75 m/s -> ~0.875m).
        let walk_input = GameplayInputState {
            forward: 1.0,
            ..GameplayInputState::default()
        };
        let mut last = r_clamp_lo;
        for _ in 0..10 {
            last = session.tick_gameplay(50, &walk_input).unwrap();
        }
        assert!(
            last.player_pos[2] > 20.7 && last.player_pos[2] < 21.05,
            "walked pos={:?}",
            last.player_pos
        );
        let cam_world = session.arena.frame_world_position(cam.frame()).unwrap();
        assert!(cam_world[2] < last.player_pos[2]);

        // Sprint forward (+Z) covers ~4.35 m/s (= ~2.175m over 0.5s).
        let z_before_sprint = last.player_pos[2];
        let sprint_input = GameplayInputState {
            forward: 1.0,
            sprint_or_handbrake: true,
            ..GameplayInputState::default()
        };
        for _ in 0..10 {
            last = session.tick_gameplay(50, &sprint_input).unwrap();
        }
        assert!(
            last.player_pos[2] - z_before_sprint > 2.0,
            "sprint delta={}",
            last.player_pos[2] - z_before_sprint
        );

        // Pure strafe right (+X) sidesteps +X while keeping facing aligned with camera.
        let x_before_right = last.player_pos[0];
        let right_input = GameplayInputState {
            right: 1.0,
            ..GameplayInputState::default()
        };
        for _ in 0..5 {
            last = session.tick_gameplay(50, &right_input).unwrap();
        }
        assert!(last.player_pos[0] > x_before_right + 0.3);
        assert!(
            last.player_yaw.abs() < 0.05,
            "strafe yaw={}",
            last.player_yaw
        );

        // Diagonal forward-right walk turns yaw smoothly positive and continues +X.
        let diag_input = GameplayInputState {
            forward: 1.0,
            right: 1.0,
            ..GameplayInputState::default()
        };
        for _ in 0..5 {
            last = session.tick_gameplay(50, &diag_input).unwrap();
        }
        assert!(last.player_yaw > 0.1, "yaw={}", last.player_yaw);
        let live_pos = session.arena.frame_world_position(player_frame).unwrap();
        assert!((live_pos[0] - last.player_pos[0]).abs() < 1e-4);

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn boarding_exiting_car_driving_forward_and_hud_update() {
        let fixture = TestFixture::new("car-drive");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, player_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let (car, car_frame) =
            spawn_dummy_actor(&mut session, scene, 4, [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        // Attach a synthetic front wheel `WHL0` child frame to verify steering animation.
        let wheel_fl = session.arena.create_dummy_frame().unwrap();
        session
            .arena
            .set_frame_name(wheel_fl, Some(b"car.WHL0"))
            .unwrap();
        session
            .arena
            .link_frame(wheel_fl, Some(car_frame), 0)
            .unwrap();
        session.arena.scene_add_frame(scene, wheel_fl).unwrap();
        session.arena.release(wheel_fl).unwrap();

        // Tick 1 on foot.
        let r0 = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(!r0.in_car);
        assert!(!session.indicators().unwrap().is_shown(INDF_TACHOMETR));

        // Board the nearby car (2.0m away <= 4.0m).
        let board_input = GameplayInputState {
            enter_exit_car_pressed: true,
            ..GameplayInputState::default()
        };
        let r_board = session.tick_gameplay(16, &board_input).unwrap();
        assert!(r_board.in_car);
        assert_eq!(session.gameplay_tick_state().in_car, Some(car));
        assert!(session.arena.graph.frame_is_on(player_frame).unwrap());
        assert_eq!(session.camera_runtime.car_frame(), Some(car_frame));
        assert_eq!(session.indicators().unwrap().radar_player_car(), Some(car));
        assert!(session.indicators().unwrap().is_shown(INDF_TACHOMETR));

        // Drive forward while steering slightly right.
        let drive_input = GameplayInputState {
            forward: 1.0,
            right: 0.4,
            ..GameplayInputState::default()
        };
        let mut r_drive = r_board;
        for _ in 0..25 {
            r_drive = session.tick_gameplay(50, &drive_input).unwrap();
        }
        assert!(r_drive.in_car);
        assert!(
            r_drive.car_speed_kmh > 15.0,
            "kmh={}",
            r_drive.car_speed_kmh
        );
        assert!(r_drive.car_gear >= 1, "gear={}", r_drive.car_gear);
        assert!(
            r_drive.player_pos[2] > 2.0,
            "car_pos={:?}",
            r_drive.player_pos
        );
        assert!(r_drive.player_yaw > 0.05, "car_yaw={}", r_drive.player_yaw);

        let (hud_speed_kmh, hud_rpm, _) = session.indicators().unwrap().tachometer_values();
        assert!(hud_speed_kmh > 15.0, "hud_speed_kmh={hud_speed_kmh}");
        assert!(hud_rpm > 0.15, "hud_rpm={hud_rpm}");

        assert!(
            session.gameplay_tick.car_steer_rad > 0.05,
            "car_steer_rad={}",
            session.gameplay_tick.car_steer_rad
        );
        let wheel_rot = session.arena.graph.frame_rotation(wheel_fl).unwrap();
        let [w, x, y, z] = wheel_rot.wxyz;
        // Row-vector local +X axle rotated by steer (right turn pushes axle toward -Z).
        let wheel_axle_z = 2.0 * (x * z - w * y);
        assert!(
            wheel_axle_z < -0.05,
            "wheel_rot={wheel_rot:?} axle_z={wheel_axle_z}"
        );
        // Rolling spin around local X must also advance while driving forward.
        assert!(
            session.gameplay_tick.vehicle_drive.wheel_spin_rad.abs() > 0.5,
            "wheel_spin_rad={}",
            session.gameplay_tick.vehicle_drive.wheel_spin_rad
        );

        // Exit the car: Tommy becomes visible 2.0m to the left and tachometer hides.
        let car_pos_before_exit = session.arena.frame_world_position(car_frame).unwrap();
        let exit_input = GameplayInputState {
            enter_exit_car_pressed: true,
            ..GameplayInputState::default()
        };
        let r_exit = session.tick_gameplay(16, &exit_input).unwrap();
        assert!(!r_exit.in_car);
        assert!(session.arena.graph.frame_is_on(player_frame).unwrap());
        assert_eq!(session.camera_runtime.car_frame(), None);
        assert_eq!(session.indicators().unwrap().radar_player_car(), None);
        assert!(!session.indicators().unwrap().is_shown(INDF_TACHOMETR));
        let exit_dx = r_exit.player_pos[0] - car_pos_before_exit[0];
        let exit_dz = r_exit.player_pos[2] - car_pos_before_exit[2];
        let exit_dist = (exit_dx * exit_dx + exit_dz * exit_dz).sqrt();
        assert!((exit_dist - 2.0).abs() < 0.2, "exit_dist={exit_dist}");

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn camera_cycling_and_free_look_orbit() {
        let fixture = TestFixture::new("camera-orbit");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        // Mode 0: normal behind (~3.6m behind).
        let r0 = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert_eq!(session.gameplay_tick_state().camera_distance_mode, 0);
        let dist0 = (r0.camera_pos[0].powi(2) + r0.camera_pos[2].powi(2)).sqrt();
        assert!((dist0 - 3.6).abs() < 0.1, "dist0={dist0}");

        // Cycle -> Mode 1: far behind (~5.2m behind).
        let cycle = GameplayInputState {
            camera_cycle_pressed: true,
            ..GameplayInputState::default()
        };
        let r1 = session.tick_gameplay(16, &cycle).unwrap();
        assert_eq!(session.gameplay_tick_state().camera_distance_mode, 1);
        let dist1 = (r1.camera_pos[0].powi(2) + r1.camera_pos[2].powi(2)).sqrt();
        assert!(dist1 > dist0 + 1.0, "dist0={dist0} dist1={dist1}");

        // Cycle -> Mode 2: close / eye-level.
        let r2 = session.tick_gameplay(16, &cycle).unwrap();
        assert_eq!(session.gameplay_tick_state().camera_distance_mode, 2);
        let dist2 = (r2.camera_pos[0].powi(2) + r2.camera_pos[2].powi(2)).sqrt();
        assert!(dist2 < 0.5, "dist2={dist2}");

        // Cycle -> wraps back to Mode 0.
        let _r3 = session.tick_gameplay(16, &cycle).unwrap();
        assert_eq!(session.gameplay_tick_state().camera_distance_mode, 0);

        // Orbit +90 degrees yaw and +0.25 rad pitch around stationary player.
        let orbit_input = GameplayInputState {
            look_yaw_delta: FRAC_PI_2,
            look_pitch_delta: 0.25,
            ..GameplayInputState::default()
        };
        let mut r_orbit = session.tick_gameplay(50, &orbit_input).unwrap();
        for _ in 0..8 {
            r_orbit = session
                .tick_gameplay(50, &GameplayInputState::default())
                .unwrap();
        }
        assert!((session.gameplay_tick_state().camera_yaw_offset - FRAC_PI_2).abs() < 1e-4);
        assert!((session.gameplay_tick_state().camera_pitch - 0.25).abs() < 1e-4);
        // Camera is now behind +X (so at negative X) and elevated by pitch.
        assert!(r_orbit.camera_pos[0] < -2.0, "cam={:?}", r_orbit.camera_pos);
        assert!(r_orbit.camera_pos[1] > 2.2, "cam={:?}", r_orbit.camera_pos);
        // Player's own heading remained 0.
        assert!(r_orbit.player_yaw.abs() < 1e-4);

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn release_gameplay_tick_host_and_discard_terminal_zero_leaks() {
        let fixture = TestFixture::new("zero-leaks");
        fixture.write("Models/Tommy.4ds", &four_ds(&[dummy_frame_bytes(b"base")]));
        fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/walk1.5ds", &synthetic_5ds(b"base"));

        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        session
            .select_host_message_pump(HostMessagePumpMode::NoWindow)
            .unwrap();

        // Create Tommy as a real loaded `I3D_model` so `.5ds` animations bind & tick.
        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
        let player = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(2);
        let player_model = session
            .driver
            .create_model_frame(&mut session.arena, &session.resources, scene)
            .unwrap();
        assert_eq!(
            session
                .caches
                .open_static_model(
                    &mut session.arena,
                    &session.installation,
                    player_model,
                    b"Tommy.i3d",
                    &mut session.cache_memory,
                )
                .unwrap(),
            0
        );
        let player_frame = player_model.root();
        session
            .arena
            .link_frame(player_frame, Some(primary), 0)
            .unwrap();
        session
            .arena
            .set_frame_position(player_frame, [0.0, 0.0, 0.0])
            .unwrap();
        session
            .arena
            .set_frame_direction(player_frame, [0.0, 0.0, 1.0], 0.0)
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();
        session.arena.scene_add_frame(scene, player_frame).unwrap();
        session.arena.release(player_frame).unwrap();
        let player_ref = session.arena.lookup_reference(player_frame);
        session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .base_state_mut_for_test(player)
            .frame = Some(player_ref);
        session.game_inline.set_player(Some(player));

        // Nearby car so we also exercise teardown while seated inside a car.
        let (_car, _car_frame) =
            spawn_dummy_actor(&mut session, scene, 4, [1.5, 0.0, 0.0], [0.0, 0.0, 1.0]);

        // Tick 1: idle animation loads and ticks immediately on Tommy's model.
        let r_idle = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(r_idle.player_anim_ticked);
        assert!(session.gameplay_tick_state().player_idle_anim_set.is_some());
        assert!(session.gameplay_tick_state().player_walk_anim_set.is_some());
        assert_eq!(session.gameplay_tick_state().active_player_anim_kind, 1);

        // Tick 2: walking switches to walk animation and ticks.
        let r_walk = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    forward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(r_walk.player_anim_ticked);
        assert_eq!(session.gameplay_tick_state().active_player_anim_kind, 2);

        // Tick 3: board car (sets `player_pre_car_parent` and hides Tommy under car).
        let r_car = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(r_car.in_car);

        // Host release restores Tommy's parent, releases all animation sets, and resets state.
        session.release_gameplay_tick_host().unwrap();
        assert_eq!(
            *session.gameplay_tick_state(),
            GameplaySessionState::default()
        );
        assert!(session.arena.graph.frame_is_on(player_frame).unwrap());
        assert_eq!(
            session.arena.links(player_frame).unwrap().parent,
            Some(primary)
        );

        // Terminal disposal leaves zero leaked frames, animation sets, or cache allocations.
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn extended_radius_car_boarding_and_live_brake_lights_restore_with_zero_leaks() {
        let fixture = TestFixture::new("brake-lights");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _player_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        // Car placed 5.5m away: within new 6.0m boarding radius (> old 4.0m).
        let (car, car_frame) =
            spawn_dummy_actor(&mut session, scene, 4, [5.5, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        // Attach synthetic `STOP`, `LIGHTBR0`, nested `BILLBOARD`, and unrelated `LIGHTLI0` frames (all initially OFF).
        let mut attach_off = |parent: FrameKey, name: &[u8]| -> FrameKey {
            let child = session.arena.create_dummy_frame().unwrap();
            session.arena.set_frame_name(child, Some(name)).unwrap();
            session.arena.link_frame(child, Some(parent), 0).unwrap();
            session.arena.set_frame_on(child, 0).unwrap();
            session.arena.scene_add_frame(scene, child).unwrap();
            session.arena.release(child).unwrap();
            child
        };
        let stop_frame = attach_off(car_frame, b"taxi.STOP_L");
        let lightbr_frame = attach_off(car_frame, b"taxi.LIGHTBR0");
        let lightbr_bb = attach_off(lightbr_frame, b"BILLBOARD");
        let headlight_frame = attach_off(car_frame, b"taxi.LIGHTLI0");

        // Board the car at 5.5m away.
        let r_board = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(r_board.in_car);
        assert_eq!(session.gameplay_tick_state().in_car, Some(car));
        assert!(!session.arena.graph.frame_is_on(stop_frame).unwrap());
        assert!(!session.arena.graph.frame_is_on(lightbr_frame).unwrap());
        assert!(!session.arena.graph.frame_is_on(lightbr_bb).unwrap());
        assert!(!session.arena.graph.frame_is_on(headlight_frame).unwrap());

        // Press brake/reverse: brake lights + billboard turn ON, headlights untouched.
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    backward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session.arena.graph.frame_is_on(stop_frame).unwrap());
        assert!(session.arena.graph.frame_is_on(lightbr_frame).unwrap());
        assert!(session.arena.graph.frame_is_on(lightbr_bb).unwrap());
        assert!(!session.arena.graph.frame_is_on(headlight_frame).unwrap());

        // Release brake: brake lights turn OFF.
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    forward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(!session.arena.graph.frame_is_on(stop_frame).unwrap());
        assert!(!session.arena.graph.frame_is_on(lightbr_frame).unwrap());
        assert!(!session.arena.graph.frame_is_on(lightbr_bb).unwrap());

        // Press handbrake: brake lights turn ON again.
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    sprint_or_handbrake: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session.arena.graph.frame_is_on(stop_frame).unwrap());
        assert!(session.arena.graph.frame_is_on(lightbr_frame).unwrap());
        assert!(session.arena.graph.frame_is_on(lightbr_bb).unwrap());

        // Teardown while braking restores original OFF states cleanly with 0 leaks.
        session.release_gameplay_tick_host().unwrap();
        assert!(!session.arena.graph.frame_is_on(stop_frame).unwrap());
        assert!(!session.arena.graph.frame_is_on(lightbr_frame).unwrap());
        assert!(!session.arena.graph.frame_is_on(lightbr_bb).unwrap());
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn weapons_police_alerts_headlights_toggle_and_tram_radar_telemetry_zero_leaks() {
        use crate::session_hud_overlay::{telemetry_from_session_with_text, RadarBlipKind};

        let fixture = TestFixture::new("weapons-police-lights");
        fixture.write("Models/poli00.4ds", &four_ds(&[dummy_frame_bytes(b"body")]));
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _player_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let (_car, car_frame) =
            spawn_dummy_actor(&mut session, scene, 4, [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        // Spawn a synthetic C_railway tram actor (kind 8 -> ActorVtable::Railway) to verify radar blip collection.
        let (_tram, _tram_frame) =
            spawn_dummy_actor(&mut session, scene, 8, [25.0, 0.0, 40.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));
        session.game_inline.set_night_mission(false);

        let headlight = session.arena.create_dummy_frame().unwrap();
        session
            .arena
            .set_frame_name(headlight, Some(b"cab.LIGHTLI0"))
            .unwrap();
        session
            .arena
            .link_frame(headlight, Some(car_frame), 0)
            .unwrap();
        session.arena.set_frame_on(headlight, 0).unwrap();
        session.arena.scene_add_frame(scene, headlight).unwrap();
        session.arena.release(headlight).unwrap();

        // Initial state: Colt 1911 holstered, no police alert, headlights off.
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(session.gameplay_tick_state().weapons.holstered);
        assert_eq!(
            session.gameplay_tick_state().weapons.active().label,
            "COLT 1911"
        );
        assert_eq!(
            session.gameplay_tick_state().police_alert,
            PoliceAlertKind::None
        );
        assert!(!session.headlights_active());

        // Firing while holstered is a no-op.
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(session.gameplay_tick_state().weapons.active().loaded, 7);
        assert_eq!(
            session.gameplay_tick_state().police_alert,
            PoliceAlertKind::None
        );

        // Select slot 1 (Colt 1911) and fire: decrements ammo and triggers Wanted.
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    select_weapon_slot: Some(1),
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(!session.gameplay_tick_state().weapons.holstered);
        assert_eq!(session.gameplay_tick_state().weapons.active().loaded, 6);
        assert_eq!(session.gameplay_tick_state().weapons.active().reserve, 42);
        assert_eq!(
            session.gameplay_tick_state().police_alert,
            PoliceAlertKind::Wanted
        );
        assert!((session.gameplay_tick_state().police_progress - 1.0).abs() < 1e-6);

        // Fire remaining 6 rounds (respecting Colt 1911 240ms cooldown) to empty
        // magazine, then trigger auto-reload on empty fire and let the 900ms reload finish.
        for _ in 0..6 {
            for _ in 0..4 {
                session
                    .tick_gameplay(80, &GameplayInputState::default())
                    .unwrap();
            }
            session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        fire_weapon: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
        }
        assert_eq!(session.gameplay_tick_state().weapons.active().loaded, 0);
        // Pulling trigger on empty mag starts timed reload.
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session.gameplay_tick_state().combat.is_reloading());
        for _ in 0..15 {
            session
                .tick_gameplay(80, &GameplayInputState::default())
                .unwrap();
        }
        assert!(!session.gameplay_tick_state().combat.is_reloading());
        assert_eq!(session.gameplay_tick_state().weapons.active().loaded, 7);
        assert_eq!(session.gameplay_tick_state().weapons.active().reserve, 35);

        // Select slot 2 (Thompson 1928) and verify telemetry snapshot.
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    select_weapon_slot: Some(2),
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        let telem_wpn = telemetry_from_session_with_text(
            &session, None, false, 0.0, 0, 0.0, [0.0; 3], 0.0, "FREERIDE", "FOLLOW", 10,
        );
        assert_eq!(telem_wpn.weapon_label.as_deref(), Some("THOMPSON 1928"));
        assert_eq!(telem_wpn.weapon_ammo, Some((50, 150)));
        assert!(!telem_wpn.weapon_holstered);
        assert_eq!(telem_wpn.police_alert, PoliceAlertKind::Wanted);
        assert!(
            telem_wpn.traffic_blips.iter().any(|b| {
                b.kind == RadarBlipKind::RailwayTram
                    && (b.world_xz[0] - 25.0).abs() < 1e-3
                    && (b.world_xz[1] - 40.0).abs() < 1e-3
            }),
            "expected RailwayTram blip in telemetry: {:?}",
            telem_wpn.traffic_blips
        );

        // Holster (`Q`), evade > 95 m away from the Tier 3 police roadblock, and let
        // the 45 s Shootout wanted timer drain back to Clear (`PoliceAlertKind::None`).
        session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    toggle_holster: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session.gameplay_tick_state().weapons.holstered);
        assert!(session
            .gameplay_tick_state()
            .police_roadblock_pos()
            .is_some());
        // Move Tommy > 95 m behind the roadblock (at [0, 0, -120]) to evade pursuit.
        assert!(session.apply_saved_player_pose([0.0, 0.0, -120.0], 0.0));
        for _ in 0..600 {
            session
                .tick_gameplay(80, &GameplayInputState::default())
                .unwrap();
            if session.gameplay_tick_state().police_alert == PoliceAlertKind::None {
                break;
            }
        }
        assert_eq!(
            session.gameplay_tick_state().police_alert,
            PoliceAlertKind::None
        );
        assert_eq!(session.gameplay_tick_state().police_progress, 0.0);
        assert!(session
            .gameplay_tick_state()
            .police_roadblock_pos()
            .is_none());

        // Move Tommy back next to the parked car, board it, toggle headlights ON
        // in daytime (`L`), and sustain > 50 km/h (below 65 km/h flee threshold)
        // for >= 800 ms to trigger Tier 1 `Speeding` (`PoliceTier::Ticket`).
        assert!(session.apply_saved_player_pose([0.0, 0.0, 0.0], 0.0));
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    toggle_headlights: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session.headlights_active());
        assert!(session.arena.graph.frame_is_on(headlight).unwrap());

        let mut last_report = GameTickReport::default();
        for _ in 0..160 {
            let throttle = if last_report.car_speed_kmh < 57.0 {
                1.0
            } else {
                0.0
            };
            last_report = session
                .tick_gameplay(
                    50,
                    &GameplayInputState {
                        forward: throttle,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            if session.gameplay_tick_state().police_alert == PoliceAlertKind::Speeding
                && session.gameplay_tick_state().police_progress > 0.0
            {
                break;
            }
        }
        assert!(
            last_report.car_speed_kmh >= crate::police_pursuit::SPEEDING_THRESHOLD_KMH,
            "car_speed_kmh={}",
            last_report.car_speed_kmh
        );
        assert_eq!(
            session.gameplay_tick_state().police_alert,
            PoliceAlertKind::Speeding
        );
        assert!(session.gameplay_tick_state().police_progress > 0.0);

        let telem_car = telemetry_from_session_with_text(
            &session,
            None,
            true,
            last_report.car_speed_kmh,
            last_report.car_gear,
            0.5,
            last_report.player_pos,
            last_report.player_yaw,
            "FREERIDE",
            "FOLLOW",
            last_report.tick_count,
        );
        assert!(telem_car.headlights_on);
        assert_eq!(telem_car.police_alert, PoliceAlertKind::Speeding);
        assert!(telem_car.police_progress.is_finite() && telem_car.police_progress > 0.0);

        // Toggle headlights OFF (`L`) restores headlight frame cleanly.
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    toggle_headlights: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(!session.headlights_active());
        assert!(!session.arena.graph.frame_is_on(headlight).unwrap());

        // Teardown leaves zero leaks.
        session.release_gameplay_tick_host().unwrap();
        assert!(!session.arena.graph.frame_is_on(headlight).unwrap());
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn speed_limiter_toggle_caps_forward_speed_at_60_kmh() {
        let fixture = TestFixture::new("speed-limiter");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _player_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let (_car, _car_frame) =
            spawn_dummy_actor(&mut session, scene, 4, [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        // Board car and enable the F5 speed limiter.
        let r_board = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    toggle_speed_limiter: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(r_board.in_car);
        assert!(r_board.speed_limiter_enabled);
        assert!(session.gameplay_tick_state().speed_limiter_enabled);

        // Hold full throttle long enough to easily exceed 60 km/h without the limiter.
        let mut max_limited_kmh = 0.0_f32;
        for _ in 0..200 {
            let report = session
                .tick_gameplay(
                    50,
                    &GameplayInputState {
                        forward: 1.0,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            assert!(report.speed_limiter_enabled);
            max_limited_kmh = max_limited_kmh.max(report.car_speed_kmh);
        }
        assert!(
            (59.5..=60.05).contains(&max_limited_kmh),
            "expected speed limiter to cap forward speed at ~60 km/h, got {max_limited_kmh}"
        );

        // Toggle speed limiter OFF and verify the car accelerates past 60 km/h.
        let r_off = session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    forward: 1.0,
                    toggle_speed_limiter: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(!r_off.speed_limiter_enabled);
        assert!(!session.gameplay_tick_state().speed_limiter_enabled);

        let mut unlimited_kmh = r_off.car_speed_kmh;
        for _ in 0..80 {
            let report = session
                .tick_gameplay(
                    50,
                    &GameplayInputState {
                        forward: 1.0,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            unlimited_kmh = unlimited_kmh.max(report.car_speed_kmh);
        }
        assert!(
            unlimited_kmh > 65.0,
            "expected car to exceed 65 km/h with speed limiter off, got {unlimited_kmh}"
        );

        // Re-enable speed limiter while exceeding 60 km/h -> smoothly decelerates back to 60 km/h.
        let r_reengage = session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    forward: 1.0,
                    toggle_speed_limiter: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(r_reengage.speed_limiter_enabled);
        assert!(
            r_reengage.car_speed_kmh < unlimited_kmh,
            "expected smooth deceleration on re-engage: before={unlimited_kmh} after={}",
            r_reengage.car_speed_kmh
        );
        let mut final_kmh = r_reengage.car_speed_kmh;
        for _ in 0..40 {
            let report = session
                .tick_gameplay(
                    50,
                    &GameplayInputState {
                        forward: 1.0,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            final_kmh = report.car_speed_kmh;
        }
        assert!(
            (final_kmh - 60.0).abs() <= 0.1,
            "expected smooth settle at 60 km/h, got {final_kmh}"
        );

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn milestone26_combat_reload_game_over_retry_and_freeride_hud_bridge() {
        use crate::combat_gameplay::CombatTarget;
        use crate::session_hud_overlay::{telemetry_from_session_with_text, RadarBlipKind};

        let fixture = TestFixture::new("m26-combat-eco");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _player_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        // Activate Freeride economy via enable_mise01_mission("free_day", ...).
        session.enable_mise01_mission("free_day", [0.0, 0.0, 0.0], 0.0);
        assert!(session.gameplay_tick_state().freeride_economy.active);

        // Place a combat target directly ahead (+Z) at 15m with 70 HP.
        session.gameplay_tick.combat_targets.push(CombatTarget {
            id: 77,
            pos_xz: [0.0, 15.0],
            radius_m: 1.5,
            health: 70,
        });

        // Draw Colt 1911 and fire shot 1 (40 dmg -> target 30 HP).
        let r1 = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    select_weapon_slot: Some(1),
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(r1.shots_fired, 1);
        assert_eq!(r1.hits_landed, 1);
        assert_eq!(r1.enemies_defeated, 0);
        assert_eq!(r1.cash_usd, 500);
        assert!(!r1.game_over);

        // HUD telemetry reflects muzzle flash, cash, freeride objective, and objective radar blip.
        let hud1 = telemetry_from_session_with_text(
            &session, None, false, 0.0, 0, 0.0, [0.0; 3], 0.0, "FREERIDE", "CHASE", 1,
        );
        assert!(hud1.muzzle_flash_alpha > 0.5);
        assert_eq!(hud1.cash_usd, Some(500));
        assert!(hud1.objective_text.is_some());
        assert!(hud1.objective_distance_m.is_some());
        assert!(hud1
            .traffic_blips
            .iter()
            .any(|b| b.kind == RadarBlipKind::Objective));
        assert_eq!(hud1.status_toast.as_deref(), Some("ZÁSAH!"));

        // Wait out Colt 1911 cooldown (240ms) and fire shot 2 to defeat target.
        for _ in 0..4 {
            session
                .tick_gameplay(80, &GameplayInputState::default())
                .unwrap();
        }
        let r2 = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(r2.shots_fired, 2);
        assert_eq!(r2.hits_landed, 2);
        assert_eq!(r2.enemies_defeated, 1);
        assert_eq!(session.gameplay_tick_state().weapons.active().loaded, 5);

        // Manual reload via R (`reload_weapon = true`).
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    reload_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session.gameplay_tick_state().combat.is_reloading());
        let hud_reload = telemetry_from_session_with_text(
            &session, None, false, 0.0, 0, 0.0, [0.0; 3], 0.0, "FREERIDE", "CHASE", 6,
        );
        assert!(hud_reload.reloading);
        for _ in 0..15 {
            session
                .tick_gameplay(80, &GameplayInputState::default())
                .unwrap();
        }
        assert!(!session.gameplay_tick_state().combat.is_reloading());
        assert_eq!(session.gameplay_tick_state().weapons.active().loaded, 7);
        assert_eq!(session.gameplay_tick_state().weapons.active().reserve, 40);

        // Apply lethal damage -> game over freezes movement & reports game_over in HUD + report.
        session.gameplay_tick.combat.apply_player_damage(100);
        let pos_before_freeze = session.game_inline.player_pos();
        let r_dead = session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    forward: 1.0,
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(r_dead.game_over);
        assert!((r_dead.player_pos[2] - pos_before_freeze[2]).abs() < 1e-4);
        assert_eq!(session.indicators().unwrap().lives(), 0);
        let hud_dead = telemetry_from_session_with_text(
            &session, None, false, 0.0, 0, 0.0, [0.0; 3], 0.0, "FREERIDE", "CHASE", 22,
        );
        assert!(hud_dead.game_over);
        assert_eq!(hud_dead.health, 0);

        // Retry resets combat, health, weapons, and police alert.
        let r_retry = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    retry_game_over: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(!r_retry.game_over);
        assert_eq!(session.gameplay_tick_state().combat.player_health, 100);
        assert_eq!(session.indicators().unwrap().lives(), 100);
        assert_eq!(
            session.gameplay_tick_state().police_alert,
            PoliceAlertKind::None
        );
        assert!(session.gameplay_tick_state().weapons.holstered);
        assert_eq!(session.gameplay_tick_state().weapons.active().loaded, 7);
        assert_eq!(session.gameplay_tick_state().weapons.active().reserve, 42);

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    #[ignore]
    fn real_mise01_car_boarding_driving_brake_lights_and_zero_leaks() {
        use crate::game_init_order::{InitStep, PresentedFrame};
        use crate::game_loadsave_controls::profile_bindings_after_load_save_init;
        use crate::game_loadsave_lifecycle::ProfileFileIntake;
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

        // Diagnostic telemetry: inspect Tommy's spawn position & nearest cars.
        let p_actor = session.resolve_gameplay_player_actor();
        let p_frame = session.resolve_gameplay_player_frame(p_actor);
        let p_pos = p_frame
            .and_then(|f| session.arena.frame_world_position(f).ok())
            .unwrap_or([0.0; 3]);
        eprintln!("MISE01 spawn player={p_actor:?} pos={p_pos:?}");
        if let Some(loader) = session.loader.as_ref() {
            let world = &loader.content.actors.world;
            let mut cars_info = Vec::new();
            for source in [
                ActorSource::Primary,
                ActorSource::Static,
                ActorSource::Active,
            ] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else { continue };
                    let Ok(st) = world.state(actor) else { continue };
                    if !matches!(st.vtable, ActorVtable::Car | ActorVtable::CarEx) {
                        continue;
                    }
                    let frame = session.resolve_live_actor_frame(actor);
                    let on = frame
                        .and_then(|f| session.arena.graph.frame_is_on(f).ok())
                        .unwrap_or(false);
                    let pos = frame.and_then(|f| session.arena.frame_world_position(f).ok());
                    let name = frame
                        .and_then(|f| session.arena.frame_name_or_empty(f).ok())
                        .map(|b| String::from_utf8_lossy(b).into_owned())
                        .unwrap_or_default();
                    let dist = pos.map(|cp| {
                        ((cp[0] - p_pos[0]).powi(2)
                            + (cp[1] - p_pos[1]).powi(2)
                            + (cp[2] - p_pos[2]).powi(2))
                        .sqrt()
                    });
                    cars_info.push((dist.unwrap_or(f32::INFINITY), source, actor, name, on, pos));
                }
            }
            cars_info.sort_by(|a, b| a.0.total_cmp(&b.0));
            for entry in cars_info.iter().take(8) {
                eprintln!(
                    "  car dist={:.2}m src={:?} actor={:?} name='{}' on={} pos={:?}",
                    entry.0, entry.1, entry.2, entry.3, entry.4, entry.5
                );
            }
        }

        // Tick 0: press E to board nearby taxi/car.
        let r0 = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        eprintln!(
            "MISE01 after E: in_car={} pos={:?} kmh={:.1}",
            r0.in_car, r0.player_pos, r0.car_speed_kmh
        );
        assert!(r0.in_car, "expected MISE01 E press to board nearby car");

        // Drive forward for 30 ticks, then brake for 10 ticks, then exit car.
        let mut last = r0;
        for _ in 0..30 {
            last = session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        forward: 1.0,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
        }
        eprintln!(
            "MISE01 after driving: in_car={} kmh={:.1} gear={}",
            last.in_car, last.car_speed_kmh, last.car_gear
        );
        assert!(last.in_car);
        assert!(last.car_speed_kmh > 1.0, "kmh={}", last.car_speed_kmh);

        let r_brake = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    backward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        let brake_lights_count = session
            .gameplay_tick_state()
            .active_car_brake_lights
            .as_ref()
            .map_or(0, |(_, v)| v.len());
        eprintln!(
            "MISE01 braking: in_car={} brake_lights={brake_lights_count} kmh={:.1}",
            r_brake.in_car, r_brake.car_speed_kmh
        );

        let r_exit = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(!r_exit.in_car);
        assert_eq!(r_exit.mission_scripts.total_isolated_actors, 0);

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn weather_particles_default_and_mission_init_follow_rain_setting() {
        let mut state = GameplaySessionState::default();
        assert!(state.rain_effects_enabled);
        assert!(!state.weather_particles.rain_scene);
        assert_eq!(state.weather_particles.rain_intensity, 0.0);

        state.enable_freeride_economy("freekrajinanoc", [0.0, 0.0, 0.0], 0.0);
        assert!(state.weather_particles.rain_scene);
        assert!((state.weather_particles.rain_intensity - 0.65).abs() < 1e-6);

        state.enable_mise01_mission("mise01", [0.0, 0.0, 0.0], 0.0);
        assert!(!state.weather_particles.rain_scene);
        assert_eq!(state.weather_particles.rain_intensity, 0.0);
    }

    #[test]
    fn milestone29_blended_stance_locomotion_visible_driver_cutscene_and_zero_leaks() {
        let fixture = TestFixture::new("m29-anim-blend");
        fixture.write("Models/Tommy.4ds", &four_ds(&[dummy_frame_bytes(b"base")]));
        fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/walk1.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/run1.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/back1.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/strafL1.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/strafR1.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/AutoRidicStativ.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/smrt stoj bricho A.5ds", &synthetic_5ds(b"base"));

        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        session
            .select_host_message_pump(HostMessagePumpMode::NoWindow)
            .unwrap();

        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
        let player = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(2);
        let player_model = session
            .driver
            .create_model_frame(&mut session.arena, &session.resources, scene)
            .unwrap();
        assert_eq!(
            session
                .caches
                .open_static_model(
                    &mut session.arena,
                    &session.installation,
                    player_model,
                    b"Tommy.i3d",
                    &mut session.cache_memory,
                )
                .unwrap(),
            0
        );
        let player_frame = player_model.root();
        session
            .arena
            .link_frame(player_frame, Some(primary), 0)
            .unwrap();
        session
            .arena
            .set_frame_position(player_frame, [0.0, 0.0, 0.0])
            .unwrap();
        session
            .arena
            .set_frame_direction(player_frame, [0.0, 0.0, 1.0], 0.0)
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();
        session.arena.scene_add_frame(scene, player_frame).unwrap();
        session.arena.release(player_frame).unwrap();
        let player_ref = session.arena.lookup_reference(player_frame);
        session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .base_state_mut_for_test(player)
            .frame = Some(player_ref);
        session.game_inline.set_player(Some(player));

        let (_car, car_frame) =
            spawn_dummy_actor(&mut session, scene, 4, [1.5, 0.0, 0.0], [0.0, 0.0, 1.0]);

        // Cutscene helper ticks standing humans without T-pose.
        let cutscene_animated = session.tick_cutscene_animations(16).unwrap();
        assert!(cutscene_animated >= 1);

        // Tick 1: unarmed idle on slot 0.
        let r_idle = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(r_idle.player_anim_ticked);
        assert_eq!(
            session.gameplay_tick_state().player_anim_blender.active_key,
            Some(HumanAnimKey::new(
                HumanWeaponStance::Unarmed,
                HumanLocomotionKind::Idle
            ))
        );

        // Tick 2: draw Pistol & walk forward -> initiates 2-slot cross-fade.
        let r_walk = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    select_weapon_slot: Some(1),
                    forward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(r_walk.player_anim_ticked);
        assert_eq!(
            session.gameplay_tick_state().player_anim_blender.active_key,
            Some(HumanAnimKey::new(
                HumanWeaponStance::Pistol,
                HumanLocomotionKind::Walk
            ))
        );
        assert!(session.gameplay_tick_state().player_anim_blender.blending);

        // Finish cross-fade (~250ms total) and verify outgoing slot stops cleanly.
        for _ in 0..6 {
            session
                .tick_gameplay(
                    50,
                    &GameplayInputState {
                        forward: 1.0,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
        }
        assert!(!session.gameplay_tick_state().player_anim_blender.blending);

        // With Pistol drawn, strafing right moves +X at ~FOOT_STRAFE_SPEED_MPS
        // while keeping Tommy facing cam_yaw (~0 rad instead of turning right).
        let x_before_strafe = session.game_inline.player_pos()[0];
        for _ in 0..4 {
            session
                .tick_gameplay(
                    50,
                    &GameplayInputState {
                        right: 1.0,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
        }
        let strafe_dx = session.game_inline.player_pos()[0] - x_before_strafe;
        assert!(
            (strafe_dx - FOOT_STRAFE_SPEED_MPS * 0.2).abs() < 0.08,
            "strafe_dx={strafe_dx}"
        );
        assert!(
            session.gameplay_tick_state().player_yaw.abs() < 0.05,
            "weapon-drawn yaw should face cam_yaw, got {}",
            session.gameplay_tick_state().player_yaw
        );
        assert_eq!(
            session.gameplay_tick_state().player_anim_blender.active_key,
            Some(HumanAnimKey::new(
                HumanWeaponStance::Pistol,
                HumanLocomotionKind::StrafeRight
            ))
        );

        // Switch to SMG and walk backward at ~FOOT_BACK_SPEED_MPS.
        let z_before_back = session.game_inline.player_pos()[2];
        for _ in 0..4 {
            session
                .tick_gameplay(
                    50,
                    &GameplayInputState {
                        select_weapon_slot: Some(2),
                        backward: 1.0,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
        }
        let back_dz = z_before_back - session.game_inline.player_pos()[2];
        assert!(
            (back_dz - FOOT_BACK_SPEED_MPS * 0.2).abs() < 0.08,
            "back_dz={back_dz}"
        );
        assert_eq!(
            session.gameplay_tick_state().player_anim_blender.active_key,
            Some(HumanAnimKey::new(
                HumanWeaponStance::Smg,
                HumanLocomotionKind::Back
            ))
        );

        // Board car: Tommy stays visible inside cab at driver seat with CarDriver anim ticking.
        let r_car = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(r_car.in_car);
        assert!(r_car.player_anim_ticked);
        assert!(session.arena.graph.frame_is_on(player_frame).unwrap());
        assert_eq!(
            session.arena.links(player_frame).unwrap().parent,
            Some(car_frame)
        );
        let seat_pos = session.arena.frame_local_position(player_frame).unwrap();
        for (a, b) in seat_pos.iter().zip(DRIVER_SEAT_LOCAL_OFFSET) {
            assert!((a - b).abs() < 1e-4, "seat_pos={seat_pos:?}");
        }
        assert_eq!(
            session.gameplay_tick_state().player_anim_blender.active_key,
            Some(HumanAnimKey::new(
                HumanWeaponStance::Unarmed,
                HumanLocomotionKind::CarDriver
            ))
        );

        // Teardown leaves zero leaked frames or animation sets.
        session.release_gameplay_tick_host().unwrap();
        assert_eq!(
            *session.gameplay_tick_state(),
            GameplaySessionState::default()
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn milestone30_crash_impact_engine_smoke_and_crosshair_telemetry() {
        use crate::combat_gameplay::CombatTarget;

        let fixture = TestFixture::new("m30-crash-smoke-aim");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _player_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let (_car, _car_frame) =
            spawn_dummy_actor(&mut session, scene, 4, [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        // Initial telemetry: zero crosshair spread, hit flash, shake, and smoke.
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert_eq!(session.gameplay_tick_state().crosshair_spread(), 0.0);
        assert_eq!(session.gameplay_tick_state().crosshair_hit_flash(), 0.0);
        assert_eq!(session.gameplay_tick_state().crash_shake_ms, 0);
        assert_eq!(session.gameplay_tick_state().engine_smoke_alpha, 0.0);
        assert!(!session.gameplay_tick_state().player_moving);

        // Moving on foot raises player_moving and crosshair_spread to >= 0.25.
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    forward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session.gameplay_tick_state().player_moving);
        assert!(
            (session.gameplay_tick_state().crosshair_spread() - 0.25).abs() < 1e-5,
            "spread={}",
            session.gameplay_tick_state().crosshair_spread()
        );

        // Camera-aligned aiming: place target to the right (+X) while Tommy faces +Z,
        // orbit camera +90 deg and draw+fire Colt 1911 on the same tick.
        let cur_pos = session.game_inline.player_pos();
        session.gameplay_tick.combat_targets.push(CombatTarget {
            id: 301,
            pos_xz: [cur_pos[0] + 15.0, cur_pos[2]],
            radius_m: 1.2,
            health: 100,
        });
        let r_shot = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    select_weapon_slot: Some(1),
                    look_yaw_delta: FRAC_PI_2,
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(r_shot.shots_fired, 1);
        assert_eq!(r_shot.hits_landed, 1);
        assert_eq!(session.gameplay_tick_state().crosshair_hit_flash_ms, 220);
        assert!((session.gameplay_tick_state().crosshair_hit_flash() - 1.0).abs() < 1e-6);
        assert!(
            session.gameplay_tick_state().crosshair_spread() > 0.2,
            "recoil spread={}",
            session.gameplay_tick_state().crosshair_spread()
        );

        // Hit flash decays smoothly to 0.0 over 250ms.
        for _ in 0..5 {
            session
                .tick_gameplay(50, &GameplayInputState::default())
                .unwrap();
        }
        assert_eq!(session.gameplay_tick_state().crosshair_hit_flash_ms, 0);
        assert_eq!(session.gameplay_tick_state().crosshair_hit_flash(), 0.0);

        // Non-finite recoil guard keeps crosshair_spread finite.
        session.gameplay_tick.combat.recoil_pitch_rad = f32::NAN;
        assert!(session.gameplay_tick_state().crosshair_spread().is_finite());
        session.gameplay_tick.combat.recoil_pitch_rad = 0.0;

        // Board car for crash impact & engine smoke tests.
        let r_board = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(r_board.in_car);
        assert!(!session.gameplay_tick_state().player_moving);
        let initial_car_hp = session.gameplay_tick_state().combat.car_health;
        assert!((initial_car_hp - 100.0).abs() < 1e-4);

        // Hard braking alone (without collision) must NOT trigger crash damage.
        session.gameplay_tick.prev_car_speed_mps = 10.0;
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    backward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!((session.gameplay_tick_state().combat.car_health - initial_car_hp).abs() < 1e-4);
        assert_eq!(session.gameplay_tick_state().crash_shake_ms, 0);

        // Sudden unbraked speed drop (> 3.5 m/s) deals crash damage, sets shake, and shows "NÁRAZ!" toast.
        let cam_before_crash = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap()
            .camera_pos;
        session.gameplay_tick.prev_car_speed_mps = 12.0;
        let r_crash = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        let hp_after_crash = session.gameplay_tick_state().combat.car_health;
        // speed_drop = 12.0 -> damage = (12.0 * 3.2).clamp(4.0, 28.0) = 28.0.
        assert!(
            (initial_car_hp - hp_after_crash - 28.0).abs() < 0.1,
            "hp_before={initial_car_hp} hp_after={hp_after_crash}"
        );
        assert_eq!(session.gameplay_tick_state().crash_shake_ms, 280);
        assert!(
            (0.95..=1.0).contains(&session.gameplay_tick_state().crash_shake_intensity),
            "intensity={}",
            session.gameplay_tick_state().crash_shake_intensity
        );
        assert_eq!(
            session.gameplay_tick_state().combat.active_toast(),
            Some("NÁRAZ!")
        );
        assert!(r_crash.camera_pos.iter().all(|c| c.is_finite()));
        assert!(r_crash.camera_target.iter().all(|c| c.is_finite()));
        let shake_delta = ((r_crash.camera_pos[0] - cam_before_crash[0]).powi(2)
            + (r_crash.camera_pos[1] - cam_before_crash[1]).powi(2)
            + (r_crash.camera_pos[2] - cam_before_crash[2]).powi(2))
        .sqrt();
        assert!(
            shake_delta > 0.005 && shake_delta < 0.30,
            "expected bounded camera shake delta, got {shake_delta}"
        );

        // Car health is 72.0 (>= 45.0): engine smoke remains inactive.
        assert_eq!(session.gameplay_tick_state().engine_smoke_alpha, 0.0);

        // Crash shake decays cleanly to 0 over 300ms.
        for _ in 0..6 {
            session
                .tick_gameplay(50, &GameplayInputState::default())
                .unwrap();
        }
        assert_eq!(session.gameplay_tick_state().crash_shake_ms, 0);
        assert_eq!(session.gameplay_tick_state().crash_shake_intensity, 0.0);

        // Drop car health below 45% (e.g., to 20.0) and verify engine_smoke_alpha rises smoothly
        // toward ((45.0 - 20.0) / 45.0) ~= 0.5556.
        session.gameplay_tick.combat.car_health = 20.0;
        for _ in 0..20 {
            session
                .tick_gameplay(50, &GameplayInputState::default())
                .unwrap();
        }
        let expected_smoke = ((45.0_f32 - 20.0) / 45.0).clamp(0.20, 0.85);
        assert!(
            (session.gameplay_tick_state().engine_smoke_alpha - expected_smoke).abs() < 0.02,
            "smoke={} expected={expected_smoke}",
            session.gameplay_tick_state().engine_smoke_alpha
        );

        // Exiting the car clears engine_smoke_alpha back to 0.0.
        let r_exit = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(!r_exit.in_car);
        assert_eq!(session.gameplay_tick_state().engine_smoke_alpha, 0.0);

        // Teardown leaves zero leaks.
        session.release_gameplay_tick_host().unwrap();
        assert_eq!(
            *session.gameplay_tick_state(),
            GameplaySessionState::default()
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn standalone_race_and_script_taxi_have_separate_progress_and_release_cleanly() {
        {
            let fixture = TestFixture::new("m31-autodrom");
            let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
            let (player, _player_frame) =
                spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            let (_car, car_frame) =
                spawn_dummy_actor(&mut session, scene, 4, [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            session.game_inline.set_player(Some(player));

            session.enable_mise01_mission("mise06-autodrom", [0.0, 0.0, 0.0], 0.0);
            assert!(session.gameplay_tick_state().autodrom_race.active);
            assert!(!session.gameplay_tick_state().mise01.active);
            let initial_rival0 = session.gameplay_tick_state().autodrom_race.rival_progress[0];

            // Board the race car and tick once -> race clock and AI rivals advance.
            let r_board = session
                .tick_gameplay(
                    50,
                    &GameplayInputState {
                        enter_exit_car_pressed: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            assert!(r_board.in_car);
            assert_eq!(
                session.gameplay_tick_state().autodrom_race.race_elapsed_ms,
                50
            );
            assert!(session.gameplay_tick_state().autodrom_race.rival_progress[0] > initial_rival0);

            // Drive onto checkpoint 0 and verify checkpoint advancement.
            let cp0 = session
                .gameplay_tick_state()
                .autodrom_race
                .next_checkpoint_xz()
                .expect("checkpoint 0 active");
            session
                .arena
                .set_frame_position(car_frame, [cp0[0], 0.0, cp0[1]])
                .unwrap();
            session.arena.update_frame(car_frame).unwrap();
            session
                .tick_gameplay(50, &GameplayInputState::default())
                .unwrap();
            assert_eq!(
                session
                    .gameplay_tick_state()
                    .autodrom_race
                    .checkpoints_passed,
                1
            );
            assert_eq!(
                session.gameplay_tick_state().autodrom_race.checkpoint_index,
                1
            );
            assert_eq!(
                session.gameplay_tick_state().autodrom_race.race_elapsed_ms,
                100
            );

            // Release and discard with zero leaks.
            session.release_gameplay_tick_host().unwrap();
            assert_eq!(
                *session.gameplay_tick_state(),
                GameplaySessionState::default()
            );
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }

        // Driving to the old host distances without a script must not award
        // cash, post a destination or advance the campaign.
        {
            let fixture = TestFixture::new("m31-mise02a-taxi");
            let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
            let (player, _player_frame) =
                spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            let (_car, car_frame) =
                spawn_dummy_actor(&mut session, scene, 4, [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            session.game_inline.set_player(Some(player));

            session.enable_mise01_mission("mise02a-taxi", [0.0, 0.0, 0.0], 0.0);
            assert!(!session.gameplay_tick_state().campaign_chapter.active);
            assert!(!session.gameplay_tick_state().autodrom_race.active);
            assert!(!session.gameplay_tick_state().mise01.active);
            let cash_before = session.gameplay_tick_state().freeride_economy.cash_usd;

            let r_board = session
                .tick_gameplay(
                    50,
                    &GameplayInputState {
                        enter_exit_car_pressed: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            assert!(r_board.in_car);
            for distance in [75.0, 180.0, 265.0, 370.0] {
                session
                    .arena
                    .set_frame_position(car_frame, [0.0, 0.0, distance])
                    .unwrap();
                session.arena.update_frame(car_frame).unwrap();
                session
                    .tick_gameplay(50, &GameplayInputState::default())
                    .unwrap();
                let state = session.gameplay_tick_state();
                assert_eq!(state.freeride_economy.cash_usd, cash_before);
                assert!(state.script_waypoint.is_none());
                assert_eq!(session.next_campaign_transition_target(), None);
            }
            // Release and discard with zero leaks.
            session.release_gameplay_tick_host().unwrap();
            assert_eq!(
                *session.gameplay_tick_state(),
                GameplaySessionState::default()
            );
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }
    }

    #[test]
    fn milestone32_3d_weapon_attach_slide_kickback_melee_and_zero_leaks() {
        use crate::combat_gameplay::{CombatTarget, BAT_DAMAGE, MELEE_FIST_DAMAGE, SHOTGUN_DAMAGE};
        use crate::weapon_models::{
            GAMEITEM_BASEBALL_BAT, GAMEITEM_COLT_1911, GAMEITEM_SHOTGUN, GAMEITEM_THOMPSON,
            ITEM_DEF_RECORD_BYTES,
        };

        let fixture = TestFixture::new("m32-3d-weapons");

        // Build synthetic `tables/predmety.def` with authentic GAMEITEM_* indices.
        let mut predmety = vec![0u8; (GAMEITEM_SHOTGUN + 1) * ITEM_DEF_RECORD_BYTES];
        let write_item = |buf: &mut [u8], id: usize, name: &[u8], model: &[u8]| {
            let base = id * ITEM_DEF_RECORD_BYTES;
            buf[base..base + name.len()].copy_from_slice(name);
            buf[base + 0x24..base + 0x24 + model.len()].copy_from_slice(model);
        };
        write_item(
            &mut predmety,
            GAMEITEM_BASEBALL_BAT,
            b"Baseballka",
            b"baseball.i3d",
        );
        write_item(
            &mut predmety,
            GAMEITEM_COLT_1911,
            b"Colt 1911",
            b"colt1911.i3d",
        );
        write_item(
            &mut predmety,
            GAMEITEM_THOMPSON,
            b"Thompson 1928",
            b"thompson.i3d",
        );
        write_item(&mut predmety, GAMEITEM_SHOTGUN, b"Pumpa", b"pumpa.i3d");
        fixture.write("tables/predmety.def", &predmety);

        // Synthetic 3D `.4ds` models: Tommy with `r_hand`, Colt 1911 with `zaver1` slide,
        // plus Thompson, Pump Shotgun, and Baseball Bat.
        fixture.write(
            "Models/Tommy.4ds",
            &four_ds(&[dummy_frame_bytes(b"base"), dummy_frame_bytes(b"r_hand")]),
        );
        fixture.write(
            "Models/colt1911.4ds",
            &four_ds(&[dummy_frame_bytes(b"zaver1")]),
        );
        fixture.write(
            "Models/thompson.4ds",
            &four_ds(&[dummy_frame_bytes(b"body")]),
        );
        fixture.write("Models/pumpa.4ds", &four_ds(&[dummy_frame_bytes(b"body")]));
        fixture.write(
            "Models/baseball.4ds",
            &four_ds(&[dummy_frame_bytes(b"body")]),
        );

        // Synthetic `.5ds` clips so idle & MeleeSwing animations bind and tick.
        fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/boj basb z LH.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/boj box L direct.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/AutoRidicStativ.5ds", &synthetic_5ds(b"base"));

        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        session
            .select_host_message_pump(HostMessagePumpMode::NoWindow)
            .unwrap();

        // Spawn Tommy as a real loaded `I3D_model` containing the `r_hand` bone.
        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
        let player = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(2);
        let player_model = session
            .driver
            .create_model_frame(&mut session.arena, &session.resources, scene)
            .unwrap();
        assert_eq!(
            session
                .caches
                .open_static_model(
                    &mut session.arena,
                    &session.installation,
                    player_model,
                    b"Tommy.i3d",
                    &mut session.cache_memory,
                )
                .unwrap(),
            0
        );
        let player_frame = player_model.root();
        session
            .arena
            .link_frame(player_frame, Some(primary), 0)
            .unwrap();
        session
            .arena
            .set_frame_position(player_frame, [0.0, 0.0, 0.0])
            .unwrap();
        session
            .arena
            .set_frame_direction(player_frame, [0.0, 0.0, 1.0], 0.0)
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();
        session.arena.scene_add_frame(scene, player_frame).unwrap();
        session.arena.release(player_frame).unwrap();
        let player_ref = session.arena.lookup_reference(player_frame);
        session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .base_state_mut_for_test(player)
            .frame = Some(player_ref);
        session.game_inline.set_player(Some(player));

        let r_hand = find_child_frame(
            &session.arena,
            player_frame,
            Some(b"r_hand"),
            ENUMF_ALL,
            MAX_LOOKUP_VISITS,
        )
        .unwrap()
        .expect("Tommy model must contain r_hand bone");

        // Nearby car for in-car detach/re-attach verification.
        let (_car, _car_frame) =
            spawn_dummy_actor(&mut session, scene, 4, [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]);

        // Verify 6-slot inventory defaults (4 core slots + Molotov & Frag Grenade).
        let inv = session.gameplay_tick_state().weapons;
        assert_eq!(inv.slots.len(), 6);
        assert_eq!(inv.slots[0].label, "COLT 1911");
        assert_eq!(
            (
                inv.slots[0].loaded,
                inv.slots[0].reserve,
                inv.slots[0].mag_size
            ),
            (7, 42, 7)
        );
        assert_eq!(inv.slots[1].label, "THOMPSON 1928");
        assert_eq!(
            (
                inv.slots[1].loaded,
                inv.slots[1].reserve,
                inv.slots[1].mag_size
            ),
            (50, 150, 50)
        );
        assert_eq!(inv.slots[2].label, "PUMP SHOTGUN");
        assert_eq!(
            (
                inv.slots[2].loaded,
                inv.slots[2].reserve,
                inv.slots[2].mag_size
            ),
            (8, 32, 8)
        );
        assert_eq!(inv.slots[3].label, "BASEBALLKA");
        assert_eq!(
            (
                inv.slots[3].loaded,
                inv.slots[3].reserve,
                inv.slots[3].mag_size
            ),
            (0, 0, 0)
        );

        // Tick 1 (holstered): predmety.def loads lazily, no 3D weapon attached.
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(session.gameplay_tick_state().weapon_visual.items_loaded);
        assert_eq!(
            session.gameplay_tick_state().weapon_visual.items.len(),
            GAMEITEM_SHOTGUN + 1
        );
        assert_eq!(
            session.gameplay_tick_state().weapon_visual.attached_slot,
            None
        );
        assert_eq!(
            session
                .gameplay_tick_state()
                .weapon_visual
                .weapon_model_frame,
            None
        );

        // Select slot 1 (Colt 1911) and fire: attaches to `r_hand`, caches `zaver1`, kicks slide back -0.04m!
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    select_weapon_slot: Some(1),
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().weapon_visual.attached_slot,
            Some(0)
        );
        let colt_frame = session
            .gameplay_tick_state()
            .weapon_visual
            .weapon_model_frame
            .expect("Colt 1911 3D model attached");
        assert_eq!(
            session.arena.links(colt_frame).unwrap().parent,
            Some(r_hand)
        );
        let slide_frame = session
            .gameplay_tick_state()
            .weapon_visual
            .slide_frame
            .expect("Colt 1911 zaver1 slide cached");
        assert_eq!(
            session.gameplay_tick_state().weapon_visual.slide_kick_ms,
            120
        );
        let slide_pos_kick = session.arena.frame_local_position(slide_frame).unwrap();
        assert!(
            (slide_pos_kick[2] - (-0.04)).abs() < 1e-5,
            "slide_pos_kick={slide_pos_kick:?}"
        );

        // Decay slide kickback over 60ms -> halfway (-0.02m), then another 60ms -> back to 0.0m.
        session
            .tick_gameplay(60, &GameplayInputState::default())
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().weapon_visual.slide_kick_ms,
            60
        );
        let slide_pos_mid = session.arena.frame_local_position(slide_frame).unwrap();
        assert!(
            (slide_pos_mid[2] - (-0.02)).abs() < 1e-5,
            "slide_pos_mid={slide_pos_mid:?}"
        );
        session
            .tick_gameplay(60, &GameplayInputState::default())
            .unwrap();
        assert_eq!(session.gameplay_tick_state().weapon_visual.slide_kick_ms, 0);
        let slide_pos_rest = session.arena.frame_local_position(slide_frame).unwrap();
        assert!(
            slide_pos_rest[2].abs() < 1e-5,
            "slide_pos_rest={slide_pos_rest:?}"
        );

        // Switch to slot 2 (Thompson 1928): old Colt model cleanly released, Thompson attached to `r_hand`.
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    select_weapon_slot: Some(2),
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session.arena.frame(colt_frame).is_err());
        assert_eq!(
            session.gameplay_tick_state().weapon_visual.attached_slot,
            Some(1)
        );
        assert_eq!(
            session.gameplay_tick_state().weapon_visual.slide_frame,
            None
        );
        let thompson_frame = session
            .gameplay_tick_state()
            .weapon_visual
            .weapon_model_frame
            .expect("Thompson 3D model attached");
        assert_eq!(
            session.arena.links(thompson_frame).unwrap().parent,
            Some(r_hand)
        );

        // Switch to slot 3 (Pump Shotgun) and verify SMG stance + 65 dmg hitscan within 28m.
        session.gameplay_tick.combat_targets.push(CombatTarget {
            id: 320,
            pos_xz: [0.0, 10.0],
            radius_m: 1.2,
            health: 100,
        });
        for _ in 0..4 {
            session
                .tick_gameplay(80, &GameplayInputState::default())
                .unwrap();
        }
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    select_weapon_slot: Some(3),
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session.arena.frame(thompson_frame).is_err());
        assert_eq!(
            session.gameplay_tick_state().weapon_visual.attached_slot,
            Some(2)
        );
        let shotgun_frame = session
            .gameplay_tick_state()
            .weapon_visual
            .weapon_model_frame
            .expect("Pump Shotgun 3D model attached");
        assert_eq!(
            session.arena.links(shotgun_frame).unwrap().parent,
            Some(r_hand)
        );
        assert_eq!(session.gameplay_tick_state().weapons.active().loaded, 7);
        assert_eq!(
            session.gameplay_tick_state().player_anim_blender.active_key,
            Some(HumanAnimKey::new(
                HumanWeaponStance::Smg,
                HumanLocomotionKind::Idle
            ))
        );
        let target_hp = session
            .gameplay_tick
            .combat_targets
            .iter()
            .find(|t| t.id == 320)
            .unwrap()
            .health;
        assert_eq!(target_hp, 100 - SHOTGUN_DAMAGE);

        // Switch to slot 4 (Baseball Bat): melee slot can fire without ammo, cannot reload.
        // Wait out shotgun fire cooldown (650ms) before swinging.
        for _ in 0..10 {
            session
                .tick_gameplay(70, &GameplayInputState::default())
                .unwrap();
        }
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    select_weapon_slot: Some(4),
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session.arena.frame(shotgun_frame).is_err());
        assert_eq!(
            session.gameplay_tick_state().weapon_visual.attached_slot,
            Some(3)
        );
        let bat_frame = session
            .gameplay_tick_state()
            .weapon_visual
            .weapon_model_frame
            .expect("Baseball Bat 3D model attached");
        assert_eq!(session.arena.links(bat_frame).unwrap().parent, Some(r_hand));
        assert!(session.gameplay_tick_state().weapons.can_fire_now());
        assert!(!session.gameplay_tick_state().weapons.can_reload_now());

        // Place close melee target 2.0m ahead (+Z) and swing Baseball Bat.
        session.gameplay_tick.combat_targets.push(CombatTarget {
            id: 321,
            pos_xz: [0.0, 2.0],
            radius_m: 1.0,
            health: 100,
        });
        let shots_before_bat = session.gameplay_tick_state().combat.shots_fired;
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().combat.shots_fired,
            shots_before_bat
        );
        assert!(session.gameplay_tick_state().combat.is_melee_swinging());
        assert_eq!(
            session.gameplay_tick_state().player_anim_blender.active_key,
            Some(HumanAnimKey::new(
                HumanWeaponStance::Unarmed,
                HumanLocomotionKind::MeleeSwing
            ))
        );
        let melee_hp_after_bat = session
            .gameplay_tick
            .combat_targets
            .iter()
            .find(|t| t.id == 321)
            .unwrap()
            .health;
        assert_eq!(melee_hp_after_bat, 100 - BAT_DAMAGE);

        // Holster (`Q`): detaches Baseball Bat cleanly. Wait out melee cooldown, then unarmed punch!
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    toggle_holster: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session.arena.frame(bat_frame).is_err());
        assert_eq!(
            session.gameplay_tick_state().weapon_visual.attached_slot,
            None
        );
        assert_eq!(
            session
                .gameplay_tick_state()
                .weapon_visual
                .weapon_model_frame,
            None
        );
        for _ in 0..8 {
            session
                .tick_gameplay(60, &GameplayInputState::default())
                .unwrap();
        }
        assert!(!session.gameplay_tick_state().combat.is_melee_swinging());

        // Unarmed fist punch while holstered hits target within 2.4m for MELEE_FIST_DAMAGE (20).
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session.gameplay_tick_state().combat.is_melee_swinging());
        assert_eq!(
            session.gameplay_tick_state().player_anim_blender.active_key,
            Some(HumanAnimKey::new(
                HumanWeaponStance::Unarmed,
                HumanLocomotionKind::MeleeSwing
            ))
        );
        let melee_hp_after_punch = session
            .gameplay_tick
            .combat_targets
            .iter()
            .find(|t| t.id == 321)
            .unwrap()
            .health;
        assert_eq!(melee_hp_after_punch, 100 - BAT_DAMAGE - MELEE_FIST_DAMAGE);

        // Equip Colt 1911, board car -> weapon detaches while driving; exit car -> re-attaches!
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    select_weapon_slot: Some(1),
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().weapon_visual.attached_slot,
            Some(0)
        );
        let colt_before_car = session
            .gameplay_tick_state()
            .weapon_visual
            .weapon_model_frame
            .unwrap();

        let r_car = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(r_car.in_car);
        assert!(session.arena.frame(colt_before_car).is_err());
        assert_eq!(
            session.gameplay_tick_state().weapon_visual.attached_slot,
            None
        );

        let r_foot = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(!r_foot.in_car);
        assert_eq!(
            session.gameplay_tick_state().weapon_visual.attached_slot,
            Some(0)
        );
        let colt_final = session
            .gameplay_tick_state()
            .weapon_visual
            .weapon_model_frame
            .expect("Colt re-attached after car exit");
        assert_eq!(
            session.arena.links(colt_final).unwrap().parent,
            Some(r_hand)
        );

        // Teardown while weapon is still attached must leave strictly zero leaks!
        session.release_gameplay_tick_host().unwrap();
        assert!(session.arena.frame(colt_final).is_err());
        assert_eq!(
            *session.gameplay_tick_state(),
            GameplaySessionState::default()
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn ballistics_and_steamship_tick_release_cleanly() {
        use crate::campaign_missions::ParnikPhase;
        use crate::combat_gameplay::CombatTarget;

        // --- Part 1: Gunshot ballistics FX (casings, tracers, impact sparks, muzzle star, retry clear) ---
        {
            let fixture = TestFixture::new("m33-ballistics-fx");
            let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
            let (player, _player_frame) =
                spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            session.game_inline.set_player(Some(player));

            // Place target directly ahead so Colt 1911 shot lands and spawns 5 impact sparks.
            session.gameplay_tick.combat_targets.push(CombatTarget {
                id: 330,
                pos_xz: [0.0, 10.0],
                radius_m: 1.5,
                health: 100,
            });

            session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        select_weapon_slot: Some(1),
                        fire_weapon: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();

            let fx = &session.gameplay_tick_state().ballistics_fx;
            assert_eq!(fx.casings.len(), 1);
            assert!(!fx.casings[0].is_shotgun_hull);
            assert_eq!(fx.tracers.len(), 1);
            assert!(!fx.tracers[0].is_pellet);
            assert_eq!(fx.sparks.len(), 5);
            assert_eq!(fx.muzzle_star_ms, 75);
            assert!((fx.muzzle_star_scale - 1.0).abs() < 1e-6);

            // Advance time so muzzle star and tracers expire, while casing remains briefly.
            for _ in 0..4 {
                session
                    .tick_gameplay(50, &GameplayInputState::default())
                    .unwrap();
            }
            assert_eq!(
                session.gameplay_tick_state().ballistics_fx.muzzle_star_ms,
                0
            );
            assert!(session
                .gameplay_tick_state()
                .ballistics_fx
                .tracers
                .is_empty());

            // Clear targets and fire Pump Shotgun (slot 3): spawns red hull + 5 buckshot pellet tracers.
            session.gameplay_tick.combat_targets.clear();
            for _ in 0..4 {
                session
                    .tick_gameplay(70, &GameplayInputState::default())
                    .unwrap();
            }
            session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        select_weapon_slot: Some(3),
                        fire_weapon: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();

            let fx_shotgun = &session.gameplay_tick_state().ballistics_fx;
            assert!(fx_shotgun.casings.iter().any(|c| c.is_shotgun_hull));
            assert_eq!(fx_shotgun.tracers.len(), 5);
            assert!(fx_shotgun.tracers.iter().all(|t| t.is_pellet));
            assert_eq!(fx_shotgun.muzzle_star_ms, 75);
            assert!((fx_shotgun.muzzle_star_scale - 1.6).abs() < 1e-6);

            // Retry from game over must clear all active ballistics FX.
            session.gameplay_tick.combat.game_over = true;
            session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        retry_game_over: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            let fx_cleared = &session.gameplay_tick_state().ballistics_fx;
            assert!(fx_cleared.casings.is_empty());
            assert!(fx_cleared.tracers.is_empty());
            assert!(fx_cleared.sparks.is_empty());
            assert_eq!(fx_cleared.muzzle_star_ms, 0);

            session.release_gameplay_tick_host().unwrap();
            assert_eq!(
                *session.gameplay_tick_state(),
                GameplaySessionState::default()
            );
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }

        // The steamship still has a host-owned combat objective.
        {
            let fixture = TestFixture::new("m33-mise14-parnik");
            let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
            let (player, player_frame) =
                spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            session.game_inline.set_player(Some(player));

            session.enable_mise01_mission("mise14-parnik", [0.0, 0.0, 0.0], 0.0);
            assert!(session.gameplay_tick_state().mise14_parnik.active);
            assert!(!session.gameplay_tick_state().mise01.active);
            assert_eq!(
                session.gameplay_tick_state().mise14_parnik.phase,
                ParnikPhase::FindCouncilman
            );

            // Approach the councilman on the upper deck stage -> EliminateCouncilman.
            let councilman = session.gameplay_tick_state().mise14_parnik.councilman_xz;
            session
                .arena
                .set_frame_position(player_frame, [councilman[0], 0.0, councilman[1] - 8.0])
                .unwrap();
            session.arena.update_frame(player_frame).unwrap();
            session
                .tick_gameplay(16, &GameplayInputState::default())
                .unwrap();
            assert_eq!(
                session.gameplay_tick_state().mise14_parnik.phase,
                ParnikPhase::EliminateCouncilman
            );

            // Fire Colt 1911 at the councilman -> spawns ballistics FX & transitions to EscapeToBoat.
            session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        select_weapon_slot: Some(1),
                        fire_weapon: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            assert_eq!(session.gameplay_tick_state().ballistics_fx.casings.len(), 1);
            assert_eq!(
                session.gameplay_tick_state().mise14_parnik.phase,
                ParnikPhase::EscapeToBoat
            );

            // Reach Paulie's stern escape boat -> MissionComplete.
            let boat = session
                .gameplay_tick_state()
                .mise14_parnik
                .active_waypoint_xz()
                .expect("boat waypoint active");
            session
                .arena
                .set_frame_position(player_frame, [boat[0], 0.0, boat[1]])
                .unwrap();
            session.arena.update_frame(player_frame).unwrap();
            session
                .tick_gameplay(16, &GameplayInputState::default())
                .unwrap();
            assert_eq!(
                session.gameplay_tick_state().mise14_parnik.phase,
                ParnikPhase::MissionComplete
            );
            assert!(session
                .gameplay_tick_state()
                .mise14_parnik
                .mission_banner()
                .is_some());

            session.release_gameplay_tick_host().unwrap();
            assert_eq!(
                *session.gameplay_tick_state(),
                GameplaySessionState::default()
            );
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }
    }

    fn spawn_named_dummy_actor(
        session: &mut MissionLoadSession,
        scene: SceneKey,
        actor_kind: u32,
        name: &[u8],
        pos: [f32; 3],
        dir: [f32; 3],
    ) -> (ActorReferenceId, FrameKey) {
        let (actor, frame) = spawn_dummy_actor(session, scene, actor_kind, pos, dir);
        session.arena.set_frame_name(frame, Some(name)).unwrap();
        (actor, frame)
    }

    #[test]
    fn milestone34_fallback_spawn_priority_tommy_free_walk_and_zero_leaks() {
        let fixture = TestFixture::new("m34-fallback-tommy");
        let (mut session, scene, cam) = open_gameplay_test_session(&fixture);

        // Place competing candidates: active camera, EnergyMeter, interior detector, and Tommy entity.
        session
            .arena
            .set_frame_position(cam.frame(), [100.0, 7.0, 150.0])
            .unwrap();
        session
            .arena
            .set_frame_direction(cam.frame(), [0.0, 0.0, 1.0], 0.0)
            .unwrap();
        session.arena.update_frame(cam.frame()).unwrap();

        spawn_named_dummy_actor(
            &mut session,
            scene,
            5,
            b"EnergyMeter",
            [900.0, 50.0, 900.0],
            [0.0, 0.0, 1.0],
        );
        spawn_named_dummy_actor(
            &mut session,
            scene,
            5,
            b"recepc_hotel",
            [200.0, 2.0, 300.0],
            [0.0, 0.0, 1.0],
        );
        spawn_named_dummy_actor(
            &mut session,
            scene,
            27,
            b"Tommy_hotel",
            [-531.8, 5.5, -437.9],
            [1.0, 0.0, 0.0],
        );

        // Tick 1: Tier 1 Tommy* entity must win over active camera and detectors.
        let r1 = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(session.gameplay_tick_state().free_camera_anchor_active);
        assert_eq!(session.gameplay_tick_state().camera_distance_mode, 2);
        assert!(
            (r1.player_pos[0] - (-531.8)).abs() < 1e-3,
            "pos={:?}",
            r1.player_pos
        );
        assert!(
            (r1.player_pos[1] - 5.5).abs() < 1e-3,
            "pos={:?}",
            r1.player_pos
        );
        assert!(
            (r1.player_pos[2] - (-437.9)).abs() < 1e-3,
            "pos={:?}",
            r1.player_pos
        );
        assert!(
            (r1.player_yaw - FRAC_PI_2).abs() < 1e-3,
            "yaw={}",
            r1.player_yaw
        );
        assert!(
            (r1.camera_pos[1] - (5.5 + FREE_CAM_EYE_HEIGHT_M)).abs() < 1e-2,
            "cam_pos={:?}",
            r1.camera_pos
        );
        assert!(
            r1.camera_target[0] > r1.camera_pos[0] + 5.0,
            "cam_pos={:?} cam_target={:?}",
            r1.camera_pos,
            r1.camera_target
        );

        // WASD free-walk + Mouse-Look exploration works cleanly inside the scene.
        let walk_look = GameplayInputState {
            forward: 1.0,
            look_yaw_delta: 0.05,
            look_pitch_delta: -0.02,
            ..GameplayInputState::default()
        };
        let mut last = r1.clone();
        for _ in 0..8 {
            last = session.tick_gameplay(50, &walk_look).unwrap();
        }
        assert!(
            last.player_pos[0] > r1.player_pos[0] + 0.4,
            "start={:?} walked={:?}",
            r1.player_pos,
            last.player_pos
        );
        assert!(
            last.player_yaw > r1.player_yaw + 0.2,
            "yaw before={} after={}",
            r1.player_yaw,
            last.player_yaw
        );
        assert!(
            last.camera_target[1] > last.camera_pos[1] + 0.5,
            "pitch up look: cam={:?} target={:?}",
            last.camera_pos,
            last.camera_target
        );

        session.release_gameplay_tick_host().unwrap();
        assert_eq!(
            *session.gameplay_tick_state(),
            GameplaySessionState::default()
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn milestone34_fallback_spawn_tiers_camera_detector_default_and_actor_player_unchanged() {
        // --- Tier 2a: Active camera wins when Tommy* is at/near origin, beating detectors & EnergyMeter ---
        {
            let fixture = TestFixture::new("m34-fallback-active-cam");
            let (mut session, scene, cam) = open_gameplay_test_session(&fixture);

            // Origin and near-origin Tommy entities (len_sq <= 0.25) must be skipped.
            spawn_named_dummy_actor(
                &mut session,
                scene,
                27,
                b"Tommy_origin",
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
            );
            spawn_named_dummy_actor(
                &mut session,
                scene,
                27,
                b"Player_tiny",
                [0.1, 0.1, 0.1],
                [0.0, 0.0, 1.0],
            );
            spawn_named_dummy_actor(
                &mut session,
                scene,
                5,
                b"EnergyMeter",
                [50.0, 5.0, 50.0],
                [0.0, 0.0, 1.0],
            );
            spawn_named_dummy_actor(
                &mut session,
                scene,
                5,
                b"bar_saliery",
                [-1783.0, -5.5, 20.0],
                [0.0, 0.0, 1.0],
            );

            session
                .arena
                .set_frame_position(cam.frame(), [-120.0, 4.2, 85.0])
                .unwrap();
            session
                .arena
                .set_frame_direction(cam.frame(), [-1.0, 0.0, 0.0], 0.0)
                .unwrap();
            session.arena.update_frame(cam.frame()).unwrap();

            let r = session
                .tick_gameplay(16, &GameplayInputState::default())
                .unwrap();
            assert!(
                (r.camera_pos[0] - (-120.0)).abs() < 1e-3,
                "cam={:?}",
                r.camera_pos
            );
            assert!(
                (r.camera_pos[1] - 4.2).abs() < 1e-3,
                "cam={:?}",
                r.camera_pos
            );
            assert!(
                (r.camera_pos[2] - 85.0).abs() < 1e-3,
                "cam={:?}",
                r.camera_pos
            );
            assert!(
                r.camera_target[0] < r.camera_pos[0] - 5.0,
                "cam={:?} target={:?}",
                r.camera_pos,
                r.camera_target
            );

            session.release_gameplay_tick_host().unwrap();
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }

        // --- Tier 2b: Named "intro_cam" frame wins when active_camera is at origin ---
        {
            let fixture = TestFixture::new("m34-fallback-named-cam");
            let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
            let primary = session.arena.scene_primary_sector(scene).unwrap().frame();

            let intro_cam = session.arena.create_dummy_frame().unwrap();
            session
                .arena
                .set_frame_name(intro_cam, Some(b"intro_cam"))
                .unwrap();
            session
                .arena
                .link_frame(intro_cam, Some(primary), 0)
                .unwrap();
            session
                .arena
                .set_frame_position(intro_cam, [42.0, 3.0, -77.0])
                .unwrap();
            session
                .arena
                .set_frame_direction(intro_cam, [0.0, 0.0, -1.0], 0.0)
                .unwrap();
            session.arena.update_frame(intro_cam).unwrap();
            session.arena.scene_add_frame(scene, intro_cam).unwrap();
            session.arena.release(intro_cam).unwrap();

            spawn_named_dummy_actor(
                &mut session,
                scene,
                5,
                b"bar_start",
                [300.0, 1.0, 300.0],
                [0.0, 0.0, 1.0],
            );

            let r = session
                .tick_gameplay(16, &GameplayInputState::default())
                .unwrap();
            assert!(
                (r.camera_pos[0] - 42.0).abs() < 1e-3,
                "cam={:?}",
                r.camera_pos
            );
            assert!(
                (r.camera_pos[1] - 3.0).abs() < 1e-3,
                "cam={:?}",
                r.camera_pos
            );
            assert!(
                (r.camera_pos[2] - (-77.0)).abs() < 1e-3,
                "cam={:?}",
                r.camera_pos
            );
            assert!(
                r.camera_target[2] < r.camera_pos[2] - 5.0,
                "cam={:?} target={:?}",
                r.camera_pos,
                r.camera_target
            );

            session.release_gameplay_tick_host().unwrap();
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }

        // --- Tier 3: Named interior detector wins over generic detector & skips EnergyMeter ---
        {
            let fixture = TestFixture::new("m34-fallback-detector");
            let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);

            spawn_named_dummy_actor(
                &mut session,
                scene,
                5,
                b"EnergyMeter",
                [500.0, 20.0, 500.0],
                [0.0, 0.0, 1.0],
            );
            spawn_named_dummy_actor(
                &mut session,
                scene,
                5,
                b"misc_trigger",
                [80.0, 1.0, 80.0],
                [0.0, 0.0, 1.0],
            );
            spawn_named_dummy_actor(
                &mut session,
                scene,
                5,
                b"saliery_bar_main",
                [-1783.0, -5.5, 20.0],
                [0.0, 0.0, 1.0],
            );

            let r = session
                .tick_gameplay(16, &GameplayInputState::default())
                .unwrap();
            assert!(
                (r.player_pos[0] - (-1783.0)).abs() < 1e-2,
                "pos={:?}",
                r.player_pos
            );
            assert!(
                (r.player_pos[1] - (-5.5)).abs() < 1e-2,
                "pos={:?}",
                r.player_pos
            );
            assert!(
                (r.player_pos[2] - 20.0).abs() < 1e-2,
                "pos={:?}",
                r.player_pos
            );
            assert!(
                (r.camera_pos[1] - (-5.5 + FREE_CAM_EYE_HEIGHT_M)).abs() < 1e-2,
                "cam={:?}",
                r.camera_pos
            );

            session.release_gameplay_tick_host().unwrap();
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }

        // --- Tier 4: Default [10.0, 5.0, 10.0] when only EnergyMeter & non-finite/origin actors exist ---
        {
            let fixture = TestFixture::new("m34-fallback-default");
            let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);

            spawn_named_dummy_actor(
                &mut session,
                scene,
                5,
                b"EnergyMeter",
                [500.0, 20.0, 500.0],
                [0.0, 0.0, 1.0],
            );
            let (_bad_actor, bad_frame) = spawn_named_dummy_actor(
                &mut session,
                scene,
                27,
                b"Tommy_nan",
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
            );
            let _ = session
                .arena
                .set_frame_position(bad_frame, [f32::NAN, 1.0, 2.0]);

            let r = session
                .tick_gameplay(16, &GameplayInputState::default())
                .unwrap();
            assert_eq!(r.player_pos, FALLBACK_DEFAULT_SPAWN_POS);
            assert!(r.camera_pos.iter().all(|v| v.is_finite()));
            assert!(r.camera_target.iter().all(|v| v.is_finite()));

            session.release_gameplay_tick_host().unwrap();
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }

        // --- Guardrail: Real ACTOR_PLAYER scenes are completely unaffected ---
        {
            let fixture = TestFixture::new("m34-actor-player-unchanged");
            let (mut session, scene, cam) = open_gameplay_test_session(&fixture);

            // Real ACTOR_PLAYER at origin [0, 0, 0] must NOT trigger fallback spawn!
            let (player, _player_frame) =
                spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            session.game_inline.set_player(Some(player));

            // Add tempting fallback candidates that must be completely ignored.
            session
                .arena
                .set_frame_position(cam.frame(), [100.0, 7.0, 150.0])
                .unwrap();
            session.arena.update_frame(cam.frame()).unwrap();
            spawn_named_dummy_actor(
                &mut session,
                scene,
                27,
                b"Tommy_cutscene",
                [-531.8, 5.5, -437.9],
                [1.0, 0.0, 0.0],
            );
            spawn_named_dummy_actor(
                &mut session,
                scene,
                5,
                b"recepc_hotel",
                [200.0, 2.0, 300.0],
                [0.0, 0.0, 1.0],
            );

            let r = session
                .tick_gameplay(16, &GameplayInputState::default())
                .unwrap();
            assert!(!session.gameplay_tick_state().free_camera_anchor_active);
            assert_eq!(session.gameplay_tick_state().camera_distance_mode, 0);
            assert_eq!(r.player_pos, [0.0, 0.0, 0.0]);
            assert!(
                (r.camera_pos[2] - (-3.6)).abs() < 0.1,
                "cam={:?}",
                r.camera_pos
            );

            session.release_gameplay_tick_host().unwrap();
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }
    }

    #[test]
    fn throwables_hostile_return_fire_medkit_and_campaign_transition_release_cleanly() {
        use crate::campaign_missions::ChapterPhase;
        use crate::combat_gameplay::{
            GRENADE_COOLDOWN_MS, GRENADE_INITIAL_AMMO, GRENADE_LABEL, MOLOTOV_COOLDOWN_MS,
            MOLOTOV_INITIAL_AMMO, MOLOTOV_LABEL, SLOT_GRENADE, SLOT_MOLOTOV,
        };
        use crate::grenade_explosions::{ThrowableKind, MOLOTOV_SMALL_FIRE_COUNT};

        // Exercise the standalone host loadout, both models, flight and impact.
        {
            let fixture = TestFixture::new("m35-throwables-freeride");
            fixture.write(
                "Models/Tommy.4ds",
                &four_ds(&[dummy_frame_bytes(b"base"), dummy_frame_bytes(b"r_hand")]),
            );
            fixture.write("Models/2mol.4ds", &four_ds(&[dummy_frame_bytes(b"bottle")]));
            fixture.write(
                "Models/2grenade.4ds",
                &four_ds(&[dummy_frame_bytes(b"body")]),
            );
            fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
            fixture.write("Anims/boj basb z LH.5ds", &synthetic_5ds(b"base"));

            let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
            session
                .select_host_message_pump(HostMessagePumpMode::NoWindow)
                .unwrap();

            let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
            let player = session
                .loader
                .as_mut()
                .unwrap()
                .content
                .create_mission_actor_for_test(2);
            let player_model = session
                .driver
                .create_model_frame(&mut session.arena, &session.resources, scene)
                .unwrap();
            assert_eq!(
                session
                    .caches
                    .open_static_model(
                        &mut session.arena,
                        &session.installation,
                        player_model,
                        b"Tommy.i3d",
                        &mut session.cache_memory,
                    )
                    .unwrap(),
                0
            );
            let player_frame = player_model.root();
            session
                .arena
                .link_frame(player_frame, Some(primary), 0)
                .unwrap();
            session
                .arena
                .set_frame_position(player_frame, [0.0, 0.0, 0.0])
                .unwrap();
            session
                .arena
                .set_frame_direction(player_frame, [0.0, 0.0, 1.0], 0.0)
                .unwrap();
            session.arena.update_frame(player_frame).unwrap();
            session.arena.scene_add_frame(scene, player_frame).unwrap();
            session.arena.release(player_frame).unwrap();
            let player_ref = session.arena.lookup_reference(player_frame);
            session
                .loader
                .as_mut()
                .unwrap()
                .content
                .actors
                .world
                .base_state_mut_for_test(player)
                .frame = Some(player_ref);
            session.game_inline.set_player(Some(player));

            let r_hand = find_child_frame(
                &session.arena,
                player_frame,
                Some(b"r_hand"),
                ENUMF_ALL,
                MAX_LOOKUP_VISITS,
            )
            .unwrap()
            .expect("Tommy model has r_hand bone");

            // Verify 6-slot weapon inventory defaults for Molotov (slot 4) & Frag Grenade (slot 5).
            let inv = session.gameplay_tick_state().weapons;
            assert_eq!(inv.slots.len(), 6);
            assert_eq!(inv.slots[SLOT_MOLOTOV].label, MOLOTOV_LABEL);
            assert_eq!(inv.slots[SLOT_MOLOTOV].loaded, MOLOTOV_INITIAL_AMMO as u16);
            assert_eq!(inv.slots[SLOT_MOLOTOV].reserve, 0);
            assert_eq!(inv.slots[SLOT_MOLOTOV].cooldown_ms, MOLOTOV_COOLDOWN_MS);
            assert!(inv.slots[SLOT_MOLOTOV].is_throwable);
            assert_eq!(inv.slots[SLOT_GRENADE].label, GRENADE_LABEL);
            assert_eq!(inv.slots[SLOT_GRENADE].loaded, GRENADE_INITIAL_AMMO as u16);
            assert_eq!(inv.slots[SLOT_GRENADE].reserve, 0);
            assert_eq!(inv.slots[SLOT_GRENADE].cooldown_ms, GRENADE_COOLDOWN_MS);
            assert!(inv.slots[SLOT_GRENADE].is_throwable);

            session.enable_mise01_mission("free_day", [0.0, 0.0, 0.0], 0.0);
            assert_eq!(
                session.gameplay_tick_state().active_mission_name,
                "free_day"
            );
            assert!(session.gameplay_tick_state().freeride_economy.active);
            assert!(session.uses_host_weapons());
            assert!(!session.gameplay_tick_state().campaign_chapter.active);
            assert_eq!(session.gameplay_tick_state().hostile_ai.active_count(), 0);
            assert_eq!(session.next_campaign_transition_target(), None);

            let car0 = [-5.0, 16.0];
            session
                .arena
                .set_frame_position(player_frame, [car0[0], 0.0, car0[1] - 13.0])
                .unwrap();
            session.arena.update_frame(player_frame).unwrap();

            // Select slot 5 (Molotov) -> attaches models/2mol.4ds to r_hand, cannot reload.
            session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        select_weapon_slot: Some(5),
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            assert_eq!(
                session.gameplay_tick_state().weapon_visual.attached_slot,
                Some(SLOT_MOLOTOV)
            );
            let mol_frame = session
                .gameplay_tick_state()
                .weapon_visual
                .weapon_model_frame
                .expect("Molotov 3D model attached");
            assert_eq!(session.arena.links(mol_frame).unwrap().parent, Some(r_hand));
            assert!(!session.gameplay_tick_state().weapons.can_reload_now());

            session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        fire_weapon: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            assert_eq!(
                session.gameplay_tick_state().weapons.slots[SLOT_MOLOTOV].loaded,
                MOLOTOV_INITIAL_AMMO as u16 - 1
            );
            assert_eq!(
                session
                    .gameplay_tick_state()
                    .grenade_explosions
                    .projectiles
                    .len(),
                1
            );
            assert_eq!(
                session.gameplay_tick_state().grenade_explosions.projectiles[0].kind,
                ThrowableKind::Molotov
            );
            assert!(session.gameplay_tick_state().combat.is_melee_swinging());

            let mut shook = false;
            for _ in 0..35 {
                session
                    .tick_gameplay(50, &GameplayInputState::default())
                    .unwrap();
                if session.gameplay_tick_state().crash_shake_ms >= 280
                    && session.gameplay_tick_state().crash_shake_intensity >= 0.65
                {
                    shook = true;
                }
                if !session
                    .gameplay_tick_state()
                    .grenade_explosions
                    .fire_zones
                    .is_empty()
                {
                    break;
                }
            }
            assert!(shook, "Molotov detonation should trigger explosion shake");
            assert_eq!(
                session
                    .gameplay_tick_state()
                    .grenade_explosions
                    .fire_zones
                    .len(),
                1 + MOLOTOV_SMALL_FIRE_COUNT
            );
            assert!(session.manual_campaign_transition_target().is_none());

            // Switch to slot 6 (Frag Grenade) -> old Molotov model released, 2grenade.4ds attached.
            for _ in 0..12 {
                session
                    .tick_gameplay(70, &GameplayInputState::default())
                    .unwrap();
            }
            let car1 = [5.0, 26.0];
            session
                .arena
                .set_frame_position(player_frame, [car1[0], 0.0, car1[1] - 13.0])
                .unwrap();
            session.arena.update_frame(player_frame).unwrap();
            session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        select_weapon_slot: Some(6),
                        fire_weapon: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            assert!(session.arena.frame(mol_frame).is_err());
            assert_eq!(
                session.gameplay_tick_state().weapon_visual.attached_slot,
                Some(SLOT_GRENADE)
            );
            let grn_frame = session
                .gameplay_tick_state()
                .weapon_visual
                .weapon_model_frame
                .expect("Frag Grenade 3D model attached");
            assert_eq!(session.arena.links(grn_frame).unwrap().parent, Some(r_hand));
            assert_eq!(
                session.gameplay_tick_state().weapons.slots[SLOT_GRENADE].loaded,
                GRENADE_INITIAL_AMMO as u16 - 1
            );
            assert_eq!(
                session
                    .gameplay_tick_state()
                    .grenade_explosions
                    .projectiles
                    .len(),
                1
            );
            assert_eq!(
                session.gameplay_tick_state().grenade_explosions.projectiles[0].kind,
                ThrowableKind::FragGrenade
            );

            // Wait for the fuse and verify the blast, without inventing target cars.
            for _ in 0..80 {
                session
                    .tick_gameplay(70, &GameplayInputState::default())
                    .unwrap();
                if session
                    .gameplay_tick_state()
                    .grenade_explosions
                    .projectiles
                    .is_empty()
                {
                    break;
                }
            }
            assert!(session
                .gameplay_tick_state()
                .grenade_explosions
                .projectiles
                .is_empty());
            assert!(
                !session
                    .gameplay_tick_state()
                    .grenade_explosions
                    .smoke_trails
                    .is_empty(),
                "Frag Grenade blast must spawn rising smoke trails"
            );

            assert!(session.next_campaign_transition_target().is_none());
            assert_eq!(session.gameplay_tick_state().hostile_ai.active_count(), 0);
            session.release_gameplay_tick_host().unwrap();
            assert!(session.arena.frame(grn_frame).is_err());
            assert_eq!(
                *session.gameplay_tick_state(),
                GameplaySessionState::default()
            );
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }

        // --- Part 2: campaign_chapter (MISE07B-CHULIGANI) hostile return-fire, headshot multiplier, Medkit heal, completion ---
        {
            let fixture = TestFixture::new("m35-campaign-chapter");
            let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
            let (player, player_frame) =
                spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            session.game_inline.set_player(Some(player));

            session.enable_mise01_mission("MISE07B-CHULIGANI", [0.0, 0.0, 0.0], 0.0);
            assert!(session.gameplay_tick_state().campaign_chapter.active);
            assert_eq!(
                session.gameplay_tick_state().campaign_chapter.enemy_count,
                4
            );
            assert_eq!(session.gameplay_tick_state().hostile_ai.active_count(), 4);
            assert_eq!(session.next_campaign_transition_target(), None);

            // Step into engagement range (< 32 m) and let hostile AI open return fire.
            let mut saw_enemy_tracer = false;
            let mut saw_blood_splash = false;
            for _ in 0..50 {
                session
                    .tick_gameplay(60, &GameplayInputState::default())
                    .unwrap();
                if session
                    .gameplay_tick_state()
                    .ballistics_fx
                    .tracers
                    .iter()
                    .any(|t| t.is_enemy)
                {
                    saw_enemy_tracer = true;
                }
                if session.gameplay_tick_state().combat.blood_splash_ms > 0 {
                    saw_blood_splash = true;
                }
                if saw_enemy_tracer
                    && saw_blood_splash
                    && session.gameplay_tick_state().combat.player_health < 100
                {
                    break;
                }
            }
            assert!(
                saw_enemy_tracer,
                "hostile AI must spawn incoming enemy tracers"
            );
            assert!(saw_blood_splash, "hostile hits must trigger blood splash");
            let damaged_hp = session.gameplay_tick_state().combat.player_health;
            assert!(
                damaged_hp < 100,
                "player should have taken return-fire damage"
            );

            // Blood splash timer decays across ticks.
            let splash_before = session.gameplay_tick_state().combat.blood_splash_ms;
            session
                .tick_gameplay(50, &GameplayInputState::default())
                .unwrap();
            assert!(session.gameplay_tick_state().combat.blood_splash_ms < splash_before);

            // Move to wall Medkit station and press G (`use_medkit_pressed`) -> heals up to +50 HP.
            let medkit = session
                .gameplay_tick_state()
                .campaign_chapter
                .medkit_blip()
                .expect("MISE04-MOTOREST has wall Medkit");
            session.restore_player_lives(35, 100);
            session
                .arena
                .set_frame_position(player_frame, [medkit[0], 0.0, medkit[1]])
                .unwrap();
            session.arena.update_frame(player_frame).unwrap();
            session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        use_medkit_pressed: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            assert!(session.gameplay_tick_state().campaign_chapter.medkit_used);
            assert_eq!(session.gameplay_tick_state().combat.player_health, 85);

            // Reach objective waypoint -> transitions ActiveObjective -> EliminateHostiles.
            let target_xz = session.gameplay_tick_state().campaign_chapter.target_xz;
            session
                .arena
                .set_frame_position(player_frame, [target_xz[0], 0.0, target_xz[1]])
                .unwrap();
            session.arena.update_frame(player_frame).unwrap();
            session
                .tick_gameplay(16, &GameplayInputState::default())
                .unwrap();
            assert_eq!(
                session.gameplay_tick_state().campaign_chapter.phase,
                ChapterPhase::EliminateHostiles
            );

            // Aim at head level (`camera_pitch = -0.10`) with Colt 1911 (40 * 1.5 = 60 dmg):
            // 1 shot leaves nearest hostile at 40 HP; 2nd shot eliminates it!
            session.gameplay_tick.camera_pitch = -0.10;
            session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        select_weapon_slot: Some(1),
                        fire_weapon: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            assert_eq!(
                session
                    .gameplay_tick_state()
                    .campaign_chapter
                    .alive_enemy_count(),
                4
            );
            assert!(
                session
                    .gameplay_tick_state()
                    .campaign_chapter
                    .enemies_slice()
                    .iter()
                    .any(|e| (e.hp - 40.0).abs() < 1e-3),
                "headshot 1.5x multiplier should drop 100 HP hostile to 40 HP"
            );

            // Wait out Colt cooldown and finish the first hostile.
            for _ in 0..4 {
                session
                    .tick_gameplay(70, &GameplayInputState::default())
                    .unwrap();
            }
            session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        fire_weapon: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            assert_eq!(
                session
                    .gameplay_tick_state()
                    .campaign_chapter
                    .alive_enemy_count(),
                3
            );
            assert_eq!(session.gameplay_tick_state().hostile_ai.active_count(), 3);

            // Finish remaining 3 hostiles with a Frag Grenade blast at the objective -> ReachExit!
            session.gameplay_tick.grenade_explosions.throw_projectile(
                ThrowableKind::FragGrenade,
                [target_xz[0], 0.5, target_xz[1]],
                [0.0, 0.0, 1.0],
                0.0,
            );
            if let Some(proj) = session
                .gameplay_tick
                .grenade_explosions
                .projectiles
                .last_mut()
            {
                proj.pos = [target_xz[0], 0.12, target_xz[1]];
                proj.vel = [0.0; 3];
                proj.at_rest = true;
                proj.fuse_remaining_ms = 50;
            }
            session
                .tick_gameplay(60, &GameplayInputState::default())
                .unwrap();
            assert_eq!(
                session
                    .gameplay_tick_state()
                    .campaign_chapter
                    .alive_enemy_count(),
                0
            );
            assert_eq!(session.gameplay_tick_state().hostile_ai.active_count(), 0);
            assert_eq!(
                session.gameplay_tick_state().campaign_chapter.phase,
                ChapterPhase::ReachExit
            );

            // Reach exit waypoint -> Complete -> next_campaign_transition_target == Some("mise08-hotel").
            let exit_xz = session.gameplay_tick_state().campaign_chapter.exit_xz;
            session
                .arena
                .set_frame_position(player_frame, [exit_xz[0], 0.0, exit_xz[1]])
                .unwrap();
            session.arena.update_frame(player_frame).unwrap();
            session
                .tick_gameplay(16, &GameplayInputState::default())
                .unwrap();
            assert_eq!(
                session.gameplay_tick_state().campaign_chapter.phase,
                ChapterPhase::Complete
            );
            assert_eq!(
                session.next_campaign_transition_target(),
                Some("mise08-hotel")
            );

            // Retry from game over clears grenade_explosions and resets chapter cleanly.
            session.gameplay_tick.combat.game_over = true;
            session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        retry_game_over: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            assert!(session
                .gameplay_tick_state()
                .grenade_explosions
                .projectiles
                .is_empty());
            assert!(session
                .gameplay_tick_state()
                .grenade_explosions
                .fire_zones
                .is_empty());
            assert_eq!(
                session.gameplay_tick_state().campaign_chapter.phase,
                ChapterPhase::ActiveObjective
            );

            session.release_gameplay_tick_host().unwrap();
            assert_eq!(
                *session.gameplay_tick_state(),
                GameplaySessionState::default()
            );
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }
    }

    #[test]
    fn milestone36_interior_spawn_rejects_exterior_cameras_and_selects_densest_interior_sector() {
        fn add_prepared_interior_sector(
            session: &mut MissionLoadSession,
            scene: SceneKey,
            name: &[u8],
            bbox: [[f32; 3]; 2],
        ) -> SectorKey {
            let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
            let sector = session.arena.create_sector_frame().unwrap();
            session
                .arena
                .set_frame_name(sector.frame(), Some(name))
                .unwrap();
            session
                .arena
                .link_frame(sector.frame(), Some(primary), 0)
                .unwrap();
            session.arena.update_frame(sector.frame()).unwrap();
            session
                .arena
                .set_frame_bound_volume(sector.frame(), bbox)
                .unwrap();
            session
                .arena
                .scene_add_frame(scene, sector.frame())
                .unwrap();
            session.arena.release(sector.frame()).unwrap();
            session
                .arena
                .sector_add_to_scene_ring(sector, Some(scene))
                .unwrap();
            session.arena.sector_make_ready(sector).unwrap();
            sector
        }

        fn add_child_dummy(
            session: &mut MissionLoadSession,
            scene: SceneKey,
            parent: FrameKey,
            name: &[u8],
            pos: [f32; 3],
        ) -> FrameKey {
            let dummy = session.arena.create_dummy_frame().unwrap();
            session.arena.set_frame_name(dummy, Some(name)).unwrap();
            session.arena.link_frame(dummy, Some(parent), 0).unwrap();
            session.arena.set_frame_position(dummy, pos).unwrap();
            session.arena.update_frame(dummy).unwrap();
            session.arena.scene_add_frame(scene, dummy).unwrap();
            session.arena.release(dummy).unwrap();
            dummy
        }

        // --- Subtest A (02NORMANCELA pattern): exterior cameras + stray Primary detector
        //     are rejected in favor of Tier 3.5 densest prepared interior sector median ---
        {
            let fixture = TestFixture::new("m36-interior-densest-sector");
            let (mut session, scene, cam) = open_gameplay_test_session(&fixture);
            let primary = session.arena.scene_primary_sector(scene).unwrap().frame();

            // Active camera & extra named exterior camera ~490 m away in Primary sector.
            session
                .arena
                .set_frame_position(cam.frame(), [-490.0, 8.0, -410.0])
                .unwrap();
            session.arena.update_frame(cam.frame()).unwrap();
            let mut screen = InspectionScreen {
                size: [800, 600],
                viewport: [0, 0, 800, 600],
            };
            let ext_cam = session
                .driver
                .create_camera_frame(&mut session.arena, &session.resources, scene, &mut screen)
                .unwrap();
            session
                .arena
                .set_frame_name(ext_cam.frame(), Some(b"camera00"))
                .unwrap();
            session
                .arena
                .link_frame(ext_cam.frame(), Some(primary), 0)
                .unwrap();
            session
                .arena
                .set_frame_position(ext_cam.frame(), [-485.0, 6.0, -405.0])
                .unwrap();
            session.arena.update_frame(ext_cam.frame()).unwrap();
            session
                .arena
                .scene_add_frame(scene, ext_cam.frame())
                .unwrap();
            session.arena.release(ext_cam.frame()).unwrap();

            // Stray exterior Primary-sector detector.
            spawn_named_dummy_actor(
                &mut session,
                scene,
                5,
                b"stray_exterior_det",
                [60.0, 1.0, 60.0],
                [0.0, 0.0, 1.0],
            );

            // Sparse interior sector (only 1 child).
            let sparse_sector = add_prepared_interior_sector(
                &mut session,
                scene,
                b"sector SCTRsparse",
                [[10.0, -2.0, 10.0], [30.0, 8.0, 30.0]],
            );
            add_child_dummy(
                &mut session,
                scene,
                sparse_sector.frame(),
                b"crate0",
                [20.0, 0.5, 20.0],
            );

            // Densest interior sector (`sector SCTRpodl`, 5 children with median [210, 1.0, 310]).
            let dense_sector = add_prepared_interior_sector(
                &mut session,
                scene,
                b"sector SCTRpodl",
                [[200.0, -2.0, 300.0], [220.0, 8.0, 320.0]],
            );
            for (idx, pos) in [
                [204.0, 0.2, 304.0],
                [208.0, 0.8, 308.0],
                [210.0, 1.0, 310.0],
                [212.0, 1.2, 312.0],
                [218.0, 2.5, 318.0],
            ]
            .into_iter()
            .enumerate()
            {
                let name = format!("cafe_prop_{idx}");
                add_child_dummy(
                    &mut session,
                    scene,
                    dense_sector.frame(),
                    name.as_bytes(),
                    pos,
                );
            }

            let r = session
                .tick_gameplay(16, &GameplayInputState::default())
                .unwrap();
            assert!(
                (r.player_pos[0] - 210.0).abs() < 1e-2,
                "pos={:?}",
                r.player_pos
            );
            assert!(
                (r.player_pos[1] - 1.0).abs() < 1e-2,
                "pos={:?}",
                r.player_pos
            );
            assert!(
                (r.player_pos[2] - 310.0).abs() < 1e-2,
                "pos={:?}",
                r.player_pos
            );
            assert!(
                (r.camera_pos[1] - (1.0 + FREE_CAM_EYE_HEIGHT_M)).abs() < 1e-2,
                "cam={:?}",
                r.camera_pos
            );

            session.release_gameplay_tick_host().unwrap();
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }

        // --- Subtest B (MISE20-GALERY pattern): exterior overview camera & exterior human
        //     are rejected in favor of interior `detekce healtu playera` / `poloha playera` ---
        {
            let fixture = TestFixture::new("m36-interior-gallery-detector");
            let (mut session, scene, cam) = open_gameplay_test_session(&fixture);

            // Exterior LS3D editor overview camera in Primary sector.
            session
                .arena
                .set_frame_position(cam.frame(), [-97.0, 4.86, -78.68])
                .unwrap();
            session.arena.update_frame(cam.frame()).unwrap();

            // Exterior Human actor in Primary sector (must lose to interior detector).
            spawn_named_dummy_actor(
                &mut session,
                scene,
                27,
                b"exterior_guard",
                [80.0, 0.0, 80.0],
                [0.0, 0.0, 1.0],
            );

            // Interior prepared sector `sector Box21` containing `detekce healtu playera`.
            let box21 = add_prepared_interior_sector(
                &mut session,
                scene,
                b"sector Box21",
                [[-40.0, -2.0, 10.0], [-10.0, 8.0, 40.0]],
            );
            let (_det_actor, det_frame) = spawn_named_dummy_actor(
                &mut session,
                scene,
                5,
                b"detekce healtu playera",
                [-25.0, 0.5, 22.0],
                [0.0, 0.0, 1.0],
            );
            session
                .arena
                .link_frame(det_frame, Some(box21.frame()), 0)
                .unwrap();
            session
                .arena
                .set_frame_position(det_frame, [-25.0, 0.5, 22.0])
                .unwrap();
            session.arena.update_frame(det_frame).unwrap();

            let r = session
                .tick_gameplay(16, &GameplayInputState::default())
                .unwrap();
            assert!(
                (r.player_pos[0] - (-25.0)).abs() < 1e-2,
                "pos={:?}",
                r.player_pos
            );
            assert!(
                (r.player_pos[1] - 0.5).abs() < 1e-2,
                "pos={:?}",
                r.player_pos
            );
            assert!(
                (r.player_pos[2] - 22.0).abs() < 1e-2,
                "pos={:?}",
                r.player_pos
            );

            // Firing Colt 1911 populates real 3D world endpoints on tracer and shell casing.
            session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        select_weapon_slot: Some(1),
                        fire_weapon: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            let fx = &session.gameplay_tick_state().ballistics_fx;
            assert_eq!(fx.tracers.len(), 1);
            assert!(fx.tracers[0].world_start.is_some());
            assert!(fx.tracers[0].world_end.is_some());
            assert_eq!(fx.casings.len(), 1);
            assert!(fx.casings[0].world_pos.is_some());
            assert!(fx.casings[0].world_vel.is_some());

            session.release_gameplay_tick_host().unwrap();
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }

        // --- Subtest C: Interior camera inside a prepared sector IS accepted by Tier 2 ---
        {
            let fixture = TestFixture::new("m36-interior-camera-accepted");
            let (mut session, scene, cam) = open_gameplay_test_session(&fixture);

            let _room = add_prepared_interior_sector(
                &mut session,
                scene,
                b"sector SCTRroom",
                [[100.0, -2.0, 100.0], [130.0, 10.0, 130.0]],
            );
            session
                .arena
                .set_frame_position(cam.frame(), [115.0, 2.5, 115.0])
                .unwrap();
            session
                .arena
                .set_frame_direction(cam.frame(), [0.0, 0.0, 1.0], 0.0)
                .unwrap();
            session.arena.update_frame(cam.frame()).unwrap();

            let r = session
                .tick_gameplay(16, &GameplayInputState::default())
                .unwrap();
            assert!(
                (r.camera_pos[0] - 115.0).abs() < 1e-2,
                "cam={:?}",
                r.camera_pos
            );
            assert!(
                (r.camera_pos[1] - 2.5).abs() < 1e-2,
                "cam={:?}",
                r.camera_pos
            );
            assert!(
                (r.camera_pos[2] - 115.0).abs() < 1e-2,
                "cam={:?}",
                r.camera_pos
            );

            session.release_gameplay_tick_host().unwrap();
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }

        // --- Subtest D: `poloha playera*` dummy inside an interior sector takes priority
        //     over exterior cameras and generic interior detectors ---
        {
            let fixture = TestFixture::new("m36-interior-poloha-playera");
            let (mut session, scene, cam) = open_gameplay_test_session(&fixture);

            // Exterior overview camera in Primary sector (must be rejected).
            session
                .arena
                .set_frame_position(cam.frame(), [-97.0, 4.86, -78.68])
                .unwrap();
            session.arena.update_frame(cam.frame()).unwrap();

            let hall = add_prepared_interior_sector(
                &mut session,
                scene,
                b"sector Box21",
                [[-30.0, -2.0, -30.0], [30.0, 10.0, 30.0]],
            );
            let (_det_actor, det_frame) = spawn_named_dummy_actor(
                &mut session,
                scene,
                5,
                b"detekce healtu playera",
                [12.0, 0.5, 12.0],
                [0.0, 0.0, 1.0],
            );
            session
                .arena
                .link_frame(det_frame, Some(hall.frame()), 0)
                .unwrap();
            session
                .arena
                .set_frame_position(det_frame, [12.0, 0.5, 12.0])
                .unwrap();
            session.arena.update_frame(det_frame).unwrap();

            add_child_dummy(
                &mut session,
                scene,
                hall.frame(),
                b"poloha playera01",
                [-8.5, 0.25, 14.0],
            );

            let r = session
                .tick_gameplay(16, &GameplayInputState::default())
                .unwrap();
            assert!(
                (r.player_pos[0] - (-8.5)).abs() < 1e-2,
                "pos={:?}",
                r.player_pos
            );
            assert!(
                (r.player_pos[1] - 0.25).abs() < 1e-2,
                "pos={:?}",
                r.player_pos
            );
            assert!(
                (r.player_pos[2] - 14.0).abs() < 1e-2,
                "pos={:?}",
                r.player_pos
            );

            session.release_gameplay_tick_host().unwrap();
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }
    }

    #[test]
    fn milestone37_crouch_jump_physics_camera_and_animation_banks() {
        let fixture = TestFixture::new("m37-crouch-jump");
        fixture.write("Models/Tommy.4ds", &four_ds(&[dummy_frame_bytes(b"base")]));
        fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/breath06a.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/walk6.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/walk7.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/jump1.5ds", &synthetic_5ds(b"base"));

        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        session
            .select_host_message_pump(HostMessagePumpMode::NoWindow)
            .unwrap();

        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
        let player = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(2);
        let player_model = session
            .driver
            .create_model_frame(&mut session.arena, &session.resources, scene)
            .unwrap();
        assert_eq!(
            session
                .caches
                .open_static_model(
                    &mut session.arena,
                    &session.installation,
                    player_model,
                    b"Tommy.i3d",
                    &mut session.cache_memory,
                )
                .unwrap(),
            0
        );
        let player_frame = player_model.root();
        session
            .arena
            .link_frame(player_frame, Some(primary), 0)
            .unwrap();
        session
            .arena
            .set_frame_position(player_frame, [0.0, 0.0, 0.0])
            .unwrap();
        session
            .arena
            .set_frame_direction(player_frame, [0.0, 0.0, 1.0], 0.0)
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();
        session.arena.scene_add_frame(scene, player_frame).unwrap();
        session.arena.release(player_frame).unwrap();
        let player_ref = session.arena.lookup_reference(player_frame);
        session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .base_state_mut_for_test(player)
            .frame = Some(player_ref);
        session.game_inline.set_player(Some(player));

        // Standing walk baseline.
        let r_stand = session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    forward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        let stand_dz = r_stand.player_pos[2];
        let stand_cam_y = r_stand.camera_pos[1];
        let stand_spread = session.gameplay_tick_state().crosshair_spread();
        assert!(!session.gameplay_tick_state().is_crouching());

        // Crouched walk: ~0.55x speed, camera target/eye lowered by -0.50m, tightened spread, crouch anim bank.
        let z_before_crouch = r_stand.player_pos[2];
        let r_crouch = session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    forward: 1.0,
                    crouch: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        let crouch_dz = r_crouch.player_pos[2] - z_before_crouch;
        assert!(session.gameplay_tick_state().is_crouching());
        assert!(
            (crouch_dz / stand_dz - CROUCH_SPEED_MULTIPLIER).abs() < 0.05,
            "crouch_dz={crouch_dz} stand_dz={stand_dz}"
        );
        assert!(
            r_crouch.camera_target[1] < r_stand.camera_target[1] - 0.45,
            "crouch target_y={} stand target_y={}",
            r_crouch.camera_target[1],
            r_stand.camera_target[1]
        );
        assert!(
            session.gameplay_tick_state().crosshair_spread() < stand_spread,
            "crouching should tighten crosshair spread"
        );
        assert_eq!(
            session.gameplay_tick_state().player_anim_blender.active_key,
            Some(HumanAnimKey::new_crouched(
                HumanWeaponStance::Unarmed,
                HumanLocomotionKind::Walk,
                true
            ))
        );
        // Settle chase camera while crouched and check eye/cam Y drop.
        let mut r_crouch_settle = r_crouch;
        for _ in 0..20 {
            r_crouch_settle = session
                .tick_gameplay(
                    50,
                    &GameplayInputState {
                        crouch: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
        }
        assert!(
            r_crouch_settle.camera_pos[1] < stand_cam_y - 0.40,
            "crouch cam_y={} stand cam_y={stand_cam_y}",
            r_crouch_settle.camera_pos[1]
        );

        // Jump cancels crouch, launches upward with vertical_vel_mps, plays Jump anim (0x005f), and lands cleanly.
        let r_jump = session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    jump_pressed: true,
                    crouch: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(!session.gameplay_tick_state().is_crouching());
        assert!(session.gameplay_tick_state().airborne);
        assert!(
            r_jump.player_pos[1] > 0.15,
            "jump pos={:?}",
            r_jump.player_pos
        );
        assert_eq!(
            session.gameplay_tick_state().player_anim_blender.active_key,
            Some(HumanAnimKey::new(
                HumanWeaponStance::Unarmed,
                HumanLocomotionKind::Jump
            ))
        );

        let mut peak_y = r_jump.player_pos[1];
        let mut landed = false;
        for _ in 0..30 {
            let r = session
                .tick_gameplay(50, &GameplayInputState::default())
                .unwrap();
            peak_y = peak_y.max(r.player_pos[1]);
            if !session.gameplay_tick_state().airborne {
                landed = true;
                assert!(
                    r.player_pos[1].abs() < 1e-3,
                    "landed pos={:?}",
                    r.player_pos
                );
                break;
            }
        }
        assert!(peak_y > 0.75, "peak_y={peak_y}");
        assert!(landed, "player should land back on ground");

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn milestone37_lockpick_progress_cancel_complete_and_reboard() {
        let fixture = TestFixture::new("m37-lockpick");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, player_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let (locked_car, _) = script_vehicle::tests::install_car(&mut session, scene);
        script_vehicle::tests::install_theft_profile(&mut session, locked_car, 2200);
        session.game_inline.set_player(Some(player));

        // Initial tick establishes spawn state with empty `unlocked_cars`.
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(session.gameplay_tick_state().unlocked_cars.is_empty());

        // Walk/move next to the locked car and verify prompt shows lockpick.
        session
            .arena
            .set_frame_position(player_frame, [10.0, 0.0, 20.0])
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().interaction_prompt(),
            Some("[E] Vypáčit zámek auta")
        );

        // Press E -> starts lockpicking (INDF_THIEF shown, lockpick_progress Some).
        let r_start = session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(!r_start.in_car);
        assert!(session.gameplay_tick_state().lockpick_progress().is_some());
        assert!(session.indicators().unwrap().is_shown(INDF_THIEF));

        // Advance 500ms -> progress increases cleanly.
        for _ in 0..10 {
            session
                .tick_gameplay(50, &GameplayInputState::default())
                .unwrap();
        }
        let mid_prog = session
            .gameplay_tick_state()
            .lockpick_progress()
            .expect("lockpick still active");
        assert!(mid_prog > 0.20 && mid_prog < 0.40, "mid_prog={mid_prog}");
        assert!((session.indicators().unwrap().thief_indicator() - mid_prog).abs() < 0.05);

        // Moving cancels lockpicking and clears INDF_THIEF.
        session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    forward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(session.gameplay_tick_state().lockpick_progress(), None);
        assert!(!session.indicators().unwrap().is_shown(INDF_THIEF));

        // The authorized model's 2200 ms includes the first input frame.
        session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        for _ in 0..42 {
            let r = session
                .tick_gameplay(50, &GameplayInputState::default())
                .unwrap();
            assert!(!r.in_car);
        }
        assert_eq!(session.gameplay_tick.lockpick.unwrap().elapsed_ms, 2150);
        assert!(
            !session
                .tick_gameplay(50, &GameplayInputState::default())
                .unwrap()
                .in_car
        );
        assert_eq!(session.load_save_progress.last_stolen, None);
        assert_eq!(session.gameplay_tick_state().lockpick_progress(), None);
        assert!(!session.indicators().unwrap().is_shown(INDF_THIEF));
        assert!(session
            .gameplay_tick_state()
            .unlocked_cars
            .contains(&locked_car));

        let enter = GameplayInputState {
            enter_exit_car_pressed: true,
            ..Default::default()
        };
        assert!(session.tick_gameplay(16, &enter).unwrap().in_car);
        assert_eq!(session.gameplay_tick_state().in_car, Some(locked_car));
        assert_eq!(session.load_save_progress.last_stolen, Some(0));

        // Exit and re-board -> already unlocked, so boarding is instant!
        let r_exit = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(!r_exit.in_car);
        assert_eq!(
            session.gameplay_tick_state().interaction_prompt(),
            Some("[E] Nastoupit do vozu")
        );
        let r_reboard = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(r_reboard.in_car);

        script_vehicle::tests::finish(session, locked_car);
    }

    #[test]
    fn milestone37_doors_trams_and_open_city_interior_guard() {
        // --- Part 1: Interactive C_door (unlocked swing + locked toast) & C_railway tram boarding ---
        {
            let fixture = TestFixture::new("m37-doors-trams");
            let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
            let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
            let (player, player_frame) =
                spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            let (door_actor, door_frame) =
                spawn_dummy_actor(&mut session, scene, 6, [1.5, 0.0, 0.0], [0.0, 0.0, 1.0]);
            let (locked_door, _locked_door_frame) =
                spawn_dummy_actor(&mut session, scene, 6, [10.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            let (tram_actor, tram_frame) =
                spawn_dummy_actor(&mut session, scene, 8, [20.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            session.game_inline.set_player(Some(player));

            {
                let world = &mut session.loader.as_mut().unwrap().content.actors.world;
                world.reset_door_links(door_actor).unwrap();
                world.reset_door_links(locked_door).unwrap();
                world.door_mut_for_test(locked_door).locked = 1;
            }
            let orig_door_rot = session.arena.graph.frame_rotation(door_frame).unwrap();

            // Prompt next to closed door says "[E] Otevřít dveře".
            session
                .tick_gameplay(16, &GameplayInputState::default())
                .unwrap();
            assert_eq!(
                session.gameplay_tick_state().interaction_prompt(),
                Some("[E] Otevřít dveře")
            );

            // Press E -> door smoothly swings open over multiple ticks.
            session
                .tick_gameplay(
                    50,
                    &GameplayInputState {
                        enter_exit_car_pressed: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            assert_eq!(
                session.gameplay_tick_state().interaction_prompt(),
                Some("[E] Zavřít dveře")
            );
            for _ in 0..10 {
                session
                    .tick_gameplay(50, &GameplayInputState::default())
                    .unwrap();
            }
            let opened_rot = session.arena.graph.frame_rotation(door_frame).unwrap();
            assert_ne!(opened_rot, orig_door_rot);
            assert_eq!(
                session.gameplay_tick_state().active_doors[0].motion,
                DoorMotionState::Open
            );

            // Move to locked door and press E -> shows Czech toast "Dveře jsou zamčené".
            session
                .arena
                .set_frame_position(player_frame, [9.0, 0.0, 0.0])
                .unwrap();
            session.arena.update_frame(player_frame).unwrap();
            session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        enter_exit_car_pressed: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            assert_eq!(
                session.gameplay_tick_state().combat.active_toast(),
                Some("Dveře jsou zamčené")
            );

            // Move next to tram and press E -> boards tram, follows tram motion, exits right sidewalk.
            session
                .arena
                .set_frame_position(player_frame, [18.0, 0.0, 0.0])
                .unwrap();
            session.arena.update_frame(player_frame).unwrap();
            session
                .tick_gameplay(16, &GameplayInputState::default())
                .unwrap();
            assert_eq!(
                session.gameplay_tick_state().interaction_prompt(),
                Some("[E] Nastoupit do tramvaje")
            );
            session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        enter_exit_car_pressed: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            assert!(session.gameplay_tick_state().is_in_tram());
            assert_eq!(session.gameplay_tick_state().in_tram, Some(tram_actor));
            assert_eq!(
                session.arena.links(player_frame).unwrap().parent,
                Some(tram_frame)
            );
            assert_eq!(
                session.gameplay_tick_state().interaction_prompt(),
                Some("[E] Vystoupit z tramvaje")
            );

            // Advance tram position and verify Tommy follows it.
            session
                .arena
                .set_frame_position(tram_frame, [20.0, 0.0, 35.0])
                .unwrap();
            session.arena.update_frame(tram_frame).unwrap();
            let r_ride = session
                .tick_gameplay(16, &GameplayInputState::default())
                .unwrap();
            assert!((r_ride.player_pos[2] - 35.0).abs() < 1e-2);

            // Press E -> exit tram onto right sidewalk (+2.2m right of +Z -> -X side, wait: right of +Z in LH is +X or -X; check dist ~2.2m).
            let r_exit = session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        enter_exit_car_pressed: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            assert!(!session.gameplay_tick_state().is_in_tram());
            assert_eq!(
                session.arena.links(player_frame).unwrap().parent,
                Some(primary)
            );
            let exit_dx = r_exit.player_pos[0] - 20.0;
            let exit_dz = r_exit.player_pos[2] - 35.0;
            let exit_dist = (exit_dx * exit_dx + exit_dz * exit_dz).sqrt();
            assert!((exit_dist - TRAM_EXIT_RIGHT_OFFSET_M).abs() < 0.15);

            // Teardown restores original door rotation cleanly with zero leaks.
            session.release_gameplay_tick_host().unwrap();
            assert_eq!(
                session.arena.graph.frame_rotation(door_frame).unwrap(),
                orig_door_rot
            );
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }

        // --- Part 2: Open-city road-network guard prevents freeridenoc interior cellar trap ---
        {
            use crate::road_network::{
                ROAD_LANE_FLAG_OFFSET, ROAD_LANE_NEIGHBOR_OFFSET, ROAD_LANE_STRIDE,
                ROAD_LINK_ENDPOINT_OFFSET, ROAD_LINK_SIZE, ROAD_NODE_SIZE, ROAD_VERSION,
            };

            let fixture = TestFixture::new("m37-freeride-road-guard");
            let mut n0 = [0u8; ROAD_NODE_SIZE];
            n0[0..4].copy_from_slice(&0.0f32.to_le_bytes());
            n0[ROAD_LANE_FLAG_OFFSET..ROAD_LANE_FLAG_OFFSET + 2]
                .copy_from_slice(&0x8000u16.to_le_bytes());
            n0[ROAD_LANE_NEIGHBOR_OFFSET..ROAD_LANE_NEIGHBOR_OFFSET + 2]
                .copy_from_slice(&1u16.to_le_bytes());
            for lane in 1..4 {
                let off = ROAD_LANE_NEIGHBOR_OFFSET + lane * ROAD_LANE_STRIDE;
                n0[off..off + 2].copy_from_slice(&0xffffu16.to_le_bytes());
            }
            let mut n1 = [0u8; ROAD_NODE_SIZE];
            n1[8..12].copy_from_slice(&100.0f32.to_le_bytes());
            n1[ROAD_LANE_FLAG_OFFSET..ROAD_LANE_FLAG_OFFSET + 2]
                .copy_from_slice(&0x8000u16.to_le_bytes());
            n1[ROAD_LANE_NEIGHBOR_OFFSET..ROAD_LANE_NEIGHBOR_OFFSET + 2]
                .copy_from_slice(&0u16.to_le_bytes());
            for lane in 1..4 {
                let off = ROAD_LANE_NEIGHBOR_OFFSET + lane * ROAD_LANE_STRIDE;
                n1[off..off + 2].copy_from_slice(&0xffffu16.to_le_bytes());
            }
            let mut l0 = [0u8; ROAD_LINK_SIZE];
            l0[8..12].copy_from_slice(&50.0f32.to_le_bytes());
            l0[ROAD_LINK_ENDPOINT_OFFSET..ROAD_LINK_ENDPOINT_OFFSET + 2]
                .copy_from_slice(&0u16.to_le_bytes());
            l0[ROAD_LINK_ENDPOINT_OFFSET + 2..ROAD_LINK_ENDPOINT_OFFSET + 4]
                .copy_from_slice(&1u16.to_le_bytes());

            let mut road_bin = Vec::new();
            road_bin.extend_from_slice(&ROAD_VERSION.to_le_bytes());
            road_bin.extend_from_slice(&2u32.to_le_bytes());
            road_bin.extend_from_slice(&1u32.to_le_bytes());
            road_bin.extend_from_slice(&n0);
            road_bin.extend_from_slice(&n1);
            road_bin.extend_from_slice(&l0);
            fixture.write("missions/mise01/road.bin", &road_bin);

            let (mut session, scene, cam) = open_gameplay_test_session(&fixture);
            let primary = session.arena.scene_primary_sector(scene).unwrap().frame();

            // Street-level exterior camera in Primary sector.
            session
                .arena
                .set_frame_position(cam.frame(), [50.0, 2.0, 80.0])
                .unwrap();
            session.arena.update_frame(cam.frame()).unwrap();

            // Interior shop cellar sector ("YellowPete") that must NOT trap open-city spawn!
            let shop_sector = session.arena.create_sector_frame().unwrap();
            session
                .arena
                .set_frame_name(shop_sector.frame(), Some(b"sector YellowPete"))
                .unwrap();
            session
                .arena
                .link_frame(shop_sector.frame(), Some(primary), 0)
                .unwrap();
            session.arena.update_frame(shop_sector.frame()).unwrap();
            session
                .arena
                .set_frame_bound_volume(
                    shop_sector.frame(),
                    [[-10.0, -5.0, -10.0], [10.0, 5.0, 10.0]],
                )
                .unwrap();
            session
                .arena
                .scene_add_frame(scene, shop_sector.frame())
                .unwrap();
            session.arena.release(shop_sector.frame()).unwrap();
            session
                .arena
                .sector_add_to_scene_ring(shop_sector, Some(scene))
                .unwrap();
            session.arena.sector_make_ready(shop_sector).unwrap();

            let r = session
                .tick_gameplay(16, &GameplayInputState::default())
                .unwrap();
            assert!(
                (r.camera_pos[0] - 50.0).abs() < 1e-2 && (r.camera_pos[2] - 80.0).abs() < 1e-2,
                "open-city map with road network must keep street camera instead of cellar: {:?}",
                r.camera_pos
            );

            session.release_gameplay_tick_host().unwrap();
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }
    }

    #[test]
    fn milestone37_hostile_3d_visuals_dropped_weapon_pickups_and_zero_leak_teardown() {
        let fixture = TestFixture::new("m37-hostile-drops");
        fixture.write(
            "Models/Gangster01.4ds",
            &four_ds(&[dummy_frame_bytes(b"base")]),
        );
        fixture.write(
            "Models/colt1911.4ds",
            &four_ds(&[dummy_frame_bytes(b"barrel")]),
        );
        fixture.write(
            "Models/thompson.4ds",
            &four_ds(&[dummy_frame_bytes(b"barrel")]),
        );
        fixture.write(
            "Models/pumpa.4ds",
            &four_ds(&[dummy_frame_bytes(b"barrel")]),
        );
        fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/breath02a.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/enm streh pis stat A.5ds", &synthetic_5ds(b"base"));
        fixture.write(
            "Anims/enm roh pis stoj fire01 L.5ds",
            &synthetic_5ds(b"base"),
        );
        fixture.write("Anims/zasah Sm bricho.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/smrt stoj bricho A.5ds", &synthetic_5ds(b"base"));

        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        session
            .select_host_message_pump(HostMessagePumpMode::NoWindow)
            .unwrap();

        let (player, player_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        // Spawn 1 Tier-A scene human ("Guard01") so hostile #1 reuses it and hostile #2 spawns Tier-B Gangster01.4ds!
        let (_guard_actor, guard_frame) = spawn_named_dummy_actor(
            &mut session,
            scene,
            27,
            b"Guard01",
            [50.0, 0.0, 50.0],
            [0.0, 0.0, 1.0],
        );

        session.gameplay_tick.hostile_ai.register_shooter(
            crate::combat_gameplay::HostileCombatant::new(1, [0.0, 0.0, 8.0], 100),
        );
        session.gameplay_tick.hostile_ai.register_shooter(
            crate::combat_gameplay::HostileCombatant::new(2, [4.0, 0.0, 10.0], 100),
        );

        session
            .tick_gameplay(50, &GameplayInputState::default())
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().active_hostile_visual_count(),
            2
        );
        assert_eq!(
            session.gameplay_tick_state().hostile_visuals[0].frame,
            guard_frame
        );
        assert!(session.gameplay_tick_state().hostile_visuals[0]
            .owned_model
            .is_none());
        assert!(session.gameplay_tick_state().hostile_visuals[1]
            .owned_model
            .is_some());
        let owned_frame = session.gameplay_tick_state().hostile_visuals[1].frame;
        let owned_pos = session.arena.frame_world_position(owned_frame).unwrap();
        assert!((owned_pos[0] - 4.0).abs() < 1e-3 && (owned_pos[2] - 10.0).abs() < 1e-3);

        // Defeat hostile #2 -> spawns a real 3D dropped weapon pickup at [4.0, 0.0, 10.0]!
        session.gameplay_tick.hostile_ai.remove_shooter(2);
        session
            .tick_gameplay(50, &GameplayInputState::default())
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().active_hostile_visual_count(),
            1
        );
        assert_eq!(session.gameplay_tick_state().dropped_weapon_count(), 1);
        let drop_frame = session.gameplay_tick_state().dropped_weapons[0]
            .model_frame
            .expect("dropped weapon 3D model spawned");
        let drop_slot = session.gameplay_tick_state().dropped_weapons[0].weapon_slot;
        let drop_ammo = session.gameplay_tick_state().dropped_weapons[0].ammo;
        let reserve_before = session.gameplay_tick_state().weapons.slots[drop_slot].reserve;

        // Walk over dropped weapon (< 1.25m) -> auto-collects, adds ammo, and immediately releases 3D model!
        session
            .arena
            .set_frame_position(player_frame, [4.2, 0.0, 10.2])
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();
        session
            .tick_gameplay(50, &GameplayInputState::default())
            .unwrap();
        assert_eq!(session.gameplay_tick_state().dropped_weapon_count(), 0);
        assert_eq!(
            session.gameplay_tick_state().weapons.slots[drop_slot].reserve,
            reserve_before + drop_ammo
        );
        assert!(
            session.arena.frame(drop_frame).is_err(),
            "collected dropped weapon model must be immediately released"
        );

        // Also defeat hostile #1 so one uncollected dropped weapon remains for teardown verification.
        session.gameplay_tick.hostile_ai.remove_shooter(1);
        session
            .tick_gameplay(50, &GameplayInputState::default())
            .unwrap();
        assert_eq!(session.gameplay_tick_state().dropped_weapon_count(), 1);
        let remaining_drop_frame = session.gameplay_tick_state().dropped_weapons[0]
            .model_frame
            .unwrap();

        // Zero-leak teardown restores Guard01's original position [50, 0, 50], releases owned Gangster01
        // and remaining dropped weapon model, and leaves MissionOwnedCounts::default()!
        session.release_gameplay_tick_host().unwrap();
        assert_eq!(
            session.gameplay_tick_state().active_hostile_visual_count(),
            0
        );
        assert_eq!(session.gameplay_tick_state().dropped_weapon_count(), 0);
        assert!(session.arena.frame(owned_frame).is_err());
        assert!(session.arena.frame(remaining_drop_frame).is_err());
        let restored_guard = session.arena.frame_world_position(guard_frame).unwrap();
        assert!(
            (restored_guard[0] - 50.0).abs() < 1e-3 && (restored_guard[2] - 50.0).abs() < 1e-3,
            "Guard01 original pos must be restored on teardown: {restored_guard:?}"
        );

        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn milestone40_pop_staged_speech_id_and_carcyclopedia_showroom_anchors() {
        let fixture = TestFixture::new("m40-speech-and-showroom");
        let (mut session, scene, cam) = open_gameplay_test_session(&fixture);
        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
        let (speaker_actor, _speaker_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);

        // 1. Verify pop_staged_speech_id drains FIFO and skips 0 entries.
        session.gameplay_tick.mission_scripts.staged_speech_ids = vec![
            (None, 0),
            (Some(speaker_actor), 10_010_010),
            (None, 0),
            (Some(speaker_actor), 20_020_020),
            (None, 0),
        ];
        assert_eq!(session.pop_staged_speech_id(), Some(10_010_010));
        assert_eq!(session.pop_staged_speech_id(), Some(20_020_020));
        assert_eq!(session.pop_staged_speech_id(), None);
        assert!(session
            .gameplay_tick
            .mission_scripts
            .staged_speech_ids
            .is_empty());

        // 2. Verify carcyclopedia_showroom_anchors resolves NGon02 and autosalon2 (case-insensitive).
        let ngon = session.arena.create_dummy_frame().unwrap();
        session.arena.set_frame_name(ngon, Some(b"ngon02")).unwrap();
        session.arena.link_frame(ngon, Some(primary), 0).unwrap();
        session
            .arena
            .set_frame_position(ngon, [1.5, 0.2, -3.0])
            .unwrap();
        session.arena.update_frame(ngon).unwrap();

        session
            .arena
            .set_frame_name(cam.frame(), Some(b"AutoSalon2"))
            .unwrap();
        session
            .arena
            .set_frame_position(cam.frame(), [6.5, 2.8, 2.0])
            .unwrap();
        session.arena.update_frame(cam.frame()).unwrap();

        let (turntable_pos, cam_pos) = session.carcyclopedia_showroom_anchors();
        assert_eq!(turntable_pos, Some([1.5, 0.2, -3.0]));
        assert_eq!(cam_pos, Some([6.5, 2.8, 2.0]));

        // Missing model cleanly returns false without leaking.
        assert!(!session.sync_carcyclopedia_car_model("nonexistent_car", 0, 0.5));
        assert!(session.gameplay_tick.carcyclopedia_car_model.is_none());

        session.arena.link_frame(ngon, None, 0).unwrap();
        session.arena.release(ngon).unwrap();
        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn extreme_wave2_reused_hostile_ids_reset_visual_binding_and_spawn_drops() {
        let fixture = TestFixture::new("extreme-wave2-respawn");
        fixture.write(
            "Models/Gangster01.4ds",
            &four_ds(&[dummy_frame_bytes(b"base")]),
        );
        fixture.write(
            "Models/colt1911.4ds",
            &four_ds(&[dummy_frame_bytes(b"barrel")]),
        );
        fixture.write(
            "Models/thompson.4ds",
            &four_ds(&[dummy_frame_bytes(b"barrel")]),
        );
        fixture.write(
            "Models/pumpa.4ds",
            &four_ds(&[dummy_frame_bytes(b"barrel")]),
        );
        fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/enm streh pis stat A.5ds", &synthetic_5ds(b"base"));
        fixture.write(
            "Anims/enm roh pis stoj fire01 L.5ds",
            &synthetic_5ds(b"base"),
        );
        fixture.write("Anims/zasah Sm bricho.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/smrt stoj bricho A.5ds", &synthetic_5ds(b"base"));

        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        session
            .select_host_message_pump(HostMessagePumpMode::NoWindow)
            .unwrap();

        let (player, _player_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        // Wave 1: hostile ID 1 spawns with shots_fired=3 (simulating Wave 1 combat).
        let mut wave1 = crate::combat_gameplay::HostileCombatant::new(1, [0.0, 0.0, 10.0], 100);
        wave1.shots_fired = 3;
        session.gameplay_tick.hostile_ai.register_shooter(wave1);
        session
            .tick_gameplay(50, &GameplayInputState::default())
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().active_hostile_visual_count(),
            1
        );
        let hostile_frame = session.gameplay_tick_state().hostile_visuals[0].frame;

        // Defeat Wave 1 hostile ID 1 -> spawns 1st weapon drop and marks binding defeated.
        session.gameplay_tick.hostile_ai.remove_shooter(1);
        session
            .tick_gameplay(50, &GameplayInputState::default())
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().active_hostile_visual_count(),
            0
        );
        assert!(session.gameplay_tick_state().hostile_visuals[0].defeated);
        assert!(session.gameplay_tick_state().hostile_visuals[0].weapon_drop_spawned);
        assert_eq!(session.gameplay_tick_state().dropped_weapon_count(), 1);

        // Simulate frame being hidden while defeated before Wave 2 reuses ID 1.
        session.arena.set_frame_on(hostile_frame, 0).unwrap();
        assert!(!session.arena.graph.frame_is_on(hostile_frame).unwrap());

        // Wave 2: register a fresh hostile reusing ID 1 at a new location (`shots_fired = 0`).
        let mut wave2 = crate::combat_gameplay::HostileCombatant::new(1, [6.0, 0.0, 12.0], 100);
        wave2.fire_timer_ms = 5_000;
        session.gameplay_tick.hostile_ai.register_shooter(wave2);
        session
            .tick_gameplay(50, &GameplayInputState::default())
            .unwrap();
        let b = &session.gameplay_tick_state().hostile_visuals[0];
        assert!(!b.defeated, "Wave 2 respawn must clear defeated flag");
        assert!(
            !b.weapon_drop_spawned,
            "Wave 2 respawn must reset weapon_drop_spawned"
        );
        assert_eq!(b.last_shots_fired, 0);
        assert_eq!(b.last_health, 100);
        assert!(
            session.arena.graph.frame_is_on(hostile_frame).unwrap(),
            "Wave 2 respawn must re-enable frame visibility"
        );

        // Wave 2 hostile fires (shots_fired 0 -> 1) -> must trigger fire_anim_ms > 0!
        let mut wave2_fired =
            crate::combat_gameplay::HostileCombatant::new(1, [6.0, 0.0, 12.0], 100);
        wave2_fired.shots_fired = 1;
        wave2_fired.fire_timer_ms = 5_000;
        session.gameplay_tick.hostile_ai.remove_shooter(1);
        session
            .gameplay_tick
            .hostile_ai
            .register_shooter(wave2_fired);
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(
            session.gameplay_tick_state().hostile_visuals[0].fire_anim_ms > 0,
            "Wave 2 firing must animate cleanly"
        );

        // Wave 2 hostile takes damage (100 -> 60 HP) -> must trigger hit_anim_ms > 0!
        session
            .gameplay_tick
            .hostile_ai
            .update_shooter_pos(1, [6.0, 0.0, 12.0], 60);
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(
            session.gameplay_tick_state().hostile_visuals[0].hit_anim_ms > 0,
            "Wave 2 damage must trigger hit reaction animation"
        );

        // Defeat Wave 2 hostile ID 1 -> must spawn a 2nd weapon drop!
        session.gameplay_tick.hostile_ai.remove_shooter(1);
        session
            .tick_gameplay(50, &GameplayInputState::default())
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().dropped_weapon_count(),
            2,
            "Wave 2 defeat must spawn a second dropped weapon pickup"
        );

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn steamship_guard_preserves_damage_and_reconciles_hits() {
        use crate::campaign_missions::ParnikPhase;
        use crate::combat_gameplay::{
            CombatTarget, CombatTickOutput, HostileCombatant, COLT_DAMAGE, MELEE_FIST_DAMAGE,
            SLOT_COLT_1911,
        };

        // The councilman preserves damage and dies only once.
        {
            let fixture = TestFixture::new("r2b-parnik-guard-hp");
            let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
            let (player, player_frame) =
                spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            session.game_inline.set_player(Some(player));

            session.enable_mise01_mission("mise14-parnik", [0.0, 0.0, 0.0], 0.0);
            let councilman_xz = session.gameplay_tick_state().mise14_parnik.councilman_xz;
            let boat_xz = session.gameplay_tick_state().mise14_parnik.boat_xz;
            // Stand 18m south of councilman (outside 12m spot/eliminate proximity radius!)
            // and aim straight at the councilman so gunfire eliminates him from range.
            let shooter_pos = [councilman_xz[0], 0.0, councilman_xz[1] - 18.0];
            session
                .arena
                .set_frame_position(player_frame, shooter_pos)
                .unwrap();
            session.arena.update_frame(player_frame).unwrap();
            session.gameplay_tick.player_yaw = 0.0;
            session.gameplay_tick.weapons.holstered = false;
            session.gameplay_tick.weapons.active_slot = SLOT_COLT_1911;

            // Shot 1: damages councilman (100 -> 60), phase stays FindCouncilman.
            session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        fire_weapon: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            let hp_after_shot1 = session
                .gameplay_tick
                .hostile_ai
                .shooters()
                .iter()
                .find(|s| s.id == PARNIK_GUARD_HOSTILE_ID)
                .map(|s| s.health);
            assert_eq!(hp_after_shot1, Some(100 - COLT_DAMAGE));
            assert_eq!(
                session.gameplay_tick_state().mise14_parnik.phase,
                ParnikPhase::FindCouncilman
            );

            // Idle ticks preserve reduced HP.
            session
                .tick_gameplay(100, &GameplayInputState::default())
                .unwrap();
            let hp_after_idle = session
                .gameplay_tick
                .hostile_ai
                .shooters()
                .iter()
                .find(|s| s.id == PARNIK_GUARD_HOSTILE_ID)
                .map(|s| s.health);
            assert_eq!(hp_after_idle, Some(100 - COLT_DAMAGE));

            // Shots 2 & 3 kill councilman -> permanently removed AND phase transitions to EscapeToBoat!
            for _ in 0..2 {
                session.gameplay_tick.combat.fire_cooldown_ms = 0;
                session
                    .tick_gameplay(
                        16,
                        &GameplayInputState {
                            fire_weapon: true,
                            ..GameplayInputState::default()
                        },
                    )
                    .unwrap();
            }
            assert!(
                session
                    .gameplay_tick
                    .hostile_ai
                    .shooters()
                    .iter()
                    .all(|s| s.id != PARNIK_GUARD_HOSTILE_ID),
                "defeated Parnik councilman must be removed from hostile_ai"
            );
            assert_eq!(
                session.gameplay_tick_state().mise14_parnik.phase,
                ParnikPhase::EscapeToBoat,
                "gunfire kill of councilman must advance mise14_parnik to EscapeToBoat"
            );
            let expected_boat_dist =
                dist_xz_finite([shooter_pos[0], shooter_pos[2]], boat_xz).unwrap();
            assert!(
                (session
                    .gameplay_tick_state()
                    .mise14_parnik
                    .distance_to_target_m
                    - expected_boat_dist)
                    .abs()
                    < 0.1
            );

            // Subsequent ticks keep councilman defeated.
            session
                .tick_gameplay(100, &GameplayInputState::default())
                .unwrap();
            assert!(session
                .gameplay_tick
                .hostile_ai
                .shooters()
                .iter()
                .all(|s| s.id != PARNIK_GUARD_HOSTILE_ID));

            session.release_gameplay_tick_host().unwrap();
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }

        // Standalone hits, chapter gating, rollback and retry.
        {
            let fixture = TestFixture::new("r2b-reconcile-and-retry");
            let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
            let (player, player_frame) =
                spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            session.game_inline.set_player(Some(player));

            // 3a: Unarmed punch reduces standalone hostile HP in `hostile_ai`.
            session
                .gameplay_tick
                .hostile_ai
                .register_shooter(HostileCombatant::new(500, [0.0, 0.0, 1.8], 100));
            session.gameplay_tick.weapons.holstered = true;
            session.gameplay_tick.player_yaw = 0.0;
            session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        fire_weapon: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            let punched_hp = session
                .gameplay_tick
                .hostile_ai
                .shooters()
                .iter()
                .find(|s| s.id == 500)
                .map(|s| s.health);
            assert_eq!(
                punched_hp,
                Some(100 - MELEE_FIST_DAMAGE),
                "unarmed punch must sync damaged HP into hostile_ai"
            );

            // 3b: Chapter enemy reconciliation gates out non-chapter hits and restores mismatched `prev_idx`.
            session.enable_mise01_mission("MISE07B-CHULIGANI", [0.0, 0.0, 0.0], 0.0);
            assert!(session.gameplay_tick.campaign_chapter.active);
            let enemy0_xz = session.gameplay_tick.campaign_chapter.enemies_slice()[0].pos_xz;
            let enemy0_hp_before = session.gameplay_tick.campaign_chapter.enemies_slice()[0].hp;
            session
                .arena
                .set_frame_position(player_frame, [enemy0_xz[0], 0.0, enemy0_xz[1] - 5.0])
                .unwrap();
            session.arena.update_frame(player_frame).unwrap();
            session.sync_combat_targets();

            // Non-chapter hit (pedestrian) must gate `reconcile_chapter_enemy_hit` so enemy0 is untouched!
            let mut ped_out = CombatTickOutput {
                shot_fired: true,
                hit_target_id: Some(PEDESTRIAN_TARGET_ID_BASE + 7),
                ..CombatTickOutput::default()
            };
            let gated = session.reconcile_chapter_enemy_hit(
                [enemy0_xz[0], 0.0, enemy0_xz[1] - 5.0],
                0.0,
                SLOT_COLT_1911,
                COLT_DAMAGE as f32,
                75.0,
                0.5,
                &mut ped_out,
            );
            assert!(
                gated.is_none(),
                "pedestrian hit must gate campaign_chapter.find_aimed_enemy"
            );
            assert_eq!(
                session.gameplay_tick.campaign_chapter.enemies_slice()[0].hp,
                enemy0_hp_before
            );

            // Mismatched `prev_idx != enemy_idx`: simulate `step_combat` killing enemy 1 (e.g. occluded)
            // while `find_aimed_enemy` hits enemy 0 -> enemy 1's target health & kill credit must be restored!
            if session.gameplay_tick.campaign_chapter.enemy_count >= 2 {
                let prev_idx = 1usize;
                let prev_id = CHAPTER_ENEMY_TARGET_ID_BASE + prev_idx as u32;
                let prev_orig_hp = session.gameplay_tick.campaign_chapter.enemies_slice()[prev_idx]
                    .hp
                    .ceil()
                    .max(1.0) as i32;
                if let Some(t) = session
                    .gameplay_tick
                    .combat_targets
                    .iter_mut()
                    .find(|t| t.id == prev_id)
                {
                    t.health = 0;
                }
                session.gameplay_tick.combat.enemies_defeated = 1;
                let mut mismatch_out = CombatTickOutput {
                    shot_fired: true,
                    hit_target_id: Some(prev_id),
                    enemy_defeated: true,
                    ..CombatTickOutput::default()
                };
                let hit = session.reconcile_chapter_enemy_hit(
                    [enemy0_xz[0], 0.0, enemy0_xz[1] - 5.0],
                    0.0,
                    SLOT_COLT_1911,
                    COLT_DAMAGE as f32,
                    75.0,
                    0.5,
                    &mut mismatch_out,
                );
                assert!(hit.is_some());
                let restored_hp = session
                    .gameplay_tick
                    .combat_targets
                    .iter()
                    .find(|t| t.id == prev_id)
                    .map(|t| t.health);
                assert_eq!(
                    restored_hp,
                    Some(prev_orig_hp),
                    "mismatched prev_idx target health must be restored"
                );
                assert_eq!(
                    session.gameplay_tick.combat.enemies_defeated, 0,
                    "stale kill credit on mismatched prev_idx must be rolled back"
                );
                assert!(!mismatch_out.enemy_defeated);
            }

            // 3c: `retry_game_over` clears stale `combat_targets`.
            session.gameplay_tick.combat_targets.push(CombatTarget {
                id: 99_999,
                pos_xz: [1.0, 2.0],
                radius_m: 1.0,
                health: 50,
            });
            session.gameplay_tick.combat.game_over = true;
            session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        horn_pressed: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        retry_game_over: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            assert!(
                session
                    .gameplay_tick
                    .combat_targets
                    .iter()
                    .all(|t| t.id != 99_999),
                "retry_game_over must clear stale combat_targets"
            );

            session.release_gameplay_tick_host().unwrap();
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }
    }

    fn minimal_material_bytes() -> Vec<u8> {
        let mut b = Vec::new();
        b.extend(0u32.to_le_bytes()); // flags
        for v in [1.0f32, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0] {
            b.extend(v.to_le_bytes());
        }
        b.push(0); // empty texture name
        b
    }

    pub(in crate::mission_load_session) fn mesh_frame_bytes(
        parent: u16,
        pos: [f32; 3],
        name: &[u8],
        verts: &[[f32; 3]],
        tris: &[[u16; 3]],
        morph_regions_levels: Option<(u8, u8)>,
    ) -> Vec<u8> {
        let visual = if morph_regions_levels.is_some() {
            5u8
        } else {
            0u8
        };
        let mut b = vec![1u8, visual, 0u8, 0u8]; // kind=1 (Mesh), visual, render_flags, logic_flags
        b.extend(parent.to_le_bytes());
        for v in [pos[0], pos[1], pos[2], 1.0f32, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0] {
            b.extend(v.to_le_bytes());
        }
        b.push(0x11); // culling (visible/on)
        b.push(u8::try_from(name.len()).unwrap());
        b.extend(name);
        b.push(0); // properties
        b.extend(0u16.to_le_bytes()); // instance_id = 0 (owns geometry)
        b.push(1); // 1 LOD
        b.extend(0.0f32.to_le_bytes()); // lod distance
        b.extend(u16::try_from(verts.len()).unwrap().to_le_bytes());
        for v in verts {
            for c in [v[0], v[1], v[2], 0.0, 1.0, 0.0, 0.0, 0.0] {
                b.extend(c.to_le_bytes());
            }
        }
        b.push(1); // 1 face group
        b.extend(u16::try_from(tris.len()).unwrap().to_le_bytes());
        for tri in tris {
            for idx in tri {
                b.extend(idx.to_le_bytes());
            }
        }
        b.extend(1u16.to_le_bytes()); // material index 1 (1-based)
        if let Some((regions, levels)) = morph_regions_levels {
            // target_count (= levels), channel_count (= regions), lod_count (= 1)
            b.push(levels);
            b.push(regions);
            b.push(1);
            for _ in 0..regions {
                // 1 morphed vertex per region (vertex 0)
                b.extend(1u16.to_le_bytes());
                for lvl in 0..levels {
                    let dy = (lvl as f32) * 0.05;
                    for c in [verts[0][0], verts[0][1] - dy, verts[0][2], 0.0, 1.0, 0.0] {
                        b.extend(c.to_le_bytes());
                    }
                }
                b.push(1); // explicit vertex index array
                b.extend(0u16.to_le_bytes()); // vertex 0
            }
            for _ in 0..10 {
                b.extend(0u32.to_le_bytes());
            }
        }
        b
    }

    pub(in crate::mission_load_session) fn four_ds_with_material(frames: &[Vec<u8>]) -> Vec<u8> {
        let mut bytes = b"4DS\0".to_vec();
        bytes.extend(29u16.to_le_bytes());
        bytes.extend([0u8; 8]);
        bytes.extend(1u16.to_le_bytes()); // 1 material
        bytes.extend(minimal_material_bytes());
        bytes.extend(u16::try_from(frames.len()).unwrap().to_le_bytes());
        for frame in frames {
            bytes.extend(frame);
        }
        bytes.push(0); // LoadAnimCount
        bytes
    }

    pub(super) fn read_level_vertex_positions(
        session: &mut MissionLoadSession,
        mesh_frame: FrameKey,
    ) -> Vec<[f32; 3]> {
        let object = session
            .arena
            .frame_object_resources(mesh_frame)
            .unwrap()
            .unwrap();
        let res = session.arena.loaded_visual_resources_mut().unwrap();
        let mesh_key = res.objects().object(object).unwrap().mesh.unwrap();
        let level_key = res
            .objects()
            .managed()
            .resources()
            .mesh_object(mesh_key)
            .unwrap()
            .levels[0]
            .unwrap();
        let count = res
            .objects()
            .managed()
            .resources()
            .mesh_level(level_key)
            .unwrap()
            .num_vertices as usize;
        assert!(res.game_lock_level_vertices(level_key, 0).unwrap());
        let window = res.game_level_vertex_window(level_key).unwrap();
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let [pos, _] = res.game_vertex_position_normal(window, i).unwrap();
            out.push(pos);
        }
        res.game_unlock_frame_buffers().unwrap();
        out
    }

    pub(super) fn find_test_child(arena: &ModelArena, root: FrameKey, name: &[u8]) -> FrameKey {
        find_child_frame(arena, root, Some(name), ENUMF_ALL, MAX_LOOKUP_VISITS)
            .unwrap()
            .unwrap()
    }

    pub(super) fn spawn_model_actor(
        session: &mut MissionLoadSession,
        scene: SceneKey,
        actor_kind: u32,
        model_rel_path: &str,
        pos: [f32; 3],
        dir: [f32; 3],
    ) -> (ActorReferenceId, FrameKey, ModelKey) {
        let sector = session.arena.scene_primary_sector(scene).unwrap().frame();
        let model = session.arena.create_model().unwrap();
        let input_name = weapon_open_input_name(model_rel_path);
        let _opened = session
            .arena
            .open_original_static_model(model, &session.installation, &input_name)
            .unwrap();
        let _ = session
            .arena
            .load_plain_visual_resources(model, &session.installation);
        let frame = model.root();
        session.arena.link_frame(frame, Some(sector), 0).unwrap();
        session.arena.set_frame_position(frame, pos).unwrap();
        session.arena.set_frame_direction(frame, dir, 0.0).unwrap();
        session.arena.set_frame_on(frame, 1).unwrap();
        session.arena.update_frame(frame).unwrap();
        session.arena.scene_add_frame(scene, frame).unwrap();
        session.arena.release(frame).unwrap();
        let frame_ref = session.arena.lookup_reference(frame);
        let actor = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(actor_kind);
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
        (actor, frame, model)
    }

    #[test]
    fn milestone42_car_body_vertex_deformation_and_pristine_restore() {
        let fixture = TestFixture::new("m42-car-deform");
        let body_verts = [
            // Front bumper vertices (within front crash radius)
            [-0.4, 0.5, 1.9],
            [0.0, 0.5, 1.95],
            [0.4, 0.5, 1.9],
            // Rear trunk vertices (far from front crash)
            [-0.4, 0.5, -1.9],
            [0.0, 0.5, -1.95],
            [0.4, 0.5, -1.9],
        ];
        let body_tris = [[0, 1, 2], [3, 4, 5]];
        let small_verts = [[-0.2, 0.0, 0.2], [0.2, 0.0, 0.2], [0.0, 0.3, 0.0]];
        let small_tris = [[0, 1, 2]];
        let car_4ds = four_ds_with_material(&[
            mesh_frame_bytes(
                0,
                [0.0, 0.0, 0.0],
                b"CAR_BODY",
                &body_verts,
                &body_tris,
                None,
            ),
            mesh_frame_bytes(
                0,
                [-0.8, 0.35, 1.3],
                b"WHL0",
                &small_verts,
                &small_tris,
                None,
            ),
            mesh_frame_bytes(
                0,
                [0.0, 1.0, 0.9],
                b"WINDOW_F",
                &small_verts,
                &small_tris,
                None,
            ),
        ]);
        fixture.write("Models/M42Car.4ds", &car_4ds);

        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let (_car, car_frame, _) = spawn_model_actor(
            &mut session,
            scene,
            4,
            "Models/M42Car.4ds",
            [1.8, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        );
        session.game_inline.set_player(Some(player));

        let body_frame = find_test_child(&session.arena, car_frame, b"CAR_BODY");
        let whl_frame = find_test_child(&session.arena, car_frame, b"WHL0");
        let win_frame = find_test_child(&session.arena, car_frame, b"WINDOW_F");

        let orig_body = read_level_vertex_positions(&mut session, body_frame);
        let orig_whl = read_level_vertex_positions(&mut session, whl_frame);
        let orig_win = read_level_vertex_positions(&mut session, win_frame);

        // Board the car.
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        let r_board = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(r_board.in_car);

        // Trigger a front crash (speed_drop = 11.0 > 3.5, unbraked).
        session.gameplay_tick.prev_car_speed_mps = 11.0;
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();

        assert_eq!(session.gameplay_tick_state().vehicle_deform_backup.len(), 1);
        assert!(
            session
                .gameplay_tick_state()
                .ballistics_fx
                .sparks
                .iter()
                .any(|s| s.world_pos.is_some()),
            "expected 3D metal-scrape sparks on car crash"
        );

        let deformed_body = read_level_vertex_positions(&mut session, body_frame);
        let after_whl = read_level_vertex_positions(&mut session, whl_frame);
        let after_win = read_level_vertex_positions(&mut session, win_frame);

        // Front vertices deformed inward (-Z), bounded to <= 0.28m; rear vertices untouched.
        let mut front_moved = false;
        for i in 0..3 {
            let dx = deformed_body[i][0] - orig_body[i][0];
            let dy = deformed_body[i][1] - orig_body[i][1];
            let dz = deformed_body[i][2] - orig_body[i][2];
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            if dist > 0.01 {
                front_moved = true;
            }
            assert!(
                dist <= VEHICLE_DEFORM_MAX_DISP_M + 1e-4,
                "vertex {i} displacement {dist} exceeded 0.28m clamp"
            );
            assert!(
                deformed_body[i][2] < orig_body[i][2],
                "front vertex {i} should crush inward (-Z)"
            );
        }
        assert!(front_moved, "front bumper vertices must deform on crash");
        for i in 3..6 {
            assert_eq!(
                deformed_body[i], orig_body[i],
                "rear vertex {i} outside crash radius must stay pristine"
            );
        }
        assert_eq!(
            after_whl, orig_whl,
            "wheel mesh must be skipped by body deform"
        );
        assert_eq!(
            after_win, orig_win,
            "glass mesh must be skipped by body deform"
        );

        // Game-over retry restores pristine vertex positions and clears backup.
        session.gameplay_tick.combat.game_over = true;
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    retry_game_over: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session
            .gameplay_tick_state()
            .vehicle_deform_backup
            .is_empty());
        assert_eq!(
            read_level_vertex_positions(&mut session, body_frame),
            orig_body
        );

        // Deform again and verify `release_gameplay_tick_host` restores pristine vertices + zero leaks.
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        session.gameplay_tick.prev_car_speed_mps = 10.0;
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert_ne!(
            read_level_vertex_positions(&mut session, body_frame),
            orig_body
        );

        session.release_gameplay_tick_host().unwrap();
        assert_eq!(
            read_level_vertex_positions(&mut session, body_frame),
            orig_body
        );
        assert_eq!(
            *session.gameplay_tick_state(),
            GameplaySessionState::default()
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    fn fire_at_front_left_wheel(session: &mut MissionLoadSession) {
        // Start level. The stock chase camera looks down even when the
        // orbit command has zero pitch. WHL0 spans y = 0.35..0.65 at z = 5.3.
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    look_pitch_delta: -(0.4f32 / 3.6).asin(),
                    ..Default::default()
                },
            )
            .unwrap();
        let report = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    select_weapon_slot: Some(1),
                    look_pitch_delta: 0.20,
                    fire_weapon: true,
                    ..Default::default()
                },
            )
            .unwrap();
        let eye = glam::Vec3::from_array(report.camera_pos);
        let direction = glam::Vec3::from_array(report.camera_target) - eye;
        let hit = eye + direction * ((5.3 - eye.z) / direction.z);
        assert!(
            hit.x.abs() < 0.2 && (0.35..0.65).contains(&hit.y),
            "{hit:?}"
        );
        assert_eq!(report.shots_fired, 1);
    }

    #[test]
    fn milestone42_punctured_tires_speed_cap_droop_sparks_gunfire_and_restore() {
        let fixture = TestFixture::new("m42-puncture");
        let small_verts = [[-0.2, 0.0, 0.2], [0.2, 0.0, 0.2], [0.0, 0.3, 0.0]];
        let small_tris = [[0, 1, 2]];
        let whl0_orig = [-0.8, 0.35, 1.3];
        let car_4ds = four_ds_with_material(&[
            mesh_frame_bytes(0, whl0_orig, b"WHL0", &small_verts, &small_tris, None),
            mesh_frame_bytes(
                0,
                [0.8, 0.35, 1.3],
                b"WHR0",
                &small_verts,
                &small_tris,
                None,
            ),
            mesh_frame_bytes(
                0,
                [-0.8, 0.35, -1.3],
                b"WHL1",
                &small_verts,
                &small_tris,
                None,
            ),
            mesh_frame_bytes(
                0,
                [0.8, 0.35, -1.3],
                b"WHR1",
                &small_verts,
                &small_tris,
                None,
            ),
        ]);
        fixture.write("Models/M42Wheels.4ds", &car_4ds);

        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        // Place Tommy directly behind WHL0's world X so shooting +Z passes within 0.45m of WHL0!
        // Car is at [0.8, 0.0, 4.0] facing +Z -> WHL0 world pos is [0.0, 0.35, 5.3].
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let (car_actor, car_frame, _) = spawn_model_actor(
            &mut session,
            scene,
            4,
            "Models/M42Wheels.4ds",
            [0.8, 0.0, 4.0],
            [0.0, 0.0, 1.0],
        );
        session.game_inline.set_player(Some(player));

        let whl0_frame = find_test_child(&session.arena, car_frame, b"WHL0");
        assert_eq!(
            session.arena.frame_local_position(whl0_frame).unwrap(),
            whl0_orig
        );

        fire_at_front_left_wheel(&mut session);
        assert!(
            session
                .gameplay_tick_state()
                .punctured_wheels_for_car(car_frame)[0],
            "gunfire ray within 0.45m of WHL0 must puncture FL tire"
        );
        let tucked_y = session.arena.frame_local_position(whl0_frame).unwrap()[1];
        assert!(
            (tucked_y - (whl0_orig[1] + PUNCTURED_WHEEL_TUCK_Y_M)).abs() < 1e-4,
            "tucked_y={tucked_y}"
        );
        assert!(
            session
                .gameplay_tick_state()
                .punctured_wheel_world_positions()
                .is_empty(),
            "rim sparks must stay empty while on foot"
        );

        // Board the car and accelerate to verify 55% top-speed cap, flat-side steering pull, and rim sparks.
        let r_board = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(r_board.in_car);

        let normal_top =
            VehicleDriveParams::from_session_car(&session, car_actor).max_forward_speed_mps;
        let expected_cap = normal_top * PUNCTURED_WHEEL_SPEED_CAP_FACTOR;
        let yaw_before = session.gameplay_tick_state().player_yaw;

        // Seed speed above cap and hold throttle for several ticks to verify cap & sparks.
        session.gameplay_tick.vehicle_drive.speed_mps = expected_cap + 6.0;
        session.gameplay_tick.car_speed_mps = expected_cap + 6.0;
        session.gameplay_tick.prev_car_speed_mps = expected_cap + 6.0;
        for _ in 0..20 {
            session
                .tick_gameplay(
                    50,
                    &GameplayInputState {
                        forward: 1.0,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
        }
        assert!(
            session.gameplay_tick_state().car_speed_mps <= expected_cap + 0.05,
            "speed {} exceeded 55% cap {expected_cap}",
            session.gameplay_tick_state().car_speed_mps
        );
        assert!(
            session.gameplay_tick_state().car_speed_mps > PUNCTURED_WHEEL_SPARK_MIN_SPEED_MPS,
            "car should be rolling fast enough for rim sparks"
        );
        assert!(
            !session
                .gameplay_tick_state()
                .punctured_wheel_world_positions()
                .is_empty(),
            "rolling punctured wheel must emit world contact spark positions"
        );
        // Left flat tire pulls heading toward the left (negative yaw change).
        assert!(
            session.gameplay_tick_state().player_yaw < yaw_before - 1e-3,
            "FL flat tire should pull steering left: before={yaw_before} after={}",
            session.gameplay_tick_state().player_yaw
        );

        // Stopping clears rim spark positions.
        session.gameplay_tick.vehicle_drive.speed_mps = 0.0;
        session.gameplay_tick.car_speed_mps = 0.0;
        session.gameplay_tick.prev_car_speed_mps = 0.0;
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(
            session
                .gameplay_tick_state()
                .punctured_wheel_world_positions()
                .is_empty(),
            "stopped car must clear punctured wheel rim sparks"
        );

        // Teardown restores pristine wheel local position and resets punctured state cleanly.
        session.release_gameplay_tick_host().unwrap();
        assert_eq!(
            session.arena.frame_local_position(whl0_frame).unwrap(),
            whl0_orig
        );
        assert_eq!(
            *session.gameplay_tick_state(),
            GameplaySessionState::default()
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn milestone42_glass_shattering_crash_gunfire_physics_and_restore() {
        let fixture = TestFixture::new("m42-glass");
        let small_verts = [[-0.2, 0.0, 0.2], [0.2, 0.0, 0.2], [0.0, 0.3, 0.0]];
        let small_tris = [[0, 1, 2]];
        let car_4ds = four_ds_with_material(&[
            mesh_frame_bytes(
                0,
                [0.0, 1.0, 0.8],
                b"WINDOW_F",
                &small_verts,
                &small_tris,
                None,
            ),
            mesh_frame_bytes(
                0,
                [-0.7, 1.0, 0.0],
                b"WINDOW_L",
                &small_verts,
                &small_tris,
                None,
            ),
        ]);
        fixture.write("Models/M42GlassCar.4ds", &car_4ds);
        let scene_win_4ds = four_ds_with_material(&[mesh_frame_bytes(
            0,
            [0.0, 0.0, 0.0],
            b"OKNO_BAR",
            &small_verts,
            &small_tris,
            None,
        )]);
        fixture.write("Models/M42SceneWin.4ds", &scene_win_4ds);

        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let (_car, car_frame, _) = spawn_model_actor(
            &mut session,
            scene,
            4,
            "Models/M42GlassCar.4ds",
            [1.5, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        );
        // Place scene window directly ahead of Tommy's exit line (x = -0.5, y = 1.4, z = 6.0).
        let sector = session.arena.scene_primary_sector(scene).unwrap().frame();
        let win_model = session.arena.create_model().unwrap();
        let win_input = weapon_open_input_name("Models/M42SceneWin.4ds");
        let _ = session
            .arena
            .open_original_static_model(win_model, &session.installation, &win_input)
            .unwrap();
        let win_root = win_model.root();
        session.arena.link_frame(win_root, Some(sector), 0).unwrap();
        session
            .arena
            .set_frame_position(win_root, [-0.5, 1.4, 6.0])
            .unwrap();
        session.arena.set_frame_on(win_root, 1).unwrap();
        session.arena.update_frame(win_root).unwrap();
        session.arena.scene_add_frame(scene, win_root).unwrap();
        session.arena.release(win_root).unwrap();
        session.game_inline.set_player(Some(player));

        let windshield = find_test_child(&session.arena, car_frame, b"WINDOW_F");
        let side_win = find_test_child(&session.arena, car_frame, b"WINDOW_L");
        let bar_win = find_test_child(&session.arena, win_root, b"OKNO_BAR");
        assert!(session.arena.graph.frame_is_on(windshield).unwrap());
        assert!(session.arena.graph.frame_is_on(bar_win).unwrap());

        // Board car and trigger a heavy crash (speed_drop = 8.0 > 6.5).
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        session.gameplay_tick.prev_car_speed_mps = 8.0;
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();

        assert!(
            !session.arena.graph.frame_is_on(windshield).unwrap(),
            "heavy crash (> 6.5 m/s) must hide WINDOW_F"
        );
        assert!(
            session.arena.graph.frame_is_on(side_win).unwrap(),
            "side window should stay intact when windshield shatters"
        );
        assert_eq!(
            session.gameplay_tick_state().glass_shards().len(),
            GLASS_SHATTER_SHARD_COUNT
        );
        assert!(session.take_glass_shatter_audio_trigger());
        assert!(!session.take_glass_shatter_audio_trigger());

        // Tick shards under gravity + bounce and confirm finite bounded motion.
        let shard0_before = session.gameplay_tick_state().glass_shards()[0];
        for _ in 0..10 {
            session
                .tick_gameplay(50, &GameplayInputState::default())
                .unwrap();
        }
        let shard0_after = session.gameplay_tick_state().glass_shards()[0];
        assert!(shard0_after.age_ms > shard0_before.age_ms);
        assert_ne!(shard0_after.pos, shard0_before.pos);
        assert!(shard0_after.pos.iter().all(|v| v.is_finite()));

        // Exit car and shoot OKNO_BAR directly ahead (+Z at [-0.5, 1.4, 6.0]).
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    select_weapon_slot: Some(1),
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(
            !session.arena.graph.frame_is_on(bar_win).unwrap(),
            "gunfire within 1.2m of OKNO_BAR must shatter and hide it"
        );
        assert!(session.take_glass_shatter_audio_trigger());
        assert!(session.gameplay_tick_state().glass_shards().len() <= MAX_GLASS_SHARDS);

        // Retry restores all shattered glass frames cleanly.
        session.gameplay_tick.combat.game_over = true;
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    retry_game_over: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session.arena.graph.frame_is_on(windshield).unwrap());
        assert!(session.arena.graph.frame_is_on(bar_win).unwrap());
        assert!(session.gameplay_tick_state().glass_shards().is_empty());

        // Shatter again and verify `release_gameplay_tick_host` restores frames + zero leaks.
        assert!(session.shatter_glass_frame(windshield, [0.0, 0.0, 1.0]));
        assert!(!session.arena.graph.frame_is_on(windshield).unwrap());
        session.release_gameplay_tick_host().unwrap();
        assert!(session.arena.graph.frame_is_on(windshield).unwrap());
        assert_eq!(
            *session.gameplay_tick_state(),
            GameplaySessionState::default()
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn milestone42_dabing_lip_sync_morph_and_jaw_fallback_zero_leaks() {
        // Part A: Real morph-capable face frame + binary `tables/dat/tommy_line.dat`.
        {
            let fixture = TestFixture::new("m42-lipsync-morph");
            let face_verts = [[0.0, 1.6, 0.0], [0.1, 1.6, 0.0], [0.0, 1.7, 0.0]];
            let face_tris = [[0, 1, 2]];
            let human_4ds = four_ds_with_material(&[mesh_frame_bytes(
                0,
                [0.0, 0.0, 0.0],
                b"HEAD_FACE",
                &face_verts,
                &face_tris,
                Some((3, 5)),
            )]);
            fixture.write("Models/M42Face.4ds", &human_4ds);

            // Build a valid 6-frame `tables/dat/tommy_line.dat` with strong mouth weights.
            let mut dat_bytes = Vec::new();
            dat_bytes.extend(7u32.to_le_bytes()); // header = 1 + 6 frames
            for _ in 0..6 {
                // [w1=240, w0=220, w2=100, w4=200, w3=180, w5=150, 0, 0]
                dat_bytes.extend([240u8, 220, 100, 200, 180, 150, 0, 0]);
            }
            fixture.write("tables/dat/tommy_line.dat", &dat_bytes);

            let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
            let (player, player_frame, _) = spawn_model_actor(
                &mut session,
                scene,
                2,
                "Models/M42Face.4ds",
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
            );
            session.game_inline.set_player(Some(player));

            let face_frame = find_test_child(&session.arena, player_frame, b"HEAD_FACE");
            assert_eq!(session.arena.morph_region_count(face_frame).unwrap(), 3);
            assert_eq!(session.arena.morph_level_count(face_frame).unwrap(), 5);

            session.start_lip_sync_speech("tommy_line");
            assert_eq!(
                session.gameplay_tick_state().lip_sync_face_frame,
                Some(face_frame)
            );

            // Tick both gameplay and cutscene scene frame and verify morph weights activate.
            session
                .tick_gameplay(50, &GameplayInputState::default())
                .unwrap();
            let w_gameplay = session.arena.morph_weight(face_frame, 0, 1).unwrap();
            assert!(
                w_gameplay > 0.1,
                "expected active dabing morph weight > 0.1, got {w_gameplay}"
            );
            let _ = session.tick_cutscene_scene_frame(50).unwrap();
            let w_cutscene = session.arena.morph_weight(face_frame, 0, 1).unwrap();
            assert!(
                w_cutscene > 0.1,
                "expected cutscene tick to keep driving dabing morph weight, got {w_cutscene}"
            );

            // Teardown resets morph weights to 0.0, runs recorder_close_reset, and leaves zero leaks.
            session.release_gameplay_tick_host().unwrap();
            for r in 0..3 {
                for l in 0..5 {
                    assert_eq!(session.arena.morph_weight(face_frame, r, l).unwrap(), 0.0);
                }
            }
            assert_eq!(
                *session.gameplay_tick_state(),
                GameplaySessionState::default()
            );
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }

        // Part B: Missing `.dat` synthetic 2.5s phoneme envelope + `"jaw"` bone fallback restore.
        {
            let fixture = TestFixture::new("m42-lipsync-jaw");
            let jaw_model = four_ds(&[dummy_frame_bytes(b"tommy_jaw")]);
            fixture.write("Models/M42Jaw.4ds", &jaw_model);

            let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
            let (player, player_frame, _) = spawn_model_actor(
                &mut session,
                scene,
                2,
                "Models/M42Jaw.4ds",
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
            );
            session.game_inline.set_player(Some(player));

            let jaw_frame = find_test_child(&session.arena, player_frame, b"tommy_jaw");
            let orig_pos = session.arena.frame_local_position(jaw_frame).unwrap();
            let orig_rot = session.arena.graph.frame_rotation(jaw_frame).unwrap();

            session.start_lip_sync_speech("missing_synthetic_speech");
            assert!(session
                .gameplay_tick_state()
                .lip_sync_fallback_jaw
                .is_some());
            assert!(session.gameplay_tick_state().lip_sync_fallback_ms >= 2000);

            session
                .tick_gameplay(60, &GameplayInputState::default())
                .unwrap();
            let animated_pos = session.arena.frame_local_position(jaw_frame).unwrap();
            let animated_rot = session.arena.graph.frame_rotation(jaw_frame).unwrap();
            assert!(
                animated_pos[1] < orig_pos[1] || animated_rot != orig_rot,
                "fallback jaw bone must articulate during speech"
            );

            session.release_gameplay_tick_host().unwrap();
            assert_eq!(
                session.arena.frame_local_position(jaw_frame).unwrap(),
                orig_pos
            );
            assert_eq!(
                session.arena.graph.frame_rotation(jaw_frame).unwrap(),
                orig_rot
            );
            assert_eq!(
                *session.gameplay_tick_state(),
                GameplaySessionState::default()
            );
            session.discard_terminal().unwrap();
            assert_eq!(
                session.owned_counts().unwrap(),
                MissionOwnedCounts::default()
            );
        }
    }

    #[test]
    fn review_pass_b1_binary_save_restore_survives_tick1_with_in_car_extreme_and_championship() {
        // Case 1: In-car save applied BEFORE Tick 1 must NOT be clobbered by Tick 1,
        // and must board the car, restore car.pos/yaw/speed, Extreme index > 0, and reset M42 visuals.
        let fixture = TestFixture::new("pass-b1-extreme-car");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _player_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let (_car, car_frame) =
            spawn_dummy_actor(&mut session, scene, 4, [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        // Seed dirty M42 puncture state to verify B10 resets it during binary save restore.
        session.gameplay_tick.set_wheel_punctured(car_frame, 0);
        assert!(
            session
                .gameplay_tick_state()
                .punctured_wheels_for_car(car_frame)[0]
        );

        let saved_yaw = 1.25_f32;
        let saved_car_pos = [42.5, 0.0, -18.25];
        let snap = crate::binary_savegame::BinarySaveSnapshot {
            extensions: crate::binary_savegame::BinarySaveExtensions::default(),
            mission_name: "EXTREME".to_string(),
            elapsed_ms: 9_876,
            chapter_phase: 0,
            cash_usd: 420,
            fares_completed: 2,
            fines_paid: 1,
            extreme_current_index: 5,
            extreme_completed_mask: 0x1f,
            extreme_challenge_accepted: true,
            police_tier: 3,
            police_progress: 0.6,
            championship_active: false,
            championship_round: 0,
            championship_points: [0; 4],
            completed_missions: vec!["MISE01".to_string()],
            player: crate::binary_savegame::BinaryPlayerState {
                pos: saved_car_pos,
                yaw: saved_yaw,
                health: 77,
                max_health: 100,
                active_slot: 1,
                holstered: false,
                in_car: true,
                weapon_slots: [(7, 21), (12, 36), (0, 0), (0, 0), (0, 0), (0, 0)],
            },
            car: Some(crate::binary_savegame::BinaryCarState {
                pos: saved_car_pos,
                yaw: saved_yaw,
                car_health: 82.0,
                car_fuel: 0.75,
                speed_mps: 0.0,
                headlights_on: true,
                speed_limiter_on: true,
            }),
            enemies: Vec::new(),
            standalone_hostiles: Vec::new(),
        };

        // Apply snapshot BEFORE any tick_gameplay call (`initialized_from_scene` starts false).
        assert!(!session.gameplay_tick_state().initialized_from_scene);
        session.apply_binary_save_snapshot(&snap).unwrap();
        assert!(session.gameplay_tick_state().initialized_from_scene);
        assert!(
            !session
                .gameplay_tick_state()
                .punctured_wheels_for_car(car_frame)[0],
            "B10: apply_binary_save_snapshot must clear punctured wheel state"
        );
        assert!(
            !session.gameplay_tick_state().police.roadblock_active(),
            "B8: Tier 3 save restore must keep roadblock_active=false until spawned"
        );

        // Run Tick 1 and verify restored in_car, car pose/yaw, and Extreme challenge index survive!
        let r1 = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(r1.in_car, "B1: Tick 1 must preserve restored in_car=true");
        assert!(
            (r1.player_pos[0] - saved_car_pos[0]).abs() < 0.25
                && (r1.player_pos[2] - saved_car_pos[2]).abs() < 0.25,
            "B1: Tick 1 must preserve restored car position, got {:?}",
            r1.player_pos
        );
        assert!(
            (session.gameplay_tick_state().player_yaw - saved_yaw).abs() < 0.05,
            "B1: Tick 1 must preserve restored yaw={saved_yaw}, got {}",
            session.gameplay_tick_state().player_yaw
        );
        let extreme = &session.gameplay_tick_state().campaign_chapter.extreme;
        assert!(extreme.active);
        assert_eq!(extreme.current_index, 5);
        assert_eq!(extreme.completed_mask, 0x1f);
        assert!(extreme.challenge_accepted);
        assert_eq!(
            extreme.active_banner,
            Some(crate::campaign_missions::EXTREME_CHALLENGES[5].czech_banner),
            "B1: Extreme challenge #5 banner & targets must be initialized on restore"
        );

        // Now restore an on-foot snapshot (`in_car=false`) while currently seated -> must exit car!
        let mut on_foot_snap = snap.clone();
        on_foot_snap.player.in_car = false;
        on_foot_snap.player.pos = [15.0, 0.0, 22.0];
        on_foot_snap.player.yaw = -0.8;
        session.apply_binary_save_snapshot(&on_foot_snap).unwrap();
        let r2 = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(
            !r2.in_car,
            "B1: restoring in_car=false must exit the car cleanly"
        );
        assert!(
            (r2.player_pos[0] - 15.0).abs() < 0.25 && (r2.player_pos[2] - 22.0).abs() < 0.25,
            "B1: on-foot restored pose must survive Tick 1, got {:?}",
            r2.player_pos
        );

        // Case 2: Restoring a Racing Championship snapshot enables championship & round/points.
        let mut champ_snap = snap;
        champ_snap.mission_name = "mise06-autodrom".to_string();
        champ_snap.championship_active = true;
        champ_snap.championship_round = 1;
        champ_snap.championship_points = [10, 6, 4, 2];
        session.apply_binary_save_snapshot(&champ_snap).unwrap();
        let r3 = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(r3.in_car);
        assert!(session.gameplay_tick_state().championship.active);
        assert_eq!(session.gameplay_tick_state().championship.round_index, 1);
        assert_eq!(
            session.gameplay_tick_state().championship.points_array(),
            [10, 6, 4, 2]
        );

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn review_pass_b2_civilian_traffic_does_not_trigger_police_arrest_while_poli_car_does() {
        let fixture = TestFixture::new("pass-b2-poli-filter");
        fixture.write(
            "Models/Policeman01.4ds",
            &four_ds(&[dummy_frame_bytes(b"base")]),
        );
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        let sector = session.arena.scene_primary_sector(scene).unwrap().frame();
        let civ_frame = session.arena.create_dummy_frame().unwrap();
        session
            .arena
            .set_frame_name(civ_frame, Some(b"fordt_civ01"))
            .unwrap();
        session
            .arena
            .link_frame(civ_frame, Some(sector), 0)
            .unwrap();
        session
            .arena
            .set_frame_position(civ_frame, [2.0, 0.0, 0.0])
            .unwrap();
        session.arena.update_frame(civ_frame).unwrap();

        let poli_frame = session.arena.create_dummy_frame().unwrap();
        session
            .arena
            .set_frame_name(poli_frame, Some(b"poli_cruiser01"))
            .unwrap();
        session
            .arena
            .link_frame(poli_frame, Some(sector), 0)
            .unwrap();
        session
            .arena
            .set_frame_position(poli_frame, [2.0, 0.0, 0.0])
            .unwrap();
        session.arena.update_frame(poli_frame).unwrap();

        // Initialize gameplay and enter Tier 2 Arrest pursuit.
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        // Keep synthetic traffic_cars entries intact across ticks without a road graph.
        session.traffic_car_statics.scipni_vcil = true;
        session
            .gameplay_tick
            .police
            .restore_from_save(crate::police_pursuit::PoliceTier::Arrest.as_u8(), 0.9);

        // 1. Civilian car 2 m away must NOT advance arrest_progress.
        session
            .gameplay_tick
            .city_tick
            .traffic_cars
            .push(city_tick::ActiveTrafficCarState {
                pool_index: 0,
                frame: civ_frame,
                car_actor: None,
                from_id: 0,
                to_id: 1,
                seg_progress: 0.0,
                seg_length: 10.0,
                pos: [2.0, 0.0, 0.0],
                dir: [0.0, 0.0, 1.0],
                speed_mps: 0.0,
                target_speed_mps: 0.0,
                lane_offset_m: 0.0,
                wheel_spin_rad: 0.0,
                wheel_frames: Vec::new(),
            });
        for _ in 0..8 {
            session
                .tick_gameplay(100, &GameplayInputState::default())
                .unwrap();
        }
        assert_eq!(
            session.gameplay_tick_state().police_arrest_progress(),
            0.0,
            "B2: civilian traffic car without 'POLI' in frame name must never trigger arrest"
        );

        // 2. Police cruiser ("POLI") 2 m away MUST fill arrest_progress while player is stationary.
        session.gameplay_tick.city_tick.traffic_cars.clear();
        session
            .gameplay_tick
            .city_tick
            .traffic_cars
            .push(city_tick::ActiveTrafficCarState {
                pool_index: 1,
                frame: poli_frame,
                car_actor: None,
                from_id: 0,
                to_id: 1,
                seg_progress: 0.0,
                seg_length: 10.0,
                pos: [2.0, 0.0, 0.0],
                dir: [0.0, 0.0, 1.0],
                speed_mps: 0.0,
                target_speed_mps: 0.0,
                lane_offset_m: 0.0,
                wheel_spin_rad: 0.0,
                wheel_frames: Vec::new(),
            });
        for _ in 0..6 {
            session
                .tick_gameplay(100, &GameplayInputState::default())
                .unwrap();
        }
        assert!(
            session.gameplay_tick_state().police_arrest_progress() > 0.15,
            "B2: police cruiser ('POLI') within arrest proximity must advance arrest meter, got {}",
            session.gameplay_tick_state().police_arrest_progress()
        );

        session.gameplay_tick.city_tick.traffic_cars.clear();
        session.arena.link_frame(civ_frame, None, 0).unwrap();
        session.arena.release(civ_frame).unwrap();
        session.arena.link_frame(poli_frame, None, 0).unwrap();
        session.arena.release(poli_frame).unwrap();
        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn review_pass_b3_b12_championship_inits_nonzero_yaw_suppresses_cutscenes_and_reverses_round2()
    {
        let fixture = TestFixture::new("pass-b3-b12-champ");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let initial_dir = direction_from_yaw(1.1);
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [20.0, 0.0, -35.0], initial_dir);
        let (car_actor, _) =
            spawn_dummy_actor(&mut session, scene, 4, [20.0, 0.0, -35.0], initial_dir);
        session.game_inline.set_player(Some(player));
        if let Some(loader) = session.loader.as_mut() {
            loader
                .content
                .actors
                .world
                .human_mut(player)
                .unwrap()
                .set_car(Some(car_actor));
        }

        // Queue a pending story cutscene command before enabling Championship mode.
        session
            .gameplay_tick
            .mission_scripts
            .pending_cutscene_commands
            .push_back(mission_script_tick::CutsceneScriptCommand::LoadFull {
                name: "missions/mise06-autodrom/story.rep".to_string(),
            });

        // Enable Championship BEFORE Tick 1: must initialize from scene and pick up non-zero yaw!
        session.enable_racing_championship().unwrap();
        assert!(session.gameplay_tick_state().initialized_from_scene);
        assert!(
            (session.gameplay_tick_state().championship.track_yaw - 1.1).abs() < 0.05,
            "B3: Championship grid yaw must come from initialized scene car (1.1), got {}",
            session.gameplay_tick_state().championship.track_yaw
        );
        assert!(
            session
                .gameplay_tick_state()
                .mission_scripts
                .pending_cutscene_commands
                .is_empty(),
            "B3: enabling Championship must clear pending story cutscene commands"
        );
        assert!(
            !session.try_start_rep_cutscene("missions/mise06-autodrom/story.rep"),
            "B3: try_start_rep_cutscene must be suppressed while Championship is active"
        );

        // Start Round 1 (forward) and verify player faces track_yaw.
        session.championship_confirm_or_advance().unwrap();
        assert!(
            (session.gameplay_tick_state().player_yaw - 1.1).abs() < 0.05,
            "Round 1 must face forward track_yaw (1.1), got {}",
            session.gameplay_tick_state().player_yaw
        );

        // Advance to Round 2 (`reversed: true`) and verify B12 faces `wrap_angle(track_yaw + PI)`!
        session.gameplay_tick.championship.phase =
            crate::racing_championship::ChampionshipPhase::RoundStandings;
        session.championship_confirm_or_advance().unwrap();
        assert_eq!(session.gameplay_tick_state().championship.round_index, 1);
        let expected_rev_yaw = wrap_angle(1.1 + PI);
        assert!(
            wrap_angle(session.gameplay_tick_state().player_yaw - expected_rev_yaw).abs() < 0.05,
            "B12: Round 2 reversed grid must face track_yaw + PI ({expected_rev_yaw}), got {}",
            session.gameplay_tick_state().player_yaw
        );

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn review_pass_b4_puncturing_vehicle_a_tire_does_not_puncture_vehicle_b() {
        let fixture = TestFixture::new("pass-b4-per-car-tires");
        let small_verts = [[-0.2, 0.0, 0.2], [0.2, 0.0, 0.2], [0.0, 0.3, 0.0]];
        let small_tris = [[0, 1, 2]];
        let car_4ds = four_ds_with_material(&[
            mesh_frame_bytes(
                0,
                [-0.8, 0.35, 1.3],
                b"WHL0",
                &small_verts,
                &small_tris,
                None,
            ),
            mesh_frame_bytes(
                0,
                [0.8, 0.35, 1.3],
                b"WHR0",
                &small_verts,
                &small_tris,
                None,
            ),
            mesh_frame_bytes(
                0,
                [-0.8, 0.35, -1.3],
                b"WHL1",
                &small_verts,
                &small_tris,
                None,
            ),
            mesh_frame_bytes(
                0,
                [0.8, 0.35, -1.3],
                b"WHR1",
                &small_verts,
                &small_tris,
                None,
            ),
        ]);
        fixture.write("Models/B4Car.4ds", &car_4ds);

        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        // Tommy at [0, 0, 0] facing +Z; Car A's WHL0 is at [0.0, 0.35, 5.3]; Car B is parked to the side.
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let (_car_a, car_a_frame, _) = spawn_model_actor(
            &mut session,
            scene,
            4,
            "Models/B4Car.4ds",
            [0.8, 0.0, 4.0],
            [0.0, 0.0, 1.0],
        );
        let (car_b, car_b_frame, _) = spawn_model_actor(
            &mut session,
            scene,
            4,
            "Models/B4Car.4ds",
            [-12.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        );
        session.game_inline.set_player(Some(player));
        session.gameplay_tick.unlocked_cars.push(car_b);

        fire_at_front_left_wheel(&mut session);
        assert!(
            session
                .gameplay_tick_state()
                .punctured_wheels_for_car(car_a_frame)[0],
            "B4: Car A's FL tire must be punctured"
        );
        assert_eq!(
            session
                .gameplay_tick_state()
                .punctured_wheels_for_car(car_b_frame),
            [false; 4],
            "B4: puncturing Car A must NOT affect Car B's tires"
        );

        // Move next to Car B, board it, and drive fast -> zero rim sparks!
        assert!(session.apply_saved_player_pose([-10.5, 0.0, 0.0], 0.0));
        let r_board = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(r_board.in_car);
        assert_eq!(session.gameplay_tick_state().in_car, Some(car_b));
        session.gameplay_tick.vehicle_drive.speed_mps = 12.0;
        session.gameplay_tick.car_speed_mps = 12.0;
        session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    forward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(
            session
                .gameplay_tick_state()
                .punctured_wheel_world_positions()
                .is_empty(),
            "B4: driving intact Car B must produce zero punctured-tire rim sparks"
        );

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn m47_m48_m49_sniper_scope_gas_refuel_and_save_v3_roundtrip() {
        let fixture = TestFixture::new("m47_m48_m49_wiring");
        let (mut session, scene, cam) = open_gameplay_test_session(&fixture);
        let station_pos = crate::city_services::RETAIL_GAS_STATIONS[0].pos;
        let (player, _) = spawn_dummy_actor(&mut session, scene, 2, station_pos, [0.0, 0.0, 1.0]);
        let (car, _) = spawn_dummy_actor(
            &mut session,
            scene,
            4,
            [station_pos[0] + 1.0, station_pos[1], station_pos[2]],
            [0.0, 0.0, 1.0],
        );
        session.game_inline.set_player(Some(player));
        session.gameplay_tick.unlocked_cars.push(car);

        // Set known initial camera FOV.
        let initial_fov = 1.0_f32;
        session.arena.camera_set_fov(cam, initial_fov).unwrap();

        // 1. Equip Mosin-Nagant (id=14) and verify Rifle stance + sniper scope toggle/FOV narrow.
        assert!(session
            .gameplay_tick
            .weapons
            .equip_item_id(crate::combat_gameplay::GAMEITEM_MOSIN_NAGANT, true));
        assert!(session.gameplay_tick.weapons.active_is_rifle());
        assert!(session.gameplay_tick.weapons.active_has_scope());

        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    toggle_sniper_scope_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session.gameplay_tick_state().sniper_scope_active);
        assert_eq!(
            session.gameplay_tick_state().sniper_saved_fov,
            Some((cam, initial_fov))
        );
        let scoped_fov = session.arena.camera_fov(cam).unwrap().unwrap();
        assert!(
            (scoped_fov - crate::player_actor::SNIPER_CAMERA_FOV).abs() < 1e-5,
            "expected narrowed sniper FOV, got {scoped_fov}"
        );

        // Holster auto-disables scope and restores original FOV.
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    toggle_holster: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(!session.gameplay_tick_state().sniper_scope_active);
        assert_eq!(session.gameplay_tick_state().sniper_saved_fov, None);
        let restored_fov = session.arena.camera_fov(cam).unwrap().unwrap();
        assert!((restored_fov - initial_fov).abs() < 1e-5);

        // Re-draw Mosin-Nagant, enable scope, then cycle weapon -> auto-disables scope.
        assert!(session
            .gameplay_tick
            .weapons
            .equip_item_id(crate::combat_gameplay::GAMEITEM_MOSIN_NAGANT, false));
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    toggle_sniper_scope_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session.gameplay_tick_state().sniper_scope_active);
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    cycle_weapon_delta: 1,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(!session.gameplay_tick_state().sniper_scope_active);
        assert!((session.arena.camera_fov(cam).unwrap().unwrap() - initial_fov).abs() < 1e-5);

        // 2. Gas station refueling in Freeride: enter car at pump with low fuel.
        session.gameplay_tick.freeride_economy.active = true;
        session.gameplay_tick.freeride_economy.cash_usd = 200;
        session.gameplay_tick.combat.car_fuel = 0.4;
        let r_enter = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(r_enter.in_car);
        let prompt = session
            .gameplay_tick_state()
            .city_service_prompt
            .as_deref()
            .expect("expected gas station prompt near Works Quarter pump");
        assert!(
            prompt.contains("[G] Natankovat"),
            "unexpected gas prompt: {prompt}"
        );

        // Press G (`use_medkit_pressed`) -> refills car_fuel to 1.0 and deducts $25.
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    use_medkit_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!((session.gameplay_tick_state().combat.car_fuel - 1.0).abs() < 1e-5);
        assert_eq!(
            session.gameplay_tick_state().freeride_economy.cash_usd,
            200 - crate::city_services::GAS_REFUEL_COST_USD
        );

        // 3. BinarySaveSnapshot v3 round-trip of GAR1 (garage_cars) & ARS1 (arsenal).
        assert!(session.gameplay_tick.salieri_garage.park_car("bolt_v8"));
        assert!(session
            .gameplay_tick
            .salieri_garage
            .park_car("lassiter_v16"));
        assert!(session
            .gameplay_tick
            .weapons
            .equip_item_id(crate::combat_gameplay::GAMEITEM_MOSIN_NAGANT, true));
        let expected_mask = session.gameplay_tick.weapons.unlocked_weapons_mask;
        let expected_slots = session.gameplay_tick.weapons.slot_item_ids;

        let snap = session.capture_binary_save_snapshot("freeride", &[]);
        assert_eq!(
            snap.extensions.garage_cars,
            vec!["bolt_v8".to_string(), "lassiter_v16".to_string()]
        );
        assert_eq!(snap.extensions.unlocked_weapons_mask, expected_mask);
        assert_eq!(snap.extensions.slot_weapon_ids, expected_slots);

        crate::binary_savegame::save_binary_slot(&fixture.0, 0, "Tommy", 1, &snap).unwrap();
        let decoded = crate::binary_savegame::load_binary_slot(&fixture.0, 0, 1).unwrap();

        // Wipe in-memory garage & arsenal, then restore from decoded v3 snapshot.
        session.gameplay_tick.salieri_garage.stored_cars.clear();
        session.gameplay_tick.weapons = LiveWeaponInventory::default();
        session.apply_binary_save_snapshot(&decoded).unwrap();
        assert_eq!(
            session.gameplay_tick_state().salieri_garage.stored_cars,
            vec!["bolt_v8".to_string(), "lassiter_v16".to_string()]
        );
        assert_eq!(
            session.gameplay_tick_state().weapons.unlocked_weapons_mask,
            expected_mask
        );
        assert_eq!(
            session.gameplay_tick_state().weapons.slot_item_ids,
            expected_slots
        );

        // 4. Enable scope again and verify release_gameplay_tick_host restores FOV & zero_leaks=true.
        session.gameplay_tick.in_car = None;
        assert!(session
            .gameplay_tick
            .weapons
            .equip_item_id(crate::combat_gameplay::GAMEITEM_MOSIN_NAGANT, false));
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    toggle_sniper_scope_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session.gameplay_tick_state().sniper_scope_active);

        session.release_gameplay_tick_host().unwrap();
        assert!((session.arena.camera_fov(cam).unwrap().unwrap() - initial_fov).abs() < 1e-5);
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn m47_m48_m49_amo1_save_roundtrip_and_garage_vehicle_spawn_zero_leaks() {
        let fixture = TestFixture::new("m51d_amo1_garage");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();

        // 1. Verify AMO1 (off-slot item_ammo + medkit_used + parnik_phase) round-trips
        //    through capture_binary_save_snapshot -> save/load -> apply_binary_save_snapshot.
        let off_slot_idx = crate::combat_gameplay::mafia_weapon_spec_index(
            crate::combat_gameplay::GAMEITEM_MOSIN_NAGANT,
        )
        .expect("Mosin-Nagant must have a valid weapon spec index");
        session.gameplay_tick.weapons.item_ammo[off_slot_idx] = Some((4, 19));
        session.gameplay_tick.campaign_chapter.medkit_used = true;
        session.gameplay_tick.mise14_parnik.active = true;
        session.gameplay_tick.mise14_parnik.phase =
            crate::campaign_missions::ParnikPhase::EscapeToBoat;

        let snap = session.capture_binary_save_snapshot("freeride", &[]);
        assert_eq!(snap.extensions.item_ammo[off_slot_idx], Some((4, 19)));
        assert!(snap.extensions.medkit_used);
        assert_eq!(
            snap.extensions.parnik_phase,
            crate::campaign_missions::ParnikPhase::EscapeToBoat as u8
        );

        crate::binary_savegame::save_binary_slot(&fixture.0, 0, "Tommy", 2, &snap).unwrap();
        let decoded = crate::binary_savegame::load_binary_slot(&fixture.0, 0, 2).unwrap();

        // Reset in-memory state before applying decoded snapshot.
        session.gameplay_tick.weapons.item_ammo = [None; 15];
        session.gameplay_tick.campaign_chapter.medkit_used = false;
        session.gameplay_tick.mise14_parnik.phase =
            crate::campaign_missions::ParnikPhase::FindCouncilman;

        session.apply_binary_save_snapshot(&decoded).unwrap();
        assert_eq!(
            session.gameplay_tick_state().weapons.item_ammo[off_slot_idx],
            Some((4, 19))
        );
        assert!(session.gameplay_tick_state().campaign_chapter.medkit_used);
        assert_eq!(
            session.gameplay_tick_state().mise14_parnik.phase,
            crate::campaign_missions::ParnikPhase::EscapeToBoat
        );

        // 2. Verify spawn_garage_vehicle returns Ok(false) cleanly with zero leaks when models are absent.
        assert!(!session.spawn_garage_vehicle("bolt_v8").unwrap());
        assert!(session.gameplay_tick_state().garage_spawned_car.is_none());
        assert!(session
            .gameplay_tick_state()
            .garage_spawned_car_name
            .is_none());

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn m53b_vms1_live_entity_and_detector_vm_state_survives_binary_save_load() {
        fn chunk(kind: u16, payload: &[u8]) -> Vec<u8> {
            [
                kind.to_le_bytes().as_slice(),
                &u32::try_from(payload.len() + 6).unwrap().to_le_bytes(),
                payload,
            ]
            .concat()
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

        let fixture = TestFixture::new("m53b_vms1_live_roundtrip");
        fixture.write("tables/version.txt", b"en");
        let mut language = vec![0; 56 + 256 * 2];
        language[..4].copy_from_slice(b"Lang");
        language[4..6].copy_from_slice(b"en");
        fixture.write("tables/lang_en.def", &language);
        fixture.write("missions/mise01/scene.4ds", &four_ds(&[]));

        let mut body = Vec::new();
        // Entity program: sets flt[0], flt[1] on tick 1 and advances PC past commandblock 0.
        body.extend(chunk(0x4000, &object_chunk(9, b"ent_vm", &[])));
        let ent_prog = program_record(
            b"ent_vm_prog",
            b"commandblock 1\ndim_flt 3\nlet flt[0] = 42.5\nlet flt[1] = -7.25\ncommandblock 0\ncommandblock 1\nlet flt[2] = 99.0\ncommandblock 0",
        );
        let ent_data = [
            vec![6u8],
            1u32.to_le_bytes().to_vec(),
            0u32.to_le_bytes().to_vec(),
            vec![0u8; 64],
            vec![0u8],
            ent_prog[6..].to_vec(),
        ]
        .concat();
        body.extend(chunk(0xae20, &actor_record(b"ent_vm", 27, &ent_data)));

        // Detector program: sets flt[0] on tick 1 and advances PC past commandblock 0.
        body.extend(chunk(0x4000, &object_chunk(9, b"det_vm", &[])));
        let det_prog = program_record(
            b"det_vm_prog",
            b"commandblock 1\ndim_flt 2\nlet flt[0] = 13.75\ncommandblock 0\ncommandblock 1\nlet flt[1] = 2.5\ncommandblock 0",
        );
        let det_data = [
            vec![0u8],
            9u32.to_le_bytes().to_vec(),
            det_prog[6..].to_vec(),
        ]
        .concat();
        body.extend(chunk(0xae20, &actor_record(b"det_vm", 5, &det_data)));

        let scene2_bytes = chunk(0x4c53, &[chunk(1, &[5, 0, 1, 0]), body].concat());
        fixture.write("missions/mise01/scene2.bin", &scene2_bytes);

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
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        // Tick 1: initializes and executes the first commandblock of both entity & detector.
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();

        let snap = session.capture_binary_save_snapshot("freeride", &[]);
        let ent_saved = snap
            .extensions
            .vm_programs
            .iter()
            .find(|p| p.kind == 0)
            .expect("entity VM program state must be captured")
            .clone();
        let det_saved = snap
            .extensions
            .vm_programs
            .iter()
            .find(|p| p.kind == 1)
            .expect("detector VM program state must be captured")
            .clone();
        assert!(ent_saved.program_counter > 0);
        assert_eq!(ent_saved.floats, vec![42.5, -7.25, 0.0]);
        assert!(det_saved.program_counter > 0);
        assert_eq!(det_saved.floats, vec![13.75, 0.0]);

        // Persist through encrypted binary save/load.
        crate::binary_savegame::save_binary_slot(&fixture.0, 0, "Tommy", 3, &snap).unwrap();
        let decoded = crate::binary_savegame::load_binary_slot(&fixture.0, 0, 3).unwrap();
        assert_eq!(decoded.extensions.vm_programs, snap.extensions.vm_programs);

        // Tick 2 mutates both programs' PC and float banks (flt[2]=99.0, flt[1]=2.5).
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        let after_tick2 = session.capture_vm_program_states();
        let ent_t2 = after_tick2.iter().find(|p| p.kind == 0).unwrap();
        let det_t2 = after_tick2.iter().find(|p| p.kind == 1).unwrap();
        assert_eq!(ent_t2.floats, vec![42.5, -7.25, 99.0]);
        assert_eq!(det_t2.floats, vec![13.75, 2.5]);

        // Restore from decoded snapshot -> both entity & detector revert to exact Tick 1 state.
        session.apply_binary_save_snapshot(&decoded).unwrap();
        let restored = session.capture_vm_program_states();
        let ent_restored = restored.iter().find(|p| p.kind == 0).unwrap();
        let det_restored = restored.iter().find(|p| p.kind == 1).unwrap();
        assert_eq!(ent_restored, &ent_saved);
        assert_eq!(det_restored, &det_saved);

        // Verify out-of-bounds PC in a crafted snapshot clamps safely (< instruction_count).
        let mut oob_snap = decoded.clone();
        for p in &mut oob_snap.extensions.vm_programs {
            p.program_counter = 999_999;
        }
        session.apply_binary_save_snapshot(&oob_snap).unwrap();
        let clamped = session.capture_vm_program_states();
        for p in &clamped {
            assert!(
                p.program_counter < 999_999,
                "PC must be clamped below active instruction count"
            );
        }

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn m56b_empty_fuel_stalls_vehicle_and_throttles_czech_toast() {
        let fixture = TestFixture::new("m56b_fuel_stall");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let (_car, _) = spawn_dummy_actor(&mut session, scene, 4, [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        // Board car and drain fuel tank to 0.0.
        let r_board = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(r_board.in_car);
        session.gameplay_tick.combat.car_fuel = 0.0;

        // Press full throttle with empty tank: car must not accelerate, RPM stalls to 0.0,
        // and Czech toast appears without spamming every tick.
        let r_stall = session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    forward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(r_stall.audio_input.car_speed_mps, 0.0);
        assert_eq!(session.gameplay_tick_state().car_rpm, 0.0);
        assert_eq!(
            session.gameplay_tick_state().combat.active_toast(),
            Some("Došlo palivo! Natankuj u čerpací stanice [G].")
        );
        let toast_ms_after_first = session
            .gameplay_tick_state()
            .combat
            .status_toast
            .as_ref()
            .unwrap()
            .1;

        for _ in 0..10 {
            let r = session
                .tick_gameplay(
                    50,
                    &GameplayInputState {
                        forward: 1.0,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            assert_eq!(r.audio_input.car_speed_mps, 0.0);
            assert_eq!(session.gameplay_tick_state().car_rpm, 0.0);
        }
        // Toast timer decayed instead of being re-triggered every tick.
        let toast_ms_later = session
            .gameplay_tick_state()
            .combat
            .status_toast
            .as_ref()
            .map_or(0, |(_, ms)| *ms);
        assert!(
            toast_ms_later < toast_ms_after_first,
            "empty-fuel toast must be throttled ({toast_ms_later} vs {toast_ms_after_first})"
        );

        // Refuel -> car immediately resumes normal acceleration.
        session.gameplay_tick.combat.car_fuel = 1.0;
        let mut refueled_speed = 0.0;
        for _ in 0..20 {
            let r = session
                .tick_gameplay(
                    50,
                    &GameplayInputState {
                        forward: 1.0,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            refueled_speed = r.audio_input.car_speed_mps;
        }
        assert!(
            refueled_speed > 1.5,
            "refueled car must accelerate cleanly, got {refueled_speed}"
        );

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn m56b_rifle_dispatch_3d_vertical_aiming_and_shotgun_pellets_in_game_tick() {
        use crate::combat_gameplay::{
            CombatTarget, HitZone, GAMEITEM_COLT_1911, GAMEITEM_MOSIN_NAGANT,
            GAMEITEM_PUMP_SHOTGUN, GAMEITEM_SAWED_OFF, GAMEITEM_SPRINGFIELD,
            GAMEITEM_THOMPSON_1928,
        };

        let fixture = TestFixture::new("m56b_combat_3d");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        // 1. Rifle dispatch by active_item_id(): Springfield (950ms, 80 dmg) & Mosin (1050ms, 100 dmg)
        //    differ from Thompson (90ms, 25 dmg) despite sharing SLOT_THOMPSON_1928.
        session.gameplay_tick.combat_targets.push(CombatTarget {
            id: 9001,
            pos_xz: [0.0, 14.0],
            radius_m: 0.7,
            health: 100,
        });
        assert!(session
            .gameplay_tick
            .weapons
            .equip_item_id(GAMEITEM_SPRINGFIELD, true));
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(session.gameplay_tick_state().combat.fire_cooldown_ms, 950);
        assert_eq!(
            session
                .gameplay_tick
                .combat_targets
                .iter()
                .find(|t| t.id == 9001)
                .unwrap()
                .health,
            20
        );

        // Mosin-Nagant deals 100 dmg with 1050ms cooldown.
        session.gameplay_tick.combat.fire_cooldown_ms = 0;
        session.gameplay_tick.combat_targets[0].health = 100;
        assert!(session
            .gameplay_tick
            .weapons
            .equip_item_id(GAMEITEM_MOSIN_NAGANT, true));
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(session.gameplay_tick_state().combat.fire_cooldown_ms, 1050);
        assert_eq!(session.gameplay_tick.combat_targets[0].health, 0);

        // Thompson still deals 25 dmg with 90ms cooldown.
        session.gameplay_tick.combat.fire_cooldown_ms = 0;
        session.gameplay_tick.combat_targets[0].health = 100;
        assert!(session
            .gameplay_tick
            .weapons
            .equip_item_id(GAMEITEM_THOMPSON_1928, true));
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(session.gameplay_tick_state().combat.fire_cooldown_ms, 90);
        assert_eq!(session.gameplay_tick.combat_targets[0].health, 75);

        // 2. True 3D vertical aiming: sky shot misses street target; torso hits Body (40 dmg);
        //    headshot hits Head (60 dmg); elevated balcony target requires aiming up.
        session.gameplay_tick.combat.fire_cooldown_ms = 0;
        session.gameplay_tick.combat.recoil_pitch_rad = 0.0;
        session.gameplay_tick.combat_targets.clear();
        session.gameplay_tick.combat_targets.push(CombatTarget {
            id: 9002,
            pos_xz: [0.0, 12.0],
            radius_m: 0.6,
            health: 100,
        });
        session.gameplay_tick.set_combat_target_y(9002, 0.0);
        assert!(session
            .gameplay_tick
            .weapons
            .equip_item_id(GAMEITEM_COLT_1911, true));

        // Aim up into the sky -> misses street target completely.
        session.gameplay_tick.camera_pitch = -0.45;
        let hits_before = session.gameplay_tick_state().combat.hits_landed;
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().combat.hits_landed,
            hits_before
        );
        assert_eq!(session.gameplay_tick.combat_targets[0].health, 100);

        // Aim level at torso (y = 1.35m) -> HitZone::Body (1.0x -> 40 dmg -> 60 HP).
        session.gameplay_tick.combat.fire_cooldown_ms = 0;
        session.gameplay_tick.combat.recoil_pitch_rad = 0.0;
        session.gameplay_tick.camera_pitch = 0.0;
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().last_shot_hit_zone,
            Some(HitZone::Body)
        );
        assert_eq!(session.gameplay_tick.combat_targets[0].health, 60);

        // Aim at head height (y = 1.65m at z = 12.0m) -> HitZone::Head (1.5x -> 60 dmg -> 0 HP).
        session.gameplay_tick.combat.fire_cooldown_ms = 0;
        session.gameplay_tick.combat.recoil_pitch_rad = 0.0;
        session.gameplay_tick.camera_pitch = -((1.65_f32 - 1.35_f32) / 12.0_f32).atan();
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().last_shot_hit_zone,
            Some(HitZone::Head)
        );
        assert_eq!(session.gameplay_tick.combat_targets[0].health, 0);

        // Elevated balcony target at feet_y = 4.0: level shot misses, aimed-up shot hits Head!
        session.gameplay_tick.combat_targets.clear();
        session.gameplay_tick.combat_targets.push(CombatTarget {
            id: 9003,
            pos_xz: [0.0, 12.0],
            radius_m: 0.6,
            health: 100,
        });
        session.gameplay_tick.set_combat_target_y(9003, 4.0);
        session.gameplay_tick.combat.fire_cooldown_ms = 0;
        session.gameplay_tick.combat.recoil_pitch_rad = 0.0;
        session.gameplay_tick.camera_pitch = 0.0;
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(
            session.gameplay_tick.combat_targets[0].health, 100,
            "level shot must miss target standing on 4m balcony"
        );

        session.gameplay_tick.combat.fire_cooldown_ms = 0;
        session.gameplay_tick.combat.recoil_pitch_rad = 0.0;
        session.gameplay_tick.camera_pitch = -((5.65_f32 - 1.35_f32) / 12.0_f32).atan();
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().last_shot_hit_zone,
            Some(HitZone::Head)
        );
        assert_eq!(session.gameplay_tick.combat_targets[0].health, 40);

        // 3. Pump Shotgun fans 5 distinct 3D pellet rays in plan_player_gunshot, and Sawed-Off
        //    hits side-by-side targets simultaneously in one shot.
        assert!(session
            .gameplay_tick
            .weapons
            .equip_item_id(GAMEITEM_PUMP_SHOTGUN, true));
        session.gameplay_tick.camera_pitch = 0.0;
        let planned = session
            .plan_player_gunshot([0.0, 0.0, 0.0], 0.0, 28.0, 0.5)
            .unwrap();
        assert_eq!(planned.total_pellets, 5);
        assert_eq!(planned.pellet_dirs.len(), 5);

        session.gameplay_tick.combat.fire_cooldown_ms = 0;
        session.gameplay_tick.combat.recoil_pitch_rad = 0.0;
        session.gameplay_tick.combat_targets.clear();
        session.gameplay_tick.combat_targets.push(CombatTarget {
            id: 9004,
            pos_xz: [-0.65, 14.0],
            radius_m: 0.45,
            health: 100,
        });
        session.gameplay_tick.combat_targets.push(CombatTarget {
            id: 9005,
            pos_xz: [0.65, 14.0],
            radius_m: 0.45,
            health: 100,
        });
        session.gameplay_tick.set_combat_target_y(9004, 0.0);
        session.gameplay_tick.set_combat_target_y(9005, 0.0);
        assert!(session
            .gameplay_tick
            .weapons
            .equip_item_id(GAMEITEM_SAWED_OFF, true));
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(
            session.gameplay_tick.combat_targets[0].health < 100
                && session.gameplay_tick.combat_targets[1].health < 100,
            "spread pellets must damage both side-by-side targets: {:?}",
            session.gameplay_tick.combat_targets
        );

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn m56b_salieri_garage_spawns_real_drivable_car_actor_and_installation_arc_zero_leaks() {
        let fixture = TestFixture::new("m56b_garage_car_actor");
        let small_verts = [[-0.2, 0.0, 0.2], [0.2, 0.0, 0.2], [0.0, 0.3, 0.0]];
        let small_tris = [[0, 1, 2]];
        let car_4ds = four_ds_with_material(&[
            mesh_frame_bytes(
                0,
                [0.0, 0.5, 0.0],
                b"CAR_BODY",
                &small_verts,
                &small_tris,
                None,
            ),
            mesh_frame_bytes(
                0,
                [-0.8, 0.35, 1.3],
                b"WHL0",
                &small_verts,
                &small_tris,
                None,
            ),
            mesh_frame_bytes(
                0,
                [0.8, 0.35, 1.3],
                b"WHR0",
                &small_verts,
                &small_tris,
                None,
            ),
            mesh_frame_bytes(
                0,
                [-0.8, 0.35, -1.3],
                b"WHL1",
                &small_verts,
                &small_tris,
                None,
            ),
            mesh_frame_bytes(
                0,
                [0.8, 0.35, -1.3],
                b"WHR1",
                &small_verts,
                &small_tris,
                None,
            ),
        ]);
        fixture.write("Models/fordt00.4ds", &car_4ds);

        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        // Verify installation_arc() contract exposes the active installation.
        let inst = session.installation_arc();
        assert!(inst.read_optional("models/fordt00.4ds").unwrap().is_some());

        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();

        // Spawn a Salieri's Garage vehicle: must bind a real boardable `ActorVtable::Car`.
        assert!(session.spawn_garage_vehicle("bolt_ace").unwrap());
        let first_actor = session
            .gameplay_tick_state()
            .garage_spawned_car_actor
            .expect("garage spawn must bind a real ActorVtable::Car actor");
        assert_eq!(
            session
                .loader()
                .unwrap()
                .content
                .actors
                .world
                .state(first_actor)
                .unwrap()
                .vtable,
            ActorVtable::Car
        );

        // Immediately discoverable by `find_nearest_boardable_car` and boardable with [E].
        let (found_actor, _) = session
            .find_nearest_boardable_car([0.0, 0.0, 0.0])
            .expect("garage car spawned 4.5m ahead must be boardable");
        assert_eq!(found_actor, first_actor);

        let r_board = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(r_board.in_car);
        assert_eq!(session.gameplay_tick_state().in_car, Some(first_actor));

        // Drive the garage car forward to prove full drivetrain physics work on it.
        let mut max_speed = 0.0_f32;
        for _ in 0..20 {
            let r = session
                .tick_gameplay(
                    50,
                    &GameplayInputState {
                        forward: 1.0,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            max_speed = max_speed.max(r.audio_input.car_speed_mps);
        }
        assert!(
            max_speed > 1.5,
            "garage-spawned ActorVtable::Car must drive normally, got {max_speed}"
        );

        // Re-spawn a second garage vehicle while seated in the first -> clean exit + teardown!
        assert!(session.spawn_garage_vehicle("fordt00").unwrap());
        assert_eq!(session.gameplay_tick_state().in_car, None);
        let second_actor = session
            .gameplay_tick_state()
            .garage_spawned_car_actor
            .expect("second garage spawn must bind a new ActorVtable::Car actor");
        assert_ne!(second_actor, first_actor);

        // Full zero-leak teardown through release_gameplay_tick_host + discard_terminal.
        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn m60c_vms2_and_wrl1_live_session_roundtrip_and_zero_leaks() {
        use crate::binary_savegame::{load_binary_slot, save_binary_slot};
        use crate::indicators::{IndicatorsState, TimerClock, INDF_TIMER};
        use crate::native_precision::Pc24PrecisionState;
        use crate::original_program::RuntimeReferenceSlot;
        use crate::session_vehicle_audio_bridge::tests::make_pcm16_wav;

        fn chunk(kind: u16, payload: &[u8]) -> Vec<u8> {
            [
                kind.to_le_bytes().as_slice(),
                &u32::try_from(payload.len() + 6).unwrap().to_le_bytes(),
                payload,
            ]
            .concat()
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

        let fixture = TestFixture::new("m60c_vms2_wrl1_roundtrip");
        fixture.write("tables/version.txt", b"en");
        let mut language = vec![0; 56 + 256 * 2];
        language[..4].copy_from_slice(b"Lang");
        language[4..6].copy_from_slice(b"en");
        fixture.write("tables/lang_en.def", &language);

        fixture.write("missions/mise01/scene.4ds", &four_ds(&[]));
        fixture.write(
            "sounds/00001111.wav",
            &make_pcm16_wav(44_100, &vec![4_000; 8_820]),
        );

        let mut body = Vec::new();
        body.extend(chunk(0x4000, &object_chunk(9, b"ent_vm", &[])));
        let ent_prog = program_record(
            b"ent_vm_prog",
            b"commandblock 1\ndim_flt 3\ndim_act 2\ndim_frm 2\nlet flt[0] = 42.5\nlet flt[1] = -7.25\nfindactor 0,\"det_vm\"\nfindframe 0,\"window_bar\"\ngosub 10\ncommandblock 0\nlabel 10\nlet flt[2] = 99.0\ncommandblock 0\nreturn",
        );
        let ent_data = [
            vec![6u8],
            1u32.to_le_bytes().to_vec(),
            0u32.to_le_bytes().to_vec(),
            vec![0u8; 64],
            vec![0u8],
            ent_prog[6..].to_vec(),
        ]
        .concat();
        body.extend(chunk(0xae20, &actor_record(b"ent_vm", 27, &ent_data)));

        body.extend(chunk(0x4000, &object_chunk(9, b"det_vm", &[])));
        let det_prog = program_record(
            b"det_vm_prog",
            b"commandblock 1\ndim_flt 2\nlet flt[0] = 13.75\ncommandblock 0\ncommandblock 1\nlet flt[1] = 2.5\ncommandblock 0",
        );
        let det_data = [
            vec![0u8],
            9u32.to_le_bytes().to_vec(),
            det_prog[6..].to_vec(),
        ]
        .concat();
        body.extend(chunk(0xae20, &actor_record(b"det_vm", 5, &det_data)));

        let scene2_bytes = chunk(0x4c53, &[chunk(1, &[5, 0, 1, 0]), body].concat());
        fixture.write("missions/mise01/scene2.bin", &scene2_bytes);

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

        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));
        let (door_actor, door_frame) =
            spawn_dummy_actor(&mut session, scene, 6, [3.0, 0.0, 4.0], [0.0, 0.0, 1.0]);
        session
            .arena
            .set_frame_name(door_frame, Some(b"bar_door"))
            .unwrap();
        let (car_actor, car_frame) =
            spawn_dummy_actor(&mut session, scene, 4, [8.0, 0.0, 2.0], [0.0, 0.0, 1.0]);
        session
            .arena
            .set_frame_name(car_frame, Some(b"salieri_car"))
            .unwrap();
        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
        let glass_frame = session.arena.create_dummy_frame().unwrap();
        session
            .arena
            .link_frame(glass_frame, Some(primary), 0)
            .unwrap();
        session
            .arena
            .set_frame_name(glass_frame, Some(b"window_bar"))
            .unwrap();
        session.arena.set_frame_on(glass_frame, 1).unwrap();
        session.arena.update_frame(glass_frame).unwrap();
        session.arena.scene_add_frame(scene, glass_frame).unwrap();
        session.arena.release(glass_frame).unwrap();

        session.enable_mise01_mission("MISE01", [0.0, 0.0, 0.0], 0.0);
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();

        // Locate ent_vm and det_vm actors.
        let (ent_actor, det_actor) = {
            let world = &session.loader.as_ref().unwrap().content.actors.world;
            let mut ent = None;
            let mut det = None;
            for src in [
                ActorSource::Primary,
                ActorSource::Static,
                ActorSource::Active,
            ] {
                for slot in world.source(src) {
                    if let Some(a) = *slot {
                        if let Some(name) = resolve_actor_stable_name(world, &session.arena, a) {
                            if name == "ent_vm" {
                                ent = Some(a);
                            } else if name == "det_vm" {
                                det = Some(a);
                            }
                        }
                    }
                }
            }
            (ent.expect("ent_vm"), det.expect("det_vm"))
        };

        // Configure rich live WRL1 + VMS2 state to capture.
        {
            let world = &mut session.loader.as_mut().unwrap().content.actors.world;
            world.set_door_locked(door_actor, true).unwrap();
            world.set_detector_signal(det_actor, true).unwrap();
            world
                .set_detector_collision_flags(
                    det_actor,
                    crate::script_lookup::DetectorCollisionFlags {
                        wait_for_hit: true,
                        dyn_colls: false,
                    },
                )
                .unwrap();
            world
                .set_human_property(ent_actor, crate::human_actor::HUMAN_PROPERTY_ENERGY, 63.5)
                .unwrap();
            world.human_mut(ent_actor).unwrap().set_weapon_kind(7);
            world.set_human_car(ent_actor, Some(car_actor)).unwrap();
            {
                let gi = world.entity_mut(ent_actor).unwrap().game_init_state_mut();
                gi.ai_state = 12;
                gi.ai_substate = 4;
            }
            let ent_frame = session.resolve_live_actor_frame(ent_actor).unwrap();
            session
                .arena
                .set_frame_position(ent_frame, [11.25, 0.5, -6.5])
                .unwrap();
            session
                .arena
                .set_frame_direction(ent_frame, direction_from_yaw(0.75), 0.0)
                .unwrap();
            session.arena.update_frame(ent_frame).unwrap();
        }
        // Swing door open, shatter window_bar glass, stage objectives, countdown timer, unbreakable car.
        session.gameplay_tick.active_doors.push(ActiveDoorState {
            actor: door_actor,
            frame: door_frame,
            orig_rot: session.arena.graph.frame_rotation(door_frame).unwrap(),
            base_rot: session.arena.graph.frame_rotation(door_frame).unwrap(),
            angle: 1.15,
            max_angle: std::f32::consts::FRAC_PI_2,
            open_speed: 0.004,
            close_speed: 0.004,
            reverse: false,
            motion: DoorMotionState::Open,
        });
        assert!(session.shatter_glass_frame(glass_frame, [0.0, 0.0, 1.0]));
        assert!(!session.arena.graph.frame_is_on(glass_frame).unwrap());
        session.game_inline.mission_objectives_clear();
        session.game_inline.mission_objectives_add(1_960_001);
        session.game_inline.mission_objectives_add(1_960_002);
        if let Some(hud) = session.indicators.as_mut() {
            hud.add_flags(INDF_TIMER);
            hud.timer_set_interval(45_000);
        }
        session
            .gameplay_tick
            .mission_scripts
            .unbreakable_cars
            .insert(car_actor.identity());

        // Capture full VMS2 + WRL1 snapshot and persist through encrypted disk codec.
        let snap = session.capture_binary_save_snapshot("MISE01", &[]);
        assert!(snap.has_vm_or_world_state());
        snap.validate_gameplay_restore().unwrap();
        let ent_vms2 = snap
            .extensions
            .vm_programs_full
            .iter()
            .find(|p| p.kind == 0 && p.owner_name == "ent_vm")
            .expect("ent_vm VMS2 record");
        assert!(
            !ent_vms2.gosub_stack.is_empty(),
            "gosub_stack must be captured in VMS2"
        );
        assert_eq!(ent_vms2.floats, vec![42.5, -7.25, 99.0]);
        assert_eq!(
            ent_vms2.actor_reg_names.first().and_then(Option::as_deref),
            Some("det_vm")
        );
        assert_eq!(
            ent_vms2.frame_reg_names.first().and_then(Option::as_deref),
            Some("window_bar")
        );
        let ws = snap
            .extensions
            .world_state
            .as_ref()
            .expect("WRL1 world_state must be populated");
        assert!(ws.doors.iter().any(|d| d.frame_name == "bar_door"
            && d.open
            && d.locked
            && (d.angle - 1.15).abs() < 1e-3));
        assert!(ws.entities.iter().any(|e| {
            e.frame_name == "ent_vm"
                && (e.health - 63.5).abs() < 1e-2
                && e.ai_state == 12
                && e.ai_substate == 4
                && e.active_weapon_id == 7
                && e.in_car_name.as_deref() == Some("salieri_car")
        }));
        assert!(ws
            .detectors
            .iter()
            .any(|d| d.frame_name == "det_vm" && d.signal == 1 && d.wait_for_hit));
        assert!(ws.broken_world_glass.iter().any(|g| g == "window_bar"));
        assert_eq!(ws.mission_objectives, vec![1_960_001, 1_960_002]);
        assert_eq!(ws.active_timer_ms, Some(45_000));
        assert_eq!(ws.unbreakable_cars, vec!["salieri_car".to_string()]);

        save_binary_slot(&fixture.0, 0, "Tommy", 1, &snap).unwrap();
        let decoded = load_binary_slot(&fixture.0, 0, 1).unwrap();
        assert_eq!(decoded, snap);

        // Mutate live world + VM registers so restore genuinely proves round-trip.
        {
            let world = &mut session.loader.as_mut().unwrap().content.actors.world;
            world.set_door_locked(door_actor, false).unwrap();
            world.set_detector_signal(det_actor, false).unwrap();
            world
                .set_detector_collision_flags(
                    det_actor,
                    crate::script_lookup::DetectorCollisionFlags {
                        wait_for_hit: false,
                        dyn_colls: false,
                    },
                )
                .unwrap();
            world
                .set_human_property(ent_actor, crate::human_actor::HUMAN_PROPERTY_ENERGY, 10.0)
                .unwrap();
            world.human_mut(ent_actor).unwrap().set_weapon_kind(0);
            world.set_human_car(ent_actor, None).unwrap();
            world.set_actor_dead(ent_actor, true).unwrap();
            let gi = world.entity_mut(ent_actor).unwrap().game_init_state_mut();
            gi.ai_state = 0;
            gi.ai_substate = 0;
            if let Ok(Some(mut prog)) = world.take_entity_program(ent_actor) {
                let empty_snap = crate::original_program::FullVmProgramSnapshot::default();
                assert!(prog.restore_full_vm_state(&empty_snap, |_| None, |_| None));
                world.return_entity_program(ent_actor, Some(prog)).unwrap();
            }
        }
        session.restore_active_doors();
        session.restore_shattered_glass_frames();
        assert!(session.arena.graph.frame_is_on(glass_frame).unwrap());
        session.game_inline.mission_objectives_clear();
        if let Some(hud) = session.indicators.as_mut() {
            hud.remove_flags(INDF_TIMER);
        }
        session
            .gameplay_tick
            .mission_scripts
            .unbreakable_cars
            .clear();

        // Restore full VMS2 + WRL1 snapshot onto active MISE01 session.
        session.apply_binary_save_snapshot(&decoded).unwrap();

        // Verify VM registers, gosub_stack, actor/frame register re-resolution, and world state!
        {
            let world = &session.loader.as_ref().unwrap().content.actors.world;
            let ent_rt = world
                .entity(ent_actor)
                .unwrap()
                .program()
                .unwrap()
                .runtime()
                .unwrap();
            assert_eq!(ent_rt.fields.gosub_stack, ent_vms2.gosub_stack);
            assert_eq!(
                ent_rt.fields.floats.as_deref(),
                Some(&[42.5, -7.25, 99.0][..])
            );
            assert_eq!(
                ent_rt.fields.actors.as_deref().and_then(|b| b.first()),
                Some(&RuntimeReferenceSlot::Reference(det_actor))
            );
            assert_eq!(
                ent_rt.fields.frames.as_deref().and_then(|b| b.first()),
                Some(&RuntimeReferenceSlot::Reference(
                    session.arena.lookup_reference(glass_frame)
                ))
            );
            assert!(world.door(door_actor).unwrap().is_locked());
            assert!(world.detector_signal(det_actor).unwrap());
            assert!(
                world
                    .detector_collision_flags(det_actor)
                    .unwrap()
                    .wait_for_hit
            );
            assert!(!world.actor_dead(ent_actor).unwrap());
            assert!(
                (world
                    .human(ent_actor)
                    .unwrap()
                    .current_properties
                    .float_component(crate::human_actor::HUMAN_PROPERTY_ENERGY)
                    - 63.5)
                    .abs()
                    < 1e-2
            );
            assert_eq!(world.human(ent_actor).unwrap().weapon_kind(), 7);
            assert_eq!(world.human_car(ent_actor).unwrap(), Some(Some(car_actor)));
            let gi = world.entity(ent_actor).unwrap().game_init_state();
            assert_eq!((gi.ai_state, gi.ai_substate), (12, 4));
        }
        assert!(session
            .gameplay_tick
            .active_doors
            .iter()
            .any(|d| d.actor == door_actor && d.motion == DoorMotionState::Open));
        assert!(
            !session.arena.graph.frame_is_on(glass_frame).unwrap(),
            "broken world glass must be re-hidden on restore"
        );
        assert!(
            session
                .gameplay_tick
                .shattered_glass_frames
                .iter()
                .any(|&(f, orig)| f == glass_frame && orig == 1),
            "re-hidden glass must save original frame state for zero-leak teardown"
        );
        assert_eq!(session.game_inline.objectives(), &[1_960_001, 1_960_002]);
        assert!(session.indicators.as_ref().unwrap().is_shown(INDF_TIMER));
        assert_eq!(
            session.indicators.as_ref().unwrap().timer_get_interval(),
            45_000
        );
        assert!(session
            .gameplay_tick
            .mission_scripts
            .unbreakable_cars
            .contains(&car_actor.identity()));

        // Zero-leak teardown restores hidden glass frame and releases all owners cleanly.
        session.release_gameplay_tick_host().unwrap();
        assert!(
            session.arena.graph.frame_is_on(glass_frame).unwrap(),
            "release_gameplay_tick_host must restore hidden glass frame"
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn m60c_active_speech_pool_animates_multiple_speakers_concurrently_on_session() {
        use crate::human_actor::{ACTOR_ENTITY, ACTOR_PLAYER};
        use crate::session_vehicle_audio_bridge::tests::make_pcm16_wav;

        let fixture = TestFixture::new("m60c_live_active_speech_pool");
        let face_frame = mesh_frame_bytes(
            0,
            [0.0; 3],
            b"base",
            &[[0.0, 1.6, 0.0], [0.1, 1.6, 0.0], [0.0, 1.7, 0.0]],
            &[[0, 1, 2]],
            Some((3, 5)),
        );
        fixture.write("Models/Face.4ds", &four_ds_with_material(&[face_frame]));
        for speech in [1111u32, 2222] {
            let stem = format!("{speech:08}");
            fixture.write(
                &format!("sounds/{stem}.wav"),
                &make_pcm16_wav(44_100, &vec![6_000; 22_050]),
            );
            let mut data = 11u32.to_le_bytes().to_vec();
            data.extend([0; 4]);
            for _ in 0..10 {
                data.extend([220, 200, 40, 60, 180, 140, 0, 0]);
            }
            fixture.write(&format!("tables/dat/{stem}.dat"), &data);
        }

        let (mut session, scene, _) = open_gameplay_test_session(&fixture);
        let (tommy, tommy_model, _) = spawn_model_actor(
            &mut session,
            scene,
            ACTOR_PLAYER,
            "Models/Face.4ds",
            [0.0; 3],
            [0.0, 0.0, 1.0],
        );
        let tommy_face = find_test_child(&session.arena, tommy_model, b"base");
        session.game_inline.set_player(Some(tommy));

        let (paulie, paulie_model, _) = spawn_model_actor(
            &mut session,
            scene,
            ACTOR_ENTITY,
            "Models/Face.4ds",
            [2.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        );
        let paulie_face = find_test_child(&session.arena, paulie_model, b"base");

        session
            .gameplay_tick
            .mission_scripts
            .staged_speech_ids
            .extend([(Some(tommy), 1111), (Some(paulie), 2222)]);

        let mut bridge = GameplayAudioBridge::default();
        assert!(session.play_pending_speech(&mut bridge));
        assert_eq!(session.gameplay_tick.active_speech.len(), 1);
        session.tick_lip_sync(40);
        assert!(session.arena.morph_weight(tommy_face, 0, 1).unwrap() > 0.0);

        // Second speaker starts while first is still active -> both animate concurrently!
        assert!(session.play_pending_speech(&mut bridge));
        assert_eq!(session.gameplay_tick.active_speech.len(), 2);
        let mut mixed = vec![0.0_f32; 1764 * 2];
        assert_eq!(bridge.mix_music_into(&mut mixed), 1764);
        session.tick_lip_sync(40);
        assert!(
            session.arena.morph_weight(tommy_face, 0, 1).unwrap() > 0.0,
            "Tommy's face must keep animating after Paulie begins speaking"
        );
        assert!(
            session.arena.morph_weight(paulie_face, 0, 1).unwrap() > 0.0,
            "Paulie's face must animate concurrently"
        );

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}
