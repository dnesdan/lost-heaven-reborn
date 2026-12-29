//! RuntimeAudio slot binding, gameplay audio cue evaluation, and session audio sync/teardown.
#![forbid(unsafe_code)]

use super::sound_catalog::{
    engine_target_pitch_for_gear, resolve_vehicle_sound_bank,
    resolve_vehicle_sound_bank_from_catalog, select_authentic_gameplay_sound_paths_from_catalog,
    select_surface_footstep_paths_from_catalog, select_weapon_gunshot_paths_from_catalog,
    FootstepSurface, VehicleSoundClass, WeaponSoundFamily, ENGINE_RPM_PITCH_MAX,
    ENGINE_RPM_PITCH_MIN, SFX_CAR_DOOR_PATH, SFX_GUNSHOT_PATH, SFX_SIREN_PATH,
    VEHICLE_AUDIO_GEAR_THRESHOLDS_KMH,
};
use super::vehicle_6dof::{
    clamp01, flush_normal, move_toward, sanitize_direction, SKID_AUDIO_THRESHOLD,
};
use super::GameplayAudioBridge;
use crate::combat_gameplay::GAMEITEM_COLT_1911;
use crate::frame_transform::{frm_wmat_valid, FrameKind};
use crate::mission_load_session::MissionLoadSession;
use crate::runtime_audio::{PlaybackQuery, RuntimeAudio, SoundId, SoundKind};
/// Dedicated high handle base for bridge-owned `RuntimeAudio` slots (disjoint
/// from `ModelArena` frame keys and legacy vehicle handles).
pub(super) const BRIDGE_SOUND_HANDLE_BASE: u32 = 0x7f00_0001;

const BRIDGE_SOUND_HANDLE_LIMIT: u32 = 0x7f00_0100;

/// On-foot walk stride length in meters (~3.33 steps/sec at 2.6 m/s).
const FOOTSTEP_WALK_STRIDE_M: f32 = 0.78;

/// On-foot sprint stride length in meters (~4.64 steps/sec at 5.2 m/s).
const FOOTSTEP_SPRINT_STRIDE_M: f32 = 1.12;

const FOOTSTEP_WALK_REF_SPEED_MPS: f32 = 2.6;

const FOOTSTEP_SPRINT_REF_SPEED_MPS: f32 = 5.2;

const FOOTSTEP_MIN_SPEED_MPS: f32 = 0.25;

/// Logical gameplay audio cue channels managed by [`GameplayAudioBridge`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameplayAudioSlot {
    Engine,
    Skid,
    Horn,
    GearShift,
    Footstep,
    Gunshot,
    CarDoor,
    Siren,
    GlassShatter,
    VehicleExplosion,
    Reload,
    CarCrash,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct BoundSoundSlot {
    pub(super) id: SoundId,
    pub(super) handle: u32,
    pub(super) owned: bool,
}

/// Per-frame gameplay state fed into [`sync_gameplay_audio`] and
/// [`GameplayAudioBridge::evaluate_cues`].
#[derive(Clone, Debug, PartialEq)]
pub struct AudioCueInput {
    pub dt_s: f32,
    pub in_car: bool,
    pub engine_running: bool,
    pub car_speed_mps: f32,
    pub car_gear: i32,
    pub car_rpm_norm: f32,
    pub engine_load: f32,
    pub clutch_engagement: f32,
    pub just_shifted: bool,
    pub skid_intensity: f32,
    pub brake_input: f32,
    pub handbrake: bool,
    pub horn_pressed: bool,
    pub on_foot_speed_mps: f32,
    pub player_pos: [f32; 3],
    pub player_velocity: [f32; 3],
    pub camera_pos: [f32; 3],
    pub camera_target: [f32; 3],
    pub master_volume: f32,
}

impl Default for AudioCueInput {
    fn default() -> Self {
        Self {
            dt_s: 1.0 / 60.0,
            in_car: false,
            engine_running: true,
            car_speed_mps: 0.0,
            car_gear: 0,
            car_rpm_norm: 0.0,
            engine_load: 0.0,
            clutch_engagement: 1.0,
            just_shifted: false,
            skid_intensity: 0.0,
            brake_input: 0.0,
            handbrake: false,
            horn_pressed: false,
            on_foot_speed_mps: 0.0,
            player_pos: [0.0; 3],
            player_velocity: [0.0; 3],
            camera_pos: [0.0; 3],
            camera_target: [0.0, 0.0, 1.0],
            master_volume: 1.0,
        }
    }
}

/// Evaluated live audio parameters for the current frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AudioCueSnapshot {
    pub engine_active: bool,
    pub engine_pitch: f32,
    pub engine_gain: f32,
    pub skid_active: bool,
    pub skid_pitch: f32,
    pub skid_gain: f32,
    pub horn_active: bool,
    pub horn_started: bool,
    pub horn_stopped: bool,
    pub horn_gain: f32,
    pub gear_shift_triggered: bool,
    pub gear_shift_gain: f32,
    pub footstep_triggered: bool,
    pub footstep_left_foot: bool,
    pub footstep_phase: f32,
    pub footstep_pitch: f32,
    pub footstep_gain: f32,
    pub gunshot_triggered: bool,
    pub gunshot_gain: f32,
    pub gunshot_pitch: f32,
    pub car_door_triggered: bool,
    pub car_door_gain: f32,
    pub siren_active: bool,
    pub siren_gain: f32,
    pub glass_shatter_triggered: bool,
    pub glass_shatter_gain: f32,
    pub reload_triggered: bool,
    pub reload_gain: f32,
    pub car_crash_triggered: bool,
    pub car_crash_gain: f32,
}

/// Observable result of [`sync_gameplay_audio`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AudioSyncReport {
    pub cues: AudioCueSnapshot,
    pub listener_pos: [f32; 3],
    pub listener_right: [f32; 3],
    pub listener_sector: Option<u32>,
    pub listener_updated: bool,
    pub engine_synced: bool,
    pub skid_synced: bool,
    pub horn_synced: bool,
    pub gear_shift_synced: bool,
    pub footstep_synced: bool,
    pub gunshot_synced: bool,
    pub car_door_synced: bool,
    pub siren_synced: bool,
    pub glass_shatter_synced: bool,
    pub reload_synced: bool,
    pub car_crash_synced: bool,
    /// Position consumed from the session when a vehicle blast was played.
    pub vehicle_explosion_pos: Option<[f32; 3]>,
}

fn classify_source_name(name: &str) -> Option<GameplayAudioSlot> {
    let lower = name.to_ascii_lowercase();
    let base = lower.rsplit('/').next().unwrap_or(lower.as_str());
    if base.contains("klakson") || base.contains("horn") {
        Some(GameplayAudioSlot::Horn)
    } else if base.contains("siren") {
        Some(GameplayAudioSlot::Siren)
    } else if base.contains("reload") || base == "colt_r.wav" || base == "r_colt.wav" {
        Some(GameplayAudioSlot::Reload)
    } else if base.contains("crash") || base.starts_with("c1_") || base.starts_with("c2_") {
        Some(GameplayAudioSlot::CarCrash)
    } else if base.contains("colt") || base.contains("revolver") || base.contains("gunshot") {
        Some(GameplayAudioSlot::Gunshot)
    } else if base.contains("t-door") || base.contains("cardoor") || base.starts_with("door0") {
        Some(GameplayAudioSlot::CarDoor)
    } else if base.contains("glass")
        || base.contains("sklo")
        || base.contains("window")
        || base.contains("okno")
    {
        Some(GameplayAudioSlot::GlassShatter)
    } else if base.contains("pneu")
        || base.contains("slip")
        || base.contains("skid")
        || base.contains("smyk")
        || base.contains("brzd")
    {
        Some(GameplayAudioSlot::Skid)
    } else if base.contains("gear") || base.contains("razen") || base.contains("shift") {
        Some(GameplayAudioSlot::GearShift)
    } else if base.contains("foot")
        || base.contains("step")
        || base.contains("krok")
        || base.contains("walk")
        || base.starts_with("c_conc")
        || base.starts_with("t_conc")
        || base.starts_with("b_conc")
    {
        Some(GameplayAudioSlot::Footstep)
    } else if base.starts_with("fordt_")
        || base.starts_with("forda_")
        || base.starts_with("fordv8_")
        || base.starts_with("chev6_")
        || base.contains("motor")
        || base.contains("engine")
        || base.contains("mot_")
        || base.contains("idle")
    {
        Some(GameplayAudioSlot::Engine)
    } else {
        None
    }
}

fn discover_existing_session_sounds(audio: &RuntimeAudio, bridge: &mut GameplayAudioBridge) {
    if !bridge.auto_discover_session_sounds {
        return;
    }
    let all_bound = bridge.engine_slot.is_some()
        && bridge.skid_slot.is_some()
        && bridge.horn_slot.is_some()
        && bridge.gear_shift_slot.is_some()
        && bridge.footstep_slot.is_some()
        && bridge.gunshot_slot.is_some()
        && bridge.car_door_slot.is_some()
        && bridge.siren_slot.is_some()
        && bridge.glass_shatter_slot.is_some()
        && bridge.reload_slot.is_some()
        && bridge.car_crash_slot.is_some();
    if all_bound {
        return;
    }
    let Ok(handles) = audio.sound_handles() else {
        return;
    };
    for handle in handles {
        let Ok(state) = audio.sound(handle) else {
            continue;
        };
        let Some(source) = state.source.as_ref() else {
            continue;
        };
        let Some(slot) = classify_source_name(&source.name) else {
            continue;
        };
        if bridge.slot_ref(slot).is_some() {
            continue;
        }
        if let Ok(id) = audio.sound_id_from_handle(handle) {
            // Never claim a handle that is already tracked as bridge-owned under another slot.
            if bridge.owned_sounds.contains(&id) {
                continue;
            }
            *bridge.slot_mut(slot) = Some(BoundSoundSlot {
                id,
                handle,
                owned: false,
            });
        }
    }
}

fn resolve_listener_pose(
    session: &MissionLoadSession,
    report: &AudioCueInput,
) -> ([f32; 3], [f32; 3], Option<u32>) {
    let mut sector = None;
    let arena = session.arena();
    if let Ok(Some(scene_key)) = session.scene() {
        if let Ok(primary) = arena.scene_primary_sector(scene_key) {
            sector = Some(primary.frame().0);
        }
        if let Ok(Some(cam_key)) = arena.scene_active_camera(scene_key) {
            let cam_frame = cam_key.frame();
            if let Ok(links) = arena.links(cam_frame) {
                if let Some(parent) = links.parent {
                    if let Ok(parent_state) = arena.state(parent) {
                        if parent_state.kind == FrameKind::Sector {
                            sector = Some(parent.0);
                        }
                    }
                }
            }
            if let Ok(cam_state) = arena.state(cam_frame) {
                let mat = if frm_wmat_valid(cam_state.flags) {
                    &cam_state.world
                } else {
                    &cam_state.local
                };
                let pos = [
                    flush_normal(mat.elements[12]),
                    flush_normal(mat.elements[13]),
                    flush_normal(mat.elements[14]),
                ];
                let right_raw = [mat.elements[0], mat.elements[1], mat.elements[2]];
                let r_sq = right_raw[0] * right_raw[0]
                    + right_raw[1] * right_raw[1]
                    + right_raw[2] * right_raw[2];
                if r_sq.is_finite() && r_sq > 1e-6 {
                    let inv = 1.0 / r_sq.sqrt();
                    let right = [
                        flush_normal(right_raw[0] * inv),
                        flush_normal(right_raw[1] * inv),
                        flush_normal(right_raw[2] * inv),
                    ];
                    return (pos, right, sector);
                }
            }
        }
    }

    // Fallback: compute listener right vector from `report.camera_pos` -> `report.camera_target`.
    let cam_pos = [
        flush_normal(report.camera_pos[0]),
        flush_normal(report.camera_pos[1]),
        flush_normal(report.camera_pos[2]),
    ];
    let fwd = sanitize_direction([
        report.camera_target[0] - cam_pos[0],
        report.camera_target[1] - cam_pos[1],
        report.camera_target[2] - cam_pos[2],
    ]);
    // Left-handed LS3DF: right = up (0, 1, 0) x forward = (fwd.z, 0, -fwd.x).
    let right = sanitize_direction([fwd[2], 0.0, -fwd[0]]);
    (cam_pos, right, sector)
}

fn sync_continuous_slot(
    audio: &RuntimeAudio,
    slot: &mut Option<BoundSoundSlot>,
    active: bool,
    gain: f32,
    pitch: Option<f32>,
    pos: [f32; 3],
    vel: [f32; 3],
) -> bool {
    let Some(bound) = slot.as_ref() else {
        return false;
    };
    if audio.sound_id_from_handle(bound.handle).ok().as_ref() != Some(&bound.id) {
        if !bound.owned {
            *slot = None;
        }
        return false;
    }

    let pos_clean = [
        flush_normal(pos[0]),
        flush_normal(pos[1]),
        flush_normal(pos[2]),
    ];
    let vel_clean = [
        flush_normal(vel[0]),
        flush_normal(vel[1]),
        flush_normal(vel[2]),
    ];
    let _ = audio.set_position(bound.handle, pos_clean, [0.0, 0.0, 1.0]);
    let _ = audio.set_velocity(bound.handle, vel_clean);

    if let Some(freq) = pitch {
        let clamped_freq = if freq.is_finite() {
            freq.clamp(0.25, 3.0)
        } else {
            1.0
        };
        let _ = audio.set_sound_frequency(&bound.id, clamped_freq);
    }
    let _ = audio.set_sound_volume(&bound.id, clamp01(gain));

    if active {
        let is_playing = audio
            .sound_is_playing(&bound.id, PlaybackQuery::Logical)
            .unwrap_or(false);
        if !is_playing {
            let _ = audio.set_sound_looping(&bound.id, true);
            let _ = audio.set_sound_playback(&bound.id, true, true);
        } else {
            let _ = audio.update_sound(&bound.id);
        }
    } else {
        let is_playing = audio
            .sound_is_playing(&bound.id, PlaybackQuery::Logical)
            .unwrap_or(false);
        if is_playing {
            let _ = audio.set_sound_playback(&bound.id, false, true);
        }
    }
    true
}

fn sync_oneshot_slot(
    audio: &RuntimeAudio,
    slot: &mut Option<BoundSoundSlot>,
    triggered: bool,
    gain: f32,
    pitch: Option<f32>,
    pos: [f32; 3],
) -> bool {
    let Some(bound) = slot.as_ref() else {
        return false;
    };
    if audio.sound_id_from_handle(bound.handle).ok().as_ref() != Some(&bound.id) {
        if !bound.owned {
            *slot = None;
        }
        return false;
    }
    if !triggered {
        return false;
    }

    let pos_clean = [
        flush_normal(pos[0]),
        flush_normal(pos[1]),
        flush_normal(pos[2]),
    ];
    let _ = audio.set_position(bound.handle, pos_clean, [0.0, 0.0, 1.0]);
    if let Some(freq) = pitch {
        let clamped_freq = if freq.is_finite() {
            freq.clamp(0.25, 3.0)
        } else {
            1.0
        };
        let _ = audio.set_sound_frequency(&bound.id, clamped_freq);
    }
    let _ = audio.set_sound_volume(&bound.id, clamp01(gain));
    let _ = audio.set_sound_looping(&bound.id, false);
    let _ = audio.seek_sound_ms(&bound.id, 0);
    let _ = audio.set_sound_playback(&bound.id, true, true);
    true
}

/// Synchronize live gameplay audio against `session`'s [`RuntimeAudio`]:
/// 1. Evaluates engine pitch/gain, brake/skid, horn, gear-shift, and footstep cues.
/// 2. Updates `RuntimeAudio` listener pose from the active scene camera (or
///    `report.camera_pos`/`camera_target` fallback).
/// 3. Modulates any bound or already-loaded car/footstep sound sources in
///    `session` WITHOUT allocating untracked/leaked sounds.
pub fn sync_gameplay_audio(
    session: &mut MissionLoadSession,
    bridge: &mut GameplayAudioBridge,
    report: &AudioCueInput,
) -> Result<AudioSyncReport, String> {
    let cues = if session.gameplay_tick_state().player_vehicle_disabled() {
        bridge.evaluate_cues(&AudioCueInput {
            engine_running: false,
            horn_pressed: false,
            ..report.clone()
        })
    } else {
        bridge.evaluate_cues(report)
    };
    let (listener_pos, listener_right, listener_sector) = resolve_listener_pose(session, report);

    // Both the session and the interactive host synchronize this listener.
    // Only the bridge with the explicit explosion slot owns the event.
    let vehicle_explosion = bridge
        .vehicle_explosion_slot
        .as_ref()
        .and_then(|_| session.take_vehicle_explosion_audio_trigger());
    let audio = session.audio();
    audio
        .set_listener(listener_pos, listener_right, listener_sector)
        .map_err(|error| format!("sync_gameplay_audio set_listener: {error}"))?;
    let _ = audio.set_listener_velocity(report.player_velocity);
    bridge.listener_set = true;

    discover_existing_session_sounds(audio, bridge);
    bridge.apply_pending_vehicle_bank_swap(audio);

    let engine_synced = sync_continuous_slot(
        audio,
        &mut bridge.engine_slot,
        cues.engine_active,
        cues.engine_gain,
        Some(cues.engine_pitch),
        report.player_pos,
        report.player_velocity,
    );
    let skid_synced = sync_continuous_slot(
        audio,
        &mut bridge.skid_slot,
        cues.skid_active,
        cues.skid_gain,
        Some(cues.skid_pitch),
        report.player_pos,
        report.player_velocity,
    );
    let horn_synced = sync_continuous_slot(
        audio,
        &mut bridge.horn_slot,
        cues.horn_active,
        cues.horn_gain,
        None,
        report.player_pos,
        report.player_velocity,
    );
    let gear_shift_synced = sync_oneshot_slot(
        audio,
        &mut bridge.gear_shift_slot,
        cues.gear_shift_triggered,
        cues.gear_shift_gain,
        None,
        report.player_pos,
    );
    let footstep_synced = {
        let surface_idx = bridge.footstep_surface.index();
        let variant_count = bridge.surface_footstep_slots[surface_idx].len();
        if surface_idx != FootstepSurface::AsphaltConcrete.index() && variant_count > 0 {
            let pick = (bridge.footstep_count as usize) % variant_count;
            let mut chosen = Some(bridge.surface_footstep_slots[surface_idx][pick].clone());
            sync_oneshot_slot(
                audio,
                &mut chosen,
                cues.footstep_triggered,
                cues.footstep_gain,
                Some(cues.footstep_pitch),
                report.player_pos,
            )
        } else if surface_idx == FootstepSurface::AsphaltConcrete.index() && variant_count > 0 {
            let total_variants = variant_count + usize::from(bridge.footstep_slot.is_some());
            let pick = (bridge.footstep_count as usize) % total_variants.max(1);
            if pick == 0 && bridge.footstep_slot.is_some() {
                sync_oneshot_slot(
                    audio,
                    &mut bridge.footstep_slot,
                    cues.footstep_triggered,
                    cues.footstep_gain,
                    Some(cues.footstep_pitch),
                    report.player_pos,
                )
            } else {
                let extra_idx = pick.saturating_sub(usize::from(bridge.footstep_slot.is_some()))
                    % variant_count;
                let mut chosen =
                    Some(bridge.surface_footstep_slots[surface_idx][extra_idx].clone());
                sync_oneshot_slot(
                    audio,
                    &mut chosen,
                    cues.footstep_triggered,
                    cues.footstep_gain,
                    Some(cues.footstep_pitch),
                    report.player_pos,
                )
            }
        } else {
            // Safe fallback to concrete `footstep_slot` when a surface pool is absent.
            sync_oneshot_slot(
                audio,
                &mut bridge.footstep_slot,
                cues.footstep_triggered,
                cues.footstep_gain,
                Some(cues.footstep_pitch),
                report.player_pos,
            )
        }
    };
    let puncture_pitch =
        (0.75 + (report.car_speed_mps.abs() / 25.0).clamp(0.0, 1.0) * 0.60).clamp(0.75, 1.45);
    let _ = sync_continuous_slot(
        audio,
        &mut bridge.tire_puncture_slot,
        bridge.driving_puncture_gain > 0.01,
        bridge.driving_puncture_gain,
        Some(puncture_pitch),
        report.player_pos,
        report.player_velocity,
    );
    let _ = sync_oneshot_slot(
        audio,
        &mut bridge.ignition_slot,
        bridge.ignition_triggered_this_frame,
        clamp01(report.master_volume) * clamp01(bridge.sfx_volume) * 0.85,
        None,
        report.player_pos,
    );
    let gunshot_pos = bridge
        .spatial_sources
        .gunshot_pos
        .unwrap_or(report.player_pos);
    let gunshot_family = WeaponSoundFamily::from_item_id(bridge.active_gunshot_item_id);
    let use_dedicated_weapon_slot = gunshot_family
        .pool_index()
        .is_some_and(|idx| bridge.weapon_gunshot_slots[idx].is_some());
    let gunshot_synced = if use_dedicated_weapon_slot {
        let slot = bridge
            .weapon_slot_mut(gunshot_family)
            .expect("pooled weapon family has slot");
        sync_oneshot_slot(
            audio,
            slot,
            cues.gunshot_triggered,
            cues.gunshot_gain,
            Some(cues.gunshot_pitch),
            gunshot_pos,
        )
    } else {
        sync_oneshot_slot(
            audio,
            &mut bridge.gunshot_slot,
            cues.gunshot_triggered,
            cues.gunshot_gain,
            Some(cues.gunshot_pitch),
            gunshot_pos,
        )
    };
    let car_door_synced = sync_oneshot_slot(
        audio,
        &mut bridge.car_door_slot,
        cues.car_door_triggered,
        cues.car_door_gain,
        None,
        report.player_pos,
    );
    let siren_pos = bridge
        .spatial_sources
        .siren_pos
        .unwrap_or(report.player_pos);
    let siren_synced = sync_continuous_slot(
        audio,
        &mut bridge.siren_slot,
        cues.siren_active,
        cues.siren_gain,
        None,
        siren_pos,
        report.player_velocity,
    );
    let glass_shatter_synced = sync_oneshot_slot(
        audio,
        &mut bridge.glass_shatter_slot,
        cues.glass_shatter_triggered,
        cues.glass_shatter_gain,
        None,
        report.player_pos,
    );
    let reload_synced = sync_oneshot_slot(
        audio,
        &mut bridge.reload_slot,
        cues.reload_triggered,
        cues.reload_gain,
        None,
        report.player_pos,
    );
    let car_crash_synced = sync_oneshot_slot(
        audio,
        &mut bridge.car_crash_slot,
        cues.car_crash_triggered,
        cues.car_crash_gain,
        None,
        report.player_pos,
    );
    let vehicle_explosion_pos = vehicle_explosion.filter(|&pos| {
        sync_oneshot_slot(
            audio,
            &mut bridge.vehicle_explosion_slot,
            true,
            clamp01(report.master_volume) * clamp01(bridge.sfx_volume),
            None,
            pos,
        )
    });

    Ok(AudioSyncReport {
        cues,
        listener_pos,
        listener_right,
        listener_sector,
        listener_updated: true,
        engine_synced,
        skid_synced,
        horn_synced,
        gear_shift_synced,
        footstep_synced,
        gunshot_synced,
        car_door_synced,
        siren_synced,
        glass_shatter_synced,
        reload_synced,
        car_crash_synced,
        vehicle_explosion_pos,
    })
}

/// Zero-leak teardown for [`GameplayAudioBridge`]:
/// - Silences any borrowed scene/car sound slots without double-releasing them.
/// - Stops and releases every bridge-owned `RuntimeAudio` sound slot.
/// - Clears the `RuntimeAudio` listener pose if set by the bridge.
/// - Resets `bridge` to its clean default state, preserving 0 leaks across all
///   44 `MissionOwnedCounts`.
pub fn release_gameplay_audio_bridge(
    session: &mut MissionLoadSession,
    bridge: &mut GameplayAudioBridge,
) -> Result<(), String> {
    let audio = session.audio();

    // 1. Silence borrowed slots cleanly (never release externally-owned sounds).
    for slot_opt in [
        &mut bridge.engine_slot,
        &mut bridge.skid_slot,
        &mut bridge.horn_slot,
        &mut bridge.gear_shift_slot,
        &mut bridge.footstep_slot,
        &mut bridge.gunshot_slot,
        &mut bridge.car_door_slot,
        &mut bridge.siren_slot,
        &mut bridge.glass_shatter_slot,
        &mut bridge.vehicle_explosion_slot,
        &mut bridge.reload_slot,
        &mut bridge.car_crash_slot,
        &mut bridge.tire_puncture_slot,
        &mut bridge.ignition_slot,
    ] {
        if let Some(bound) = slot_opt.take() {
            if !bound.owned && audio.owns(bound.handle) {
                let _ = audio.set_sound_playback(&bound.id, false, true);
            }
        }
    }
    for slot_opt in &mut bridge.weapon_gunshot_slots {
        if let Some(bound) = slot_opt.take() {
            if !bound.owned && audio.owns(bound.handle) {
                let _ = audio.set_sound_playback(&bound.id, false, true);
            }
        }
    }
    for surface_slots in &mut bridge.surface_footstep_slots {
        for bound in surface_slots.drain(..) {
            if !bound.owned && audio.owns(bound.handle) {
                let _ = audio.set_sound_playback(&bound.id, false, true);
            }
        }
    }

    // 2. Release every bridge-owned sound handle from `RuntimeAudio`.
    let mut remaining_owned = Vec::new();
    let mut first_error: Option<String> = None;
    for id in bridge.owned_sounds.drain(..) {
        let _ = audio.set_sound_playback(&id, false, false);
        match audio.release_sound(&id) {
            Ok(()) => {}
            Err(error) => {
                // Stale identity means another teardown already released it.
                if !error.0.contains("stale sound identity") {
                    if first_error.is_none() {
                        first_error = Some(format!("release_gameplay_audio_bridge sound: {error}"));
                    }
                    remaining_owned.push(id);
                }
            }
        }
    }
    bridge.owned_sounds = remaining_owned;

    // 3. Clear listener pose if the bridge set it, and drop buffered voice/music PCM.
    bridge.clear_voice();
    bridge.clear_music();
    if bridge.listener_set {
        audio
            .clear_listener()
            .map_err(|error| format!("release_gameplay_audio_bridge clear_listener: {error}"))?;
        bridge.listener_set = false;
    }

    if let Some(error) = first_error {
        return Err(error);
    }

    *bridge = GameplayAudioBridge::default();
    Ok(())
}

impl GameplayAudioBridge {
    /// Switch the player's active vehicle model name so engine sound banks and
    /// driving layers (decel/reverse/pitch character) adapt dynamically when
    /// Tommy enters a different car. The next [`sync_gameplay_audio`] call
    /// performs the zero-leak `RuntimeAudio` engine slot swap automatically.
    pub fn set_player_vehicle_model(&mut self, model_name: &str) {
        let trimmed = model_name.trim();
        let next_class = VehicleSoundClass::from_model_name(trimmed);
        let changed = !self.player_vehicle_model.eq_ignore_ascii_case(trimmed)
            || self.player_vehicle_sound_class != next_class;
        self.player_vehicle_model = trimmed.to_string();
        if changed {
            self.player_vehicle_sound_class = next_class;
            self.pending_vehicle_bank_reload = true;
            if let Some(decel) = self.vehicle_layers.cached_decel_pcm.get(&next_class) {
                self.vehicle_layers.decel_pcm = decel.clone();
                self.vehicle_layers.decel_cursor = 0;
            }
            if let Some(rev) = self.vehicle_layers.cached_reverse_pcm.get(&next_class) {
                self.vehicle_layers.reverse_pcm = rev.clone();
                self.vehicle_layers.reverse_cursor = 0.0;
            }
        }
    }

    /// Active player vehicle model identifier set via [`Self::set_player_vehicle_model`].
    pub fn player_vehicle_model(&self) -> &str {
        &self.player_vehicle_model
    }

    /// Resolved [`VehicleSoundClass`] for the active player vehicle.
    pub fn player_vehicle_sound_class(&self) -> VehicleSoundClass {
        self.player_vehicle_sound_class
    }

    /// Immediately switch the active player vehicle sound bank against `audio`
    /// and `installation` with guaranteed zero-leak slot replacement.
    pub fn switch_player_vehicle_model_from_installation(
        &mut self,
        audio: &RuntimeAudio,
        installation: &lhr_assets::Installation,
        model_name: &str,
    ) -> Result<bool, String> {
        self.set_player_vehicle_model(model_name);
        let bank = resolve_vehicle_sound_bank(model_name, installation);
        let mut swapped = false;
        if let Some(idle_path) = bank.idle.as_deref() {
            swapped = self.attach_owned_sound_from_installation(
                GameplayAudioSlot::Engine,
                audio,
                installation,
                idle_path,
            )?;
        }
        if let Some(decel_path) = bank.decel.as_deref() {
            if let Ok(Some(pcm)) =
                Self::decode_installation_wav_stereo_f32_bounded(installation, decel_path, 6.0)
            {
                self.vehicle_layers.decel_pcm = pcm;
                self.vehicle_layers.decel_cursor = 0;
            }
        }
        if let Some(rev_path) = bank.reverse.as_deref() {
            if let Ok(Some(pcm)) =
                Self::decode_installation_wav_stereo_f32_bounded(installation, rev_path, 6.0)
            {
                self.vehicle_layers.reverse_pcm = pcm;
                self.vehicle_layers.reverse_cursor = 0.0;
            }
        }
        if let Some(wind_path) = bank.wind_road.as_deref() {
            if self.vehicle_layers.wind_road_pcm.is_empty() {
                if let Ok(Some(pcm)) =
                    Self::decode_installation_wav_stereo_f32_bounded(installation, wind_path, 6.0)
                {
                    self.vehicle_layers.wind_road_pcm = pcm;
                    self.vehicle_layers.wind_road_cursor = 0;
                }
            }
        }
        self.pending_vehicle_bank_reload = false;
        Ok(swapped)
    }

    /// Set the active ground surface material for on-foot footsteps.
    pub fn set_footstep_surface(&mut self, surface: FootstepSurface) {
        self.footstep_surface = surface;
    }

    /// Current active [`FootstepSurface`] used for footstep cue selection.
    pub fn footstep_surface(&self) -> FootstepSurface {
        self.footstep_surface
    }

    /// Whether a dedicated `RuntimeAudio` footstep WAV pool is bound for `surface`.
    pub fn has_footstep_surface_slot(&self, surface: FootstepSurface) -> bool {
        if !self.surface_footstep_slots[surface.index()].is_empty() {
            return true;
        }
        surface == FootstepSurface::AsphaltConcrete && self.footstep_slot.is_some()
    }

    /// Enable or disable the rolling tire-puncture (`pneu_punc.wav`) cue layer.
    pub fn set_tire_punctured(&mut self, punctured: bool) {
        self.tire_punctured = punctured;
    }

    /// Queue a one-shot engine ignition/starter cue (`*_on.wav`).
    pub fn trigger_ignition(&mut self) {
        self.pending_ignition = true;
    }

    /// Current subtle speed-scaled wind/road rush gain (`0.0..=1.0`).
    pub fn driving_wind_gain(&self) -> f32 {
        self.driving_wind_gain
    }

    /// Current off-throttle deceleration layer gain (`0.0..=1.0`).
    pub fn driving_decel_gain(&self) -> f32 {
        self.driving_decel_gain
    }

    /// Current reverse gear whine gain (`0.0..=1.0`).
    pub fn driving_reverse_gain(&self) -> f32 {
        self.driving_reverse_gain
    }

    fn apply_pending_vehicle_bank_swap(&mut self, audio: &RuntimeAudio) {
        if !self.pending_vehicle_bank_reload {
            return;
        }
        self.pending_vehicle_bank_reload = false;
        let class = self.player_vehicle_sound_class;
        let Some((path, wav_bytes)) = self
            .vehicle_layers
            .cached_engine_wavs
            .get(&class)
            .or_else(|| {
                self.vehicle_layers
                    .cached_engine_wavs
                    .get(&VehicleSoundClass::BoltModelT)
            })
            .cloned()
        else {
            return;
        };
        let Ok(handle) = self.allocate_bridge_handle(audio) else {
            return;
        };
        if audio.create_sound_at(handle).is_err() {
            return;
        }
        let Ok(id) = audio.sound_id_from_handle(handle) else {
            return;
        };
        let opened = matches!(audio.open_wav_bytes(handle, &path, &wav_bytes), Ok(true));
        if !opened {
            let _ = audio.release_sound(&id);
            return;
        }
        let config_res = audio
            .set_sound_kind(&id, SoundKind::Point)
            .and_then(|()| audio.set_sound_range(&id, [4.0, 60.0, 0.3, 0.2]))
            .and_then(|()| audio.set_sound_looping(&id, true))
            .and_then(|()| audio.set_sound_volume(&id, 0.0));
        if config_res.is_err() {
            let _ = audio.release_sound(&id);
            return;
        }
        if self
            .detach_slot_if_owned(GameplayAudioSlot::Engine, audio)
            .is_err()
        {
            let _ = audio.release_sound(&id);
            return;
        }
        self.owned_sounds.push(id.clone());
        self.engine_slot = Some(BoundSoundSlot {
            id,
            handle,
            owned: true,
        });
    }

    /// Current active automatic 4-speed audio gear (`1..=4`) tracked for
    /// `C_Vehicle_sounds` RPM pitch modulation.
    pub fn current_gear(&self) -> u8 {
        self.current_gear.clamp(1, 4)
    }

    /// Current smoothed engine RPM playback pitch ratio (`0.72..=1.85`).
    pub fn engine_rpm_pitch(&self) -> f32 {
        self.engine_rpm_pitch
            .clamp(ENGINE_RPM_PITCH_MIN, ENGINE_RPM_PITCH_MAX)
    }

    /// Advance 4-gear automatic audio shifting (`22`, `48`, `78` km/h) and smooth
    /// `engine_rpm_pitch` (`0.72..=1.85`) from vehicle speed (`km/h`) and throttle.
    ///
    /// Returns `(current_gear, engine_rpm_pitch, upshifted)`.
    pub fn update_engine_rpm_and_gear(
        &mut self,
        speed_kmh: f32,
        throttle: f32,
        dt_s: f32,
    ) -> (u8, f32, bool) {
        let speed = if speed_kmh.is_finite() {
            speed_kmh.abs()
        } else {
            0.0
        };
        let dt = if dt_s.is_finite() && dt_s > 0.0 {
            dt_s.min(0.1)
        } else {
            0.0
        };

        const DOWNSHIFT_THRESHOLDS_KMH: [f32; 3] = [18.0, 42.0, 70.0];
        let prev_gear = self.current_gear.clamp(1, 4);
        let mut next_gear = prev_gear;
        while next_gear < 4 && speed >= VEHICLE_AUDIO_GEAR_THRESHOLDS_KMH[(next_gear - 1) as usize]
        {
            next_gear += 1;
        }
        while next_gear > 1 && speed < DOWNSHIFT_THRESHOLDS_KMH[(next_gear - 2) as usize] {
            next_gear -= 1;
        }
        let upshifted = next_gear > prev_gear;
        self.current_gear = next_gear;

        let target_pitch = engine_target_pitch_for_gear(next_gear, speed, throttle);
        if dt > 0.0 {
            let alpha = (14.0 * dt).min(1.0);
            self.engine_rpm_pitch = (self.engine_rpm_pitch
                + (target_pitch - self.engine_rpm_pitch) * alpha)
                .clamp(ENGINE_RPM_PITCH_MIN, ENGINE_RPM_PITCH_MAX);
        } else {
            self.engine_rpm_pitch = target_pitch;
        }
        self.engine_pitch = self.engine_rpm_pitch;
        (self.current_gear, self.engine_rpm_pitch, upshifted)
    }

    /// Total footsteps triggered since creation or last release.
    pub fn footstep_count(&self) -> u64 {
        self.footstep_count
    }

    /// Number of bridge-owned `RuntimeAudio` sound handles currently tracked
    /// for release in [`release_gameplay_audio_bridge`].
    pub fn owned_sound_count(&self) -> usize {
        self.owned_sounds.len()
    }

    /// Whether `slot` currently has a bound `RuntimeAudio` handle.
    pub fn has_slot(&self, slot: GameplayAudioSlot) -> bool {
        self.slot_ref(slot).is_some()
    }

    fn slot_ref(&self, slot: GameplayAudioSlot) -> Option<&BoundSoundSlot> {
        match slot {
            GameplayAudioSlot::Engine => self.engine_slot.as_ref(),
            GameplayAudioSlot::Skid => self.skid_slot.as_ref(),
            GameplayAudioSlot::Horn => self.horn_slot.as_ref(),
            GameplayAudioSlot::GearShift => self.gear_shift_slot.as_ref(),
            GameplayAudioSlot::Footstep => self.footstep_slot.as_ref(),
            GameplayAudioSlot::Gunshot => self.gunshot_slot.as_ref(),
            GameplayAudioSlot::CarDoor => self.car_door_slot.as_ref(),
            GameplayAudioSlot::Siren => self.siren_slot.as_ref(),
            GameplayAudioSlot::GlassShatter => self.glass_shatter_slot.as_ref(),
            GameplayAudioSlot::VehicleExplosion => self.vehicle_explosion_slot.as_ref(),
            GameplayAudioSlot::Reload => self.reload_slot.as_ref(),
            GameplayAudioSlot::CarCrash => self.car_crash_slot.as_ref(),
        }
    }

    fn slot_mut(&mut self, slot: GameplayAudioSlot) -> &mut Option<BoundSoundSlot> {
        match slot {
            GameplayAudioSlot::Engine => &mut self.engine_slot,
            GameplayAudioSlot::Skid => &mut self.skid_slot,
            GameplayAudioSlot::Horn => &mut self.horn_slot,
            GameplayAudioSlot::GearShift => &mut self.gear_shift_slot,
            GameplayAudioSlot::Footstep => &mut self.footstep_slot,
            GameplayAudioSlot::Gunshot => &mut self.gunshot_slot,
            GameplayAudioSlot::CarDoor => &mut self.car_door_slot,
            GameplayAudioSlot::Siren => &mut self.siren_slot,
            GameplayAudioSlot::GlassShatter => &mut self.glass_shatter_slot,
            GameplayAudioSlot::VehicleExplosion => &mut self.vehicle_explosion_slot,
            GameplayAudioSlot::Reload => &mut self.reload_slot,
            GameplayAudioSlot::CarCrash => &mut self.car_crash_slot,
        }
    }

    /// Whether a dedicated retail per-weapon gunshot WAV is cached for `item_id`.
    pub fn has_weapon_gunshot_slot(&self, item_id: u16) -> bool {
        WeaponSoundFamily::from_item_id(item_id)
            .pool_index()
            .is_some_and(|idx| self.weapon_gunshot_slots[idx].is_some())
    }

    /// Resolve the playback pitch ratio for `item_id`'s gunshot: `1.0` when a
    /// dedicated retail WAV is cached for its weapon family, or the family's
    /// pitch-differentiated fallback ratio when sharing `colt_l.wav`.
    pub fn gunshot_pitch_for_item(&self, item_id: u16) -> f32 {
        let family = WeaponSoundFamily::from_item_id(item_id);
        if family
            .pool_index()
            .is_some_and(|idx| self.weapon_gunshot_slots[idx].is_some())
        {
            1.0
        } else {
            family.fallback_pitch()
        }
    }

    fn weapon_slot_mut(
        &mut self,
        family: WeaponSoundFamily,
    ) -> Option<&mut Option<BoundSoundSlot>> {
        family
            .pool_index()
            .map(|idx| &mut self.weapon_gunshot_slots[idx])
    }

    /// Queue a one-shot gunshot SFX (`sounds/colt_l.wav`) for the next audio sync.
    /// Delegates to [`Self::trigger_gunshot_for_item`] with [`GAMEITEM_COLT_1911`].
    pub fn trigger_gunshot(&mut self) {
        self.trigger_gunshot_for_item(GAMEITEM_COLT_1911);
    }

    /// Queue a one-shot per-weapon gunshot SFX for retail `predmety.def`
    /// `item_id`, routing to a cached weapon-family WAV when present or falling
    /// back to pitch-differentiated `colt_l.wav`.
    pub fn trigger_gunshot_for_item(&mut self, item_id: u16) {
        self.pending_gunshot = true;
        self.pending_gunshot_item_id = item_id;
    }

    /// Queue a one-shot weapon reload SFX for the next audio sync.
    pub fn trigger_reload(&mut self) {
        self.pending_reload = true;
    }

    /// Queue a one-shot car crash SFX for the next audio sync with impact
    /// `intensity` clamped to `0.2..=1.0`, scaling gain proportionally.
    pub fn trigger_car_crash(&mut self, intensity: f32) {
        let clamped = if intensity.is_finite() {
            intensity.clamp(0.2, 1.0)
        } else {
            0.2
        };
        self.pending_car_crash_intensity = Some(
            self.pending_car_crash_intensity
                .map_or(clamped, |prev| prev.max(clamped)),
        );
    }

    /// Queue a one-shot car door SFX (`sounds/t-door.wav`) for the next audio sync.
    pub fn trigger_car_door(&mut self) {
        self.pending_car_door = true;
    }

    /// Queue a one-shot glass-shatter SFX for the next audio sync.
    pub fn trigger_glass_shatter(&mut self) {
        self.pending_glass_shatter = true;
    }

    /// Enable or disable the looping police siren SFX (`sounds/sirene1.wav`).
    pub fn set_siren(&mut self, active: bool) {
        self.siren_active = active;
    }

    /// Whether the looping police siren SFX is currently enabled.
    pub fn siren_active(&self) -> bool {
        self.siren_active
    }

    /// Discover and attach authentic seamless `A0.dta` vehicle, weapon, and
    /// footstep WAV loops from `installation` via [`select_authentic_gameplay_sound_paths`],
    /// plus per-weapon gunshot WAVs when present in the archive.
    ///
    /// Never fails if any optional sound is missing; returns the number of newly
    /// attached owned slots.
    pub fn attach_authentic_sounds_from_installation(
        &mut self,
        audio: &RuntimeAudio,
        installation: &lhr_assets::Installation,
    ) -> usize {
        let Ok(asset_paths) = installation.asset_paths("sounds") else {
            return 0;
        };
        let mut selected = select_authentic_gameplay_sound_paths_from_catalog(&asset_paths);
        if !self.player_vehicle_model.is_empty() {
            let veh_bank =
                resolve_vehicle_sound_bank_from_catalog(&self.player_vehicle_model, &asset_paths);
            if veh_bank.idle.is_some() {
                selected.engine = veh_bank.idle;
            }
            if veh_bank.brake_squeal.is_some() {
                selected.skid = veh_bank.brake_squeal;
            }
        }
        let mut attached = 0usize;
        for (slot, maybe_path) in selected.iter_slots() {
            if self.has_slot(slot) {
                continue;
            }
            if let Some(path) = maybe_path {
                if matches!(
                    self.attach_owned_sound_from_installation(slot, audio, installation, path),
                    Ok(true)
                ) {
                    attached += 1;
                }
            }
        }

        let weapon_paths = select_weapon_gunshot_paths_from_catalog(&asset_paths);
        for family in WeaponSoundFamily::POOLED_FAMILIES {
            let Some(idx) = family.pool_index() else {
                continue;
            };
            if self.weapon_gunshot_slots[idx].is_some() {
                continue;
            }
            if let Some(path) = weapon_paths[idx].as_deref() {
                if matches!(
                    self.attach_owned_weapon_gunshot_from_installation(
                        family,
                        audio,
                        installation,
                        path,
                    ),
                    Ok(true)
                ) {
                    attached += 1;
                }
            }
        }

        // Attach per-surface footstep pools for non-concrete surfaces (and extra
        // concrete variants) when dedicated surface WAVs exist in `A0.dta`.
        let surface_paths = select_surface_footstep_paths_from_catalog(&asset_paths);
        for surface in FootstepSurface::ALL {
            if !self.surface_footstep_slots[surface.index()].is_empty() {
                continue;
            }
            let candidates = surface_paths.raw_paths_for(surface);
            if surface == FootstepSurface::AsphaltConcrete {
                // Concrete primary already lives in `footstep_slot`; skip duplicating a single file.
                if candidates.len() <= 1 {
                    continue;
                }
                for path in candidates.iter().skip(1) {
                    if let Ok(Some(bound)) =
                        self.attach_owned_auxiliary_slot(audio, installation, path, false)
                    {
                        self.surface_footstep_slots[surface.index()].push(bound);
                        attached += 1;
                    }
                }
            } else {
                for path in candidates {
                    if let Ok(Some(bound)) =
                        self.attach_owned_auxiliary_slot(audio, installation, path, false)
                    {
                        self.surface_footstep_slots[surface.index()].push(bound);
                        attached += 1;
                    }
                }
            }
        }

        // Attach optional tire puncture (`pneu_punc.wav`) and vehicle ignition (`*_on.wav`).
        let veh_bank =
            resolve_vehicle_sound_bank_from_catalog(&self.player_vehicle_model, &asset_paths);
        if self.tire_puncture_slot.is_none() {
            if let Some(path) = veh_bank.tire_puncture.as_deref() {
                if let Ok(Some(bound)) =
                    self.attach_owned_auxiliary_slot(audio, installation, path, true)
                {
                    self.tire_puncture_slot = Some(bound);
                    attached += 1;
                }
            }
        }
        if self.ignition_slot.is_none() {
            if let Some(path) = veh_bank.ignition.as_deref() {
                if let Ok(Some(bound)) =
                    self.attach_owned_auxiliary_slot(audio, installation, path, false)
                {
                    self.ignition_slot = Some(bound);
                    attached += 1;
                }
            }
        }

        // Populate in-memory real `A0.dta` WAV caches for ambient loops/explosion
        // and per-vehicle driving layers (wind/decel/reverse + dynamic engine swap).
        let _ = self.load_ambient_wav_bank_from_catalog(installation, &asset_paths);
        self.load_vehicle_layers_from_catalog(installation, &asset_paths);
        self.pending_vehicle_bank_reload = false;
        attached
    }

    fn attach_owned_auxiliary_slot(
        &mut self,
        audio: &RuntimeAudio,
        installation: &lhr_assets::Installation,
        sound_path: &str,
        looping: bool,
    ) -> Result<Option<BoundSoundSlot>, String> {
        let handle = self.allocate_bridge_handle(audio)?;
        audio
            .create_sound_at(handle)
            .map_err(|error| format!("bridge create_sound_at({handle:#x}): {error}"))?;
        let id = audio
            .sound_id_from_handle(handle)
            .map_err(|error| format!("bridge sound_id({handle:#x}): {error}"))?;
        let open_result = audio.open_original_sound(handle, sound_path, 0, installation);
        let opened = match open_result {
            Ok(0) => true,
            Ok(_) => false,
            Err(error) => {
                let _ = audio.release_sound(&id);
                return Err(format!("bridge open_original_sound({sound_path}): {error}"));
            }
        };
        if !opened {
            let _ = audio.release_sound(&id);
            return Ok(None);
        }
        let config_res = audio
            .set_sound_kind(&id, SoundKind::Point)
            .and_then(|()| audio.set_sound_range(&id, [4.0, 60.0, 0.3, 0.2]))
            .and_then(|()| audio.set_sound_looping(&id, looping))
            .and_then(|()| audio.set_sound_volume(&id, 0.0));
        if let Err(error) = config_res {
            let _ = audio.release_sound(&id);
            return Err(format!("bridge configure sound({sound_path}): {error}"));
        }
        self.owned_sounds.push(id.clone());
        Ok(Some(BoundSoundSlot {
            id,
            handle,
            owned: true,
        }))
    }

    fn attach_owned_weapon_gunshot_from_installation(
        &mut self,
        family: WeaponSoundFamily,
        audio: &RuntimeAudio,
        installation: &lhr_assets::Installation,
        sound_path: &str,
    ) -> Result<bool, String> {
        let Some(idx) = family.pool_index() else {
            return Ok(false);
        };
        let handle = self.allocate_bridge_handle(audio)?;
        audio
            .create_sound_at(handle)
            .map_err(|error| format!("bridge create_sound_at({handle:#x}): {error}"))?;
        let id = audio
            .sound_id_from_handle(handle)
            .map_err(|error| format!("bridge sound_id({handle:#x}): {error}"))?;

        let open_result = audio.open_original_sound(handle, sound_path, 0, installation);
        let opened = match open_result {
            Ok(0) => true,
            Ok(_) => false,
            Err(error) => {
                let _ = audio.release_sound(&id);
                return Err(format!("bridge open_original_sound({sound_path}): {error}"));
            }
        };
        if !opened {
            let _ = audio.release_sound(&id);
            return Ok(false);
        }

        let config_res = audio
            .set_sound_kind(&id, SoundKind::Point)
            .and_then(|()| audio.set_sound_range(&id, [4.0, 60.0, 0.3, 0.2]))
            .and_then(|()| audio.set_sound_looping(&id, false))
            .and_then(|()| audio.set_sound_volume(&id, 0.0));
        if let Err(error) = config_res {
            let _ = audio.release_sound(&id);
            return Err(format!("bridge configure sound({sound_path}): {error}"));
        }

        if let Some(existing) = self.weapon_gunshot_slots[idx].take() {
            if existing.owned {
                let _ = audio.set_sound_playback(&existing.id, false, false);
                if audio.owns(existing.handle) {
                    let _ = audio.release_sound(&existing.id);
                }
                self.owned_sounds
                    .retain(|owned_id| owned_id != &existing.id);
            }
        }
        self.owned_sounds.push(id.clone());
        self.weapon_gunshot_slots[idx] = Some(BoundSoundSlot {
            id,
            handle,
            owned: true,
        });
        Ok(true)
    }

    /// Optionally attach the canonical Mafia 1 WAV SFX clips (`colt_l.wav`,
    /// `t-door.wav`, `sirene1.wav`) from `installation` when present.
    ///
    /// Never fails if any optional clip is missing or uses an unsupported codec;
    /// returns the number of newly attached slots.
    pub fn attach_default_sfx_from_installation(
        &mut self,
        audio: &RuntimeAudio,
        installation: &lhr_assets::Installation,
    ) -> usize {
        let mut attached = 0usize;
        for (slot, path) in [
            (GameplayAudioSlot::Gunshot, SFX_GUNSHOT_PATH),
            (GameplayAudioSlot::CarDoor, SFX_CAR_DOOR_PATH),
            (GameplayAudioSlot::Siren, SFX_SIREN_PATH),
        ] {
            if self.has_slot(slot) {
                continue;
            }
            if matches!(
                self.attach_owned_sound_from_installation(slot, audio, installation, path),
                Ok(true)
            ) {
                attached += 1;
            }
        }
        attached
    }

    /// Bind an existing externally-owned `RuntimeAudio` sound handle to `slot`.
    /// Borrowed slots are silenced on teardown and never double-released.
    pub fn attach_borrowed_slot(
        &mut self,
        slot: GameplayAudioSlot,
        audio: &RuntimeAudio,
        handle: u32,
    ) -> Result<(), String> {
        let id = audio
            .sound_id_from_handle(handle)
            .map_err(|error| format!("attach_borrowed_slot {handle:#x}: {error}"))?;
        if self.slot_ref(slot).is_some_and(|bound| bound.id == id) {
            if let Some(bound) = self.slot_mut(slot).as_mut() {
                bound.handle = handle;
            }
            return Ok(());
        }
        self.detach_slot_if_owned(slot, audio)?;
        *self.slot_mut(slot) = Some(BoundSoundSlot {
            id,
            handle,
            owned: false,
        });
        Ok(())
    }

    /// Register an already-created `RuntimeAudio` handle as bridge-owned for
    /// `slot`. [`release_gameplay_audio_bridge`] guarantees releasing it.
    pub fn attach_owned_sound_from_handle(
        &mut self,
        slot: GameplayAudioSlot,
        audio: &RuntimeAudio,
        handle: u32,
    ) -> Result<(), String> {
        let id = audio
            .sound_id_from_handle(handle)
            .map_err(|error| format!("attach_owned_sound_from_handle {handle:#x}: {error}"))?;
        if self.slot_ref(slot).is_some_and(|bound| bound.id == id) {
            if !self.owned_sounds.contains(&id) {
                self.owned_sounds.push(id.clone());
            }
            *self.slot_mut(slot) = Some(BoundSoundSlot {
                id,
                handle,
                owned: true,
            });
            return Ok(());
        }
        self.detach_slot_if_owned(slot, audio)?;
        if !self.owned_sounds.contains(&id) {
            self.owned_sounds.push(id.clone());
        }
        *self.slot_mut(slot) = Some(BoundSoundSlot {
            id,
            handle,
            owned: true,
        });
        Ok(())
    }

    /// Allocate a tracked bridge-owned `RuntimeAudio` slot and open `sound_path`
    /// from `installation`. Returns `Ok(false)` without leaking any handle if
    /// the sound file is absent from the installation.
    pub fn attach_owned_sound_from_installation(
        &mut self,
        slot: GameplayAudioSlot,
        audio: &RuntimeAudio,
        installation: &lhr_assets::Installation,
        sound_path: &str,
    ) -> Result<bool, String> {
        let handle = self.allocate_bridge_handle(audio)?;
        audio
            .create_sound_at(handle)
            .map_err(|error| format!("bridge create_sound_at({handle:#x}): {error}"))?;
        let id = match audio.sound_id_from_handle(handle) {
            Ok(id) => id,
            Err(error) => {
                return Err(format!("bridge sound_id({handle:#x}): {error}"));
            }
        };

        let open_result = audio.open_original_sound(handle, sound_path, 0, installation);
        let opened = match open_result {
            Ok(0) => true,
            Ok(_) => false,
            Err(error) => {
                let _ = audio.release_sound(&id);
                return Err(format!("bridge open_original_sound({sound_path}): {error}"));
            }
        };

        if !opened {
            let _ = audio.release_sound(&id);
            return Ok(false);
        }

        let looping = matches!(
            slot,
            GameplayAudioSlot::Engine
                | GameplayAudioSlot::Skid
                | GameplayAudioSlot::Horn
                | GameplayAudioSlot::Siren
        );
        let range = match slot {
            // Point-source range read from the same sounds.dat row as the WAV.
            GameplayAudioSlot::VehicleExplosion => [35.0, 120.0, 0.4, 0.4],
            _ => [4.0, 60.0, 0.3, 0.2],
        };
        let config_res = audio
            .set_sound_kind(&id, SoundKind::Point)
            .and_then(|()| audio.set_sound_range(&id, range))
            .and_then(|()| audio.set_sound_looping(&id, looping))
            .and_then(|()| audio.set_sound_volume(&id, 0.0));
        if let Err(error) = config_res {
            let _ = audio.release_sound(&id);
            return Err(format!("bridge configure sound({sound_path}): {error}"));
        }

        if let Err(error) = self.detach_slot_if_owned(slot, audio) {
            let _ = audio.release_sound(&id);
            return Err(error);
        }
        self.owned_sounds.push(id.clone());
        *self.slot_mut(slot) = Some(BoundSoundSlot {
            id,
            handle,
            owned: true,
        });
        Ok(true)
    }

    fn allocate_bridge_handle(&mut self, audio: &RuntimeAudio) -> Result<u32, String> {
        let start = self.next_bridge_handle;
        let span = BRIDGE_SOUND_HANDLE_LIMIT - BRIDGE_SOUND_HANDLE_BASE;
        for offset in 0..span {
            let candidate =
                BRIDGE_SOUND_HANDLE_BASE + ((start - BRIDGE_SOUND_HANDLE_BASE + offset) % span);
            if !audio.owns(candidate) {
                self.next_bridge_handle =
                    BRIDGE_SOUND_HANDLE_BASE + ((candidate - BRIDGE_SOUND_HANDLE_BASE + 1) % span);
                return Ok(candidate);
            }
        }
        Err("bridge sound handle pool exhausted".into())
    }

    pub(super) fn detach_slot_if_owned(
        &mut self,
        slot: GameplayAudioSlot,
        audio: &RuntimeAudio,
    ) -> Result<(), String> {
        let existing = self.slot_mut(slot).take();
        if let Some(bound) = existing {
            if bound.owned {
                let _ = audio.set_sound_playback(&bound.id, false, false);
                if audio.owns(bound.handle) {
                    audio
                        .release_sound(&bound.id)
                        .map_err(|error| format!("release replaced bridge sound: {error}"))?;
                }
                self.owned_sounds.retain(|id| id != &bound.id);
            } else if audio.owns(bound.handle) {
                let _ = audio.set_sound_playback(&bound.id, false, true);
            }
        }
        Ok(())
    }

    /// Evaluate all live driving & footstep audio cues from `input`.
    pub fn evaluate_cues(&mut self, input: &AudioCueInput) -> AudioCueSnapshot {
        let dt = if input.dt_s.is_finite() && input.dt_s > 0.0 {
            input.dt_s.min(0.1)
        } else {
            0.0
        };
        let master = clamp01(input.master_volume) * clamp01(self.sfx_volume);
        let rpm_norm = clamp01(input.car_rpm_norm);
        let load = clamp01(input.engine_load);
        let clutch = clamp01(input.clutch_engagement);

        self.gear_shift_cooldown_s = (self.gear_shift_cooldown_s - dt).max(0.0);

        // 1. Engine loop pitch & gain with authentic 4-gear RPM pitch modulation
        //    (`current_gear: 1..=4` shifting at 22 / 48 / 78 km/h; `engine_rpm_pitch`
        //    smoothly bounded to `0.72..=1.85`).
        let engine_wanted = input.in_car && input.engine_running;
        let car_speed_abs = if input.car_speed_mps.is_finite() {
            input.car_speed_mps.abs()
        } else {
            0.0
        };
        let speed_kmh = car_speed_abs * 3.6;
        let auto_upshifted = if input.in_car {
            let clutch_dip = (1.0 - clutch) * 0.06;
            if speed_kmh <= 0.5 {
                // Stationary revving (neutral / dyno) modulates smoothly via `car_rpm_norm` + load.
                let target_rpm_pitch = (ENGINE_RPM_PITCH_MIN + rpm_norm * 1.05 + load * 0.08
                    - clutch_dip)
                    .clamp(ENGINE_RPM_PITCH_MIN, ENGINE_RPM_PITCH_MAX);
                if dt > 0.0 {
                    let pitch_alpha = (14.0 * dt).min(1.0);
                    self.engine_rpm_pitch = (self.engine_rpm_pitch
                        + (target_rpm_pitch - self.engine_rpm_pitch) * pitch_alpha)
                        .clamp(ENGINE_RPM_PITCH_MIN, ENGINE_RPM_PITCH_MAX);
                } else {
                    self.engine_rpm_pitch = target_rpm_pitch;
                }
                self.engine_pitch = self.engine_rpm_pitch;
                false
            } else {
                let throttle_hint = load.max(rpm_norm * 0.25);
                let (_gear, speed_pitch, upshifted) =
                    self.update_engine_rpm_and_gear(speed_kmh, throttle_hint, dt);
                if clutch_dip > 0.0 {
                    self.engine_rpm_pitch = (speed_pitch - clutch_dip)
                        .clamp(ENGINE_RPM_PITCH_MIN, ENGINE_RPM_PITCH_MAX);
                }
                self.engine_pitch = self.engine_rpm_pitch;
                self.last_in_car && upshifted
            }
        } else {
            self.current_gear = 1;
            if dt > 0.0 {
                let pitch_alpha = (14.0 * dt).min(1.0);
                self.engine_rpm_pitch = (self.engine_rpm_pitch
                    + (ENGINE_RPM_PITCH_MIN - self.engine_rpm_pitch) * pitch_alpha)
                    .clamp(ENGINE_RPM_PITCH_MIN, ENGINE_RPM_PITCH_MAX);
            } else {
                self.engine_rpm_pitch = ENGINE_RPM_PITCH_MIN;
            }
            self.engine_pitch = self.engine_rpm_pitch;
            false
        };

        let target_engine_gain = if engine_wanted {
            let effective_rpm = ((self.engine_rpm_pitch - ENGINE_RPM_PITCH_MIN)
                / (ENGINE_RPM_PITCH_MAX - ENGINE_RPM_PITCH_MIN))
                .clamp(0.0, 1.0)
                .max(rpm_norm);
            ((0.28 + effective_rpm * 0.30 + load * 0.32) * master).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if dt > 0.0 {
            let gain_rate = if target_engine_gain > self.engine_gain {
                5.0
            } else {
                7.5
            };
            self.engine_gain = move_toward(self.engine_gain, target_engine_gain, gain_rate * dt);
        } else {
            self.engine_gain = target_engine_gain;
        }
        let engine_active = self.engine_gain >= 0.01;

        // 2. Tire brake/drift skid threshold & envelope.
        let fallback_skid = if input.in_car
            && car_speed_abs > 3.0
            && (input.handbrake || clamp01(input.brake_input) > 0.75)
        {
            let spd = ((car_speed_abs - 3.0) / 8.0).clamp(0.2, 1.0);
            if input.handbrake {
                0.85 * spd
            } else {
                0.55 * spd
            }
        } else {
            0.0
        };
        let raw_skid = if input.in_car {
            clamp01(input.skid_intensity).max(fallback_skid)
        } else {
            0.0
        };
        let target_skid_gain = if raw_skid >= SKID_AUDIO_THRESHOLD {
            let norm =
                ((raw_skid - SKID_AUDIO_THRESHOLD) / (1.0 - SKID_AUDIO_THRESHOLD)).clamp(0.0, 1.0);
            (norm * 0.85 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if dt > 0.0 {
            let rate = if target_skid_gain > self.skid_gain {
                4.5
            } else {
                6.0
            };
            self.skid_gain = move_toward(self.skid_gain, target_skid_gain, rate * dt);
        } else {
            self.skid_gain = target_skid_gain;
        }
        let skid_active = self.skid_gain >= 0.02;
        let skid_pitch = (0.85 + (car_speed_abs / 35.0).clamp(0.0, 1.0) * 0.40).clamp(0.80, 1.30);

        // 3. Horn cue with rising/falling edge flags.
        let horn_now = input.in_car && input.horn_pressed;
        let horn_started = horn_now && !self.horn_active;
        let horn_stopped = !horn_now && self.horn_active;
        self.horn_active = horn_now;
        let horn_gain = if horn_now {
            (0.90 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };

        // 4. Gear-shift clunk cue with retrigger cooldown (fires on explicit
        //    drivetrain shifts OR automatic 22/48/78 km/h upshifts).
        let gear_changed = input.in_car && self.last_in_car && input.car_gear != self.last_gear;
        let gear_shift_triggered = input.in_car
            && (input.just_shifted || gear_changed || auto_upshifted)
            && self.gear_shift_cooldown_s <= 0.0;
        if gear_shift_triggered {
            self.gear_shift_cooldown_s = 0.25;
        }
        let gear_shift_gain = if gear_shift_triggered {
            (0.65 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };

        self.last_in_car = input.in_car;
        self.last_gear = input.car_gear;

        // 4b. Subtle driving layers: speed-scaled wind/road rush, off-throttle
        //     deceleration, reverse gear whine, punctured tire roll, ignition.
        let pitch_scale = self.player_vehicle_sound_class.pitch_scale();
        if (pitch_scale - 1.0).abs() > 1e-4 {
            self.engine_pitch = (self.engine_rpm_pitch * pitch_scale).clamp(0.55, 2.25);
        }
        let target_wind = if input.in_car && car_speed_abs > 5.0 {
            let norm = ((speed_kmh - 18.0) / 110.0).clamp(0.0, 1.0);
            (norm * norm * 0.22 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let target_decel = if engine_wanted && car_speed_abs > 3.5 && load < 0.20 {
            let off_thr = ((0.20 - load) / 0.20).clamp(0.0, 1.0);
            let spd = (car_speed_abs / 22.0).clamp(0.0, 1.0);
            (off_thr * spd * 0.26 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let target_reverse = if engine_wanted && input.car_gear < 0 && car_speed_abs > 0.4 {
            ((car_speed_abs / 6.0).clamp(0.0, 1.0) * 0.28 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if dt > 0.0 {
            self.driving_wind_gain = move_toward(self.driving_wind_gain, target_wind, 3.0 * dt);
            self.driving_decel_gain = move_toward(self.driving_decel_gain, target_decel, 4.5 * dt);
            self.driving_reverse_gain =
                move_toward(self.driving_reverse_gain, target_reverse, 6.0 * dt);
        } else {
            self.driving_wind_gain = target_wind;
            self.driving_decel_gain = target_decel;
            self.driving_reverse_gain = target_reverse;
        }
        self.driving_reverse_pitch =
            (0.75 + (car_speed_abs / 10.0).clamp(0.0, 1.0) * 0.85).clamp(0.70, 1.75);
        self.driving_puncture_gain = if input.in_car && self.tire_punctured && car_speed_abs > 1.5 {
            ((car_speed_abs / 16.0).clamp(0.2, 1.0) * 0.55 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.ignition_triggered_this_frame = std::mem::take(&mut self.pending_ignition);

        // 5. Rhythmic on-foot footsteps synchronized to walking distance/phase.
        let foot_speed = if !input.in_car && input.on_foot_speed_mps.is_finite() {
            input.on_foot_speed_mps.max(0.0)
        } else {
            0.0
        };
        let mut footstep_triggered = false;
        let mut footstep_pitch = 1.0_f32;
        let mut footstep_gain = 0.0_f32;
        let footstep_phase = if foot_speed >= FOOTSTEP_MIN_SPEED_MPS && dt > 0.0 {
            let sprint_blend = ((foot_speed - FOOTSTEP_WALK_REF_SPEED_MPS)
                / (FOOTSTEP_SPRINT_REF_SPEED_MPS - FOOTSTEP_WALK_REF_SPEED_MPS))
                .clamp(0.0, 1.0);
            let stride_m = FOOTSTEP_WALK_STRIDE_M
                + (FOOTSTEP_SPRINT_STRIDE_M - FOOTSTEP_WALK_STRIDE_M) * sprint_blend;
            self.footstep_distance_m += foot_speed * dt;
            if self.footstep_distance_m >= stride_m {
                let steps = (self.footstep_distance_m / stride_m).floor() as u64;
                self.footstep_distance_m -= (steps as f32) * stride_m;
                if self.footstep_distance_m < 0.0 {
                    self.footstep_distance_m = 0.0;
                }
                self.footstep_count = self.footstep_count.saturating_add(steps.max(1));
                if steps % 2 == 1 {
                    self.footstep_left_foot = !self.footstep_left_foot;
                }
                footstep_triggered = true;
                let foot_offset = if self.footstep_left_foot { -0.04 } else { 0.04 };
                footstep_pitch = (1.0 + foot_offset + sprint_blend * 0.08).clamp(0.85, 1.25);
                footstep_gain = ((0.45 + sprint_blend * 0.33) * master).clamp(0.0, 1.0);
            }
            (self.footstep_distance_m / stride_m).clamp(0.0, 1.0)
        } else {
            self.footstep_distance_m = 0.0;
            0.0
        };

        // 6. Optional one-shot gunshot / reload / car-crash / car-door SFX and looping police siren.
        let gunshot_triggered = std::mem::take(&mut self.pending_gunshot);
        let gunshot_pitch = if gunshot_triggered {
            self.active_gunshot_item_id = self.pending_gunshot_item_id;
            self.gunshot_pitch_for_item(self.active_gunshot_item_id)
        } else {
            1.0
        };
        let gunshot_gain = if gunshot_triggered {
            (0.95 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let car_door_triggered = std::mem::take(&mut self.pending_car_door);
        let car_door_gain = if car_door_triggered {
            (0.80 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let siren_active = self.siren_active;
        let siren_gain = if siren_active {
            (0.75 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let glass_shatter_triggered = std::mem::take(&mut self.pending_glass_shatter);
        let glass_shatter_gain = if glass_shatter_triggered {
            (0.92 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let reload_triggered = std::mem::take(&mut self.pending_reload);
        let reload_gain = if reload_triggered {
            (0.85 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let car_crash_intensity = self.pending_car_crash_intensity.take();
        let car_crash_triggered = car_crash_intensity.is_some();
        let car_crash_gain = if let Some(intensity) = car_crash_intensity {
            let clamped = if intensity.is_finite() {
                intensity.clamp(0.2, 1.0)
            } else {
                0.2
            };
            (clamped * master).clamp(0.0, 1.0)
        } else {
            0.0
        };

        AudioCueSnapshot {
            engine_active,
            engine_pitch: flush_normal(self.engine_pitch),
            engine_gain: flush_normal(self.engine_gain),
            skid_active,
            skid_pitch: flush_normal(skid_pitch),
            skid_gain: flush_normal(self.skid_gain),
            horn_active: horn_now,
            horn_started,
            horn_stopped,
            horn_gain: flush_normal(horn_gain),
            gear_shift_triggered,
            gear_shift_gain: flush_normal(gear_shift_gain),
            footstep_triggered,
            footstep_left_foot: self.footstep_left_foot,
            footstep_phase: flush_normal(footstep_phase),
            footstep_pitch: flush_normal(footstep_pitch),
            footstep_gain: flush_normal(footstep_gain),
            gunshot_triggered,
            gunshot_gain: flush_normal(gunshot_gain),
            gunshot_pitch: flush_normal(gunshot_pitch),
            car_door_triggered,
            car_door_gain: flush_normal(car_door_gain),
            siren_active,
            siren_gain: flush_normal(siren_gain),
            glass_shatter_triggered,
            glass_shatter_gain: flush_normal(glass_shatter_gain),
            reload_triggered,
            reload_gain: flush_normal(reload_gain),
            car_crash_triggered,
            car_crash_gain: flush_normal(car_crash_gain),
        }
    }
}
