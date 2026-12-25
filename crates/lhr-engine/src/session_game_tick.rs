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

use std::convert::Infallible;
use std::f32::consts::{PI, TAU};

use super::{
    city_tick, mission_script_tick, CityTickReport, CityTickState, MissionLoadSession,
    MissionScriptTickReport, MissionScriptTickState,
};
use crate::actor_world::{ActorSource, ActorVtable};
use crate::animation_blending::I3DANIMOP_LOOP;
use crate::animation_catalog::original_anim_info_name;
use crate::animation_set_store::{open_animation_set_from_installation, AnimationSetKey};
use crate::collision_query::{CollisionLineOutputs, CollisionLineRequest, CollisionTraversalState};
use crate::frame_camera::CameraKey;
use crate::frame_lookup::{find_child_frame, MAX_LOOKUP_VISITS};
use crate::frame_transform::{FrameKey, FrameKind};
use crate::game_camera_begin::{CameraSettings, CAMERA_C_BEHIND_HELLBOY, CAMERA_P_BEHIND};
use crate::game_collision::NoDynamicCollisionResolver;
use crate::human_actor::ACTOR_PLAYER;
use crate::human_anim_blender::{
    catalog_codes_for, stride_synced_delta_ms, HumanAnimBlender, HumanAnimKey, HumanAnimSetCache,
    HumanLocomotionKind, HumanWeaponStance,
};
use crate::indicators::{INDF_PLAYER, INDF_TACHOMETR};
use crate::model_loading::{ModelArena, ModelKey};
use crate::native_precision::Pc24PrecisionState;
use crate::rmorf::{RmorfVisualBackend, RmorfVisualHandle};
use crate::scene_ownership::SceneKey;
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};
use crate::session_hud_overlay::PoliceAlertKind;
use crate::session_vehicle_audio_bridge::{
    chassis_direction_and_roll, collect_car_wheel_frames, release_gameplay_audio_bridge,
    step_vehicle_drive, sync_gameplay_audio, wheel_local_rotation_quat, AudioCueInput,
    GameplayAudioBridge, VehicleDriveParams, VehicleDriveState, VehicleDriveStepOutput,
};
use crate::weapon_models;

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

/// Lost Heaven city speed limit (km/h) above which `PoliceAlertKind::Speeding` triggers.
const POLICE_SPEED_LIMIT_KMH: f32 = 50.0;
/// Authentic Mafia 1 city speed limiter cap (`60 km/h` / `~40 mph` = `16.6667 m/s`).
const SPEED_LIMITER_MAX_MPS: f32 = 60.0 / 3.6;
/// Smooth deceleration rate (m/s^2) when speed limiter engages above the cap.
const SPEED_LIMITER_DECEL_MPS2: f32 = 12.0;
/// Police alert progress decay rate per second when below speed limit and not firing.
const POLICE_DECAY_PER_SEC: f32 = 0.25;
/// Police speeding alert build-up rate per second while exceeding [`POLICE_SPEED_LIMIT_KMH`].
const POLICE_SPEEDING_BUILD_PER_SEC: f32 = 0.35;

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
];

/// Deterministic hostile AI IDs for dedicated-mission guards.
const MORELLO_GUARD_HOSTILE_ID: u32 = 101;
const PARNIK_GUARD_HOSTILE_ID: u32 = 102;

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
    /// Currently selected slot index (`0` = Colt 1911, `1` = Thompson 1928,
    /// `2` = Pump Shotgun, `3` = Baseball Bat, `4` = Molotov, `5` = Frag Grenade).
    pub active_slot: usize,
    /// `true` when holstered (`POUZDRO`), `false` when drawn.
    pub holstered: bool,
}

impl Default for LiveWeaponInventory {
    fn default() -> Self {
        Self {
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

/// Per-frame host player input sampled by the window/runner for [`MissionLoadSession::tick_gameplay`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameplayInputState {
    pub forward: f32,
    pub backward: f32,
    pub left: f32,
    pub right: f32,
    pub sprint_or_handbrake: bool,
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
    pub toggle_holster: bool,
    pub fire_weapon: bool,
    pub reload_weapon: bool,
    /// Press `G` to use a nearby wall Medkit station (`+50 HP`).
    pub use_medkit_pressed: bool,
    pub retry_game_over: bool,
    pub look_yaw_delta: f32,
    pub look_pitch_delta: f32,
}

/// Persistent interactive gameplay state stored on [`MissionLoadSession`] as `gameplay_tick`.
#[derive(Clone, Debug, PartialEq)]
pub struct GameplaySessionState {
    pub tick_count: u64,
    pub elapsed_ms: u64,
    pub player_yaw: f32,
    pub camera_yaw_offset: f32,
    pub camera_pitch: f32,
    /// `0` = normal behind, `1` = far behind, `2` = hood/first-person.
    pub camera_distance_mode: u8,
    pub in_car: Option<ActorReferenceId>,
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
    pub weapons: LiveWeaponInventory,
    pub weapon_visual: crate::weapon_models::EquippedWeaponVisualState,
    pub police_alert: PoliceAlertKind,
    pub police_progress: f32,
    pub mise01: crate::mise01_mission::Mise01MissionState,
    pub autodrom_race: crate::campaign_missions::AutodromRaceState,
    pub mise02a_taxi: crate::campaign_missions::Mise02aTaxiState,
    pub mise03_morello: crate::campaign_missions::Mise03MorelloState,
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
    pub initialized_from_scene: bool,
}

impl Default for GameplaySessionState {
    fn default() -> Self {
        Self {
            tick_count: 0,
            elapsed_ms: 0,
            player_yaw: 0.0,
            camera_yaw_offset: 0.0,
            camera_pitch: 0.0,
            camera_distance_mode: 0,
            in_car: None,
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
            weapons: LiveWeaponInventory::default(),
            weapon_visual: crate::weapon_models::EquippedWeaponVisualState::default(),
            police_alert: PoliceAlertKind::default(),
            police_progress: 0.0,
            mise01: crate::mise01_mission::Mise01MissionState::default(),
            autodrom_race: crate::campaign_missions::AutodromRaceState::default(),
            mise02a_taxi: crate::campaign_missions::Mise02aTaxiState::default(),
            mise03_morello: crate::campaign_missions::Mise03MorelloState::default(),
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
        self.mise01 = crate::mise01_mission::Mise01MissionState::for_mission(
            mission_name,
            start_pos,
            start_yaw,
        );
        self.autodrom_race = crate::campaign_missions::AutodromRaceState::for_mission(
            mission_name,
            start_pos,
            start_yaw,
        );
        self.mise02a_taxi = crate::campaign_missions::Mise02aTaxiState::for_mission(
            mission_name,
            start_pos,
            start_yaw,
        );
        self.mise03_morello = crate::campaign_missions::Mise03MorelloState::for_mission(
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
        if self.mise03_morello.active
            && self.mise03_morello.phase != crate::campaign_missions::MorelloPhase::MissionComplete
        {
            let guard = self.mise03_morello.guard_xz;
            self.hostile_ai
                .register_shooter(crate::combat_gameplay::HostileCombatant::new(
                    MORELLO_GUARD_HOSTILE_ID,
                    [guard[0], y, guard[1]],
                    100,
                ));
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

    /// Normalized `[0.0, 1.0]` dynamic crosshair bloom combining weapon recoil
    /// kick and on-foot movement spread.
    pub fn crosshair_spread(&self) -> f32 {
        let recoil = if self.combat.recoil_pitch_rad.is_finite() {
            self.combat.recoil_pitch_rad
        } else {
            0.0
        };
        let moving_bloom = if self.player_moving { 0.25 } else { 0.0 };
        let raw = recoil * 6.0 + moving_bloom;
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
}

/// Default profile camera modes for `GameCameraRuntime::set_car`.
struct GameplayCameraSettings;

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

fn weapon_open_input_name(candidate: &str) -> String {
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

fn query_ground_height_in_collision(
    collision: &crate::game_collision::GameCollision,
    pos: [f32; 3],
) -> f32 {
    query_ground_hit_y_in_collision(collision, pos).unwrap_or_else(|| flush_pc24(pos[1]))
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

    /// Enable the `MISE01` ("Nabídka, která se neodmítá") mission state machine
    /// when booting `MISE01` (no-op / inactive for other mission names).
    pub fn enable_mise01_mission(
        &mut self,
        mission_name: &str,
        start_pos: [f32; 3],
        start_yaw: f32,
    ) {
        self.gameplay_tick
            .enable_mise01_mission(mission_name, start_pos, start_yaw);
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

    /// Returns the next story scene ID in retail Mafia (2002) campaign order
    /// once the currently active mission or chapter has completed.
    pub fn next_campaign_transition_target(&self) -> Option<&'static str> {
        let gt = &self.gameplay_tick;
        let completed = gt.mise01.is_complete()
            || (gt.mise02a_taxi.active
                && gt.mise02a_taxi.phase
                    == crate::campaign_missions::TaxiShiftPhase::ShiftComplete)
            || (gt.mise03_morello.active
                && gt.mise03_morello.phase
                    == crate::campaign_missions::MorelloPhase::MissionComplete)
            || (gt.autodrom_race.active && gt.autodrom_race.finished)
            || (gt.mise14_parnik.active
                && gt.mise14_parnik.phase
                    == crate::campaign_missions::ParnikPhase::MissionComplete)
            || (gt.campaign_chapter.active
                && gt.campaign_chapter.phase == crate::campaign_missions::ChapterPhase::Complete);
        if !completed {
            return None;
        }
        crate::campaign_missions::next_campaign_scene(&gt.active_mission_name)
    }

    /// Whether vehicle headlights are currently enabled (respecting interactive
    /// `L` override, falling back to `session.game_inline.night_mission()`).
    pub fn headlights_active(&self) -> bool {
        self.gameplay_tick
            .city_tick
            .headlights_override
            .unwrap_or_else(|| self.game_inline.night_mission())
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
        self.open_terminal_guard()?;
        let clamped_ms = dt_ms.clamp(GAME_TICK_MIN_MS, GAME_TICK_MAX_MS);
        let dt_sec = clamped_ms as f32 * 0.001_f32;

        // Handle game-over retry or freeze movement/combat inputs while game over.
        let mut effective_input = input.clone();
        if self.gameplay_tick.combat.game_over {
            if input.retry_game_over {
                self.gameplay_tick.combat.reset_for_retry();
                self.gameplay_tick.weapons = LiveWeaponInventory::default();
                self.gameplay_tick.police_alert = PoliceAlertKind::None;
                self.gameplay_tick.police_progress = 0.0;
                self.gameplay_tick.prev_car_speed_mps = 0.0;
                self.gameplay_tick.crash_shake_ms = 0;
                self.gameplay_tick.crash_shake_intensity = 0.0;
                self.gameplay_tick.crosshair_hit_flash_ms = 0;
                self.gameplay_tick.engine_smoke_alpha = 0.0;
                self.gameplay_tick.player_moving = false;
                self.gameplay_tick.ballistics_fx.clear();
                self.gameplay_tick.grenade_explosions.clear();
                self.gameplay_tick.hostile_ai.clear();
                let retry_y = self.game_inline.player_pos()[1];
                if self.gameplay_tick.campaign_chapter.active
                    && !self.gameplay_tick.active_mission_name.is_empty()
                {
                    let mission_name = self.gameplay_tick.active_mission_name.clone();
                    let spawn_xz = self.gameplay_tick.campaign_chapter.spawn_xz;
                    let start_pos = [spawn_xz[0], retry_y, spawn_xz[1]];
                    let start_yaw = self.gameplay_tick.player_yaw;
                    self.gameplay_tick.campaign_chapter =
                        crate::campaign_missions::CampaignChapterState::for_mission(
                            &mission_name,
                            start_pos,
                            start_yaw,
                        );
                }
                self.gameplay_tick.register_mission_hostiles(retry_y);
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
                effective_input.enter_exit_car_pressed = false;
                effective_input.fire_weapon = false;
                effective_input.reload_weapon = false;
                effective_input.use_medkit_pressed = false;
            }
        }

        let core = Pc24PrecisionState::run_owner(
            self,
            |session| &mut session.precision,
            |session| session.tick_gameplay_core(clamped_ms, dt_sec, &effective_input),
        )?;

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
        if input.toggle_headlights {
            let want_lights = !self.headlights_active();
            self.gameplay_tick.city_tick.headlights_override = Some(want_lights);
        }

        // Living city AI tick (traffic cars, pedestrians, railways, drawbridges)
        // manages its own PC24 precision scope.
        let mut city_state = std::mem::take(&mut self.gameplay_tick.city_tick);
        let city_res = city_tick::tick_city_actors(self, &mut city_state, clamped_ms);
        self.gameplay_tick.city_tick = city_state;
        let city_tick_report = city_res?;

        // Live mission script tick (entity & detector scripts with graceful
        // per-actor frontier isolation).
        let mut script_state = std::mem::take(&mut self.gameplay_tick.mission_scripts);
        let script_res = mission_script_tick::tick_mission_scripts_in_gameplay(
            self,
            &mut script_state,
            clamped_ms,
        );
        self.gameplay_tick.mission_scripts = script_state;
        let mission_scripts_report = script_res?;

        // Synchronize RuntimeAudio listener pose and driving/footstep cues.
        let in_car = self.gameplay_tick.in_car.is_some();
        let (fwd_x, fwd_z) = self.gameplay_tick.player_yaw.sin_cos();
        let player_speed = self.game_inline.player_speed();
        let signed_speed = if in_car {
            self.gameplay_tick.car_speed_mps
        } else {
            player_speed
        };
        let drive_out = core.drive_step.as_ref();
        let cue_input = AudioCueInput {
            dt_s: dt_sec,
            in_car,
            engine_running: in_car,
            car_speed_mps: self.gameplay_tick.car_speed_mps,
            car_gear: self.gameplay_tick.car_gear,
            car_rpm_norm: self.gameplay_tick.car_rpm,
            engine_load: drive_out.map_or(0.0, |d| d.engine_load),
            clutch_engagement: drive_out.map_or(1.0, |d| d.clutch_engagement),
            just_shifted: drive_out.is_some_and(|d| d.just_shifted),
            skid_intensity: drive_out.map_or(0.0, |d| d.skid_intensity),
            brake_input: clamp01(input.backward),
            handbrake: input.sprint_or_handbrake,
            horn_pressed: input.horn_pressed,
            on_foot_speed_mps: if in_car { 0.0 } else { player_speed },
            player_pos: core.player_pos,
            player_velocity: [fwd_x * signed_speed, 0.0, fwd_z * signed_speed],
            camera_pos: core.camera_pos,
            camera_target: core.camera_target,
            master_volume: 1.0,
        };
        let (nearest_traffic, nearest_tram, pursuer_dist) =
            self.compute_spatial_audio_distances(core.player_pos);
        let mut audio_bridge = std::mem::take(&mut self.gameplay_tick.audio_bridge);
        audio_bridge.set_spatial_distances(nearest_traffic, nearest_tram, pursuer_dist);
        if core.shot_fired {
            audio_bridge.trigger_gunshot();
        }
        let _ = sync_gameplay_audio(self, &mut audio_bridge, &cue_input);
        self.gameplay_tick.audio_bridge = audio_bridge;

        let car_speed_kmh = self.gameplay_tick.car_speed_mps.abs() * 3.6;
        if self.gameplay_tick.mise01.active {
            let player_yaw = self.gameplay_tick.player_yaw;
            self.gameplay_tick.mise01.tick(
                clamped_ms,
                core.player_pos,
                player_yaw,
                in_car,
                car_speed_kmh,
            );
        }

        let player_yaw = self.gameplay_tick.player_yaw;
        let _freeride_out = self.gameplay_tick.freeride_economy.tick(
            clamped_ms,
            [core.player_pos[0], core.player_pos[2]],
            player_yaw,
            in_car,
            car_speed_kmh,
            core.shot_fired,
            &mut self.gameplay_tick.police_alert,
            &mut self.gameplay_tick.police_progress,
        );

        // Keep combat targets synced with newly ticked pedestrians and pursuer.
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
        })
    }

    fn tick_gameplay_core(
        &mut self,
        dt_ms: u32,
        dt_sec: f32,
        input: &GameplayInputState,
    ) -> Result<CoreTickOutput, String> {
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

        // Ensure `in_car` still names a live car frame if one is stored.
        if let Some(car_actor) = self.gameplay_tick.in_car {
            if self.resolve_live_actor_frame(car_actor).is_none() {
                self.restore_saved_brake_lights();
                self.gameplay_tick.in_car = None;
                self.gameplay_tick.car_speed_mps = 0.0;
                self.gameplay_tick.prev_car_speed_mps = 0.0;
                self.gameplay_tick.car_steer_rad = 0.0;
                self.gameplay_tick.car_gear = 0;
                self.gameplay_tick.car_rpm = 0.0;
                self.gameplay_tick.engine_smoke_alpha = 0.0;
                self.gameplay_tick.vehicle_drive = VehicleDriveState::default();
            }
        }

        // Handle boarding / exiting a vehicle.
        let mut car_transitioned = false;
        if input.enter_exit_car_pressed {
            car_transitioned =
                self.handle_enter_exit_car(player_actor, player_frame, primary_sector)?;
        }

        // Handle authentic Mafia 1 speed limiter toggle (`F5`).
        if input.toggle_speed_limiter {
            self.gameplay_tick.speed_limiter_enabled = !self.gameplay_tick.speed_limiter_enabled;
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

        // Handle weapon selection (`1`/`2`/`3`/`4`) and holster toggle (`Q`) before
        // locomotion so stance-specific orientation & animation select immediately.
        if let Some(slot) = input.select_weapon_slot {
            let prev_slot = self.gameplay_tick.weapons.active_slot;
            let was_holstered = self.gameplay_tick.weapons.holstered;
            self.gameplay_tick.weapons.select_and_draw(slot);
            let unholstered_now = was_holstered && !self.gameplay_tick.weapons.holstered;
            if self.gameplay_tick.weapons.active_slot != prev_slot || unholstered_now {
                self.gameplay_tick.combat.reload_remaining_ms = 0;
                if unholstered_now {
                    self.gameplay_tick.combat.fire_cooldown_ms = 0;
                    self.gameplay_tick.combat.melee_swing_ms = 0;
                }
            }
        }
        if input.toggle_holster {
            self.gameplay_tick.weapons.toggle_holster();
            if self.gameplay_tick.weapons.holstered {
                self.gameplay_tick.combat.reload_remaining_ms = 0;
            }
        }

        // Locomotion & animation.
        let mut player_anim_ticked = false;
        let mut drive_step = None;
        let mut collision_impact = false;
        let player_pos = if let Some(car_actor) = self.gameplay_tick.in_car {
            let (pos, step_out, coll_impact) = self.tick_driving_in_car(
                car_actor,
                player_actor,
                player_frame,
                dt_ms,
                dt_sec,
                input,
                &mut player_anim_ticked,
            )?;
            drive_step = step_out;
            collision_impact = coll_impact;
            pos
        } else {
            self.tick_on_foot_movement(
                player_actor,
                player_frame,
                dt_ms,
                dt_sec,
                input,
                &mut player_anim_ticked,
            )?
        };

        let in_car_now = self.gameplay_tick.in_car.is_some();
        if in_car_now {
            let prev_speed = finite_or_zero(self.gameplay_tick.prev_car_speed_mps).abs();
            let cur_speed = finite_or_zero(self.gameplay_tick.car_speed_mps).abs();
            let speed_drop = (prev_speed - cur_speed).max(0.0);
            let braking_only = clamp01(input.backward) >= 0.5 || input.sprint_or_handbrake;
            if speed_drop > 3.5 && (collision_impact || !braking_only) {
                let damage = (speed_drop * 3.2).clamp(4.0, 28.0);
                self.gameplay_tick.combat.apply_car_damage(damage, true);
                self.gameplay_tick.crash_shake_ms = 280;
                self.gameplay_tick.crash_shake_intensity = (speed_drop / 12.0).clamp(0.15, 1.0);
                if damage >= 10.0 {
                    self.gameplay_tick.combat.set_toast("NÁRAZ!", 1200);
                }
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

        self.sync_combat_targets();
        self.gameplay_tick
            .combat
            .step_fuel(dt_ms, in_car_now, speed_kmh);
        self.gameplay_tick.weather_particles.tick(
            dt_ms,
            in_car_now,
            speed_kmh,
            self.gameplay_tick.rain_effects_enabled,
        );
        self.gameplay_tick.ballistics_fx.tick(dt_ms);
        if self.gameplay_tick.autodrom_race.active {
            self.gameplay_tick
                .autodrom_race
                .tick(dt_ms, player_pos, speed_kmh);
        }
        if self.gameplay_tick.mise02a_taxi.active {
            let earned = self.gameplay_tick.mise02a_taxi.tick(
                dt_ms,
                player_pos,
                self.gameplay_tick.player_yaw,
                in_car_now,
            );
            if earned > 0 {
                self.gameplay_tick.freeride_economy.cash_usd = self
                    .gameplay_tick
                    .freeride_economy
                    .cash_usd
                    .saturating_add(earned);
            }
        }

        let active_slot = self.gameplay_tick.weapons.active_slot;
        let can_fire_weapon = !in_car_now && self.gameplay_tick.weapons.can_fire_now();
        let can_reload_weapon = !in_car_now && self.gameplay_tick.weapons.can_reload_now();
        let auto_reload_on_empty_fire = input.fire_weapon
            && !in_car_now
            && !self.gameplay_tick.weapons.holstered
            && !crate::combat_gameplay::is_melee_slot(active_slot)
            && !crate::combat_gameplay::is_throwable_slot(active_slot)
            && self.gameplay_tick.weapons.active().loaded == 0
            && self.gameplay_tick.weapons.active().reserve > 0;
        let reload_requested = input.reload_weapon || auto_reload_on_empty_fire;
        let fire_requested = input.fire_weapon && !in_car_now;
        let morello_pursuer_xz = (self.gameplay_tick.mise01.active
            && self.gameplay_tick.mise01.pursuer_active)
            .then_some(self.gameplay_tick.mise01.pursuer_xz);

        let aim_yaw = if !self.gameplay_tick.weapons.holstered {
            wrap_angle(self.gameplay_tick.player_yaw + self.gameplay_tick.camera_yaw_offset)
        } else {
            self.gameplay_tick.player_yaw
        };

        let combat_out = self.gameplay_tick.combat.step_combat(
            dt_ms,
            [player_pos[0], player_pos[2]],
            aim_yaw,
            in_car_now,
            fire_requested,
            reload_requested,
            active_slot,
            can_fire_weapon,
            can_reload_weapon,
            &mut self.gameplay_tick.combat_targets,
            morello_pursuer_xz,
        );
        if combat_out.reload_completed {
            self.gameplay_tick.weapons.finish_reload();
        }
        if combat_out.shot_fired {
            self.gameplay_tick.weapons.consume_one_round();
            self.gameplay_tick
                .ballistics_fx
                .spawn_gunshot(active_slot, combat_out.hit_target_id.is_some());
        }
        let mut throw_triggered = false;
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
                self.gameplay_tick.weapons.consume_one_round();
                self.gameplay_tick.combat.melee_swing_ms = self
                    .gameplay_tick
                    .combat
                    .melee_swing_ms
                    .max(crate::combat_gameplay::MELEE_SWING_DURATION_MS);
                throw_triggered = true;
            }
        }
        if let Some(target_id) = combat_out.hit_target_id {
            self.gameplay_tick.crosshair_hit_flash_ms = 220;
            if target_id >= 1_000 {
                let mut city_state = std::mem::take(&mut self.gameplay_tick.city_tick);
                city_tick::trigger_pedestrian_combat_reaction(
                    self,
                    &mut city_state,
                    target_id - 1_000,
                    combat_out.enemy_defeated,
                );
                self.gameplay_tick.city_tick = city_state;
            }
        }
        let mut punch_swung = false;
        let mut melee_swung = combat_out.melee_swung || throw_triggered;
        if !in_car_now
            && self.gameplay_tick.weapons.holstered
            && input.fire_weapon
            && !self.gameplay_tick.combat.game_over
        {
            let punch_out = self.gameplay_tick.combat.step_unarmed_punch(
                [player_pos[0], player_pos[2]],
                aim_yaw,
                &mut self.gameplay_tick.combat_targets,
            );
            punch_swung = punch_out.melee_swung;
            melee_swung |= punch_swung;
            if let Some(target_id) = punch_out.hit_target_id {
                self.gameplay_tick.crosshair_hit_flash_ms = 220;
                if target_id >= 1_000 {
                    let mut city_state = std::mem::take(&mut self.gameplay_tick.city_tick);
                    city_tick::trigger_pedestrian_combat_reaction(
                        self,
                        &mut city_state,
                        target_id - 1_000,
                        punch_out.enemy_defeated,
                    );
                    self.gameplay_tick.city_tick = city_state;
                }
            }
        }
        let attack_triggered = combat_out.shot_fired || combat_out.melee_swung || punch_swung;

        // Route player firearm/melee attacks through authentic `C_human::Hit`
        // body-part and close-range shotgun multipliers into `campaign_chapter`.
        if attack_triggered && self.gameplay_tick.campaign_chapter.active {
            let (weapon_slot, base_damage, range) = if punch_swung {
                (
                    crate::combat_gameplay::SLOT_BASEBALL_BAT,
                    crate::combat_gameplay::MELEE_FIST_DAMAGE as f32,
                    crate::combat_gameplay::MELEE_FIST_RANGE_M,
                )
            } else {
                match active_slot {
                    crate::combat_gameplay::SLOT_THOMPSON_1928 => (
                        active_slot,
                        crate::combat_gameplay::THOMPSON_DAMAGE as f32,
                        crate::combat_gameplay::WEAPON_MAX_RANGE_M,
                    ),
                    crate::combat_gameplay::SLOT_PUMP_SHOTGUN => (
                        active_slot,
                        crate::combat_gameplay::SHOTGUN_DAMAGE as f32,
                        crate::combat_gameplay::SHOTGUN_MAX_RANGE_M,
                    ),
                    crate::combat_gameplay::SLOT_BASEBALL_BAT => (
                        active_slot,
                        crate::combat_gameplay::BAT_DAMAGE as f32,
                        crate::combat_gameplay::BAT_MELEE_RANGE_M,
                    ),
                    _ => (
                        crate::combat_gameplay::SLOT_COLT_1911,
                        crate::combat_gameplay::COLT_DAMAGE as f32,
                        crate::combat_gameplay::WEAPON_MAX_RANGE_M,
                    ),
                }
            };
            let nearest_dist = self
                .gameplay_tick
                .campaign_chapter
                .enemies_slice()
                .iter()
                .filter(|e| e.alive)
                .filter_map(|e| dist_xz_finite([player_pos[0], player_pos[2]], e.pos_xz))
                .filter(|&d| d <= range)
                .fold(f32::INFINITY, f32::min);
            if nearest_dist.is_finite() {
                let hit_part = if (-0.30..=-0.04).contains(&self.gameplay_tick.camera_pitch) {
                    crate::combat_gameplay::HitBodyPart::Head
                } else {
                    crate::combat_gameplay::HitBodyPart::Body
                };
                let (authentic_dmg, _knockdown) =
                    crate::combat_gameplay::compute_authentic_shot_damage(
                        weapon_slot,
                        base_damage,
                        hit_part,
                        nearest_dist,
                    );
                let kills = self.gameplay_tick.campaign_chapter.apply_player_attack(
                    player_pos,
                    range,
                    authentic_dmg,
                );
                if combat_out.hit_target_id.is_none() {
                    self.gameplay_tick.combat.hits_landed =
                        self.gameplay_tick.combat.hits_landed.saturating_add(1);
                }
                self.gameplay_tick.crosshair_hit_flash_ms = 220;
                if kills > 0 {
                    self.gameplay_tick.combat.enemies_defeated = self
                        .gameplay_tick
                        .combat
                        .enemies_defeated
                        .saturating_add(kills as u32);
                }
            }
        }

        // Tick thrown Molotovs, Frag Grenades, explosions, fire pools, and smoke trails.
        let explosion_events = {
            let collision = &self.collision;
            let base_y = player_pos[1];
            self.gameplay_tick.grenade_explosions.tick(dt_ms, |x, z| {
                query_ground_height_in_collision(collision, [x, base_y, z])
            })
        };
        for ev in explosion_events {
            if self.gameplay_tick.mise03_morello.active {
                self.gameplay_tick
                    .mise03_morello
                    .apply_explosion_or_fire(ev.pos, ev.radius, ev.power);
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
        }

        // Apply ongoing Molotov fire-zone DPS each tick to mission targets & chapter hostiles.
        for fz in &self.gameplay_tick.grenade_explosions.fire_zones {
            if fz.remaining_ms == 0 || fz.damage_dps <= 0.0 || fz.radius_m <= 0.0 {
                continue;
            }
            let fire_dmg = fz.damage_dps * dt_sec;
            if self.gameplay_tick.mise03_morello.active {
                self.gameplay_tick.mise03_morello.apply_explosion_or_fire(
                    fz.pos,
                    fz.radius_m,
                    fire_dmg,
                );
            }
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

        if self.gameplay_tick.mise03_morello.active {
            self.gameplay_tick
                .mise03_morello
                .tick(dt_ms, player_pos, attack_triggered, in_car_now);
            let y = finite_or_zero(player_pos[1]);
            if self.gameplay_tick.mise03_morello.phase
                == crate::campaign_missions::MorelloPhase::MissionComplete
            {
                self.gameplay_tick
                    .hostile_ai
                    .remove_shooter(MORELLO_GUARD_HOSTILE_ID);
            } else {
                let g = self.gameplay_tick.mise03_morello.guard_xz;
                let pos = [g[0], y, g[1]];
                if !self.gameplay_tick.hostile_ai.update_shooter_pos(
                    MORELLO_GUARD_HOSTILE_ID,
                    pos,
                    100,
                ) {
                    self.gameplay_tick.hostile_ai.register_shooter(
                        crate::combat_gameplay::HostileCombatant::new(
                            MORELLO_GUARD_HOSTILE_ID,
                            pos,
                            100,
                        ),
                    );
                }
            }
        }
        if self.gameplay_tick.mise14_parnik.active {
            self.gameplay_tick
                .mise14_parnik
                .tick(dt_ms, player_pos, attack_triggered);
            let y = finite_or_zero(player_pos[1]);
            if matches!(
                self.gameplay_tick.mise14_parnik.phase,
                crate::campaign_missions::ParnikPhase::FindCouncilman
                    | crate::campaign_missions::ParnikPhase::EliminateCouncilman
            ) {
                let g = self.gameplay_tick.mise14_parnik.councilman_xz;
                let pos = [g[0], y, g[1]];
                if !self.gameplay_tick.hostile_ai.update_shooter_pos(
                    PARNIK_GUARD_HOSTILE_ID,
                    pos,
                    100,
                ) {
                    self.gameplay_tick.hostile_ai.register_shooter(
                        crate::combat_gameplay::HostileCombatant::new(
                            PARNIK_GUARD_HOSTILE_ID,
                            pos,
                            100,
                        ),
                    );
                }
            } else {
                self.gameplay_tick
                    .hostile_ai
                    .remove_shooter(PARNIK_GUARD_HOSTILE_ID);
            }
        }

        // Tick universal campaign chapter controller and sync alive hostiles into `hostile_ai`.
        if self.gameplay_tick.campaign_chapter.active {
            self.gameplay_tick.campaign_chapter.tick(dt_ms, player_pos);
            let y = finite_or_zero(player_pos[1]);
            for (idx, enemy) in self
                .gameplay_tick
                .campaign_chapter
                .enemies_slice()
                .iter()
                .enumerate()
            {
                let id = (idx + 1) as u32;
                if enemy.alive {
                    let hp = enemy.hp.ceil().max(1.0) as i32;
                    let pos = [enemy.pos_xz[0], y, enemy.pos_xz[1]];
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
                }
            }
        }

        // Tick hostile return-fire AI: spawn incoming enemy tracers and apply player hit damage.
        let hostile_events = self.gameplay_tick.hostile_ai.tick(
            dt_ms,
            player_pos,
            !self.gameplay_tick.combat.game_over,
        );
        for ev in hostile_events {
            self.gameplay_tick
                .ballistics_fx
                .spawn_enemy_tracer(ev.shooter_pos, ev.target_pos);
            if ev.hit_player && ev.damage.is_finite() && ev.damage > 0.0 {
                let dmg = ev.damage.round().max(1.0) as i32;
                self.gameplay_tick.combat.apply_player_damage(dmg);
                self.gameplay_tick.combat.blood_splash_ms =
                    self.gameplay_tick.combat.blood_splash_ms.max(360);
                self.gameplay_tick.combat.damage_flash_ms =
                    self.gameplay_tick.combat.damage_flash_ms.max(220);
            }
        }

        // Handle wall Medkit heal (`G`). Only consume a one-use Medkit when Tommy
        // actually needs healing (`player_health < player_max_health`).
        if input.use_medkit_pressed
            && !self.gameplay_tick.combat.game_over
            && self.gameplay_tick.combat.player_health < self.gameplay_tick.combat.player_max_health
            && self
                .gameplay_tick
                .campaign_chapter
                .try_use_medkit(player_pos)
        {
            let healed = self.gameplay_tick.combat.heal_player(50);
            if healed > 0 {
                self.gameplay_tick.hostile_ai.blood_splash_ms = 0;
                self.gameplay_tick
                    .combat
                    .set_toast(format!("LÉKÁRNIČKA (+{healed} HP)"), 2200);
            }
        }
        if melee_swung && !in_car_now {
            if let Some(pframe) = player_frame {
                let swing_key =
                    HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::MeleeSwing);
                if self.apply_player_blended_animation(pframe, swing_key, 0, 0.0, false) {
                    player_anim_ticked = true;
                }
            }
        }
        let fired_weapon = combat_out.shot_fired;
        let colt_shot_fired =
            combat_out.shot_fired && active_slot == crate::combat_gameplay::SLOT_COLT_1911;
        self.sync_equipped_weapon_mesh(player_frame, dt_ms, colt_shot_fired);

        // Smoothly update engine damage smoke telemetry when vehicle hull drops below 45%.
        let target_smoke = if in_car_now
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

        // Update Lost Heaven police speeding / wanted alert state.
        let cur_progress = clamp01(self.gameplay_tick.police_progress);
        if fired_weapon {
            self.gameplay_tick.police_alert = PoliceAlertKind::Wanted;
            self.gameplay_tick.police_progress = 1.0;
        } else if in_car_now && speed_kmh >= POLICE_SPEED_LIMIT_KMH {
            if self.gameplay_tick.police_alert != PoliceAlertKind::Wanted {
                self.gameplay_tick.police_alert = PoliceAlertKind::Speeding;
            }
            self.gameplay_tick.police_progress =
                clamp01(cur_progress.max(0.35) + dt_sec * POLICE_SPEEDING_BUILD_PER_SEC);
        } else {
            let next_progress = clamp01(cur_progress - dt_sec * POLICE_DECAY_PER_SEC);
            self.gameplay_tick.police_progress = next_progress;
            if next_progress <= 0.0 {
                self.gameplay_tick.police_alert = PoliceAlertKind::None;
            }
        }

        // Live chase / orbit camera placement.
        let snap_camera = is_first_tick || car_transitioned || camera_cycled;
        let (camera_pos, camera_target) = self.tick_chase_camera(
            active_camera,
            primary_sector,
            player_pos,
            dt_sec,
            snap_camera,
            orbit_moved,
        )?;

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
        self.update_gameplay_hud(dt_ms);

        Ok(CoreTickOutput {
            player_pos,
            camera_pos,
            camera_target,
            player_anim_ticked,
            rmorf_entries,
            debris_active,
            drive_step,
            shot_fired: fired_weapon,
        })
    }

    /// Compute nearest XZ distances (meters) from `player_pos` to active living-city
    /// traffic cars, active railway trams/wagons, and Morello's pursuer for 3D
    /// spatial ambient audio attenuation.
    fn compute_spatial_audio_distances(
        &mut self,
        player_pos: [f32; 3],
    ) -> (Option<f32>, Option<f32>, Option<f32>) {
        let player_xz = [player_pos[0], player_pos[2]];

        let mut nearest_traffic: Option<f32> = None;
        for car in &self.gameplay_tick.city_tick.traffic_cars {
            let pos = self
                .arena
                .frame_world_position(car.frame)
                .unwrap_or(car.pos);
            if let Some(d) = dist_xz_finite(player_xz, [pos[0], pos[2]]) {
                nearest_traffic = Some(nearest_traffic.map_or(d, |cur| cur.min(d)));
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

        let mut nearest_tram: Option<f32> = None;
        for frame in tram_frames {
            if let Ok(pos) = self.arena.frame_world_position(frame) {
                if let Some(d) = dist_xz_finite(player_xz, [pos[0], pos[2]]) {
                    nearest_tram = Some(nearest_tram.map_or(d, |cur| cur.min(d)));
                }
            }
        }
        for pos in tram_fallback_positions {
            if let Some(d) = dist_xz_finite(player_xz, [pos[0], pos[2]]) {
                nearest_tram = Some(nearest_tram.map_or(d, |cur| cur.min(d)));
            }
        }

        let pursuer_dist =
            if self.gameplay_tick.mise01.active && self.gameplay_tick.mise01.pursuer_active {
                dist_xz_finite(player_xz, self.gameplay_tick.mise01.pursuer_xz)
            } else {
                None
            };

        (nearest_traffic, nearest_tram, pursuer_dist)
    }

    /// Synchronize `combat_targets` with active city pedestrians and Morello's
    /// pursuer while preserving per-target remaining `health` by `id`.
    fn sync_combat_targets(&mut self) {
        const MORELLO_PURSUER_TARGET_ID: u32 = 1;
        const PEDESTRIAN_TARGET_ID_BASE: u32 = 1_000;

        // Sync active city pedestrians.
        for ped in &self.gameplay_tick.city_tick.pedestrians {
            let pos_xz = [ped.pos[0], ped.pos[2]];
            if !pos_xz[0].is_finite() || !pos_xz[1].is_finite() {
                continue;
            }
            let id = PEDESTRIAN_TARGET_ID_BASE.saturating_add(ped.frame.0);
            if let Some(existing) = self
                .gameplay_tick
                .combat_targets
                .iter_mut()
                .find(|t| t.id == id)
            {
                existing.pos_xz = pos_xz;
            } else {
                self.gameplay_tick
                    .combat_targets
                    .push(crate::combat_gameplay::CombatTarget {
                        id,
                        pos_xz,
                        radius_m: 1.0,
                        health: 100,
                    });
            }
        }

        // Sync Morello's pursuer in MISE01.
        if self.gameplay_tick.mise01.active && self.gameplay_tick.mise01.pursuer_active {
            let pursuer_xz = self.gameplay_tick.mise01.pursuer_xz;
            if pursuer_xz[0].is_finite() && pursuer_xz[1].is_finite() {
                if let Some(existing) = self
                    .gameplay_tick
                    .combat_targets
                    .iter_mut()
                    .find(|t| t.id == MORELLO_PURSUER_TARGET_ID)
                {
                    existing.pos_xz = pursuer_xz;
                    existing.radius_m = 2.6;
                } else {
                    self.gameplay_tick
                        .combat_targets
                        .push(crate::combat_gameplay::CombatTarget {
                            id: MORELLO_PURSUER_TARGET_ID,
                            pos_xz: pursuer_xz,
                            radius_m: 2.6,
                            health: 100,
                        });
                }
            }
        } else {
            self.gameplay_tick
                .combat_targets
                .retain(|t| t.id != MORELLO_PURSUER_TARGET_ID);
        }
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

    fn resolve_live_actor_frame(&self, actor: ActorReferenceId) -> Option<FrameKey> {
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

    /// Deterministic, original-scene-grounded spawn fallback priority chain for
    /// scenes where `player_actor` is `None`:
    /// 1. `Tommy*` / `Player*` human or entity actor frame with finite non-origin position.
    /// 2. Scene's active camera or named `"camera"` / `"cam"` / `"intro"` camera frame.
    /// 3. Any live human/entity, car, named interior gameplay detector, or other
    ///    non-`EnergyMeter` actor with a finite non-origin position.
    /// 4. Last-resort default `[10.0, 5.0, 10.0]`.
    fn resolve_fallback_spawn_pose(
        &mut self,
        scene: Option<SceneKey>,
        active_camera: Option<CameraKey>,
    ) -> FallbackSpawnPose {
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
            let dir = self
                .arena
                .frame_world_direction(frame)
                .map(sanitize_direction)
                .unwrap_or([0.0, 0.0, 1.0]);
            let is_on = self.arena.graph.frame_is_on(frame).unwrap_or(false);
            let prio = u8::from(!is_on);
            if best_tommy.is_none_or(|(best_prio, _, _)| prio < best_prio) {
                best_tommy = Some((prio, pos, dir));
                if prio == 0 {
                    break;
                }
            }
        }
        if let Some((_, pos, dir)) = best_tommy {
            let ground_y = self.query_ground_height(pos);
            return FallbackSpawnPose {
                anchor_pos: [flush_pc24(pos[0]), ground_y, flush_pc24(pos[2])],
                yaw: yaw_from_direction(dir),
                pitch: 0.0,
                eye_height: FREE_CAM_EYE_HEIGHT_M,
                forward_offset: FREE_CAM_HUMAN_FWD_OFFSET_M,
            };
        }

        // Tier 2a: scene's active camera if finite, non-origin, and not the
        // LS3D default editor camera sentinel `[10.0, 5.0, 10.0]`.
        let mut best_camera: Option<([f32; 3], [f32; 3])> = None;
        if let Some(cam) = active_camera {
            let cam_frame = cam.frame();
            if !frame_name_is_energy_meter(actor_frame_name(&self.arena, cam_frame)) {
                if let Ok(pos) = self.arena.frame_world_position(cam_frame) {
                    if is_valid_non_origin_pos(pos) && !is_default_editor_camera_pos(pos) {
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
        // or other `FrameKind::Camera` in the scene graph.
        if best_camera.is_none() {
            if let Some(scene_key) = scene {
                let mut stack = vec![scene_key.root()];
                if let Ok(scene_obj) = self.arena.scene(scene_key) {
                    for &sector in &scene_obj.sectors {
                        stack.push(sector.frame());
                    }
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

        // Tier 3: live human/entity, car, named interior gameplay detector, or
        // first finite non-origin detector/actor not named `"EnergyMeter"`.
        let mut best_interior: Option<(u8, ActorVtable, [f32; 3], [f32; 3])> = None;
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
            if best_interior.is_some_and(|(best_prio, _, _, _)| prio >= best_prio) {
                continue;
            }
            let Ok(pos) = self.arena.frame_world_position(frame) else {
                continue;
            };
            if !is_valid_non_origin_pos(pos) {
                continue;
            }
            let dir = self
                .arena
                .frame_world_direction(frame)
                .map(sanitize_direction)
                .unwrap_or([0.0, 0.0, 1.0]);
            best_interior = Some((prio, vtable, pos, dir));
            if prio == 0 {
                break;
            }
        }
        if let Some((_, vtable, pos, dir)) = best_interior {
            let ground_y = self.query_ground_height(pos);
            let forward_offset = if matches!(vtable, ActorVtable::Human | ActorVtable::Entity) {
                FREE_CAM_HUMAN_FWD_OFFSET_M
            } else {
                0.0
            };
            return FallbackSpawnPose {
                anchor_pos: [flush_pc24(pos[0]), ground_y, flush_pc24(pos[2])],
                yaw: yaw_from_direction(dir),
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
        self.gameplay_tick.initialized_from_scene = true;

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
            self.gameplay_tick.car_gear = 1;
            self.gameplay_tick.car_rpm = 0.15;
            if let Some(indicators) = self.indicators.as_mut() {
                indicators.radar_set_player_car(Some(car_actor));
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
                let _ = self.arena.link_frame(pframe, Some(cframe), 0);
                let _ = self
                    .arena
                    .set_frame_position(pframe, DRIVER_SEAT_LOCAL_OFFSET);
                let _ = self.arena.set_frame_direction(pframe, [0.0, 0.0, 1.0], 0.0);
                let _ = self.arena.set_frame_on(pframe, 1);
                let _ = self.arena.update_frame(pframe);
                let _ = self.apply_player_blended_animation(
                    pframe,
                    HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::CarDriver),
                    0,
                    0.0,
                    true,
                );
            }
        } else if let Some(pframe) = player_frame {
            let _ = self.apply_player_blended_animation(
                pframe,
                HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Idle),
                0,
                0.0,
                true,
            );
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
            return HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::CarDriver);
        }
        if self.gameplay_tick.combat.is_melee_swinging() {
            return HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::MeleeSwing);
        }
        let stance = if self.gameplay_tick.weapons.holstered {
            HumanWeaponStance::Unarmed
        } else {
            match self.gameplay_tick.weapons.active_slot {
                0 => HumanWeaponStance::Pistol,
                1 | 2 => HumanWeaponStance::Smg,
                _ => HumanWeaponStance::Unarmed,
            }
        };
        let loco = if !moving {
            HumanLocomotionKind::Idle
        } else if input.sprint_or_handbrake && input.forward > 0.1 {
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
        HumanAnimKey::new(stance, loco)
    }

    fn apply_player_blended_animation(
        &mut self,
        player_frame: FrameKey,
        key: HumanAnimKey,
        dt_ms: u32,
        actual_speed_mps: f32,
        instant: bool,
    ) -> bool {
        if !self
            .arena
            .state(player_frame)
            .is_ok_and(|st| st.kind == FrameKind::Model)
        {
            return false;
        }
        let model = ModelKey(player_frame);
        let Ok(model_frames) = self.arena.model(model).map(|m| m.frames.clone()) else {
            return false;
        };
        let Some(set_key) = self.resolve_player_anim_set(key) else {
            return false;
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
            .unwrap_or(false)
    }

    fn handle_enter_exit_car(
        &mut self,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
        primary_sector: Option<FrameKey>,
    ) -> Result<bool, String> {
        let Some(pframe) = player_frame else {
            return Ok(false);
        };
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

            if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
                let world = &mut loader.content.actors.world;
                if let Ok(human) = world.human_mut(actor) {
                    human.set_car(None);
                }
                if let Ok(base) = world.state_mut_inner(actor) {
                    base.set_pos(exit_pos);
                    base.set_dir(horiz_dir);
                }
            }

            self.restore_saved_brake_lights();
            self.gameplay_tick.in_car = None;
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
            let _ = self.apply_player_blended_animation(pframe, exit_key, 0, 0.0, true);

            return Ok(true);
        }

        // On foot: find nearest visible drivable car (primary/static/active mission
        // `C_car`/`C_car_ex` or active city traffic car) within boarding radius.
        let player_pos = self
            .arena
            .frame_world_position(pframe)
            .unwrap_or_else(|_| self.game_inline.player_pos());
        let Some((car_actor, car_frame)) = self.find_nearest_boardable_car(player_pos) else {
            return Ok(false);
        };

        // If boarding an active city traffic car, detach it from autonomous
        // road-graph AI and record its pool index as commandeered so exiting
        // keeps it parked in place instead of respawning it back on the road
        // (`city_tick.saved_frames` still restores its original state on teardown).
        let mut commandeered_pool_indices = Vec::new();
        self.gameplay_tick.city_tick.traffic_cars.retain(|traffic| {
            let matched = traffic.frame == car_frame || traffic.car_actor == Some(car_actor);
            if matched {
                commandeered_pool_indices.push((traffic.pool_index, car_actor, traffic.frame));
            }
            !matched
        });
        for entry in commandeered_pool_indices {
            if !self
                .gameplay_tick
                .city_tick
                .commandeered_traffic_cars
                .iter()
                .any(|&(idx, _, _)| idx == entry.0)
            {
                self.gameplay_tick
                    .city_tick
                    .commandeered_traffic_cars
                    .push(entry);
            }
        }

        self.gameplay_tick.player_pre_car_parent =
            self.arena.links(pframe).ok().and_then(|links| links.parent);

        self.arena
            .link_frame(pframe, Some(car_frame), 0)
            .map_err(|error| format!("board car LinkTo: {error:?}"))?;
        self.arena
            .set_frame_position(pframe, DRIVER_SEAT_LOCAL_OFFSET)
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
        let _ = self.apply_player_blended_animation(
            pframe,
            HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::CarDriver),
            0,
            0.0,
            true,
        );

        if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
            if let Ok(human) = loader.content.actors.world.human_mut(actor) {
                human.set_car(Some(car_actor));
            }
        }

        let car_dir = self
            .arena
            .frame_world_direction(car_frame)
            .unwrap_or_else(|_| direction_from_yaw(self.gameplay_tick.player_yaw));
        self.gameplay_tick.in_car = Some(car_actor);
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

        Ok(true)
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
        for (frame, orig_on) in self.gameplay_tick.saved_brake_light_states.drain(..) {
            if self.arena.frame(frame).is_ok() {
                let _ = self.arena.set_frame_on(frame, orig_on);
            }
        }
        self.gameplay_tick.active_car_brake_lights = None;
    }

    fn tick_free_camera_on_foot_movement(
        &mut self,
        dt_sec: f32,
        input: &GameplayInputState,
    ) -> [f32; 3] {
        let cur_pos = flush_vec3(self.game_inline.player_pos());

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

        let (next_pos, actual_speed) = if moving {
            let dir_x = wish_x / wish_len;
            let dir_z = wish_z / wish_len;
            let speed = if input.sprint_or_handbrake && input.forward > 0.1 {
                FOOT_SPRINT_SPEED_MPS
            } else if input.backward > 0.1 && input.forward <= 0.1 {
                FOOT_BACK_SPEED_MPS
            } else if move_fwd.abs() <= 0.1 {
                FOOT_STRAFE_SPEED_MPS
            } else {
                FOOT_WALK_SPEED_MPS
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
        } else if grounded_mode {
            let grounded_y = self.query_ground_height(cur_pos);
            ([cur_pos[0], grounded_y, cur_pos[2]], 0.0)
        } else {
            (cur_pos, 0.0)
        };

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
        let weapon_drawn = !self.gameplay_tick.weapons.holstered;

        let (new_pos, actual_speed_mps) = if moving {
            let dir_x = wish_x / wish_len;
            let dir_z = wish_z / wish_len;
            let speed = match anim_key.loco {
                HumanLocomotionKind::Run => FOOT_SPRINT_SPEED_MPS,
                HumanLocomotionKind::Back => FOOT_BACK_SPEED_MPS,
                HumanLocomotionKind::StrafeLeft | HumanLocomotionKind::StrafeRight => {
                    FOOT_STRAFE_SPEED_MPS
                }
                _ => FOOT_WALK_SPEED_MPS,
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
            let next_pos = self.resolve_session_on_foot_move(cur_pos, desired_pos).pos;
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
            let grounded_y = self.query_ground_height(cur_pos);
            let next_pos = [flush_pc24(cur_pos[0]), grounded_y, flush_pc24(cur_pos[2])];
            let mut needs_update = false;
            if (grounded_y - cur_pos[1]).abs() > 1e-4 {
                self.arena
                    .set_frame_position(pframe, next_pos)
                    .map_err(|error| format!("on-foot idle ground SetPos: {error:?}"))?;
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
            self.apply_player_blended_animation(pframe, anim_key, dt_ms, actual_speed_mps, false);

        Ok(new_pos)
    }

    #[allow(clippy::too_many_arguments)]
    fn tick_driving_in_car(
        &mut self,
        car_actor: ActorReferenceId,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
        dt_ms: u32,
        dt_sec: f32,
        input: &GameplayInputState,
        player_anim_ticked: &mut bool,
    ) -> Result<([f32; 3], Option<VehicleDriveStepOutput>, bool), String> {
        self.gameplay_tick.player_moving = false;
        let Some(car_frame) = self.resolve_live_actor_frame(car_actor) else {
            return Ok((self.game_inline.player_pos(), None, false));
        };
        let cur_pos = self
            .arena
            .frame_world_position(car_frame)
            .map_err(|error| format!("car GetWorldPos: {error:?}"))?;

        let throttle = clamp01(input.forward);
        let brake_or_rev = clamp01(input.backward);
        let steer_input = clamp01(input.right) - clamp01(input.left);

        // Extract per-vehicle `C_Vehicle` drivetrain/suspension parameters and
        // advance authentic gear-ratio torque, clutch, aero drag, suspension
        // squat/dive/roll, and 4-wheel spin + steering lock.
        let params = VehicleDriveParams::from_session_car(self, car_actor);
        let drive = step_vehicle_drive(
            &mut self.gameplay_tick.vehicle_drive,
            &params,
            throttle,
            brake_or_rev,
            input.sprint_or_handbrake,
            steer_input,
            dt_sec,
        );
        let mut speed = flush_pc24(drive.speed_mps);
        if self.gameplay_tick.speed_limiter_enabled && speed > SPEED_LIMITER_MAX_MPS {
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
        let collision_impact = coll.hit_wall || coll.hit_traffic || coll.hit_curb;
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
        let (car_dir, body_roll) = chassis_direction_and_roll(
            self.gameplay_tick.player_yaw,
            slope_dy,
            drive.body_pitch_rad,
            drive.body_roll_rad,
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

        // Spin & steer all four wheel frames (`WHL0`/`WHR0` front, `WHL1`/`WHR1` rear).
        let wheels = collect_car_wheel_frames(&self.arena, car_frame);
        if !wheels.front.is_empty() {
            let front_rot = wheel_local_rotation_quat(steer, drive.wheel_spin_rad);
            for wheel in wheels.front {
                let _ = self.arena.graph.assign_rotation(wheel, front_rot);
                let _ = self.arena.update_frame(wheel);
            }
        }
        if !wheels.rear.is_empty() {
            let rear_rot = wheel_local_rotation_quat(0.0, drive.rear_wheel_spin_rad);
            for wheel in wheels.rear {
                let _ = self.arena.graph.assign_rotation(wheel, rear_rot);
                let _ = self.arena.update_frame(wheel);
            }
        }

        // Toggle player car brake lights (`STOP` / `LIGHTBR*`) while braking or
        // holding handbrake, saving original frame state for clean exit/teardown.
        let braking = brake_or_rev > 0.05 || input.sprint_or_handbrake;
        self.sync_player_car_brake_lights(car_frame, braking);

        // Keep Tommy's seated frame world transform synchronized with the car
        // and play his live seated driver animation inside the cab.
        if let Some(pframe) = player_frame {
            let _ = self.arena.update_frame(pframe);
            let driver_key = self.desired_player_anim_key(input, true, false);
            *player_anim_ticked =
                self.apply_player_blended_animation(pframe, driver_key, dt_ms, 0.0, false);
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

        Ok((next_pos, Some(drive), collision_impact))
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

        let (desired_pos, target) = if mode == 2 {
            // Mode 2: hood / first-person close camera.
            let (fwd_offset, eye_height) = if in_car {
                (0.45, 1.45)
            } else if self.gameplay_tick.free_camera_anchor_active {
                (
                    flush_pc24(self.gameplay_tick.free_camera_forward_offset),
                    flush_pc24(self.gameplay_tick.free_camera_eye_height),
                )
            } else {
                (0.15, 1.65)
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
                flush_pc24(anchor_pos[1] + target_height + free_cam_y_adj),
                flush_pc24(anchor_pos[2]),
            ];
            let horiz = dist * cos_p.max(0.25);
            let extra_y = dist * sin_p;
            let mut cam_pos = [
                flush_pc24(anchor_pos[0] - sin_y * horiz),
                flush_pc24(anchor_pos[1] + height + free_cam_y_adj + extra_y),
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
            reject_mask: 0,
        };
        let mut outputs = CollisionLineOutputs::default();
        let mut traversal = CollisionTraversalState::default();
        let mut resolver = NoDynamicCollisionResolver;
        match self
            .collision
            .test_line_v(&request, &mut outputs, &mut traversal, &mut resolver)
        {
            Ok(Some(hit)) if hit.fraction.is_finite() && hit.fraction < 1.0 => Some(hit.fraction),
            _ => None,
        }
    }

    fn update_gameplay_hud(&mut self, dt_ms: u32) {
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
        if let Some(car_actor) = self.gameplay_tick.in_car {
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
        indicators.tick_fade(dt_ms);
    }

    /// Cleanly unlink, close, and release any currently attached 3D weapon
    /// model from Tommy's hand bone with zero frame/resource leaks.
    fn detach_equipped_weapon_mesh(&mut self) {
        let wframe = self.gameplay_tick.weapon_visual.weapon_model_frame.take();
        self.gameplay_tick.weapon_visual.slide_frame = None;
        self.gameplay_tick.weapon_visual.attached_slot = None;
        self.gameplay_tick.weapon_visual.slide_kick_ms = 0;

        if let Some(wframe) = wframe {
            if self.arena.frame(wframe).is_ok() {
                let _ = self.arena.link_frame(wframe, None, 0);
                if self
                    .arena
                    .state(wframe)
                    .is_ok_and(|st| st.kind == FrameKind::Model)
                {
                    let _ = self.arena.close(ModelKey(wframe));
                }
                let _ = self.arena.release(wframe);
            }
        }
    }

    /// Synchronize the live 3D `.4ds` weapon model attached to Tommy's `"r_hand"`
    /// bone and advance Colt 1911 `"zaver1"` slide kickback.
    fn sync_equipped_weapon_mesh(
        &mut self,
        player_frame: Option<FrameKey>,
        dt_ms: u32,
        colt_shot_fired: bool,
    ) {
        if !self.gameplay_tick.weapon_visual.items_loaded {
            self.gameplay_tick.weapon_visual.items_loaded = true;
            if let Ok(Some(bytes)) = self.installation.read_optional("tables/predmety.def") {
                self.gameplay_tick.weapon_visual.items = weapon_models::parse_predmety_def(&bytes);
            }
        }

        let desired_slot =
            if self.gameplay_tick.weapons.holstered || self.gameplay_tick.in_car.is_some() {
                None
            } else {
                let slot = self.gameplay_tick.weapons.active_slot;
                if crate::combat_gameplay::is_throwable_slot(slot)
                    && self.gameplay_tick.weapons.active().loaded == 0
                {
                    None
                } else {
                    Some(slot)
                }
            };

        if desired_slot != self.gameplay_tick.weapon_visual.attached_slot {
            self.detach_equipped_weapon_mesh();

            if let (Some(slot), Some(pframe)) = (desired_slot, player_frame) {
                if self.arena.frame(pframe).is_ok() {
                    let hand_frame = find_child_frame(
                        &self.arena,
                        pframe,
                        Some(b"r_hand"),
                        ENUMF_ALL,
                        MAX_LOOKUP_VISITS,
                    )
                    .ok()
                    .flatten()
                    .or_else(|| {
                        find_child_frame(
                            &self.arena,
                            pframe,
                            Some(b"Rhand"),
                            ENUMF_ALL,
                            MAX_LOOKUP_VISITS,
                        )
                        .ok()
                        .flatten()
                    })
                    .unwrap_or(pframe);

                    let candidates = weapon_models::resolve_weapon_model_candidates(
                        &self.gameplay_tick.weapon_visual.items,
                        slot,
                    );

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
                        match self.arena.open_original_static_model(
                            model,
                            &self.installation,
                            &input_name,
                        ) {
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

                    if let Some(model) = opened_model {
                        let wframe = model.root();
                        let _ = self.arena.link_frame(wframe, Some(hand_frame), 0);
                        let _ = self.arena.set_frame_position(wframe, [0.0, 0.0, 0.0]);
                        let _ = self.arena.set_frame_direction(wframe, [0.0, 0.0, 1.0], 0.0);
                        let _ = self.arena.set_frame_on(wframe, 1);
                        let _ = self.arena.update_frame(wframe);

                        let slide_frame = if slot == crate::combat_gameplay::SLOT_COLT_1911 {
                            find_child_frame(
                                &self.arena,
                                wframe,
                                Some(weapon_models::COLT_1911_SLIDE_FRAME_NAME.as_bytes()),
                                ENUMF_ALL,
                                MAX_LOOKUP_VISITS,
                            )
                            .ok()
                            .flatten()
                        } else {
                            None
                        };

                        self.gameplay_tick.weapon_visual.attached_slot = Some(slot);
                        self.gameplay_tick.weapon_visual.weapon_model_frame = Some(wframe);
                        self.gameplay_tick.weapon_visual.slide_frame = slide_frame;
                        self.gameplay_tick.weapon_visual.slide_kick_ms = 0;
                    }
                }
            }
        } else if let Some(wframe) = self.gameplay_tick.weapon_visual.weapon_model_frame {
            if self.arena.frame(wframe).is_ok() {
                let _ = self.arena.update_frame(wframe);
            }
        }

        if colt_shot_fired {
            self.gameplay_tick.weapon_visual.slide_kick_ms = 120;
        } else {
            self.gameplay_tick.weapon_visual.slide_kick_ms = self
                .gameplay_tick
                .weapon_visual
                .slide_kick_ms
                .saturating_sub(dt_ms);
        }

        if let Some(slide) = self.gameplay_tick.weapon_visual.slide_frame {
            if self.arena.frame(slide).is_ok() {
                let offset_z = self.gameplay_tick.weapon_visual.slide_offset_z();
                let _ = self.arena.set_frame_position(slide, [0.0, 0.0, offset_z]);
                let _ = self.arena.update_frame(slide);
            }
        }
    }

    /// Zero-leak host teardown for interactive gameplay tick state:
    /// detaches any attached 3D weapon model, stops and detaches any animation
    /// bound on Tommy's model, restores Tommy's pre-car parent frame and
    /// visibility if currently seated in a vehicle, releases caller references
    /// on loaded idle/walk animation sets, and resets `self.gameplay_tick` to
    /// its default state.
    pub(crate) fn release_gameplay_tick_host(&mut self) -> Result<(), String> {
        self.detach_equipped_weapon_mesh();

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

                if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
                    if let Ok(human) = loader.content.actors.world.human_mut(actor) {
                        human.set_car(None);
                    }
                }
            }
        }

        self.gameplay_tick.player_anim_blender.reset();
        self.restore_saved_brake_lights();

        for (child, bits) in self.gameplay_tick.saved_player_callback_flags.drain(..) {
            if self.arena.frame(child).is_ok() {
                let _ = self.arena.graph.change_flags(child, 0, bits);
            }
        }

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

        let mut audio_bridge = std::mem::take(&mut self.gameplay_tick.audio_bridge);
        if let Err(error) = release_gameplay_audio_bridge(self, &mut audio_bridge) {
            self.gameplay_tick.audio_bridge = audio_bridge;
            return Err(error);
        }

        self.gameplay_tick.grenade_explosions.clear();
        self.gameplay_tick.hostile_ai.clear();
        self.gameplay_tick = GameplaySessionState::default();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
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

    struct TestFixture(std::path::PathBuf);

    impl TestFixture {
        fn new(tag: &str) -> Self {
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

    fn synthetic_5ds(bone_name: &[u8]) -> Vec<u8> {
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

    fn open_gameplay_test_session(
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

    fn spawn_dummy_actor(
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

        // Holster (`Q`) and let Wanted alert decay smoothly back to None.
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
        for _ in 0..90 {
            session
                .tick_gameplay(50, &GameplayInputState::default())
                .unwrap();
        }
        assert_eq!(
            session.gameplay_tick_state().police_alert,
            PoliceAlertKind::None
        );
        assert_eq!(session.gameplay_tick_state().police_progress, 0.0);

        // Board car, toggle headlights ON in daytime (`L`), and accelerate past 50 km/h.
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
        for _ in 0..120 {
            last_report = session
                .tick_gameplay(
                    50,
                    &GameplayInputState {
                        forward: 1.0,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            if last_report.car_speed_kmh >= POLICE_SPEED_LIMIT_KMH + 5.0 {
                break;
            }
        }
        assert!(
            last_report.car_speed_kmh >= POLICE_SPEED_LIMIT_KMH,
            "car_speed_kmh={}",
            last_report.car_speed_kmh
        );
        assert_eq!(
            session.gameplay_tick_state().police_alert,
            PoliceAlertKind::Speeding
        );
        assert!(session.gameplay_tick_state().police_progress >= 0.35);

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
    fn milestone31_autodrom_and_mise02a_taxi_tick_and_release_zero_leaks() {
        use crate::campaign_missions::{TaxiShiftPhase, TAXI_SHIFT_PAYOUT_USD};

        // --- Part 1: mise06-autodrom Fairplay circuit race ---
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
            assert!(!session.gameplay_tick_state().mise02a_taxi.active);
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

        // --- Part 2: mise02a-taxi Chapter 2 taxi shift ---
        {
            let fixture = TestFixture::new("m31-mise02a-taxi");
            let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
            let (player, _player_frame) =
                spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            let (_car, car_frame) =
                spawn_dummy_actor(&mut session, scene, 4, [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            session.game_inline.set_player(Some(player));

            session.enable_mise01_mission("mise02a-taxi", [0.0, 0.0, 0.0], 0.0);
            assert!(session.gameplay_tick_state().mise02a_taxi.active);
            assert!(!session.gameplay_tick_state().autodrom_race.active);
            assert!(!session.gameplay_tick_state().mise01.active);
            assert_eq!(
                session.gameplay_tick_state().mise02a_taxi.phase,
                TaxiShiftPhase::Pickup
            );
            let cash_before = session.gameplay_tick_state().freeride_economy.cash_usd;

            // Board the cab and tick once -> shift timer advances.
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
            assert_eq!(session.gameplay_tick_state().mise02a_taxi.elapsed_ms, 50);

            // Drive to customer 1 pickup waypoint -> transitions to Dropoff.
            let pickup_wp = session
                .gameplay_tick_state()
                .mise02a_taxi
                .waypoint_xz()
                .expect("pickup waypoint");
            session
                .arena
                .set_frame_position(car_frame, [pickup_wp[0], 0.0, pickup_wp[1]])
                .unwrap();
            session.arena.update_frame(car_frame).unwrap();
            session
                .tick_gameplay(50, &GameplayInputState::default())
                .unwrap();
            assert_eq!(
                session.gameplay_tick_state().mise02a_taxi.phase,
                TaxiShiftPhase::Dropoff
            );
            assert!(session
                .gameplay_tick_state()
                .mise02a_taxi
                .active_toast()
                .is_some());

            // Drive to dropoff waypoint -> awards +$100 to both taxi state and freeride_economy.cash_usd.
            let dropoff_wp = session
                .gameplay_tick_state()
                .mise02a_taxi
                .waypoint_xz()
                .expect("dropoff waypoint");
            session
                .arena
                .set_frame_position(car_frame, [dropoff_wp[0], 0.0, dropoff_wp[1]])
                .unwrap();
            session.arena.update_frame(car_frame).unwrap();
            let r_drop = session
                .tick_gameplay(50, &GameplayInputState::default())
                .unwrap();
            assert_eq!(
                session
                    .gameplay_tick_state()
                    .mise02a_taxi
                    .customers_completed,
                1
            );
            assert_eq!(
                session.gameplay_tick_state().mise02a_taxi.earnings_usd,
                TAXI_SHIFT_PAYOUT_USD
            );
            assert_eq!(
                session.gameplay_tick_state().freeride_economy.cash_usd,
                cash_before + TAXI_SHIFT_PAYOUT_USD
            );
            assert_eq!(r_drop.cash_usd, cash_before + TAXI_SHIFT_PAYOUT_USD);
            assert_eq!(
                session.gameplay_tick_state().mise02a_taxi.phase,
                TaxiShiftPhase::Pickup
            );
            assert_eq!(session.gameplay_tick_state().mise02a_taxi.customer_index, 1);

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
    fn milestone33_ballistics_fx_mise03_and_mise14_tick_zero_leaks() {
        use crate::campaign_missions::{MorelloPhase, ParnikPhase};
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

        // --- Part 2: mise03-morello ("Molotov Party") progression ---
        {
            let fixture = TestFixture::new("m33-mise03-morello");
            let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
            let (player, player_frame) =
                spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            session.game_inline.set_player(Some(player));

            session.enable_mise01_mission("mise03-morello", [0.0, 0.0, 0.0], 0.0);
            assert!(session.gameplay_tick_state().mise03_morello.active);
            assert!(!session.gameplay_tick_state().mise14_parnik.active);
            assert!(!session.gameplay_tick_state().mise01.active);
            assert_eq!(
                session.gameplay_tick_state().mise03_morello.phase,
                MorelloPhase::SmashCars
            );

            // Car 0: move within attack reach (6m away, outside 4.5m contact radius) and trigger unarmed punch.
            let car0 = session.gameplay_tick_state().mise03_morello.car_xz[0];
            session
                .arena
                .set_frame_position(player_frame, [car0[0], 0.0, car0[1] - 6.0])
                .unwrap();
            session.arena.update_frame(player_frame).unwrap();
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
                    .mise03_morello
                    .cars_destroyed_count,
                1
            );

            // Wait out melee cooldown, then smash car 1 with Baseball Bat (slot 4).
            for _ in 0..8 {
                session
                    .tick_gameplay(70, &GameplayInputState::default())
                    .unwrap();
            }
            let car1 = session.gameplay_tick_state().mise03_morello.car_xz[1];
            session
                .arena
                .set_frame_position(player_frame, [car1[0], 0.0, car1[1] - 6.0])
                .unwrap();
            session.arena.update_frame(player_frame).unwrap();
            session
                .tick_gameplay(
                    16,
                    &GameplayInputState {
                        select_weapon_slot: Some(4),
                        fire_weapon: true,
                        ..GameplayInputState::default()
                    },
                )
                .unwrap();
            assert_eq!(
                session
                    .gameplay_tick_state()
                    .mise03_morello
                    .cars_destroyed_count,
                2
            );

            // Wait out cooldown, then destroy car 2 with Colt 1911 shot (slot 1) -> EscapeToSalieri.
            for _ in 0..8 {
                session
                    .tick_gameplay(70, &GameplayInputState::default())
                    .unwrap();
            }
            let car2 = session.gameplay_tick_state().mise03_morello.car_xz[2];
            session
                .arena
                .set_frame_position(player_frame, [car2[0], 0.0, car2[1] - 6.0])
                .unwrap();
            session.arena.update_frame(player_frame).unwrap();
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
                    .mise03_morello
                    .cars_destroyed_count,
                3
            );
            assert_eq!(
                session.gameplay_tick_state().mise03_morello.phase,
                MorelloPhase::EscapeToSalieri
            );

            // Escape back to Salieri's bar -> MissionComplete.
            let escape = session
                .gameplay_tick_state()
                .mise03_morello
                .escape_target_xz()
                .expect("escape waypoint active");
            session
                .arena
                .set_frame_position(player_frame, [escape[0], 0.0, escape[1]])
                .unwrap();
            session.arena.update_frame(player_frame).unwrap();
            session
                .tick_gameplay(16, &GameplayInputState::default())
                .unwrap();
            assert_eq!(
                session.gameplay_tick_state().mise03_morello.phase,
                MorelloPhase::MissionComplete
            );
            assert!(session
                .gameplay_tick_state()
                .mise03_morello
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

        // --- Part 3: mise14-parnik ("Všechno nejlepší — Parník") progression ---
        {
            let fixture = TestFixture::new("m33-mise14-parnik");
            let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
            let (player, player_frame) =
                spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            session.game_inline.set_player(Some(player));

            session.enable_mise01_mission("mise14-parnik", [0.0, 0.0, 0.0], 0.0);
            assert!(session.gameplay_tick_state().mise14_parnik.active);
            assert!(!session.gameplay_tick_state().mise03_morello.active);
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
    fn milestone35_throwables_morello_molotov_hostile_return_fire_medkit_and_campaign_transition_zero_leaks(
    ) {
        use crate::campaign_missions::{ChapterPhase, MorelloPhase};
        use crate::combat_gameplay::{
            GRENADE_COOLDOWN_MS, GRENADE_INITIAL_AMMO, GRENADE_LABEL, MOLOTOV_COOLDOWN_MS,
            MOLOTOV_INITIAL_AMMO, MOLOTOV_LABEL, SLOT_GRENADE, SLOT_MOLOTOV,
        };
        use crate::grenade_explosions::{ThrowableKind, MOLOTOV_SMALL_FIRE_COUNT};

        // --- Part 1: 6-slot Molotov/Grenade 3D attach + mise03-morello Molotov/Grenade car destruction ---
        {
            let fixture = TestFixture::new("m35-throwables-morello");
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

            session.enable_mise01_mission("mise03-morello", [0.0, 0.0, 0.0], 0.0);
            assert_eq!(
                session.gameplay_tick_state().active_mission_name,
                "mise03-morello"
            );
            assert!(session.gameplay_tick_state().mise03_morello.active);
            assert_eq!(session.gameplay_tick_state().hostile_ai.active_count(), 1);
            assert_eq!(session.next_campaign_transition_target(), None);

            // Position Tommy 13.0 m back from Car 0 (outside 10 m melee/attack reach) facing +Z.
            let car0 = session.gameplay_tick_state().mise03_morello.car_xz[0];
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

            // Throw Molotov toward Car 0 -> ammo 4 -> 3, projectile in flight, throw anim active.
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

            // Advance physics until Molotov hits ground & ignites Car 0!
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
            assert_eq!(
                session
                    .gameplay_tick_state()
                    .mise03_morello
                    .cars_destroyed_count,
                1,
                "Molotov impact & fire zone should destroy Morello Car 0"
            );

            // Switch to slot 6 (Frag Grenade) -> old Molotov model released, 2grenade.4ds attached.
            for _ in 0..12 {
                session
                    .tick_gameplay(70, &GameplayInputState::default())
                    .unwrap();
            }
            let car1 = session.gameplay_tick_state().mise03_morello.car_xz[1];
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

            // Advance past 5000 ms Frag Grenade fuse (15 m blast destroys Car 1 & Car 2!).
            for _ in 0..80 {
                session
                    .tick_gameplay(70, &GameplayInputState::default())
                    .unwrap();
                if session.gameplay_tick_state().mise03_morello.phase
                    == MorelloPhase::EscapeToSalieri
                {
                    break;
                }
            }
            assert_eq!(
                session
                    .gameplay_tick_state()
                    .mise03_morello
                    .cars_destroyed_count,
                3
            );
            assert_eq!(
                session.gameplay_tick_state().mise03_morello.phase,
                MorelloPhase::EscapeToSalieri
            );
            assert!(
                !session
                    .gameplay_tick_state()
                    .grenade_explosions
                    .smoke_trails
                    .is_empty(),
                "Frag Grenade blast must spawn rising smoke trails"
            );

            // Escape to Salieri's bar -> MissionComplete & next transition targets MISE04-MOTOREST.
            let escape = session
                .gameplay_tick_state()
                .mise03_morello
                .escape_target_xz()
                .expect("escape waypoint");
            session
                .arena
                .set_frame_position(player_frame, [escape[0], 0.0, escape[1]])
                .unwrap();
            session.arena.update_frame(player_frame).unwrap();
            session
                .tick_gameplay(16, &GameplayInputState::default())
                .unwrap();
            assert_eq!(
                session.gameplay_tick_state().mise03_morello.phase,
                MorelloPhase::MissionComplete
            );
            assert_eq!(
                session.next_campaign_transition_target(),
                Some("MISE04-MOTOREST")
            );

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

        // --- Part 2: campaign_chapter (MISE04-MOTOREST) hostile return-fire, headshot multiplier, Medkit heal, completion ---
        {
            let fixture = TestFixture::new("m35-campaign-chapter");
            let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
            let (player, player_frame) =
                spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            session.game_inline.set_player(Some(player));

            session.enable_mise01_mission("MISE04-MOTOREST", [0.0, 0.0, 0.0], 0.0);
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
            session.gameplay_tick.combat.player_health = 35;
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

            // Reach exit waypoint -> Complete -> next_campaign_transition_target == Some("mise05-mesto").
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
                Some("mise05-mesto")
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
}
