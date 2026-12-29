//! Authentic `C_Vehicle` drivetrain/suspension physics adapter and live
//! `RuntimeAudio` driving & footstep audio bridge for [`crate::mission_load_session::MissionLoadSession`].
//!
//! Bridges the reconstructed `C_Vehicle` parameter layout (`mafia-re`
//! `game/vehicles/C_Vehicle.h`, `C_Vehicle.cpp`, `C_Vehicle_kernel.cpp`,
//! `C_Vehicle_sounds.cpp`) into interactive gameplay ticking without touching
//! global state or leaking audio slots.
#![forbid(unsafe_code)]

mod audio_mixer;
mod bridge;
#[path = "mafia_music.rs"]
pub mod mafia_music;
mod sound_catalog;
#[path = "session_vehicle_audio_bridge/speech.rs"]
pub(crate) mod speech;
#[path = "session_vehicle_audio_bridge/streams.rs"]
mod streams;
mod vehicle_6dof;

#[cfg(test)]
#[path = "session_vehicle_audio_bridge/inline_tests.rs"]
pub(crate) mod tests;

pub use audio_mixer::{spatial_distance_gain, stereo_pan_gains, SpatialAudioSources};
pub use bridge::{
    release_gameplay_audio_bridge, sync_gameplay_audio, AudioCueInput, AudioCueSnapshot,
    AudioSyncReport, GameplayAudioSlot,
};
pub use sound_catalog::{
    compute_engine_gear_and_pitch, resolve_vehicle_sound_bank,
    resolve_vehicle_sound_bank_from_catalog, select_authentic_gameplay_sound_paths,
    select_authentic_gameplay_sound_paths_from_catalog, select_surface_footstep_paths_from_catalog,
    FootstepSurface, GameplaySoundPaths, SurfaceFootstepPaths, VehicleSoundBankPaths,
    VehicleSoundClass, WeaponSoundFamily, ENGINE_RPM_PITCH_MAX, ENGINE_RPM_PITCH_MIN,
    MAX_SPATIAL_VOICE_CHANNELS, SFX_CAR_DOOR_PATH, SFX_GUNSHOT_PATH, SFX_SIREN_PATH,
    VEHICLE_AUDIO_GEAR_THRESHOLDS_KMH,
};
pub use vehicle_6dof::{
    chassis_direction_and_roll, collect_car_wheel_frames, step_vehicle_drive,
    step_vehicle_drive_6dof, step_vehicle_drive_with_input, wheel_local_rotation_quat,
    CarWheelFrames, VehicleDrive6DofInput, VehicleDriveInput, VehicleDriveParams,
    VehicleDriveState, VehicleDriveStepOutput, AIRBORNE_LAUNCH_CLEARANCE_M, MAX_FORWARD_GEARS,
    ROLLOVER_FLIP_THRESHOLD_RAD, SKID_AUDIO_THRESHOLD, SURFACE_GRIP_ASPHALT, SURFACE_GRIP_COBBLE,
    SURFACE_GRIP_DIRT, SURFACE_GRIP_WET_MULTIPLIER,
};

use crate::combat_gameplay::GAMEITEM_COLT_1911;
use crate::runtime_audio::SoundId;
use audio_mixer::{
    AmbientWavBank, SpatialVoiceChannel, VehicleDrivingLayerBank, DEFAULT_MUSIC_VOLUME,
    DEFAULT_SFX_VOLUME,
};
use bridge::{BoundSoundSlot, BRIDGE_SOUND_HANDLE_BASE};
use sound_catalog::WEAPON_GUNSHOT_POOL_LEN;

// Test-only imports visible to `tests` via `use super::*;`.
#[cfg(test)]
use crate::combat_gameplay::{
    GAMEITEM_BASEBALL_BAT, GAMEITEM_COLT_DETECTIVE, GAMEITEM_MOSIN_NAGANT, GAMEITEM_PUMP_SHOTGUN,
    GAMEITEM_SAWED_OFF, GAMEITEM_SPRINGFIELD, GAMEITEM_SW_MODEL_27, GAMEITEM_THOMPSON_1928,
};
#[cfg(test)]
use crate::mission_load_session::MissionLoadSession;
#[cfg(test)]
use crate::runtime_audio::{PlaybackQuery, RuntimeAudio, SoundKind};
#[cfg(test)]
use crate::vehicle_owner::VehicleOwnerState;
#[cfg(test)]
use std::f32::consts::{SQRT_2, TAU};
#[cfg(test)]
use vehicle_6dof::{
    DEFAULT_IDLE_RPM, VEH_OFF_DRIVE_WHEEL_RADIUS, VEH_OFF_FRONT_AXLE_POS, VEH_OFF_GEAR_RATIOS,
    VEH_OFF_MASS, VEH_OFF_MAX_ROTATIONS, VEH_OFF_MAX_SPEED, VEH_OFF_MIN_ROTATIONS,
    VEH_OFF_NUM_GEARS, VEH_OFF_REAR_AXLE_POS, VEH_OFF_REVERSE_GEAR_RATIO, VEH_OFF_STEER_MAX_FAST,
    VEH_OFF_STEER_MAX_SLOW, VEH_OFF_TOP_GEAR_SPEED,
};
/// Persistent gameplay audio state and leak-tracked `RuntimeAudio` slot
/// bindings for engine loop, tire skid, horn, gear-shift, and rhythmic
/// footstep playback.
///
/// Every sound slot allocated via [`Self::attach_owned_sound_from_installation`]
/// or [`Self::attach_owned_sound_from_handle`] is recorded in `owned_sounds` and
/// released cleanly by [`release_gameplay_audio_bridge`], guaranteeing zero
/// leaks across all 44 `MissionOwnedCounts`.
#[derive(Clone, Debug, PartialEq)]
pub struct GameplayAudioBridge {
    /// Whether [`sync_gameplay_audio`] may discover already-loaded matching
    /// sounds in `session.audio()` as read-only borrowed slots.
    pub auto_discover_session_sounds: bool,
    /// Master volume multiplier for background `.ogg` soundtrack mixing (`0.0..=1.0`).
    pub music_volume: f32,
    /// Master volume multiplier for SFX, engine, horn, gunshot, siren, voiceover,
    /// and 3D spatial ambient audio (`0.0..=1.0`).
    pub sfx_volume: f32,
    /// Distance in meters to the nearest nearby traffic vehicle, if any.
    pub nearest_traffic_dist_m: Option<f32>,
    /// Distance in meters to the nearest nearby streetcar/tram, if any.
    pub nearest_tram_dist_m: Option<f32>,
    /// Distance in meters to an approaching pursuer vehicle, if any.
    pub pursuer_dist_m: Option<f32>,
    /// When `true`, a user car-radio override track is playing and
    /// `stage_script_streams` preserves `music_pcm` while no script `IShow`
    /// stream is playing. Cleared automatically when a script stream starts.
    pub radio_override_active: bool,
    engine_gain: f32,
    engine_pitch: f32,
    current_gear: u8,
    engine_rpm_pitch: f32,
    skid_gain: f32,
    horn_active: bool,
    last_in_car: bool,
    last_gear: i32,
    gear_shift_cooldown_s: f32,
    footstep_distance_m: f32,
    footstep_left_foot: bool,
    footstep_count: u64,
    listener_set: bool,
    next_bridge_handle: u32,
    engine_slot: Option<BoundSoundSlot>,
    skid_slot: Option<BoundSoundSlot>,
    horn_slot: Option<BoundSoundSlot>,
    gear_shift_slot: Option<BoundSoundSlot>,
    footstep_slot: Option<BoundSoundSlot>,
    gunshot_slot: Option<BoundSoundSlot>,
    car_door_slot: Option<BoundSoundSlot>,
    siren_slot: Option<BoundSoundSlot>,
    glass_shatter_slot: Option<BoundSoundSlot>,
    vehicle_explosion_slot: Option<BoundSoundSlot>,
    reload_slot: Option<BoundSoundSlot>,
    car_crash_slot: Option<BoundSoundSlot>,
    tire_puncture_slot: Option<BoundSoundSlot>,
    ignition_slot: Option<BoundSoundSlot>,
    weapon_gunshot_slots: [Option<BoundSoundSlot>; WEAPON_GUNSHOT_POOL_LEN],
    surface_footstep_slots: [Vec<BoundSoundSlot>; FootstepSurface::COUNT],
    footstep_surface: FootstepSurface,
    player_vehicle_model: String,
    player_vehicle_sound_class: VehicleSoundClass,
    pending_vehicle_bank_reload: bool,
    tire_punctured: bool,
    pending_ignition: bool,
    driving_wind_gain: f32,
    driving_decel_gain: f32,
    driving_reverse_gain: f32,
    driving_reverse_pitch: f32,
    driving_puncture_gain: f32,
    ignition_triggered_this_frame: bool,
    pending_gunshot: bool,
    pending_gunshot_item_id: u16,
    active_gunshot_item_id: u16,
    pending_car_door: bool,
    pending_glass_shatter: bool,
    pending_reload: bool,
    pending_car_crash_intensity: Option<f32>,
    siren_active: bool,
    music_pcm: Vec<f32>,
    music_cursor: usize,
    music_gain: f32,
    music_track: Option<String>,
    streams: streams::StreamAudio,
    voice_pcm: Vec<f32>,
    voice_cursor: usize,
    voice_gain: f32,
    voice_world_pos: Option<[f32; 3]>,
    voice_use_spatial_source_pos: bool,
    voice_age_seq: u64,
    next_voice_seq: u64,
    spatial_voices: Vec<SpatialVoiceChannel>,
    speech: Option<speech::SpeechPlayback>,
    ambient_wavs: AmbientWavBank,
    vehicle_layers: VehicleDrivingLayerBank,
    spatial_sample_index: u64,
    spatial_sources: SpatialAudioSources,
    explosion_boom_pos: Option<[f32; 3]>,
    explosion_boom_remaining_samples: u32,
    explosion_boom_elapsed_samples: u32,
    owned_sounds: Vec<SoundId>,
}

impl Default for GameplayAudioBridge {
    fn default() -> Self {
        Self {
            auto_discover_session_sounds: true,
            music_volume: DEFAULT_MUSIC_VOLUME,
            sfx_volume: DEFAULT_SFX_VOLUME,
            nearest_traffic_dist_m: None,
            nearest_tram_dist_m: None,
            pursuer_dist_m: None,
            radio_override_active: false,
            engine_gain: 0.0,
            engine_pitch: ENGINE_RPM_PITCH_MIN,
            current_gear: 1,
            engine_rpm_pitch: ENGINE_RPM_PITCH_MIN,
            skid_gain: 0.0,
            horn_active: false,
            last_in_car: false,
            last_gear: 0,
            gear_shift_cooldown_s: 0.0,
            footstep_distance_m: 0.0,
            footstep_left_foot: false,
            footstep_count: 0,
            listener_set: false,
            next_bridge_handle: BRIDGE_SOUND_HANDLE_BASE,
            engine_slot: None,
            skid_slot: None,
            horn_slot: None,
            gear_shift_slot: None,
            footstep_slot: None,
            gunshot_slot: None,
            car_door_slot: None,
            siren_slot: None,
            glass_shatter_slot: None,
            vehicle_explosion_slot: None,
            reload_slot: None,
            car_crash_slot: None,
            tire_puncture_slot: None,
            ignition_slot: None,
            weapon_gunshot_slots: [None, None, None, None, None],
            surface_footstep_slots: [Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            footstep_surface: FootstepSurface::default(),
            player_vehicle_model: String::new(),
            player_vehicle_sound_class: VehicleSoundClass::default(),
            pending_vehicle_bank_reload: false,
            tire_punctured: false,
            pending_ignition: false,
            driving_wind_gain: 0.0,
            driving_decel_gain: 0.0,
            driving_reverse_gain: 0.0,
            driving_reverse_pitch: 1.0,
            driving_puncture_gain: 0.0,
            ignition_triggered_this_frame: false,
            pending_gunshot: false,
            pending_gunshot_item_id: GAMEITEM_COLT_1911,
            active_gunshot_item_id: GAMEITEM_COLT_1911,
            pending_car_door: false,
            pending_glass_shatter: false,
            pending_reload: false,
            pending_car_crash_intensity: None,
            siren_active: false,
            music_pcm: Vec::new(),
            music_cursor: 0,
            music_gain: 0.0,
            music_track: None,
            streams: streams::StreamAudio::default(),
            voice_pcm: Vec::new(),
            voice_cursor: 0,
            voice_gain: 0.0,
            voice_world_pos: None,
            voice_use_spatial_source_pos: true,
            voice_age_seq: 0,
            next_voice_seq: 1,
            spatial_voices: Vec::new(),
            speech: None,
            ambient_wavs: AmbientWavBank::default(),
            vehicle_layers: VehicleDrivingLayerBank::default(),
            spatial_sample_index: 0,
            spatial_sources: SpatialAudioSources::default(),
            explosion_boom_pos: None,
            explosion_boom_remaining_samples: 0,
            explosion_boom_elapsed_samples: 0,
            owned_sounds: Vec::new(),
        }
    }
}
