//! Stereo PCM audio mixer, spatial panning/attenuation, voice/music buffers, and ambient/driving WAV banks.
#![forbid(unsafe_code)]

use super::bridge::BRIDGE_SOUND_HANDLE_BASE;
use super::sound_catalog::{
    resolve_vehicle_sound_bank_from_catalog, VehicleSoundClass, MAX_SPATIAL_VOICE_CHANNELS,
};
use super::vehicle_6dof::{clamp01, sanitize_direction};
use super::{mafia_music, speech, streams, GameplayAudioBridge};
use crate::mise01_mission::Mise01Phase;
use crate::runtime_audio::{RuntimeAudio, SoundKind};
use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_4, SQRT_2};
#[derive(Clone, Debug, PartialEq)]
pub(super) struct SpatialVoiceChannel {
    pub(super) pcm: Vec<f32>,
    pub(super) cursor: usize,
    pub(super) gain: f32,
    pub(super) world_pos: Option<[f32; 3]>,
    pub(super) age_seq: u64,
    pub(super) speech: Option<speech::SpeechPlayback>,
}

impl SpatialVoiceChannel {
    pub(super) fn is_active(&self) -> bool {
        self.cursor + 1 < self.pcm.len()
            && self.gain > 0.0
            && self.speech.as_ref().is_none_or(|s| !s.stop.stopped())
    }
}

/// Real `A0.dta` stereo 44.1 kHz WAV buffers replacing procedural sine-wave
/// ambient/explosion synths whenever archive WAVs are available.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct AmbientWavBank {
    pub(super) traffic_loop_pcm: Vec<f32>,
    pub(super) traffic_cursor: usize,
    traffic_horn_pcm: Vec<f32>,
    traffic_horn_cursor: usize,
    pub(super) tram_roll_pcm: Vec<f32>,
    pub(super) tram_roll_cursor: usize,
    pub(super) tram_bell_pcm: Vec<f32>,
    pub(super) tram_bell_cursor: usize,
    pub(super) tram_bell_active: bool,
    pub(super) tram_bell_cooldown_samples: u32,
    pub(super) pursuer_engine_pcm: Vec<f32>,
    pub(super) pursuer_engine_cursor: usize,
    pub(super) pursuer_siren_pcm: Vec<f32>,
    pub(super) pursuer_siren_cursor: usize,
    pub(super) explosion_pcm: Vec<f32>,
    pub(super) explosion_cursor: usize,
}

/// Cached per-vehicle driving audio layer PCM buffers (wind/road rush,
/// off-throttle decel, and reverse gear whine) plus raw WAV bytes for zero-leak
/// dynamic engine bank swapping in [`sync_gameplay_audio`].
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct VehicleDrivingLayerBank {
    pub(super) wind_road_pcm: Vec<f32>,
    pub(super) wind_road_cursor: usize,
    pub(super) decel_pcm: Vec<f32>,
    pub(super) decel_cursor: usize,
    pub(super) reverse_pcm: Vec<f32>,
    pub(super) reverse_cursor: f64,
    pub(super) cached_engine_wavs: BTreeMap<VehicleSoundClass, (String, Vec<u8>)>,
    pub(super) cached_decel_pcm: BTreeMap<VehicleSoundClass, Vec<f32>>,
    pub(super) cached_reverse_pcm: BTreeMap<VehicleSoundClass, Vec<f32>>,
}

/// Default master music volume multiplier (`0.0..=1.0`).
pub(super) const DEFAULT_MUSIC_VOLUME: f32 = 0.75;

/// Default master SFX volume multiplier (`0.0..=1.0`).
pub(super) const DEFAULT_SFX_VOLUME: f32 = 0.85;

/// Assumed stereo sample rate for procedural spatial ambient synthesis (44.1 kHz).
const SPATIAL_AMBIENT_SAMPLE_RATE_HZ: f32 = 44_100.0;

/// Spatial rolloff reference and maximum distances (meters) for nearby traffic cars.
const SPATIAL_TRAFFIC_REF_M: f32 = 6.0;

const SPATIAL_TRAFFIC_MAX_M: f32 = 48.0;

/// Spatial rolloff reference and maximum distances (meters) for nearby streetcar/trams.
const SPATIAL_TRAM_REF_M: f32 = 8.0;

const SPATIAL_TRAM_MAX_M: f32 = 60.0;

/// Spatial rolloff reference and maximum distances (meters) for an approaching pursuer.
const SPATIAL_PURSUER_REF_M: f32 = 5.0;

const SPATIAL_PURSUER_MAX_M: f32 = 45.0;

/// Spatial rolloff reference and maximum distances (meters) for a 3D explosion boom.
const SPATIAL_EXPLOSION_REF_M: f32 = 12.0;

const SPATIAL_EXPLOSION_MAX_M: f32 = 120.0;

/// Spatial rolloff reference and maximum distances (meters) for an NPC 3D voice-over.
const SPATIAL_VOICE_REF_M: f32 = 4.0;

const SPATIAL_VOICE_MAX_M: f32 = 35.0;

/// Duration of the procedural 3D explosion rumble burst at 44,100 Hz (~1.25 s).
const EXPLOSION_BOOM_SAMPLES: u32 = 55_125;

/// Compute finite-guarded inverse-distance spatial attenuation gain in `0.0..=1.0`.
///
/// - Returns `0.0` when `distance_m >= max_distance_m`, when `distance_m < 0.0`,
///   when any argument is non-finite, or when `ref_distance_m <= 0.0` or
///   `max_distance_m <= 0.0`.
/// - Returns `1.0` when `0.0 <= distance_m <= ref_distance_m` (and `< max_distance_m`).
/// - Monotonically decays via inverse-distance rolloff to `0.0` at `max_distance_m`.
pub fn spatial_distance_gain(distance_m: f32, ref_distance_m: f32, max_distance_m: f32) -> f32 {
    if !distance_m.is_finite()
        || !ref_distance_m.is_finite()
        || !max_distance_m.is_finite()
        || distance_m < 0.0
        || ref_distance_m <= 0.0
        || max_distance_m <= 0.0
        || distance_m >= max_distance_m
    {
        return 0.0;
    }
    if distance_m <= ref_distance_m || max_distance_m <= ref_distance_m {
        return 1.0;
    }
    let raw = ref_distance_m / distance_m;
    let floor = ref_distance_m / max_distance_m;
    let denom = 1.0 - floor;
    if denom <= 1e-6 {
        return 0.0;
    }
    ((raw - floor) / denom).clamp(0.0, 1.0)
}

fn sanitize_finite_pos3(pos: [f32; 3]) -> Option<[f32; 3]> {
    if pos[0].is_finite() && pos[1].is_finite() && pos[2].is_finite() {
        Some(pos)
    } else {
        None
    }
}

fn vec3_distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// Compute constant-power 3D stereo panning gains `(gain_l, gain_r)` with
/// finite-guarded inverse-distance attenuation via [`spatial_distance_gain`].
///
/// - Centered (`pan == 0.0`) yields `(atten, atten)`.
/// - Hard-left (`pan == -1.0`) yields `(atten * SQRT_2, 0.0)`.
/// - Hard-right (`pan == +1.0`) yields `(0.0, atten * SQRT_2)`.
/// - Non-finite inputs or distances `>= max_dist_m` yield `(0.0, 0.0)`.
pub fn stereo_pan_gains(
    source_pos: [f32; 3],
    cam_pos: [f32; 3],
    cam_right: [f32; 3],
    ref_dist_m: f32,
    max_dist_m: f32,
) -> (f32, f32) {
    if sanitize_finite_pos3(source_pos).is_none()
        || sanitize_finite_pos3(cam_pos).is_none()
        || sanitize_finite_pos3(cam_right).is_none()
        || !ref_dist_m.is_finite()
        || !max_dist_m.is_finite()
    {
        return (0.0, 0.0);
    }

    let delta = [
        source_pos[0] - cam_pos[0],
        source_pos[1] - cam_pos[1],
        source_pos[2] - cam_pos[2],
    ];
    let dist_sq = delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2];
    if !dist_sq.is_finite() {
        return (0.0, 0.0);
    }
    let dist = dist_sq.sqrt();
    let atten = spatial_distance_gain(dist, ref_dist_m, max_dist_m);
    if atten <= 0.0 {
        return (0.0, 0.0);
    }

    let pan = if dist <= 1e-5 {
        0.0
    } else {
        let right_len_sq =
            cam_right[0] * cam_right[0] + cam_right[1] * cam_right[1] + cam_right[2] * cam_right[2];
        if !right_len_sq.is_finite() || right_len_sq <= 1e-12 {
            0.0
        } else {
            let inv_right = 1.0 / right_len_sq.sqrt();
            let rx = cam_right[0] * inv_right;
            let ry = cam_right[1] * inv_right;
            let rz = cam_right[2] * inv_right;
            let dot = delta[0] * rx + delta[1] * ry + delta[2] * rz;
            if dot.is_finite() {
                (dot / dist).clamp(-1.0, 1.0)
            } else {
                0.0
            }
        }
    };

    let angle = (pan + 1.0) * FRAC_PI_4;
    let raw_l = atten * angle.cos() * SQRT_2;
    let raw_r = atten * angle.sin() * SQRT_2;
    let gain_l = if raw_l.is_finite() && raw_l > 1e-6 {
        raw_l
    } else {
        0.0
    };
    let gain_r = if raw_r.is_finite() && raw_r > 1e-6 {
        raw_r
    } else {
        0.0
    };
    (gain_l, gain_r)
}

/// 3D world-space listener pose and optional spatial sound source positions
/// consumed by [`GameplayAudioBridge::set_spatial_sources`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialAudioSources {
    pub listener_pos: [f32; 3],
    pub listener_right: [f32; 3],
    pub traffic_horn_pos: Option<[f32; 3]>,
    pub nearest_traffic_pos: Option<[f32; 3]>,
    pub nearest_tram_pos: Option<[f32; 3]>,
    pub pursuer_pos: Option<[f32; 3]>,
    pub siren_pos: Option<[f32; 3]>,
    pub gunshot_pos: Option<[f32; 3]>,
    pub explosion_pos: Option<[f32; 3]>,
    pub voice_pos: Option<[f32; 3]>,
}

impl Default for SpatialAudioSources {
    fn default() -> Self {
        Self {
            listener_pos: [0.0; 3],
            listener_right: [1.0, 0.0, 0.0],
            traffic_horn_pos: None,
            nearest_traffic_pos: None,
            nearest_tram_pos: None,
            pursuer_pos: None,
            siren_pos: None,
            gunshot_pos: None,
            explosion_pos: None,
            voice_pos: None,
        }
    }
}

struct BlockMixGains {
    voice_len: usize,
    primary_voice_gain: f32,
    primary_voice_active: bool,
    voice_pan_l: f32,
    voice_pan_r: f32,
    extra_voice_params: [(f32, f32, f32); MAX_SPATIAL_VOICE_CHANNELS],
    extra_voices_active: bool,
    horn_gains: Option<(f32, f32)>,
    traffic_gain_l: f32,
    traffic_gain_r: f32,
    traffic_active: bool,
    tram_gain_l: f32,
    tram_gain_r: f32,
    tram_active: bool,
    pursuer_gain_l: f32,
    pursuer_gain_r: f32,
    pursuer_active: bool,
    boom_gain_l: f32,
    boom_gain_r: f32,
    boom_active: bool,
    wind_gain: f32,
    decel_gain: f32,
    reverse_gain: f32,
    reverse_pitch: f64,
    driving_layers_active: bool,
}

impl GameplayAudioBridge {
    /// Set master music and SFX volume multipliers, finite-clamped to `0.0..=1.0`.
    pub fn set_volume_levels(&mut self, music_volume: f32, sfx_volume: f32) {
        self.music_volume = clamp01(music_volume);
        self.sfx_volume = clamp01(sfx_volume);
    }

    /// Update 3D distances (in meters) to nearby traffic cars, streetcar/trams,
    /// and approaching pursuers for distance-attenuated spatial ambient mixing.
    /// Non-finite or negative distances are normalized to `None`.
    pub fn set_spatial_distances(
        &mut self,
        nearest_traffic_dist_m: Option<f32>,
        nearest_tram_dist_m: Option<f32>,
        pursuer_dist_m: Option<f32>,
    ) {
        let sanitize = |d: Option<f32>| d.filter(|v| v.is_finite() && *v >= 0.0);
        self.nearest_traffic_dist_m = sanitize(nearest_traffic_dist_m);
        self.nearest_tram_dist_m = sanitize(nearest_tram_dist_m);
        self.pursuer_dist_m = sanitize(pursuer_dist_m);
        self.spatial_sources.traffic_horn_pos = None;
        self.spatial_sources.nearest_traffic_pos = None;
        self.spatial_sources.nearest_tram_pos = None;
        self.spatial_sources.pursuer_pos = None;
    }

    /// Update 3D listener pose and spatial sound source positions for stereo
    /// panning in [`Self::mix_music_into`] and 3D `RuntimeAudio` placement in
    /// [`sync_gameplay_audio`].
    ///
    /// Also refreshes `nearest_traffic_dist_m`, `nearest_tram_dist_m`, and
    /// `pursuer_dist_m` for compatibility with distance-based observers.
    pub fn set_spatial_sources(&mut self, sources: SpatialAudioSources) {
        let listener_pos = sanitize_finite_pos3(sources.listener_pos).unwrap_or([0.0; 3]);
        let listener_right = sanitize_finite_pos3(sources.listener_right)
            .filter(|r| (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]) > 1e-12)
            .unwrap_or([1.0, 0.0, 0.0]);
        let sanitized = SpatialAudioSources {
            listener_pos,
            listener_right,
            traffic_horn_pos: sources.traffic_horn_pos.and_then(sanitize_finite_pos3),
            nearest_traffic_pos: sources.nearest_traffic_pos.and_then(sanitize_finite_pos3),
            nearest_tram_pos: sources.nearest_tram_pos.and_then(sanitize_finite_pos3),
            pursuer_pos: sources.pursuer_pos.and_then(sanitize_finite_pos3),
            siren_pos: sources.siren_pos.and_then(sanitize_finite_pos3),
            gunshot_pos: sources.gunshot_pos.and_then(sanitize_finite_pos3),
            explosion_pos: sources.explosion_pos.and_then(sanitize_finite_pos3),
            voice_pos: sources.voice_pos.and_then(sanitize_finite_pos3),
        };
        if sanitized.traffic_horn_pos.is_some() && self.spatial_sources.traffic_horn_pos.is_none() {
            self.ambient_wavs.traffic_horn_cursor = 0;
        }
        self.nearest_traffic_dist_m = sanitized
            .nearest_traffic_pos
            .map(|p| vec3_distance(listener_pos, p));
        self.nearest_tram_dist_m = sanitized
            .nearest_tram_pos
            .map(|p| vec3_distance(listener_pos, p));
        self.pursuer_dist_m = sanitized
            .pursuer_pos
            .map(|p| vec3_distance(listener_pos, p));
        self.spatial_sources = sanitized;
    }

    /// Trigger a 3D stereo-panned explosion blast mixed inside
    /// [`Self::mix_music_into`] (playing the real `A0.dta` explosion WAV when
    /// loaded, falling back to procedural sub-rumble in archive-less tests).
    /// When `source_pos` is `None`, falls back to `spatial_sources.explosion_pos`
    /// or centered stereo if unset.
    pub fn trigger_explosion_boom(&mut self, source_pos: Option<[f32; 3]>) {
        self.explosion_boom_pos = source_pos
            .and_then(sanitize_finite_pos3)
            .or(self.spatial_sources.explosion_pos);
        self.ambient_wavs.explosion_cursor = 0;
        let wav_frames = (self.ambient_wavs.explosion_pcm.len() / 2) as u32;
        self.explosion_boom_remaining_samples = if wav_frames > 0 {
            wav_frames
        } else {
            EXPLOSION_BOOM_SAMPLES
        };
        self.explosion_boom_elapsed_samples = 0;
    }

    /// Update the active 3D listener `(pos, forward)` pose used for spatial
    /// voice-over and ambient stereo panning (left-handed LS3DF:
    /// `right = up × forward`).
    pub fn set_listener_pose(&mut self, listener_pos: [f32; 3], listener_forward: [f32; 3]) {
        let pos = sanitize_finite_pos3(listener_pos).unwrap_or([0.0; 3]);
        let fwd = sanitize_direction(listener_forward);
        let right = sanitize_direction([fwd[2], 0.0, -fwd[0]]);
        self.spatial_sources.listener_pos = pos;
        self.spatial_sources.listener_right = right;
    }

    /// Whether real `A0.dta` traffic engine loop PCM is loaded.
    pub fn has_ambient_wav_traffic(&self) -> bool {
        self.ambient_wavs.traffic_loop_pcm.len() >= 2
    }

    /// Whether real `A0.dta` streetcar/tram roll loop PCM is loaded.
    pub fn has_ambient_wav_tram(&self) -> bool {
        self.ambient_wavs.tram_roll_pcm.len() >= 2
    }

    /// Whether real `A0.dta` pursuer engine or siren loop PCM is loaded.
    pub fn has_ambient_wav_pursuer(&self) -> bool {
        self.ambient_wavs.pursuer_engine_pcm.len() >= 2
            || self.ambient_wavs.pursuer_siren_pcm.len() >= 2
    }

    /// Whether real `A0.dta` explosion blast WAV PCM is loaded.
    pub fn has_ambient_wav_explosion(&self) -> bool {
        self.ambient_wavs.explosion_pcm.len() >= 2
    }

    /// Load real `A0.dta` stereo WAV loops/one-shots for nearby traffic engines,
    /// streetcar/tram roll & bell, police pursuit engine & siren, and explosion
    /// blasts. Missing WAVs leave their buffers empty so procedural fallbacks
    /// continue working automatically in synthetic unit tests.
    pub fn load_ambient_wav_bank_from_installation(
        &mut self,
        installation: &lhr_assets::Installation,
    ) -> usize {
        let Ok(asset_paths) = installation.asset_paths("sounds") else {
            return 0;
        };
        self.load_ambient_wav_bank_from_catalog(installation, &asset_paths)
    }

    pub(super) fn load_ambient_wav_bank_from_catalog(
        &mut self,
        installation: &lhr_assets::Installation,
        asset_paths: &[String],
    ) -> usize {
        let mut wavs: Vec<(String, String)> = asset_paths
            .iter()
            .filter_map(|raw| {
                let norm = raw.replace('\\', "/");
                let lower = norm.to_ascii_lowercase();
                if lower.ends_with(".wav") {
                    Some((lower, norm))
                } else {
                    None
                }
            })
            .collect();
        wavs.sort_unstable_by(|a, b| a.0.cmp(&b.0));

        let find_preferred = |preferred: &[&str]| -> Option<String> {
            for &target in preferred {
                let target_base = target.rsplit('/').next().unwrap_or(target);
                if let Some((_, orig)) = wavs.iter().find(|(lower, _)| {
                    lower == target || lower.rsplit('/').next() == Some(target_base)
                }) {
                    return Some(orig.clone());
                }
            }
            None
        };

        let mut loaded = 0usize;
        let load_buf = |path: Option<String>, max_s: f32| -> Option<Vec<f32>> {
            let path = path?;
            Self::decode_installation_wav_stereo_f32_bounded(installation, &path, max_s)
                .ok()
                .flatten()
                .filter(|pcm| pcm.len() >= 2)
        };

        if self.ambient_wavs.traffic_horn_pcm.is_empty() {
            let horn = super::sound_catalog::select_authentic_gameplay_sound_paths_from_catalog(
                asset_paths,
            )
            .horn;
            if let Some(pcm) = load_buf(horn, 3.0) {
                self.ambient_wavs.traffic_horn_pcm = pcm;
                loaded += 1;
            }
        }
        if self.ambient_wavs.traffic_loop_pcm.is_empty() {
            if let Some(pcm) = load_buf(
                find_preferred(&[
                    "sounds/forda_npc.wav",
                    "sounds/fordt_npc.wav",
                    "sounds/chev6_npc.wav",
                    "sounds/fordv8_npc.wav",
                    "sounds/buick_npc.wav",
                    "sounds/cad_npc.wav",
                    "sounds/truck_npc.wav",
                ]),
                6.0,
            ) {
                self.ambient_wavs.traffic_loop_pcm = pcm;
                self.ambient_wavs.traffic_cursor = 0;
                loaded += 1;
            }
        }
        if self.ambient_wavs.tram_roll_pcm.is_empty() {
            if let Some(pcm) = load_buf(
                find_preferred(&[
                    "sounds/tram1.wav",
                    "sounds/tram2.1.wav",
                    "sounds/tram3.1.wav",
                    "sounds/railway.wav",
                ]),
                6.0,
            ) {
                self.ambient_wavs.tram_roll_pcm = pcm;
                self.ambient_wavs.tram_roll_cursor = 0;
                loaded += 1;
            }
        }
        if self.ambient_wavs.tram_bell_pcm.is_empty() {
            if let Some(pcm) = load_buf(
                find_preferred(&[
                    "sounds/m_bell1.wav",
                    "sounds/m_bell2.wav",
                    "sounds/tram2.2.wav",
                ]),
                4.0,
            ) {
                self.ambient_wavs.tram_bell_pcm = pcm;
                self.ambient_wavs.tram_bell_cursor = 0;
                loaded += 1;
            }
        }
        if self.ambient_wavs.pursuer_engine_pcm.is_empty() {
            if let Some(pcm) = load_buf(
                find_preferred(&[
                    "sounds/fordv8_npc.wav",
                    "sounds/chev6_npc.wav",
                    "sounds/forda_npc.wav",
                    "sounds/fordv8_0.wav",
                ]),
                6.0,
            ) {
                self.ambient_wavs.pursuer_engine_pcm = pcm;
                self.ambient_wavs.pursuer_engine_cursor = 0;
                loaded += 1;
            }
        }
        if self.ambient_wavs.pursuer_siren_pcm.is_empty() {
            if let Some(pcm) = load_buf(
                find_preferred(&[
                    "sounds/sirene1.wav",
                    "sounds/sirene2.wav",
                    "sounds/m_police.wav",
                ]),
                6.0,
            ) {
                self.ambient_wavs.pursuer_siren_pcm = pcm;
                self.ambient_wavs.pursuer_siren_cursor = 0;
                loaded += 1;
            }
        }
        if self.ambient_wavs.explosion_pcm.is_empty() {
            if let Some(pcm) = load_buf(
                find_preferred(&["sounds/expl1.wav", "sounds/cardeath.wav"]),
                6.0,
            ) {
                self.ambient_wavs.explosion_pcm = pcm;
                self.ambient_wavs.explosion_cursor = 0;
                loaded += 1;
            }
        }
        loaded
    }

    pub(super) fn load_vehicle_layers_from_catalog(
        &mut self,
        installation: &lhr_assets::Installation,
        asset_paths: &[String],
    ) {
        let active_bank =
            resolve_vehicle_sound_bank_from_catalog(&self.player_vehicle_model, asset_paths);
        if self.vehicle_layers.wind_road_pcm.is_empty() {
            if let Some(path) = active_bank.wind_road.as_deref() {
                if let Ok(Some(pcm)) =
                    Self::decode_installation_wav_stereo_f32_bounded(installation, path, 6.0)
                {
                    if pcm.len() >= 2 {
                        self.vehicle_layers.wind_road_pcm = pcm;
                        self.vehicle_layers.wind_road_cursor = 0;
                    }
                }
            }
        }

        // Cache per-class engine WAV bytes (deduplicated by path) and decel/reverse PCM
        // so `set_player_vehicle_model(&mut self, model_name)` can swap banks dynamically
        // during `sync_gameplay_audio` with zero leaks and zero extra upfront slots.
        let mut raw_cache: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut decel_cache: BTreeMap<String, Vec<f32>> = BTreeMap::new();
        let mut reverse_cache: BTreeMap<String, Vec<f32>> = BTreeMap::new();

        for class in VehicleSoundClass::ALL {
            let probe_name = match class {
                VehicleSoundClass::BoltModelT => "fordt",
                VehicleSoundClass::BoltModelA => "forda",
                VehicleSoundClass::BoltV8 => "fordv8",
                VehicleSoundClass::SchubertSix => "schubert",
                VehicleSoundClass::LassiterV16 => "lassiter",
                VehicleSoundClass::Thor810 => "thor",
                VehicleSoundClass::SilverFletcher => "silver",
                VehicleSoundClass::CelesteMarque => "celeste",
                VehicleSoundClass::RaceCar => "race",
                VehicleSoundClass::Truck => "truck",
                VehicleSoundClass::Bus => "bus",
                VehicleSoundClass::Police => "police",
                VehicleSoundClass::CoupeSedan => "buick",
            };
            let bank = resolve_vehicle_sound_bank_from_catalog(probe_name, asset_paths);
            if let Some(idle_path) = bank.idle {
                let normalized = idle_path.replace('\\', "/");
                let bytes = raw_cache.entry(normalized.clone()).or_insert_with(|| {
                    installation
                        .read_optional(&normalized)
                        .ok()
                        .flatten()
                        .unwrap_or_default()
                });
                if !bytes.is_empty() {
                    self.vehicle_layers
                        .cached_engine_wavs
                        .insert(class, (normalized, bytes.clone()));
                }
            }
            if let Some(decel_path) = bank.decel {
                let normalized = decel_path.replace('\\', "/");
                let pcm = decel_cache.entry(normalized.clone()).or_insert_with(|| {
                    Self::decode_installation_wav_stereo_f32_bounded(installation, &normalized, 6.0)
                        .ok()
                        .flatten()
                        .unwrap_or_default()
                });
                if pcm.len() >= 2 {
                    self.vehicle_layers
                        .cached_decel_pcm
                        .insert(class, pcm.clone());
                }
            }
            if let Some(rev_path) = bank.reverse {
                let normalized = rev_path.replace('\\', "/");
                let pcm = reverse_cache.entry(normalized.clone()).or_insert_with(|| {
                    Self::decode_installation_wav_stereo_f32_bounded(installation, &normalized, 6.0)
                        .ok()
                        .flatten()
                        .unwrap_or_default()
                });
                if pcm.len() >= 2 {
                    self.vehicle_layers
                        .cached_reverse_pcm
                        .insert(class, pcm.clone());
                }
            }
        }

        if let Some(decel) = self
            .vehicle_layers
            .cached_decel_pcm
            .get(&self.player_vehicle_sound_class)
        {
            self.vehicle_layers.decel_pcm = decel.clone();
            self.vehicle_layers.decel_cursor = 0;
        }
        if let Some(rev) = self
            .vehicle_layers
            .cached_reverse_pcm
            .get(&self.player_vehicle_sound_class)
        {
            self.vehicle_layers.reverse_pcm = rev.clone();
            self.vehicle_layers.reverse_cursor = 0.0;
        }
    }

    /// Replace the looping background music buffer (interleaved stereo `f32` at
    /// 44,100 Hz) and set its mix gain (`0.0..=1.0`).
    pub fn set_music_pcm(&mut self, mut stereo_f32: Vec<f32>, gain: f32) {
        if !stereo_f32.len().is_multiple_of(2) {
            stereo_f32.pop();
        }
        for sample in &mut stereo_f32 {
            if !sample.is_finite() {
                *sample = 0.0;
            }
        }
        self.music_pcm = stereo_f32;
        self.music_cursor = 0;
        self.music_gain = clamp01(gain);
        self.music_track = None;
    }

    /// Stop and clear any loaded looping background music PCM.
    pub fn clear_music(&mut self) {
        self.streams = streams::StreamAudio::default();
        self.music_pcm.clear();
        self.music_cursor = 0;
        self.music_gain = 0.0;
        self.music_track = None;
    }

    /// Whether a non-empty background music track is currently active.
    pub fn has_music(&self) -> bool {
        self.music_pcm.len() >= 2 && self.music_gain > 0.0
    }

    /// Currently loaded mission music track path, if loaded via
    /// [`Self::load_and_play_mission_music`].
    pub fn music_track(&self) -> Option<&str> {
        self.music_track.as_deref()
    }

    /// Current background music mix gain (`0.0..=1.0`).
    pub fn music_gain(&self) -> f32 {
        self.music_gain
    }

    /// Update the background music mix gain (`0.0..=1.0`) without resetting
    /// the playback cursor.
    pub fn set_music_gain(&mut self, gain: f32) {
        self.music_gain = clamp01(gain);
    }

    /// Decode an explicit OGG soundtrack asset at `track_path` from
    /// `installation` (bounded by `max_seconds`) and start looping playback at
    /// `gain`, reusing [`mafia_music::decode_ogg_to_stereo_f32`] and
    /// [`Self::set_music_pcm`].
    ///
    /// Returns `Ok(false)` if the OGG file is absent from `installation`, or
    /// `Ok(true)` if the track is loaded (or already active).
    pub fn load_and_play_track_path(
        &mut self,
        installation: &lhr_assets::Installation,
        track_path: &str,
        gain: f32,
        max_seconds: f32,
    ) -> Result<bool, String> {
        let normalized = track_path.replace('\\', "/");
        if self
            .music_track
            .as_deref()
            .is_some_and(|current| current.eq_ignore_ascii_case(&normalized))
            && self.music_pcm.len() >= 2
        {
            self.music_gain = clamp01(gain);
            return Ok(true);
        }
        let Some(ogg_bytes) = installation
            .read_optional(&normalized)
            .map_err(|error| format!("reading music track {track_path}: {error:?}"))?
        else {
            return Ok(false);
        };
        let pcm = mafia_music::decode_ogg_to_stereo_f32(&ogg_bytes, max_seconds)?;
        self.set_music_pcm(pcm, gain);
        self.music_track = Some(normalized);
        Ok(true)
    }

    /// Resolve the Mafia 1 OGG soundtrack for `mission` / `mise01_phase`,
    /// decode it from `installation` (bounded by `max_seconds`), and start
    /// looping playback at `gain`.
    ///
    /// Returns `Ok(false)` if the OGG file is absent from `installation`, or
    /// `Ok(true)` if the track is loaded (or already active).
    pub fn load_and_play_mission_music(
        &mut self,
        installation: &lhr_assets::Installation,
        mission: &str,
        mise01_phase: Option<Mise01Phase>,
        gain: f32,
        max_seconds: f32,
    ) -> Result<bool, String> {
        let track = mafia_music::music_track_for_mission(mission, mise01_phase);
        self.load_and_play_track_path(installation, track, gain, max_seconds)
    }

    /// Start a one-shot stereo voice-over PCM clip (interleaved stereo `f32` at
    /// 44,100 Hz) at `gain` (clamped to `0.0..=2.0`) on the primary voice channel.
    pub fn play_voice_pcm(&mut self, mut stereo_f32: Vec<f32>, gain: f32) {
        if !stereo_f32.len().is_multiple_of(2) {
            stereo_f32.pop();
        }
        let clamped_gain = if gain.is_finite() {
            gain.clamp(0.0, 2.0)
        } else {
            0.0
        };
        if stereo_f32.len() < 2 || clamped_gain <= 0.0 {
            self.clear_primary_voice();
            return;
        }
        for sample in &mut stereo_f32 {
            if !sample.is_finite() {
                *sample = 0.0;
            }
        }
        self.clear_primary_voice();
        self.voice_pcm = stereo_f32;
        self.voice_cursor = 0;
        self.voice_gain = clamped_gain;
        self.voice_world_pos = None;
        self.voice_use_spatial_source_pos = true;
        self.voice_age_seq = self.next_voice_seq;
        self.next_voice_seq = self.next_voice_seq.wrapping_add(1);
    }

    /// Queue a 3D spatialized voice-over PCM clip (interleaved stereo `f32` at
    /// 44,100 Hz) into the 4-channel spatial voice pool (`MAX_SPATIAL_VOICE_CHANNELS = 4`).
    ///
    /// When `world_pos` is `Some([x, y, z])`, applies constant-power 3D stereo
    /// panning and inverse-distance attenuation against the active listener pose;
    /// when `None` (narration/radio), plays centered stereo. Ducks music cleanly
    /// while any voice channel is active.
    pub fn play_spatial_voice(&mut self, pcm: Vec<f32>, world_pos: Option<[f32; 3]>) {
        self.play_spatial_voice_with_gain(pcm, 1.0, world_pos);
    }

    /// Queue a 3D spatialized voice-over PCM clip with explicit `gain` (`0.0..=2.0`)
    /// into the 4-channel spatial voice pool.
    pub fn play_spatial_voice_with_gain(
        &mut self,
        mut stereo_f32: Vec<f32>,
        gain: f32,
        world_pos: Option<[f32; 3]>,
    ) {
        if !stereo_f32.len().is_multiple_of(2) {
            stereo_f32.pop();
        }
        let clamped_gain = if gain.is_finite() {
            gain.clamp(0.0, 2.0)
        } else {
            0.0
        };
        if stereo_f32.len() < 2 || clamped_gain <= 0.0 {
            return;
        }
        for sample in &mut stereo_f32 {
            if !sample.is_finite() {
                *sample = 0.0;
            }
        }
        let sanitized_pos = world_pos.and_then(sanitize_finite_pos3);
        self.spatial_voices.retain(SpatialVoiceChannel::is_active);
        let seq = self.next_voice_seq;
        self.next_voice_seq = self.next_voice_seq.wrapping_add(1);

        if !self.has_primary_voice() {
            self.clear_primary_voice();
            self.voice_pcm = stereo_f32;
            self.voice_cursor = 0;
            self.voice_gain = clamped_gain;
            self.voice_world_pos = sanitized_pos;
            self.voice_use_spatial_source_pos = false;
            self.voice_age_seq = seq;
            return;
        }
        if self.spatial_voices.len() < MAX_SPATIAL_VOICE_CHANNELS - 1 {
            self.spatial_voices.push(SpatialVoiceChannel {
                pcm: stereo_f32,
                cursor: 0,
                gain: clamped_gain,
                world_pos: sanitized_pos,
                age_seq: seq,
                speech: None,
            });
            return;
        }
        // Pool full (4 active channels): evict the oldest channel, preferring
        // non-recorder channels over an active tracked `SpeechPlayback`.
        let oldest_extra = self
            .spatial_voices
            .iter()
            .enumerate()
            .min_by_key(|(_, ch)| ch.age_seq)
            .map(|(i, ch)| (i, ch.age_seq));
        let replace_primary = self.speech.is_none()
            && oldest_extra.is_none_or(|(_, extra_seq)| self.voice_age_seq <= extra_seq);
        if replace_primary {
            self.clear_primary_voice();
            self.voice_pcm = stereo_f32;
            self.voice_cursor = 0;
            self.voice_gain = clamped_gain;
            self.voice_world_pos = sanitized_pos;
            self.voice_use_spatial_source_pos = false;
            self.voice_age_seq = seq;
        } else if let Some((idx, _)) = oldest_extra {
            if let Some(old_speech) = self.spatial_voices[idx].speech.take() {
                old_speech.finish();
            }
            self.spatial_voices[idx] = SpatialVoiceChannel {
                pcm: stereo_f32,
                cursor: 0,
                gain: clamped_gain,
                world_pos: sanitized_pos,
                age_seq: seq,
                speech: None,
            };
        }
    }

    /// Move the active primary voice (including its live `SpeechPlayback` cursor)
    /// into the concurrent 4-channel spatial voice pool at `world_pos` without
    /// stopping or finishing it, freeing Channel 0 for a concurrent speaker.
    pub fn promote_primary_voice_to_spatial(&mut self, world_pos: Option<[f32; 3]>) -> bool {
        if !self.has_primary_voice() {
            return false;
        }
        self.prune_inactive_spatial_voices();
        let pcm = std::mem::take(&mut self.voice_pcm);
        let cursor = self.voice_cursor;
        let gain = self.voice_gain;
        let speech = self.speech.take();
        let seq = self.voice_age_seq;
        let pos = world_pos
            .and_then(sanitize_finite_pos3)
            .or(self.voice_world_pos);
        self.voice_cursor = 0;
        self.voice_gain = 0.0;
        self.voice_world_pos = None;
        self.voice_use_spatial_source_pos = true;

        if self.spatial_voices.len() >= MAX_SPATIAL_VOICE_CHANNELS - 1 {
            if let Some((idx, _)) = self
                .spatial_voices
                .iter()
                .enumerate()
                .min_by_key(|(_, ch)| ch.age_seq)
            {
                let mut evicted = self.spatial_voices.remove(idx);
                if let Some(old_speech) = evicted.speech.take() {
                    old_speech.finish();
                }
            }
        }
        self.spatial_voices.push(SpatialVoiceChannel {
            pcm,
            cursor,
            gain,
            world_pos: pos,
            age_seq: seq,
            speech,
        });
        true
    }

    fn prune_inactive_spatial_voices(&mut self) {
        for ch in &mut self.spatial_voices {
            if !ch.is_active() {
                if let Some(speech) = ch.speech.take() {
                    speech.finish();
                }
            }
        }
        self.spatial_voices.retain(SpatialVoiceChannel::is_active);
    }

    /// Number of currently active concurrent voice channels (`0..=4`).
    pub fn active_voice_count(&self) -> usize {
        usize::from(self.has_primary_voice())
            + self
                .spatial_voices
                .iter()
                .filter(|ch| ch.is_active())
                .count()
    }

    /// Decode a WAV asset at `path` from `installation` into 44,100 Hz
    /// interleaved stereo `f32` PCM — first via pure-Rust [`crate::runtime_audio::PcmSource::from_wav`]
    /// (requiring no external `ffmpeg`), falling back to `ffmpeg` via
    /// [`mafia_music::decode_audio_bytes_to_stereo_f32`] for non-PCM codecs.
    fn decode_installation_wav_stereo_f32(
        installation: &lhr_assets::Installation,
        path: &str,
    ) -> Result<Option<Vec<f32>>, String> {
        Self::decode_installation_wav_stereo_f32_bounded(
            installation,
            path,
            mafia_music::MAX_MUSIC_SECONDS,
        )
    }

    pub(super) fn decode_installation_wav_stereo_f32_bounded(
        installation: &lhr_assets::Installation,
        path: &str,
        max_seconds: f32,
    ) -> Result<Option<Vec<f32>>, String> {
        let normalized = path.replace('\\', "/");
        let Some(wav_bytes) = installation
            .read_optional(&normalized)
            .map_err(|error| format!("reading voice track {path}: {error:?}"))?
        else {
            return Ok(None);
        };

        if let Ok(source) = crate::runtime_audio::PcmSource::from_wav(&normalized, &wav_bytes) {
            let src_frames = source.frames();
            if src_frames > 0 && source.sample_rate > 0 {
                let max_out_frames =
                    (max_seconds * mafia_music::MUSIC_SAMPLE_RATE as f32).ceil() as usize;
                let exact_out_frames = ((src_frames as f64)
                    * f64::from(mafia_music::MUSIC_SAMPLE_RATE)
                    / f64::from(source.sample_rate))
                .ceil() as usize;
                let out_frames = exact_out_frames.clamp(1, max_out_frames.max(1));

                let scratch = RuntimeAudio::default();
                let handle = BRIDGE_SOUND_HANDLE_BASE;
                if scratch.create_sound_at(handle).is_ok() {
                    if let Ok(id) = scratch.sound_id_from_handle(handle) {
                        if matches!(
                            scratch.open_wav_bytes(handle, &normalized, &wav_bytes),
                            Ok(true)
                        ) {
                            let prepared = scratch
                                .set_listener([0.0; 3], [1.0, 0.0, 0.0], None)
                                .and_then(|()| scratch.set_sound_kind(&id, SoundKind::Ambient))
                                .and_then(|()| scratch.set_sound_looping(&id, false))
                                .and_then(|()| scratch.set_sound_volume(&id, 1.0))
                                .and_then(|()| scratch.set_sound_frequency(&id, 1.0))
                                .and_then(|()| scratch.set_sound_playback(&id, true, true));
                            if prepared.is_ok() {
                                let mut stereo = vec![0.0_f32; out_frames * 2];
                                if scratch
                                    .mix_stereo(mafia_music::MUSIC_SAMPLE_RATE, &mut stereo)
                                    .is_ok()
                                {
                                    return Ok(Some(stereo));
                                }
                            }
                        }
                    }
                }
            }
        }

        let pcm = mafia_music::decode_audio_bytes_to_stereo_f32(&wav_bytes, "wav", max_seconds)?;
        Ok(Some(pcm))
    }

    /// Decode a WAV voice-over clip at `path` from `installation` and start
    /// one-shot stereo playback at `gain` (automatically ducking background
    /// music to `0.45x` during [`Self::mix_music_into`]).
    ///
    /// Uses pure-Rust [`crate::runtime_audio::PcmSource::from_wav`] first without
    /// requiring external `ffmpeg`, falling back to `decode_audio_bytes_to_stereo_f32`.
    /// Returns `Ok(false)` if `path` is absent from `installation`, or
    /// `Ok(true)` once queued for playback.
    pub fn play_voice_from_installation(
        &mut self,
        installation: &lhr_assets::Installation,
        path: &str,
        gain: f32,
    ) -> Result<bool, String> {
        let Some(pcm) = Self::decode_installation_wav_stereo_f32(installation, path)? else {
            return Ok(false);
        };
        if pcm.len() < 2 {
            return Ok(false);
        }
        self.play_voice_pcm(pcm, gain);
        Ok(self.has_voice())
    }

    /// Decode a chapter voice-over WAV at `rel_path` from `installation` (first
    /// via pure-Rust `PcmSource::from_wav`, falling back to
    /// `decode_audio_bytes_to_stereo_f32`) and queue it into `voice_pcm` at full
    /// voice gain with automatic `0.45x` music ducking during mixing.
    ///
    /// Returns `true` if queued for playback, or `false` if absent or undecodable.
    pub fn play_voice_track(
        &mut self,
        installation: &lhr_assets::Installation,
        rel_path: &str,
    ) -> bool {
        matches!(
            self.play_voice_from_installation(installation, rel_path, 1.0),
            Ok(true)
        )
    }

    fn clear_primary_voice(&mut self) {
        if let Some(speech) = self.speech.take() {
            speech.finish();
        }
        self.voice_pcm.clear();
        self.voice_cursor = 0;
        self.voice_gain = 0.0;
        self.voice_world_pos = None;
        self.voice_use_spatial_source_pos = true;
    }

    fn has_primary_voice(&self) -> bool {
        self.voice_cursor + 1 < self.voice_pcm.len()
            && self.voice_gain > 0.0
            && self.speech.as_ref().is_none_or(|s| !s.stop.stopped())
    }

    /// Stop and clear all active one-shot voice-over PCM buffers across the
    /// primary channel and all concurrent 3D spatial voice channels.
    pub fn clear_voice(&mut self) {
        self.clear_primary_voice();
        for mut ch in self.spatial_voices.drain(..) {
            if let Some(speech) = ch.speech.take() {
                speech.finish();
            }
        }
    }

    /// Whether any one-shot voice-over channel is currently playing.
    pub fn has_voice(&self) -> bool {
        self.has_primary_voice()
            || self
                .spatial_voices
                .iter()
                .any(SpatialVoiceChannel::is_active)
    }

    /// Additively mix looping background music, up to 4 concurrent 3D
    /// spatialized voice-over channels, real `A0.dta` driving layers (wind/road
    /// rush, off-throttle decel, reverse whine), and 3D distance-attenuated
    /// ambient/explosion audio (real `A0.dta` WAVs with procedural fallback)
    /// underneath already-mixed stereo `f32` SFX/engine PCM.
    ///
    /// Wraps music smoothly at the end of the track, ducks music to `0.45`
    /// while any voice channel plays, applies `music_volume` to background
    /// music and `sfx_volume` to voice-over and ambient/driving audio, and
    /// auto-clears finished voice channels.
    ///
    /// Returns the number of stereo frames mixed.
    pub fn mix_music_into(&mut self, stereo_out: &mut [f32]) -> usize {
        self.discard_stopped_speech();
        self.mix_audio_block(stereo_out, None)
    }

    /// Finite-safe additive output sample accumulator and `[-1.0, 1.0]` limiter.
    fn apply_soft_limiter(base: f32, mix: f32) -> f32 {
        let sum = base + if mix.is_finite() { mix } else { 0.0 };
        if sum.is_finite() {
            sum.clamp(-1.0, 1.0)
        } else {
            0.0
        }
    }

    /// Precompute per-block voice, spatial ambient, and driving-layer stereo gains
    /// while advancing muted speech and out-of-range explosion timers cleanly.
    fn prepare_spatial_and_voice_mix(
        &mut self,
        block_samples: usize,
        sfx_vol: f32,
    ) -> BlockMixGains {
        let voice_len = self.voice_pcm.len() & !1;
        let primary_voice_gain = if self.voice_gain.is_finite() {
            self.voice_gain.clamp(0.0, 2.0) * sfx_vol
        } else {
            0.0
        };
        // Muted speech advances without contributing any mixed frames or
        // ducking music. It must not hold subsequent lines behind a silent clip.
        if primary_voice_gain == 0.0 && self.has_primary_voice() {
            self.voice_cursor = self.voice_cursor.saturating_add(block_samples);
            if self.voice_cursor >= voice_len {
                self.clear_primary_voice();
            } else if let Some(speech) = self.speech.as_ref() {
                speech.advance_to(self.voice_cursor / 2);
            }
        }
        let primary_voice_active = primary_voice_gain > 0.0 && self.has_primary_voice();

        // Prune stopped spatial channels and advance muted ones so they expire cleanly.
        self.prune_inactive_spatial_voices();
        if sfx_vol == 0.0 && !self.spatial_voices.is_empty() {
            for ch in &mut self.spatial_voices {
                let ch_len = ch.pcm.len() & !1;
                ch.cursor = ch.cursor.saturating_add(block_samples);
                if ch.cursor >= ch_len {
                    if let Some(speech) = ch.speech.take() {
                        speech.finish();
                    }
                } else if let Some(speech) = ch.speech.as_ref() {
                    speech.advance_to(ch.cursor / 2);
                }
            }
            self.spatial_voices.retain(SpatialVoiceChannel::is_active);
        }

        let listener_pos = self.spatial_sources.listener_pos;
        let listener_right = self.spatial_sources.listener_right;

        let (traffic_gain_l, traffic_gain_r) =
            if let Some(pos) = self.spatial_sources.nearest_traffic_pos {
                let (gl, gr) = stereo_pan_gains(
                    pos,
                    listener_pos,
                    listener_right,
                    SPATIAL_TRAFFIC_REF_M,
                    SPATIAL_TRAFFIC_MAX_M,
                );
                (gl * sfx_vol, gr * sfx_vol)
            } else {
                let g = self.nearest_traffic_dist_m.map_or(0.0, |d| {
                    spatial_distance_gain(d, SPATIAL_TRAFFIC_REF_M, SPATIAL_TRAFFIC_MAX_M)
                }) * sfx_vol;
                (g, g)
            };
        let (tram_gain_l, tram_gain_r) = if let Some(pos) = self.spatial_sources.nearest_tram_pos {
            let (gl, gr) = stereo_pan_gains(
                pos,
                listener_pos,
                listener_right,
                SPATIAL_TRAM_REF_M,
                SPATIAL_TRAM_MAX_M,
            );
            (gl * sfx_vol, gr * sfx_vol)
        } else {
            let g = self.nearest_tram_dist_m.map_or(0.0, |d| {
                spatial_distance_gain(d, SPATIAL_TRAM_REF_M, SPATIAL_TRAM_MAX_M)
            }) * sfx_vol;
            (g, g)
        };
        let (pursuer_gain_l, pursuer_gain_r) = if let Some(pos) = self.spatial_sources.pursuer_pos {
            let (gl, gr) = stereo_pan_gains(
                pos,
                listener_pos,
                listener_right,
                SPATIAL_PURSUER_REF_M,
                SPATIAL_PURSUER_MAX_M,
            );
            (gl * sfx_vol, gr * sfx_vol)
        } else {
            let g = self.pursuer_dist_m.map_or(0.0, |d| {
                spatial_distance_gain(d, SPATIAL_PURSUER_REF_M, SPATIAL_PURSUER_MAX_M)
            }) * sfx_vol;
            (g, g)
        };
        let (boom_gain_l, boom_gain_r) = if self.explosion_boom_remaining_samples > 0 {
            if let Some(pos) = self
                .explosion_boom_pos
                .or(self.spatial_sources.explosion_pos)
            {
                let (gl, gr) = stereo_pan_gains(
                    pos,
                    listener_pos,
                    listener_right,
                    SPATIAL_EXPLOSION_REF_M,
                    SPATIAL_EXPLOSION_MAX_M,
                );
                (gl * sfx_vol, gr * sfx_vol)
            } else {
                (sfx_vol, sfx_vol)
            }
        } else {
            (0.0, 0.0)
        };

        let primary_voice_world_pos = self.voice_world_pos.or_else(|| {
            self.voice_use_spatial_source_pos
                .then_some(self.spatial_sources.voice_pos)
                .flatten()
        });
        let (voice_pan_l, voice_pan_r) = if let Some(pos) = primary_voice_world_pos {
            stereo_pan_gains(
                pos,
                listener_pos,
                listener_right,
                SPATIAL_VOICE_REF_M,
                SPATIAL_VOICE_MAX_M,
            )
        } else {
            (1.0, 1.0)
        };

        let mut extra_voice_params: [(f32, f32, f32); MAX_SPATIAL_VOICE_CHANNELS] =
            [(0.0, 0.0, 0.0); MAX_SPATIAL_VOICE_CHANNELS];
        let mut extra_voices_active = false;
        for (idx, ch) in self
            .spatial_voices
            .iter()
            .take(MAX_SPATIAL_VOICE_CHANNELS)
            .enumerate()
        {
            if ch.is_active() && sfx_vol > 0.0 {
                let g = ch.gain * sfx_vol;
                let (pl, pr) = if let Some(pos) = ch.world_pos {
                    stereo_pan_gains(
                        pos,
                        listener_pos,
                        listener_right,
                        SPATIAL_VOICE_REF_M,
                        SPATIAL_VOICE_MAX_M,
                    )
                } else {
                    (1.0, 1.0)
                };
                extra_voice_params[idx] = (g, pl, pr);
                if g > 0.0 {
                    extra_voices_active = true;
                }
            }
        }

        let horn_gains = self
            .spatial_sources
            .traffic_horn_pos
            .filter(|_| self.ambient_wavs.traffic_horn_pcm.len() >= 2 && sfx_vol > 0.0)
            .map(|pos| {
                let (l, r) = stereo_pan_gains(
                    pos,
                    listener_pos,
                    listener_right,
                    SPATIAL_TRAFFIC_REF_M,
                    SPATIAL_TRAFFIC_MAX_M,
                );
                (l * sfx_vol * 0.45, r * sfx_vol * 0.45)
            })
            .filter(|(l, r)| *l > 1e-4 || *r > 1e-4);
        let traffic_active = traffic_gain_l > 1e-4 || traffic_gain_r > 1e-4;
        let tram_active = tram_gain_l > 1e-4 || tram_gain_r > 1e-4;
        let pursuer_active = pursuer_gain_l > 1e-4 || pursuer_gain_r > 1e-4;
        let boom_active =
            self.explosion_boom_remaining_samples > 0 && (boom_gain_l > 1e-4 || boom_gain_r > 1e-4);
        if self.explosion_boom_remaining_samples > 0 && !boom_active {
            // Advance muted/out-of-range explosion burst so it expires naturally.
            let frames = (block_samples / 2) as u32;
            self.explosion_boom_remaining_samples =
                self.explosion_boom_remaining_samples.saturating_sub(frames);
            self.explosion_boom_elapsed_samples =
                self.explosion_boom_elapsed_samples.saturating_add(frames);
        }

        let wind_gain = if sfx_vol > 0.0 {
            self.driving_wind_gain
        } else {
            0.0
        };
        let decel_gain = if sfx_vol > 0.0 {
            self.driving_decel_gain
        } else {
            0.0
        };
        let reverse_gain = if sfx_vol > 0.0 {
            self.driving_reverse_gain
        } else {
            0.0
        };
        let reverse_pitch = f64::from(self.driving_reverse_pitch.clamp(0.5, 2.0));
        let driving_layers_active = wind_gain > 1e-4 || decel_gain > 1e-4 || reverse_gain > 1e-4;

        BlockMixGains {
            voice_len,
            primary_voice_gain,
            primary_voice_active,
            voice_pan_l,
            voice_pan_r,
            extra_voice_params,
            extra_voices_active,
            horn_gains,
            traffic_gain_l,
            traffic_gain_r,
            traffic_active,
            tram_gain_l,
            tram_gain_r,
            tram_active,
            pursuer_gain_l,
            pursuer_gain_r,
            pursuer_active,
            boom_gain_l,
            boom_gain_r,
            boom_active,
            wind_gain,
            decel_gain,
            reverse_gain,
            reverse_pitch,
            driving_layers_active,
        }
    }

    /// Mix one stereo frame of primary and spatial voice channels with 3D panning.
    #[allow(clippy::too_many_arguments)]
    fn mix_voice_spatial_dsp(
        &mut self,
        gains: &BlockMixGains,
        primary_voice_active: &mut bool,
        extra_voices_active: &mut bool,
        mix_l: &mut f32,
        mix_r: &mut f32,
        background: &mut [f32; 2],
    ) {
        if *primary_voice_active {
            let vl = self.voice_pcm[self.voice_cursor];
            let vr = self.voice_pcm[self.voice_cursor + 1];
            if vl.is_finite() {
                *mix_l += vl * gains.primary_voice_gain * gains.voice_pan_l;
            }
            if vr.is_finite() {
                *mix_r += vr * gains.primary_voice_gain * gains.voice_pan_r;
            }
            self.voice_cursor += 2;
            if self.voice_cursor + 1 >= gains.voice_len {
                self.clear_primary_voice();
                *primary_voice_active = false;
            }
        }

        if *extra_voices_active {
            let mut any_extra_left = false;
            for (idx, ch) in self
                .spatial_voices
                .iter_mut()
                .take(MAX_SPATIAL_VOICE_CHANNELS)
                .enumerate()
            {
                if !ch.is_active() {
                    continue;
                }
                let (g, pl, pr) = gains.extra_voice_params[idx];
                if g > 0.0 {
                    let vl = ch.pcm[ch.cursor];
                    let vr = ch.pcm[ch.cursor + 1];
                    let contrib_l = if vl.is_finite() { vl * g * pl } else { 0.0 };
                    let contrib_r = if vr.is_finite() { vr * g * pr } else { 0.0 };
                    *mix_l += contrib_l;
                    *mix_r += contrib_r;
                    background[0] += contrib_l;
                    background[1] += contrib_r;
                }
                ch.cursor += 2;
                if ch.is_active() {
                    any_extra_left = true;
                } else if let Some(speech) = ch.speech.take() {
                    speech.finish();
                }
            }
            *extra_voices_active = any_extra_left;
        }
    }

    /// Mix one stereo frame of 3D spatialized traffic, streetcar/tram, pursuer,
    /// and explosion boom ambient layers (real `A0.dta` WAVs or procedural fallback).
    fn mix_spatial_ambient_frame(
        &mut self,
        gains: &BlockMixGains,
        sfx_vol: f32,
        boom_active: &mut bool,
        spatial_active: &mut bool,
    ) -> [f32; 2] {
        let mut out = [0.0_f32; 2];
        let t = (self.spatial_sample_index as f64) / f64::from(SPATIAL_AMBIENT_SAMPLE_RATE_HZ);
        self.spatial_sample_index = self.spatial_sample_index.wrapping_add(1);
        let sin_phase = |freq_hz: f64, offset: f64| -> f32 {
            let phase =
                (std::f64::consts::TAU * freq_hz * t + offset).rem_euclid(std::f64::consts::TAU);
            phase.sin() as f32
        };

        // Independent channel so the player horn can sound at the same time.
        if let Some((l, r)) = gains.horn_gains {
            let bank = &mut self.ambient_wavs;
            let i = bank.traffic_horn_cursor;
            let mono = (bank.traffic_horn_pcm[i] + bank.traffic_horn_pcm[i + 1]) * 0.5;
            out[0] += mono * l;
            out[1] += mono * r;
            bank.traffic_horn_cursor = if i + 3 < bank.traffic_horn_pcm.len() {
                i + 2
            } else {
                0
            };
        }
        // Nearby traffic engine: real `A0.dta` NPC engine loop WAV, or procedural fallback.
        if gains.traffic_active {
            let traffic_len = self.ambient_wavs.traffic_loop_pcm.len() & !1;
            if traffic_len >= 2 {
                if self.ambient_wavs.traffic_cursor + 1 >= traffic_len {
                    self.ambient_wavs.traffic_cursor = 0;
                }
                let sl = self.ambient_wavs.traffic_loop_pcm[self.ambient_wavs.traffic_cursor];
                let sr = self.ambient_wavs.traffic_loop_pcm[self.ambient_wavs.traffic_cursor + 1];
                self.ambient_wavs.traffic_cursor += 2;
                if self.ambient_wavs.traffic_cursor >= traffic_len {
                    self.ambient_wavs.traffic_cursor = 0;
                }
                let mono = 0.5 * (sl + sr);
                out[0] += mono * 0.28 * gains.traffic_gain_l;
                out[1] += mono * 0.28 * gains.traffic_gain_r;
            } else {
                let throb = 0.80 + 0.20 * sin_phase(4.5, 0.0);
                out[0] += (0.65 * sin_phase(58.0, 0.0) + 0.35 * sin_phase(116.0, 0.0))
                    * throb
                    * 0.10
                    * gains.traffic_gain_l;
                out[1] += (0.65 * sin_phase(58.0, 0.25) + 0.35 * sin_phase(116.0, 0.50))
                    * throb
                    * 0.10
                    * gains.traffic_gain_r;
            }
        }

        // Nearby streetcar/tram: real `A0.dta` tram roll + periodic bell WAVs, or procedural fallback.
        if gains.tram_active {
            let tram_len = self.ambient_wavs.tram_roll_pcm.len() & !1;
            if tram_len >= 2 {
                if self.ambient_wavs.tram_roll_cursor + 1 >= tram_len {
                    self.ambient_wavs.tram_roll_cursor = 0;
                }
                let sl = self.ambient_wavs.tram_roll_pcm[self.ambient_wavs.tram_roll_cursor];
                let sr = self.ambient_wavs.tram_roll_pcm[self.ambient_wavs.tram_roll_cursor + 1];
                self.ambient_wavs.tram_roll_cursor += 2;
                if self.ambient_wavs.tram_roll_cursor >= tram_len {
                    self.ambient_wavs.tram_roll_cursor = 0;
                }
                let mut mono = 0.5 * (sl + sr) * 0.30;

                let bell_len = self.ambient_wavs.tram_bell_pcm.len() & !1;
                if bell_len >= 2 {
                    if !self.ambient_wavs.tram_bell_active {
                        if self.ambient_wavs.tram_bell_cooldown_samples == 0
                            && gains.tram_gain_l.max(gains.tram_gain_r) > 0.35 * sfx_vol
                        {
                            self.ambient_wavs.tram_bell_active = true;
                            self.ambient_wavs.tram_bell_cursor = 0;
                            self.ambient_wavs.tram_bell_cooldown_samples =
                                (SPATIAL_AMBIENT_SAMPLE_RATE_HZ as u32) * 5;
                        } else {
                            self.ambient_wavs.tram_bell_cooldown_samples = self
                                .ambient_wavs
                                .tram_bell_cooldown_samples
                                .saturating_sub(1);
                        }
                    }
                    if self.ambient_wavs.tram_bell_active {
                        let bl =
                            self.ambient_wavs.tram_bell_pcm[self.ambient_wavs.tram_bell_cursor];
                        let br =
                            self.ambient_wavs.tram_bell_pcm[self.ambient_wavs.tram_bell_cursor + 1];
                        mono += 0.5 * (bl + br) * 0.22;
                        self.ambient_wavs.tram_bell_cursor += 2;
                        if self.ambient_wavs.tram_bell_cursor + 1 >= bell_len {
                            self.ambient_wavs.tram_bell_active = false;
                            self.ambient_wavs.tram_bell_cursor = 0;
                        }
                    }
                }
                out[0] += mono * gains.tram_gain_l;
                out[1] += mono * gains.tram_gain_r;
            } else {
                let rail_base = sin_phase(46.0, 0.0) * 0.55;
                let clack_pulse = (0.5 + 0.5 * sin_phase(2.4, 0.0)).powi(4);
                let metallic_l = (0.60 * sin_phase(185.0, 0.0) + 0.40 * sin_phase(310.0, 0.0))
                    * (0.25 + 0.75 * clack_pulse);
                let metallic_r = (0.60 * sin_phase(185.0, 0.35) + 0.40 * sin_phase(310.0, 0.60))
                    * (0.25 + 0.75 * clack_pulse);
                out[0] += (rail_base + 0.45 * metallic_l) * 0.11 * gains.tram_gain_l;
                out[1] += (rail_base + 0.45 * metallic_r) * 0.11 * gains.tram_gain_r;
            }
        }

        // Approaching pursuer: real `A0.dta` police engine/siren WAV loops, or procedural fallback.
        if gains.pursuer_active {
            let eng_len = self.ambient_wavs.pursuer_engine_pcm.len() & !1;
            let sir_len = self.ambient_wavs.pursuer_siren_pcm.len() & !1;
            if eng_len >= 2 || sir_len >= 2 {
                let mut mono = 0.0_f32;
                if eng_len >= 2 {
                    if self.ambient_wavs.pursuer_engine_cursor + 1 >= eng_len {
                        self.ambient_wavs.pursuer_engine_cursor = 0;
                    }
                    let el = self.ambient_wavs.pursuer_engine_pcm
                        [self.ambient_wavs.pursuer_engine_cursor];
                    let er = self.ambient_wavs.pursuer_engine_pcm
                        [self.ambient_wavs.pursuer_engine_cursor + 1];
                    self.ambient_wavs.pursuer_engine_cursor += 2;
                    if self.ambient_wavs.pursuer_engine_cursor >= eng_len {
                        self.ambient_wavs.pursuer_engine_cursor = 0;
                    }
                    mono += 0.5 * (el + er) * 0.28;
                }
                if sir_len >= 2 {
                    if self.ambient_wavs.pursuer_siren_cursor + 1 >= sir_len {
                        self.ambient_wavs.pursuer_siren_cursor = 0;
                    }
                    let sl =
                        self.ambient_wavs.pursuer_siren_pcm[self.ambient_wavs.pursuer_siren_cursor];
                    let sr = self.ambient_wavs.pursuer_siren_pcm
                        [self.ambient_wavs.pursuer_siren_cursor + 1];
                    self.ambient_wavs.pursuer_siren_cursor += 2;
                    if self.ambient_wavs.pursuer_siren_cursor >= sir_len {
                        self.ambient_wavs.pursuer_siren_cursor = 0;
                    }
                    mono += 0.5 * (sl + sr) * 0.22;
                }
                out[0] += mono * gains.pursuer_gain_l;
                out[1] += mono * gains.pursuer_gain_r;
            } else {
                let growl_mod = 0.72 + 0.28 * sin_phase(9.0, 0.0);
                out[0] += (0.55 * sin_phase(92.0, 0.0)
                    + 0.30 * sin_phase(184.0, 0.0)
                    + 0.15 * sin_phase(276.0, 0.0))
                    * growl_mod
                    * 0.13
                    * gains.pursuer_gain_l;
                out[1] += (0.55 * sin_phase(92.0, 0.20)
                    + 0.30 * sin_phase(184.0, 0.40)
                    + 0.15 * sin_phase(276.0, 0.60))
                    * growl_mod
                    * 0.13
                    * gains.pursuer_gain_r;
            }
        }

        // 3D explosion blast: real `A0.dta` explosion WAV one-shot, or procedural fallback.
        if *boom_active {
            let expl_len = self.ambient_wavs.explosion_pcm.len() & !1;
            if expl_len >= 2 && self.ambient_wavs.explosion_cursor + 1 < expl_len {
                let el = self.ambient_wavs.explosion_pcm[self.ambient_wavs.explosion_cursor];
                let er = self.ambient_wavs.explosion_pcm[self.ambient_wavs.explosion_cursor + 1];
                let mono = 0.5 * (el + er) * 0.85;
                out[0] += mono * gains.boom_gain_l;
                out[1] += mono * gains.boom_gain_r;
                self.ambient_wavs.explosion_cursor += 2;
                self.explosion_boom_elapsed_samples =
                    self.explosion_boom_elapsed_samples.saturating_add(1);
                self.explosion_boom_remaining_samples =
                    self.explosion_boom_remaining_samples.saturating_sub(1);
                if self.explosion_boom_cursor_done(expl_len) {
                    self.explosion_boom_remaining_samples = 0;
                    *boom_active = false;
                    *spatial_active = gains.horn_gains.is_some()
                        || gains.traffic_active
                        || gains.tram_active
                        || gains.pursuer_active;
                }
            } else {
                let bt =
                    (self.explosion_boom_elapsed_samples as f32) / SPATIAL_AMBIENT_SAMPLE_RATE_HZ;
                let env = (-bt * 4.5).exp();
                let sub_l = (0.55 * sin_phase(38.0, 0.0)
                    + 0.30 * sin_phase(64.0, 0.4)
                    + 0.15 * sin_phase(98.0, 0.9))
                    * env
                    * 0.42;
                let sub_r = (0.55 * sin_phase(38.0, 0.15)
                    + 0.30 * sin_phase(64.0, 0.55)
                    + 0.15 * sin_phase(98.0, 1.05))
                    * env
                    * 0.42;
                out[0] += sub_l * gains.boom_gain_l;
                out[1] += sub_r * gains.boom_gain_r;
                self.explosion_boom_elapsed_samples =
                    self.explosion_boom_elapsed_samples.saturating_add(1);
                self.explosion_boom_remaining_samples =
                    self.explosion_boom_remaining_samples.saturating_sub(1);
                if self.explosion_boom_remaining_samples == 0 {
                    *boom_active = false;
                    *spatial_active = gains.horn_gains.is_some()
                        || gains.traffic_active
                        || gains.tram_active
                        || gains.pursuer_active;
                }
            }
        }

        out
    }

    /// Mix one stereo frame of speed-scaled wind/road rush, off-throttle decel,
    /// and reverse-gear whine driving layers.
    fn mix_driving_layers_frame(&mut self, gains: &BlockMixGains) -> [f32; 2] {
        let mut layer_l = 0.0_f32;
        let mut layer_r = 0.0_f32;
        if gains.wind_gain > 1e-4 {
            let wind_len = self.vehicle_layers.wind_road_pcm.len() & !1;
            if wind_len >= 2 {
                if self.vehicle_layers.wind_road_cursor + 1 >= wind_len {
                    self.vehicle_layers.wind_road_cursor = 0;
                }
                layer_l += self.vehicle_layers.wind_road_pcm[self.vehicle_layers.wind_road_cursor]
                    * gains.wind_gain;
                layer_r += self.vehicle_layers.wind_road_pcm
                    [self.vehicle_layers.wind_road_cursor + 1]
                    * gains.wind_gain;
                self.vehicle_layers.wind_road_cursor += 2;
                if self.vehicle_layers.wind_road_cursor >= wind_len {
                    self.vehicle_layers.wind_road_cursor = 0;
                }
            }
        }
        if gains.decel_gain > 1e-4 {
            let decel_len = self.vehicle_layers.decel_pcm.len() & !1;
            if decel_len >= 2 {
                if self.vehicle_layers.decel_cursor + 1 >= decel_len {
                    self.vehicle_layers.decel_cursor = 0;
                }
                layer_l += self.vehicle_layers.decel_pcm[self.vehicle_layers.decel_cursor]
                    * gains.decel_gain;
                layer_r += self.vehicle_layers.decel_pcm[self.vehicle_layers.decel_cursor + 1]
                    * gains.decel_gain;
                self.vehicle_layers.decel_cursor += 2;
                if self.vehicle_layers.decel_cursor >= decel_len {
                    self.vehicle_layers.decel_cursor = 0;
                }
            }
        }
        if gains.reverse_gain > 1e-4 {
            let rev_frames = self.vehicle_layers.reverse_pcm.len() / 2;
            if rev_frames >= 1 {
                let idx = (self.vehicle_layers.reverse_cursor as usize) % rev_frames;
                layer_l += self.vehicle_layers.reverse_pcm[idx * 2] * gains.reverse_gain;
                layer_r += self.vehicle_layers.reverse_pcm[idx * 2 + 1] * gains.reverse_gain;
                self.vehicle_layers.reverse_cursor = (self.vehicle_layers.reverse_cursor
                    + gains.reverse_pitch)
                    % (rev_frames as f64);
            }
        }
        [layer_l, layer_r]
    }

    pub(super) fn mix_audio_block(
        &mut self,
        stereo_out: &mut [f32],
        mut voice: Option<&mut crate::runtime_audio::VoiceMix>,
    ) -> usize {
        if stereo_out.len() < 2 {
            return 0;
        }
        let music_vol = clamp01(self.music_volume);
        let sfx_vol = clamp01(self.sfx_volume);

        let music_gain = clamp01(self.music_gain) * music_vol;
        let scripted = !self.streams.block.is_empty();
        let music_active = if scripted {
            music_vol > 0.0
        } else {
            self.music_pcm.len() >= 2 && music_gain > 0.0
        };

        let block_samples = stereo_out.len() & !1;
        let gains = self.prepare_spatial_and_voice_mix(block_samples, sfx_vol);
        let mut primary_voice_active = gains.primary_voice_active;
        let mut extra_voices_active = gains.extra_voices_active;
        let mut boom_active = gains.boom_active;
        let mut spatial_active = gains.horn_gains.is_some()
            || gains.traffic_active
            || gains.tram_active
            || gains.pursuer_active
            || boom_active;
        let driving_layers_active = gains.driving_layers_active;

        if !music_active
            && !primary_voice_active
            && !extra_voices_active
            && !spatial_active
            && !driving_layers_active
        {
            self.streams.block.clear();
            return 0;
        }

        const VOICE_MUSIC_DUCK: f32 = 0.45;
        let music_len = self.music_pcm.len() & !1;
        let mut mixed_frames = 0usize;

        for frame in stereo_out.as_chunks_mut::<2>().0 {
            let mut mix_l = 0.0_f32;
            let mut mix_r = 0.0_f32;
            let primary_voiced =
                primary_voice_active && (gains.voice_pan_l > 1e-4 || gains.voice_pan_r > 1e-4);
            let extra_voiced = extra_voices_active
                && self
                    .spatial_voices
                    .iter()
                    .enumerate()
                    .take(MAX_SPATIAL_VOICE_CHANNELS)
                    .any(|(i, ch)| {
                        let (g, pl, pr) = gains.extra_voice_params[i];
                        ch.is_active() && g > 0.0 && (pl > 1e-4 || pr > 1e-4)
                    });
            let any_voiced = primary_voiced || extra_voiced;
            let duck = if any_voiced { VOICE_MUSIC_DUCK } else { 1.0 };
            let mut background = [0.0_f32; 2];

            if scripted {
                if let Some([left, right]) = self.streams.block.as_chunks::<2>().0.get(mixed_frames)
                {
                    background = [left * music_vol, right * music_vol];
                    mix_l += background[0] * duck;
                    mix_r += background[1] * duck;
                }
            } else if music_active {
                if self.music_cursor + 1 >= music_len {
                    self.music_cursor = 0;
                }
                let ml = self.music_pcm[self.music_cursor];
                let mr = self.music_pcm[self.music_cursor + 1];
                if ml.is_finite() {
                    background[0] = ml * music_gain;
                    mix_l += background[0] * duck;
                }
                if mr.is_finite() {
                    background[1] = mr * music_gain;
                    mix_r += background[1] * duck;
                }
                self.music_cursor += 2;
                if self.music_cursor >= music_len {
                    self.music_cursor = 0;
                }
            }

            self.mix_voice_spatial_dsp(
                &gains,
                &mut primary_voice_active,
                &mut extra_voices_active,
                &mut mix_l,
                &mut mix_r,
                &mut background,
            );

            if spatial_active {
                let [sl, sr] = self.mix_spatial_ambient_frame(
                    &gains,
                    sfx_vol,
                    &mut boom_active,
                    &mut spatial_active,
                );
                mix_l += sl;
                mix_r += sr;
                background[0] += sl;
                background[1] += sr;
            }

            if driving_layers_active {
                let [layer_l, layer_r] = self.mix_driving_layers_frame(&gains);
                mix_l += layer_l;
                mix_r += layer_r;
                background[0] += layer_l;
                background[1] += layer_r;
            }

            let base_l = if frame[0].is_finite() { frame[0] } else { 0.0 };
            let base_r = if frame[1].is_finite() { frame[1] } else { 0.0 };
            if primary_voiced {
                if let Some(mix) = voice.as_deref_mut() {
                    mix.without_voice.push([
                        Self::apply_soft_limiter(base_l, background[0]),
                        Self::apply_soft_limiter(base_r, background[1]),
                    ]);
                }
            }
            frame[0] = Self::apply_soft_limiter(base_l, mix_l);
            frame[1] = Self::apply_soft_limiter(base_r, mix_r);
            mixed_frames += 1;

            if !music_active
                && !primary_voice_active
                && !extra_voices_active
                && !spatial_active
                && !driving_layers_active
            {
                break;
            }
        }
        for ch in &self.spatial_voices {
            if ch.is_active() {
                if let Some(speech) = ch.speech.as_ref() {
                    speech.advance_to(ch.cursor / 2);
                }
            }
        }
        self.prune_inactive_spatial_voices();
        self.streams.block.clear();
        if let Some(speech) = self.speech.as_ref() {
            speech.advance_to(self.voice_cursor / 2);
        }
        mixed_frames
    }

    fn explosion_boom_cursor_done(&self, expl_len: usize) -> bool {
        self.explosion_boom_remaining_samples == 0
            || self.ambient_wavs.explosion_cursor + 1 >= expl_len
    }
}
