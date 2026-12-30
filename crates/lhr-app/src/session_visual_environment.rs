//! Authentic Lost Heaven visual environment derivation (`LabEnvironment`) from
//! a live [`MissionLoadSession`]'s real scene sectors, fog lights, ambient/sun
//! lights, camera far clip plane, and weather system words.
//!
//! # Backdrop-sector & sky diagnosis
//!
//! Original Mafia `scene2.bin` chunk `0x3200` (`CT_BG_COLOR`) is read and
//! ignored natively (zeroed into `scene.field_220`), while the visible sky is
//! drawn by the `Backdrop sector` (`scene.sectors[1]`, e.g. `zapad` containing
//! `Box03`/`Box02`/`slunko` in `freeride` or `Box01` in `MISE01`) and blended
//! into the horizon by the active sector's `I3DLIGHT_FOG` (`mlha`, light type
//! `5`) light.
//!
//! When `scene_render::snapshot_scene` evaluates LOD for backdrop frames using
//! the world-space camera position instead of the backdrop-space origin
//! `[0, 0, 0]`, distant player spawns (such as Freeride at `[-1985, -3, 29]`)
//! LOD-cull `Box03`/`Box02` out of `snapshot.frame.backdrop.draws`, leaving
//! only the renderer's clear color (`LabEnvironment::default().background`,
//! near-black `[0.025, 0.035, 0.055]`) with distance fog disabled.
//!
//! This module reads the real scene fog light, ambient/directional lights,
//! camera far plane, and weather words (`WSF_ON` / `WSF_SNOW` / `W_COUNT` /
//! `W_WIND`) from [`MissionLoadSession`] to populate a validated
//! [`lhr_render::LabEnvironment`] (preserving `DebugView::Source` so baked
//! lightmaps and vertex lighting stay authentic), with a tasteful Lost Heaven
//! daytime/nighttime fallback only when a scene leaves fog and ambient lights
//! absent or zeroed.
#![forbid(unsafe_code)]

use lhr_engine::{
    frame_transform::FrameKey, mission_load_session::MissionLoadSession,
    scene_ownership::SectorKey, scene_weather,
};
use lhr_render::{DebugView, FogMode, LabEnvironment, Renderer, Weather};

/// Default camera far clip plane in meters when a scene has no active camera.
const DEFAULT_CAMERA_FAR_M: f32 = 280.0;
/// Luminance threshold separating daytime vs nighttime ambient lighting.
const DAYTIME_AMBIENT_LUMINANCE_THRESHOLD: f32 = 0.25;
/// Maximum camera eye coordinate accepted by `Renderer::set_lab_environment`.
const MAX_LAB_EYE_COORD: f32 = 1.0e8;
/// Wrap period for `Renderer::set_lab_environment` preview time (seconds).
const MAX_LAB_PREVIEW_SECONDS: f32 = 1.0e6;
/// Particle count corresponding to full (`1.0`) screen-space precipitation preview.
const FULL_PRECIPITATION_PARTICLE_COUNT: f32 = 1500.0;

/// Daytime Lost Heaven fallback sky clear color (crisp 1930s sky-blue).
const FALLBACK_DAY_SKY: [f32; 3] = [0.42, 0.56, 0.72];
/// Daytime Lost Heaven fallback horizon haze fog color.
const FALLBACK_DAY_FOG: [f32; 3] = [0.38, 0.45, 0.52];
/// Nighttime Lost Heaven fallback sky clear color (deep midnight blue-indigo).
const FALLBACK_NIGHT_SKY: [f32; 3] = [0.065, 0.095, 0.165];
/// Nighttime Lost Heaven fallback atmospheric street-haze fog color.
const FALLBACK_NIGHT_FOG: [f32; 3] = [0.075, 0.095, 0.145];

/// Extracted `I3DLIGHT_FOG` / `I3DLIGHT_POINTAMBIENT` / `I3DLIGHT_POINTFOG`
/// parameters from a live scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtractedFogLight {
    /// LS3DF light type (`5` = `I3DLIGHT_FOG`, `6` = `I3DLIGHT_POINTAMBIENT`,
    /// `7` = `I3DLIGHT_POINTFOG`).
    pub light_type: u32,
    /// Unscaled diffuse RGB (`0.0..=1.0`).
    pub color: [f32; 3],
    /// Near fog fraction (`range[0] * 0.01`, e.g. `0.30` for 30%).
    pub near_frac: f32,
    /// Far fog fraction (`range[1] * 0.01`, e.g. `1.00` for 100%).
    pub far_frac: f32,
    /// Fog attenuation mode (`Linear`, `Exp`, or `Exp2`).
    pub fog_mode: FogMode,
    /// Raw exponential fog density (`light.range[0].clamp(0.0, 10.0)` for
    /// `Exp` / `Exp2`, `0.0` for `Linear`).
    pub density: f32,
}

/// Extracted `I3DLIGHT_LAYEREDFOG` (type `8`) height-attenuated fog parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtractedLayeredFog {
    pub color: [f32; 3],
    pub bottom_y: f32,
    pub top_y: f32,
    pub density: f32,
}

/// Extracted directional sun/moon light (`I3DLIGHT_DIRECTIONAL`, type `3`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtractedSunLight {
    pub color: [f32; 3],
    pub intensity: f32,
    pub direction: [f32; 3],
}

/// Raw atmospheric inputs extracted from a live [`MissionLoadSession`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtractedSceneAtmosphere {
    pub fog_light: Option<ExtractedFogLight>,
    pub layered_fog: Option<ExtractedLayeredFog>,
    pub ambient_color: Option<[f32; 3]>,
    pub sun_light: Option<ExtractedSunLight>,
    pub camera_far: f32,
    pub weather_flags: u32,
    pub weather_count: u32,
    pub weather_density: f32,
    pub weather_wind_x: f32,
}

impl Default for ExtractedSceneAtmosphere {
    fn default() -> Self {
        Self {
            fog_light: None,
            layered_fog: None,
            ambient_color: None,
            sun_light: None,
            camera_far: DEFAULT_CAMERA_FAR_M,
            weather_flags: 0,
            weather_count: 0,
            weather_density: 0.0,
            weather_wind_x: 0.15,
        }
    }
}

/// Complete presentation environment derived for a live [`MissionLoadSession`].
#[derive(Clone, Debug, PartialEq)]
pub struct SessionVisualEnvironment {
    pub environment: LabEnvironment,
    /// Active camera eye in GPU presentation space (`[x, y, -z]`, matching
    /// `scene_render.rs` Z reflection) for accurate distance-fog evaluation.
    pub eye: [f32; 3],
    /// Active camera far clip plane in meters.
    pub camera_far: f32,
    /// `true` if fog came from an enabled scene fog light rather than fallback.
    pub fog_from_scene: bool,
    /// `true` if ambient sky tint came from an enabled scene ambient light.
    pub ambient_from_scene: bool,
    /// `true` if rain/snow preview came from live scene weather words (`WSF_ON`).
    pub weather_from_scene: bool,
}

fn sanitize_unit(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn sanitize_rgb(rgb: [f32; 3]) -> [f32; 3] {
    [
        sanitize_unit(rgb[0]),
        sanitize_unit(rgb[1]),
        sanitize_unit(rgb[2]),
    ]
}

fn rgb_is_nonzero(rgb: [f32; 3]) -> bool {
    rgb[0].max(rgb[1]).max(rgb[2]) > 0.001
}

fn rgb_luminance(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = sanitize_unit(t);
    [
        sanitize_unit(a[0] + (b[0] - a[0]) * t),
        sanitize_unit(a[1] + (b[1] - a[1]) * t),
        sanitize_unit(a[2] + (b[2] - a[2]) * t),
    ]
}

/// Returns `true` for the Autoencyklopedie / Carcyclopedia indoor showroom (`autosalon`).
pub fn is_showroom_mission(mission_name: &str) -> bool {
    mission_name.trim().eq_ignore_ascii_case("autosalon")
}

/// Returns `true` for night missions (names containing `"night"` or `"noc"`,
/// or night story chapters `mise01`, `mise04`, `mise07`, `mise10`, `mise12`,
/// `mise15`, `mise16`, `mise18` including suffixed variants such as
/// `"mise04-mesto"`, `"mise07-sara"`, `"mise10-letiste"`).
pub fn is_night_mission(mission_name: &str) -> bool {
    let lower = mission_name.trim().to_ascii_lowercase();
    lower.contains("night")
        || lower.contains("noc")
        || [
            "mise01", "mise04", "mise07", "mise10", "mise12", "mise15", "mise16", "mise18",
        ]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
}

/// Convert a PC/source-space camera position `[x, y, z]` into GPU presentation
/// space `[x, y, -z]` (clamped and finite for `Renderer::set_lab_environment`).
pub fn reflect_eye_to_gpu(pc_pos: [f32; 3]) -> [f32; 3] {
    let sanitize = |v: f32| {
        if v.is_finite() {
            v.clamp(-MAX_LAB_EYE_COORD, MAX_LAB_EYE_COORD)
        } else {
            0.0
        }
    };
    [
        sanitize(pc_pos[0]),
        sanitize(pc_pos[1]),
        sanitize(-pc_pos[2]),
    ]
}

/// Read the active camera eye in GPU presentation space (`[x, y, -z]`), falling
/// back to `fallback_pc_pos` reflected along Z if no active camera is present.
pub fn presentation_camera_eye(
    session: &MissionLoadSession,
    fallback_pc_pos: [f32; 3],
) -> [f32; 3] {
    let arena = session.arena();
    if let Ok(Some(scene_key)) = session.scene() {
        if let Ok(Some(camera)) = arena.scene_active_camera(scene_key) {
            if let Ok(state) = arena.state(camera.frame()) {
                let elements = state.world.elements;
                let world_pos = [elements[12], elements[13], elements[14]];
                if world_pos.iter().all(|v| v.is_finite()) {
                    return reflect_eye_to_gpu(world_pos);
                }
            }
        }
    }
    reflect_eye_to_gpu(fallback_pc_pos)
}

fn extract_fog_light_fields(
    light_type: u32,
    raw_color: [f32; 3],
    range: [f32; 2],
    near_scaled: f32,
    far_scaled: f32,
) -> Option<ExtractedFogLight> {
    let fog_mode = match light_type {
        5 => FogMode::Linear,
        6 => FogMode::Exp,
        7 => FogMode::Exp2,
        _ => return None,
    };
    let color = sanitize_rgb(raw_color);
    if !rgb_is_nonzero(color) {
        return None;
    }
    let (near_frac, far_frac) = if far_scaled.is_finite() && far_scaled > 0.0 {
        (
            if near_scaled.is_finite() {
                near_scaled
            } else {
                0.0
            },
            far_scaled,
        )
    } else {
        (
            if range[0].is_finite() {
                range[0] * 0.01
            } else {
                0.2
            },
            if range[1].is_finite() && range[1] > 0.0 {
                range[1] * 0.01
            } else {
                1.0
            },
        )
    };
    let density = match light_type {
        6 | 7 if range[0].is_finite() => range[0].clamp(0.0, 10.0),
        _ => 0.0,
    };
    Some(ExtractedFogLight {
        light_type,
        color,
        near_frac,
        far_frac,
        fog_mode,
        density,
    })
}

fn read_fog_light_from_key(
    arena: &lhr_engine::model_loading::ModelArena,
    key: FrameKey,
) -> Option<ExtractedFogLight> {
    let state = arena.state(key).ok()?;
    if state.flags & 1 == 0 {
        return None;
    }
    let light = arena.light(key).ok()?;
    extract_fog_light_fields(
        light.light_type,
        light.color,
        light.range,
        light.near_scaled,
        light.far_scaled,
    )
}

fn candidate_sector_order(
    camera_sector: Option<SectorKey>,
    primary_sector: SectorKey,
) -> [Option<SectorKey>; 2] {
    match camera_sector {
        Some(sec) if sec != primary_sector => [Some(sec), Some(primary_sector)],
        _ => [Some(primary_sector), None],
    }
}

fn read_sector_fog_light(
    arena: &lhr_engine::model_loading::ModelArena,
    sector_key: SectorKey,
) -> Option<ExtractedFogLight> {
    let sector = arena.sector(sector_key).ok()?;
    // Fast-path: sector's selected fog_light pointer.
    if let Some(fog_key) = sector.fog_light {
        if let Some(fog) = read_fog_light_from_key(arena, fog_key) {
            return Some(fog);
        }
    }
    // Fallback scan over active lights of type 5 | 6 | 7 in this sector.
    for &light_key in &sector.lights {
        if let Some(fog) = read_fog_light_from_key(arena, light_key) {
            return Some(fog);
        }
    }
    None
}

fn select_fog_light_for_sectors<F>(
    candidate_sectors: [Option<SectorKey>; 2],
    mut read_sector_fog: F,
) -> Option<ExtractedFogLight>
where
    F: FnMut(SectorKey) -> Option<ExtractedFogLight>,
{
    for sector_key in candidate_sectors.into_iter().flatten() {
        if let Some(fog) = read_sector_fog(sector_key) {
            return Some(fog);
        }
    }
    None
}

/// Extract real fog, ambient, directional sun, camera far-plane, and weather
/// words directly from a live [`MissionLoadSession`].
///
/// # Ordering invariant
///
/// Callers must run a scene snapshot pass (`snapshot_loaded_resident_scene` or
/// `snapshot_loaded_scene`) before calling this function so that
/// `ModelArena::camera_update` -> `ModelArena::scene_get_sector` has already
/// refreshed the active camera's live `cam.sector` membership.
pub fn extract_scene_atmosphere(session: &MissionLoadSession) -> ExtractedSceneAtmosphere {
    let mut out = ExtractedSceneAtmosphere::default();
    let Ok(Some(scene_key)) = session.scene() else {
        return out;
    };
    let arena = session.arena();
    let Ok(scene) = arena.scene(scene_key) else {
        return out;
    };
    let primary_sector = scene.sectors[0];

    // Camera far clip plane and active camera sector.
    let mut camera_sector = None;
    if let Ok(Some(camera)) = arena.scene_active_camera(scene_key) {
        if let Ok(cam) = arena.camera(camera) {
            if let Some(far) = cam.scalar(0x148) {
                if far.is_finite() && far > 1.0 {
                    out.camera_far = far.clamp(10.0, 100_000.0);
                }
            }
            camera_sector = cam.sector;
        }
    }

    // Check active camera's live sector first, then Primary sector (deduplicated, allocation-free).
    let candidate_sectors = candidate_sector_order(camera_sector, primary_sector);

    // Resolve fog from the active camera sector first (its `fog_light` or active
    // lights of type 5 | 6 | 7) before falling back to `primary_sector`.
    out.fog_light = select_fog_light_for_sectors(candidate_sectors, |sector_key| {
        read_sector_fog_light(arena, sector_key)
    });

    let mut best_ambient_lum: f32 = 0.0;
    let mut best_sun_lum: f32 = 0.0;

    for sector_key in candidate_sectors.into_iter().flatten() {
        let Ok(sector) = arena.sector(sector_key) else {
            continue;
        };

        // Single pass over sector lights for layered fog, ambient, and directional sun.
        for &light_key in &sector.lights {
            let Ok(state) = arena.state(light_key) else {
                continue;
            };
            if state.flags & 1 == 0 {
                continue;
            }
            let Ok(light) = arena.light(light_key) else {
                continue;
            };
            match light.light_type {
                8 if out.layered_fog.is_none() => {
                    // I3DLIGHT_LAYEREDFOG: height-attenuated ground/river mist.
                    let color = sanitize_rgb(light.color);
                    if rgb_is_nonzero(color) {
                        let base_y = if light.position[1].is_finite() {
                            light.position[1].clamp(-10_000.0, 10_000.0)
                        } else {
                            0.0
                        };
                        let r0 = if light.range[0].is_finite() {
                            light.range[0].clamp(-1_000.0, 1_000.0)
                        } else {
                            -5.0
                        };
                        let r1 = if light.range[1].is_finite() {
                            light.range[1].clamp(-1_000.0, 1_000.0)
                        } else {
                            12.0
                        };
                        let bottom_y = (base_y + r0.min(r1)).clamp(-99_999.0, 99_998.0);
                        let top_y = if (r1 - r0).abs() > 0.1 {
                            (base_y + r0.max(r1)).clamp(bottom_y + 0.1, 99_999.0)
                        } else {
                            (bottom_y + 12.0).clamp(bottom_y + 0.1, 99_999.0)
                        };
                        let density = if light.intensity.is_finite() && light.intensity > 0.0 {
                            (light.intensity * 0.02).clamp(0.001, 0.5)
                        } else {
                            0.015
                        };
                        out.layered_fog = Some(ExtractedLayeredFog {
                            color,
                            bottom_y,
                            top_y,
                            density,
                        });
                    }
                }
                4 => {
                    // I3DLIGHT_AMBIENT: scaled_color = color * intensity.
                    let raw = if light.scaled_color.iter().all(|v| v.is_finite())
                        && rgb_is_nonzero(sanitize_rgb(light.scaled_color))
                    {
                        light.scaled_color
                    } else {
                        let p = if light.intensity.is_finite() {
                            light.intensity.max(0.0)
                        } else {
                            1.0
                        };
                        [light.color[0] * p, light.color[1] * p, light.color[2] * p]
                    };
                    let rgb = sanitize_rgb(raw);
                    let lum = rgb_luminance(rgb);
                    if lum > best_ambient_lum && rgb_is_nonzero(rgb) {
                        best_ambient_lum = lum;
                        out.ambient_color = Some(rgb);
                    }
                }
                3 => {
                    // I3DLIGHT_DIRECTIONAL: sun/moon key light.
                    let rgb = sanitize_rgb(light.color);
                    let intensity = if light.intensity.is_finite() {
                        light.intensity.clamp(0.0, 4.0)
                    } else {
                        1.0
                    };
                    let score = rgb_luminance(rgb) * intensity;
                    if score > best_sun_lum && rgb_is_nonzero(rgb) {
                        best_sun_lum = score;
                        out.sun_light = Some(ExtractedSunLight {
                            color: rgb,
                            intensity,
                            direction: light.direction,
                        });
                    }
                }
                _ => {}
            }
        }
    }

    // Read live scene weather words from SceneResources construction.
    if let Some(construction) = session.resources().construction(scene_key) {
        out.weather_flags = construction.weather_word(0x298).unwrap_or(0);
        out.weather_count = construction.weather_word(0x2c0).unwrap_or(0);
        out.weather_density = construction
            .weather_word(0x2ac)
            .map(f32::from_bits)
            .filter(|v| v.is_finite())
            .unwrap_or(0.0);
        out.weather_wind_x = construction
            .weather_word(0x2c8)
            .map(f32::from_bits)
            .filter(|v| v.is_finite())
            .unwrap_or(0.15);
    }

    out
}

/// Convert a light travel direction `[dx, dy, dz]` (pointing *from* the sun
/// toward the ground in Mafia world coordinates) into
/// `(azimuth_degrees, elevation_degrees)` for [`LabEnvironment`] in GPU
/// Z-reflected space.
fn sun_angles_from_direction(direction: [f32; 3]) -> (f32, f32) {
    if !direction.iter().all(|v| v.is_finite()) {
        return (-35.0, 45.0);
    }
    // `LabEnvironment` stores the vector pointing TOWARD the sun in GPU space,
    // which reflects Z relative to Mafia world space (`[-dx, -dy, -(-dz)]`).
    let to_sun = [-direction[0], -direction[1], direction[2]];
    let len_sq = to_sun[0] * to_sun[0] + to_sun[1] * to_sun[1] + to_sun[2] * to_sun[2];
    if !len_sq.is_finite() || len_sq < 1.0e-8 {
        return (-35.0, 45.0);
    }
    let inv = 1.0 / len_sq.sqrt();
    let nx = to_sun[0] * inv;
    let ny = (to_sun[1] * inv).clamp(-1.0, 1.0);
    let nz = to_sun[2] * inv;
    let elevation = ny.asin().to_degrees().clamp(-90.0, 90.0);
    let azimuth = nx.atan2(nz).to_degrees().clamp(-180.0, 180.0);
    (azimuth, elevation)
}

/// Build a validated [`LabEnvironment`] purely from [`ExtractedSceneAtmosphere`]
/// and `mission_name`. Returns `(env, fog_from_scene, ambient_from_scene, weather_from_scene)`.
#[allow(dead_code)]
pub fn build_lab_environment(
    atmosphere: &ExtractedSceneAtmosphere,
    mission_name: &str,
) -> (LabEnvironment, bool, bool, bool) {
    build_lab_environment_with_draw_distance(atmosphere, mission_name, 1.0)
}

/// Build a validated [`LabEnvironment`] from [`ExtractedSceneAtmosphere`],
/// `mission_name`, and user `draw_distance_multiplier` (`0.75 | 1.0 | 1.5`).
pub fn build_lab_environment_with_draw_distance(
    atmosphere: &ExtractedSceneAtmosphere,
    mission_name: &str,
    draw_distance_multiplier: f32,
) -> (LabEnvironment, bool, bool, bool) {
    let dist_scale = if draw_distance_multiplier.is_finite() && draw_distance_multiplier > 0.0 {
        draw_distance_multiplier.clamp(0.5, 2.0)
    } else {
        1.0
    };
    let camera_far = if atmosphere.camera_far.is_finite() && atmosphere.camera_far > 10.0 {
        (atmosphere.camera_far * dist_scale).clamp(10.0, 100_000.0)
    } else {
        (DEFAULT_CAMERA_FAR_M * dist_scale).clamp(10.0, 100_000.0)
    };

    let ambient_color = atmosphere
        .ambient_color
        .map(sanitize_rgb)
        .filter(|&c| rgb_is_nonzero(c));
    let ambient_from_scene = ambient_color.is_some();

    let showroom = is_showroom_mission(mission_name);

    let night_hint = if showroom {
        false
    } else {
        match ambient_color {
            Some(amb) => rgb_luminance(amb) < DAYTIME_AMBIENT_LUMINANCE_THRESHOLD,
            None => is_night_mission(mission_name),
        }
    };

    let defaults = LabEnvironment::default();

    // 1. Fog parameters from real I3DLIGHT_FOG / I3DLIGHT_POINTAMBIENT /
    //    I3DLIGHT_POINTFOG, or authentic fallback.
    let (fog_color, fog_start, fog_end, fog_mode, fog_density, fog_from_scene) =
        match atmosphere.fog_light {
            Some(fog) if rgb_is_nonzero(sanitize_rgb(fog.color)) => {
                let color = sanitize_rgb(fog.color);
                let mode = fog.fog_mode;
                let density =
                    if matches!(mode, FogMode::Exp | FogMode::Exp2) && fog.density.is_finite() {
                        let base = fog.density.clamp(0.0, 10.0);
                        if dist_scale > 0.0 {
                            (base / dist_scale).clamp(0.0, 10.0)
                        } else {
                            base
                        }
                    } else {
                        0.0
                    };
                let (start, end) = if mode == FogMode::Linear {
                    let far_frac = if fog.far_frac.is_finite() && fog.far_frac > 0.01 {
                        fog.far_frac.clamp(0.05, 10.0)
                    } else {
                        1.0
                    };
                    let near_frac = if fog.near_frac.is_finite() {
                        fog.near_frac.clamp(0.0, 0.98)
                    } else {
                        0.25
                    };
                    let end = (camera_far * far_frac).clamp(15.0, 100_000.0);
                    let start = (end * near_frac).clamp(0.0, end - 1.0);
                    (start, end)
                } else {
                    let end = (camera_far * 0.95).clamp(15.0, 100_000.0);
                    let start = (end * 0.20).clamp(0.0, end - 1.0);
                    (start, end)
                };
                (color, start, end, mode, density, true)
            }
            _ => {
                if night_hint {
                    let end = (camera_far * 0.90).clamp(40.0, 100_000.0);
                    let start = (end * 0.20).clamp(15.0, end - 1.0);
                    (
                        FALLBACK_NIGHT_FOG,
                        start,
                        end,
                        FogMode::Linear,
                        defaults.fog_density,
                        false,
                    )
                } else {
                    let end = camera_far.clamp(60.0, 100_000.0);
                    let start = (end * 0.30).clamp(20.0, end - 1.0);
                    (
                        FALLBACK_DAY_FOG,
                        start,
                        end,
                        FogMode::Linear,
                        defaults.fog_density,
                        false,
                    )
                }
            }
        };

    // 2. Sky clear color (`background`), harmonized with real scene fog + ambient.
    let background = match (fog_from_scene, ambient_color) {
        (true, Some(amb)) => {
            if rgb_luminance(amb) >= DAYTIME_AMBIENT_LUMINANCE_THRESHOLD {
                // Daytime: lift toward real sky-blue ambient while harmonizing with horizon fog.
                lerp_rgb(fog_color, amb, 0.65)
            } else {
                // Nighttime: deep atmospheric midnight indigo matching MISE01 night skybox.
                lerp_rgb(fog_color, amb, 0.45)
            }
        }
        (true, None) => fog_color,
        (false, Some(amb)) => amb,
        (false, None) => {
            if night_hint {
                FALLBACK_NIGHT_SKY
            } else {
                FALLBACK_DAY_SKY
            }
        }
    };

    // 3. Directional sun/moon & ambient balance for live dynamic mesh lighting
    //    (keeps daytime cars/humans crisp and sunlit, gives the Autoencyklopedie
    //    indoor showroom bright warm gallery lighting, and keeps nighttime actors
    //    realistically dark-ambient lit so headlights & streetlamps illuminate them).
    let (sun_color, sun_intensity, sun_azimuth_degrees, sun_elevation_degrees) = if showroom {
        ([1.0, 0.96, 0.90], 0.75, -25.0, 48.0)
    } else {
        match atmosphere.sun_light {
            Some(sun) => {
                let (az, el) = sun_angles_from_direction(sun.direction);
                let intensity = if !sun.intensity.is_finite() {
                    if night_hint {
                        0.22
                    } else {
                        0.75
                    }
                } else if sun.intensity <= 0.0 {
                    0.0
                } else if night_hint {
                    sun.intensity.clamp(0.0, 0.55)
                } else {
                    (sun.intensity * 0.55).clamp(0.25, 1.15)
                };
                (sanitize_rgb(sun.color), intensity, az, el)
            }
            None if night_hint => ([0.54, 0.60, 0.68], 0.22, -30.0, 50.0),
            None => ([1.0, 0.95, 0.85], 0.75, -35.0, 45.0),
        }
    };
    let ambient_scalar = if showroom {
        0.72
    } else {
        match ambient_color {
            Some(amb) if night_hint => rgb_luminance(amb).clamp(0.10, 0.24),
            Some(amb) => rgb_luminance(amb).clamp(0.35, 0.65),
            None if night_hint => 0.18,
            None => 0.50,
        }
    };

    // 4. Live rain/snow precipitation from LS3DF scene weather words.
    let weather_on =
        scene_weather::weather_is_on(atmosphere.weather_flags) && atmosphere.weather_count > 0;
    let (weather, precipitation, wind, weather_from_scene) = if weather_on {
        let kind = if scene_weather::weather_is_snow(atmosphere.weather_flags) {
            Weather::Snow
        } else {
            Weather::Rain
        };
        let amount =
            (atmosphere.weather_count as f32 / FULL_PRECIPITATION_PARTICLE_COUNT).clamp(0.15, 1.0);
        let wind = if atmosphere.weather_wind_x.is_finite() {
            atmosphere.weather_wind_x.clamp(-2.0, 2.0)
        } else {
            0.15
        };
        (kind, amount, wind, true)
    } else {
        (Weather::Clear, 0.0, 0.15, false)
    };

    let (
        layered_fog_enabled,
        layered_fog_color,
        layered_fog_bottom_y,
        layered_fog_top_y,
        layered_fog_density,
    ) = match atmosphere.layered_fog {
        Some(lf) if rgb_is_nonzero(sanitize_rgb(lf.color)) => {
            let bottom = if lf.bottom_y.is_finite() {
                lf.bottom_y.clamp(-99_999.0, 99_998.0)
            } else {
                defaults.layered_fog_bottom_y
            };
            let top = if lf.top_y.is_finite() && lf.top_y > bottom {
                lf.top_y.clamp(bottom + 0.1, 99_999.0)
            } else {
                (bottom + 12.0).clamp(bottom + 0.1, 99_999.0)
            };
            let density = if lf.density.is_finite() {
                lf.density.clamp(0.0, 10.0)
            } else {
                defaults.layered_fog_density
            };
            (true, sanitize_rgb(lf.color), bottom, top, density)
        }
        _ => (
            false,
            defaults.layered_fog_color,
            defaults.layered_fog_bottom_y,
            defaults.layered_fog_top_y,
            defaults.layered_fog_density,
        ),
    };

    let fog_end = fog_end.max(fog_start + 1.0).min(100_000.0);
    let fog_start = fog_start.min(fog_end - 1.0).max(0.0);

    let env = LabEnvironment {
        enabled: true,
        background,
        ambient: ambient_scalar,
        sun_intensity,
        sun_azimuth_degrees,
        sun_elevation_degrees,
        sun_color,
        exposure: 1.0,
        saturation: 1.0,
        fog_start,
        fog_end,
        fog_color,
        fog_enabled: true,
        fog_mode,
        fog_density,
        weather,
        precipitation,
        wind,
        debug_view: DebugView::Source,
        layered_fog_enabled,
        layered_fog_color,
        layered_fog_bottom_y,
        layered_fog_top_y,
        layered_fog_density,
        water_uv_scroll: [0.0, 0.0],
        dynamic_mesh_lighting: true,
    };

    (env, fog_from_scene, ambient_from_scene, weather_from_scene)
}

/// Derive a complete [`SessionVisualEnvironment`] from a live [`MissionLoadSession`].
#[allow(dead_code)]
pub fn derive_session_visual_environment(
    session: &MissionLoadSession,
    mission_name: &str,
    fallback_camera_pos_pc: [f32; 3],
) -> SessionVisualEnvironment {
    derive_session_visual_environment_with_draw_distance(
        session,
        mission_name,
        fallback_camera_pos_pc,
        1.0,
    )
}

/// Derive a complete [`SessionVisualEnvironment`] with a user draw-distance multiplier.
pub fn derive_session_visual_environment_with_draw_distance(
    session: &MissionLoadSession,
    mission_name: &str,
    fallback_camera_pos_pc: [f32; 3],
    draw_distance_multiplier: f32,
) -> SessionVisualEnvironment {
    let atmosphere = extract_scene_atmosphere(session);
    let (environment, fog_from_scene, ambient_from_scene, weather_from_scene) =
        build_lab_environment_with_draw_distance(
            &atmosphere,
            mission_name,
            draw_distance_multiplier,
        );
    let eye = presentation_camera_eye(session, fallback_camera_pos_pc);
    SessionVisualEnvironment {
        environment,
        eye,
        camera_far: atmosphere.camera_far,
        fog_from_scene,
        ambient_from_scene,
        weather_from_scene,
    }
}

/// Derive and apply the mission's authentic visual environment to `renderer`.
pub fn apply_session_visual_environment(
    renderer: &mut Renderer,
    session: &MissionLoadSession,
    mission_name: &str,
    fallback_camera_pos_pc: [f32; 3],
    preview_seconds: f32,
) -> Result<SessionVisualEnvironment, String> {
    apply_session_visual_environment_with_draw_distance(
        renderer,
        session,
        mission_name,
        fallback_camera_pos_pc,
        preview_seconds,
        1.0,
    )
}

/// Derive and apply the mission's authentic visual environment with a user
/// draw-distance multiplier.
#[allow(dead_code)]
pub fn apply_session_visual_environment_with_draw_distance(
    renderer: &mut Renderer,
    session: &MissionLoadSession,
    mission_name: &str,
    fallback_camera_pos_pc: [f32; 3],
    preview_seconds: f32,
    draw_distance_multiplier: f32,
) -> Result<SessionVisualEnvironment, String> {
    let mut derived = derive_session_visual_environment_with_draw_distance(
        session,
        mission_name,
        fallback_camera_pos_pc,
        draw_distance_multiplier,
    );
    let seconds = if preview_seconds.is_finite() && preview_seconds >= 0.0 {
        preview_seconds % MAX_LAB_PREVIEW_SECONDS
    } else {
        0.0
    };
    if seconds > 0.0 {
        derived.environment.water_uv_scroll = [
            (seconds * 0.035).rem_euclid(1.0),
            (seconds * 0.018).rem_euclid(1.0),
        ];
    }
    let night = is_night_mission(mission_name);
    let showroom = is_showroom_mission(mission_name);
    renderer.set_shadow_map(lhr_render::ShadowMapConfig {
        enabled: !night && !showroom,
        resolution: 1024,
        half_extent: 65.0,
        bias: 0.0018,
        strength: 0.38,
        focus_center: derived.eye,
    });
    renderer.set_lab_environment(derived.environment, derived.eye, seconds)?;
    Ok(derived)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freeride_real_lights_derive_authentic_daytime_sky_and_linear_fog() {
        // Exact parameters observed in real `missions/freeride/scene2.bin`.
        let atmosphere = ExtractedSceneAtmosphere {
            fog_light: Some(ExtractedFogLight {
                light_type: 5,
                color: [0.333, 0.376, 0.400],
                near_frac: 0.30,
                far_frac: 1.00,
                fog_mode: FogMode::Linear,
                density: 0.0,
            }),
            layered_fog: None,
            ambient_color: Some([0.4693, 0.5512, 0.6981]),
            sun_light: Some(ExtractedSunLight {
                color: [0.804, 0.596, 0.361],
                intensity: 2.0,
                direction: [0.24309, -0.90262, -0.35523],
            }),
            camera_far: 280.0,
            weather_flags: 0x6,
            weather_count: 1000,
            weather_density: 0.025,
            weather_wind_x: 0.1987,
        };
        let (env, fog_real, amb_real, weather_real) =
            build_lab_environment(&atmosphere, "freeride");
        assert!(env.validate().is_ok());
        assert!(env.enabled);
        assert!(env.dynamic_mesh_lighting);
        assert!(env.fog_enabled);
        assert!(fog_real);
        assert!(amb_real);
        assert!(!weather_real);
        assert_eq!(env.debug_view, DebugView::Source);
        assert_eq!(env.weather, Weather::Clear);
        assert_eq!(env.precipitation, 0.0);
        assert_eq!(env.fog_color, [0.333, 0.376, 0.400]);
        assert!((env.fog_start - 84.0).abs() < 1e-3);
        assert!((env.fog_end - 280.0).abs() < 1e-3);
        // Daytime sky must be clearly blue-tinted and bright, never near-black.
        assert!(env.background[2] > env.background[0]);
        assert!(env.background[2] > 0.55);
        assert!(env.sun_elevation_degrees > 60.0);
        assert!(env.ambient >= 0.35 && env.ambient <= 0.65);
        assert!(env.sun_intensity >= 0.5 && env.sun_intensity <= 1.15);
    }

    #[test]
    fn mise01_real_lights_derive_authentic_midnight_indigo_and_night_fog() {
        // Exact parameters observed in real `missions/MISE01/scene2.bin`.
        let atmosphere = ExtractedSceneAtmosphere {
            fog_light: Some(ExtractedFogLight {
                light_type: 5,
                color: [0.067, 0.086, 0.141],
                near_frac: 0.20,
                far_frac: 0.90,
                fog_mode: FogMode::Linear,
                density: 0.0,
            }),
            layered_fog: None,
            ambient_color: Some([0.1083, 0.1272, 0.1611]),
            sun_light: Some(ExtractedSunLight {
                color: [0.537, 0.604, 0.627],
                intensity: 0.3,
                direction: [0.24309, -0.83593, -0.49206],
            }),
            camera_far: 300.0,
            weather_flags: 0x6,
            weather_count: 1000,
            weather_density: 0.025,
            weather_wind_x: 0.1987,
        };
        let (env, fog_real, amb_real, weather_real) = build_lab_environment(&atmosphere, "MISE01");
        assert!(env.validate().is_ok());
        assert!(env.enabled);
        assert!(env.dynamic_mesh_lighting);
        assert!(env.fog_enabled);
        assert!(fog_real);
        assert!(amb_real);
        assert!(!weather_real);
        assert_eq!(env.debug_view, DebugView::Source);
        assert_eq!(env.fog_color, [0.067, 0.086, 0.141]);
        assert!((env.fog_start - 54.0).abs() < 1e-3);
        assert!((env.fog_end - 270.0).abs() < 1e-3);
        // Deep midnight blue-indigo: blue dominates, noticeably above flat black.
        assert!(env.background[2] > env.background[0]);
        assert!(env.background[2] > 0.12 && env.background[2] < 0.25);
        // Nighttime cars/humans stay realistically dark-ambient lit for headlights/streetlamps.
        assert!(env.ambient <= 0.24 && env.ambient >= 0.10);
        assert!(env.sun_intensity <= 0.55);
    }

    #[test]
    fn zeroed_scene_falls_back_cleanly_for_day_and_night_missions() {
        let empty = ExtractedSceneAtmosphere::default();

        let (day_env, day_fog, day_amb, day_weather) = build_lab_environment(&empty, "freeride");
        assert!(day_env.validate().is_ok());
        assert!(day_env.dynamic_mesh_lighting);
        assert!(!day_fog && !day_amb && !day_weather);
        assert_eq!(day_env.background, FALLBACK_DAY_SKY);
        assert_eq!(day_env.fog_color, FALLBACK_DAY_FOG);
        assert!(day_env.fog_enabled);
        assert!(day_env.fog_end > day_env.fog_start);

        let (night_env, night_fog, night_amb, night_weather) =
            build_lab_environment(&empty, "MISE01");
        assert!(night_env.validate().is_ok());
        assert!(night_env.dynamic_mesh_lighting);
        assert!(!night_fog && !night_amb && !night_weather);
        assert_eq!(night_env.background, FALLBACK_NIGHT_SKY);
        assert_eq!(night_env.fog_color, FALLBACK_NIGHT_FOG);
        assert!(night_env.fog_enabled);
        assert!(night_env.fog_end > night_env.fog_start);
        assert!(day_env.background[2] > night_env.background[2]);
        assert!(day_env.ambient > night_env.ambient);
        assert!(night_env.ambient < 0.25);
        assert!(day_env.sun_intensity > night_env.sun_intensity);
    }

    #[test]
    fn live_weather_words_activate_rain_and_snow_preview_with_clamped_wind() {
        let rain_atmo = ExtractedSceneAtmosphere {
            weather_flags: scene_weather::WSF_ON,
            weather_count: 1000,
            weather_wind_x: 0.75,
            ..ExtractedSceneAtmosphere::default()
        };
        let (rain_env, _, _, rain_active) = build_lab_environment(&rain_atmo, "MISE01");
        assert!(rain_env.validate().is_ok());
        assert!(rain_active);
        assert_eq!(rain_env.weather, Weather::Rain);
        assert!(rain_env.precipitation > 0.5 && rain_env.precipitation <= 1.0);
        assert!((rain_env.wind - 0.75).abs() < 1e-6);

        let snow_atmo = ExtractedSceneAtmosphere {
            weather_flags: scene_weather::WSF_ON | scene_weather::WSF_SNOW,
            weather_count: 3000,
            weather_wind_x: -9.0,
            ..ExtractedSceneAtmosphere::default()
        };
        let (snow_env, _, _, snow_active) = build_lab_environment(&snow_atmo, "freeride");
        assert!(snow_env.validate().is_ok());
        assert!(snow_active);
        assert_eq!(snow_env.weather, Weather::Snow);
        assert_eq!(snow_env.precipitation, 1.0);
        assert_eq!(snow_env.wind, -2.0);
    }

    #[test]
    fn nonfinite_and_extreme_inputs_produce_valid_environment_and_reflected_eye() {
        let broken = ExtractedSceneAtmosphere {
            fog_light: Some(ExtractedFogLight {
                light_type: 5,
                color: [f32::NAN, 0.5, f32::INFINITY],
                near_frac: f32::NAN,
                far_frac: -5.0,
                fog_mode: FogMode::Linear,
                density: f32::NAN,
            }),
            layered_fog: None,
            ambient_color: Some([f32::NEG_INFINITY, 2.5, 0.5]),
            sun_light: Some(ExtractedSunLight {
                color: [1.0, 1.0, 1.0],
                intensity: f32::INFINITY,
                direction: [0.0, 0.0, 0.0],
            }),
            camera_far: f32::NAN,
            weather_flags: scene_weather::WSF_ON,
            weather_count: 500,
            weather_density: f32::NAN,
            weather_wind_x: f32::NAN,
        };
        let (env, _, _, _) = build_lab_environment(&broken, "freeride");
        assert!(env.validate().is_ok());

        assert_eq!(reflect_eye_to_gpu([10.0, 2.0, 185.5]), [10.0, 2.0, -185.5]);
        assert_eq!(
            reflect_eye_to_gpu([f32::NAN, f32::INFINITY, -1.0e12]),
            [0.0, 0.0, MAX_LAB_EYE_COORD]
        );
        assert_eq!(
            reflect_eye_to_gpu([2.0e9, -2.0e9, 10.0]),
            [MAX_LAB_EYE_COORD, -MAX_LAB_EYE_COORD, -10.0]
        );
    }

    #[test]
    fn layered_fog_and_draw_distance_multiplier_populate_valid_environment() {
        let atmo = ExtractedSceneAtmosphere {
            layered_fog: Some(ExtractedLayeredFog {
                color: [0.42, 0.48, 0.55],
                bottom_y: -3.0,
                top_y: 12.0,
                density: 0.035,
            }),
            camera_far: 200.0,
            ..ExtractedSceneAtmosphere::default()
        };
        let (env_near, _, _, _) = build_lab_environment_with_draw_distance(&atmo, "freeride", 0.75);
        let (env_far, _, _, _) = build_lab_environment_with_draw_distance(&atmo, "freeride", 1.5);
        assert!(env_near.validate().is_ok());
        assert!(env_far.validate().is_ok());
        assert!(env_near.layered_fog_enabled);
        assert_eq!(env_near.layered_fog_color, [0.42, 0.48, 0.55]);
        assert_eq!(env_near.layered_fog_bottom_y, -3.0);
        assert_eq!(env_near.layered_fog_top_y, 12.0);
        assert!((env_near.layered_fog_density - 0.035).abs() < 1e-6);
        assert!(env_far.fog_end > env_near.fog_end);
    }

    #[test]
    fn sun_angles_from_direction_reflects_z_across_all_azimuth_quadrants() {
        // Each tuple is (Mafia light travel direction, expected azimuth range in GPU space).
        // Mafia world -> GPU reflects Z, so `to_sun_gpu = normalize([-dx, -dy, dz])`.
        let cases = [
            ([0.5_f32, -0.5, 0.5], (-90.0_f32, 0.0_f32)), // to_sun = (-x, +y, +z) -> Q4 (-45 deg)
            ([-0.5, -0.5, 0.5], (0.0, 90.0)),             // to_sun = (+x, +y, +z) -> Q1 (+45 deg)
            ([-0.5, -0.5, -0.5], (90.0, 180.0)),          // to_sun = (+x, +y, -z) -> Q2 (+135 deg)
            ([0.5, -0.5, -0.5], (-180.0, -90.0)),         // to_sun = (-x, +y, -z) -> Q3 (-135 deg)
            ([0.24309, -0.90262, -0.35523], (-180.0, -90.0)), // freeride scene2.bin sun
        ];
        for (dir, (min_az, max_az)) in cases {
            let (az_deg, el_deg) = sun_angles_from_direction(dir);
            assert!(
                az_deg > min_az && az_deg < max_az,
                "dir={dir:?} yielded azimuth {az_deg}, expected in ({min_az}, {max_az})"
            );
            assert!(el_deg > 0.0 && el_deg < 90.0);
            let az = az_deg.to_radians();
            let el = el_deg.to_radians();
            let gpu_sun = [el.cos() * az.sin(), el.sin(), el.cos() * az.cos()];
            let raw = [-dir[0], -dir[1], dir[2]];
            let len = (raw[0] * raw[0] + raw[1] * raw[1] + raw[2] * raw[2]).sqrt();
            let expected = [raw[0] / len, raw[1] / len, raw[2] / len];
            for axis in 0..3 {
                assert!(
                    (gpu_sun[axis] - expected[axis]).abs() < 1e-5,
                    "axis {axis} mismatch for dir={dir:?}: got {gpu_sun:?}, expected {expected:?}"
                );
            }
        }
    }

    #[test]
    fn point_ambient_type_6_produces_exp_fog_with_raw_density() {
        let fog = extract_fog_light_fields(6, [0.22, 0.25, 0.30], [0.045, 100.0], 0.00045, 1.0)
            .expect("type 6 fog light");
        assert_eq!(fog.light_type, 6);
        assert_eq!(fog.fog_mode, FogMode::Exp);
        assert!((fog.density - 0.045).abs() < 1e-6);

        let clamped_hi =
            extract_fog_light_fields(6, [0.2, 0.2, 0.2], [25.0, 100.0], 0.25, 1.0).unwrap();
        assert_eq!(clamped_hi.density, 10.0);
        let clamped_lo =
            extract_fog_light_fields(6, [0.2, 0.2, 0.2], [-3.0, 100.0], -0.03, 1.0).unwrap();
        assert_eq!(clamped_lo.density, 0.0);
        let nonfinite =
            extract_fog_light_fields(6, [0.2, 0.2, 0.2], [f32::NAN, 100.0], f32::NAN, 1.0).unwrap();
        assert_eq!(nonfinite.density, 0.0);

        let atmo = ExtractedSceneAtmosphere {
            fog_light: Some(fog),
            camera_far: 240.0,
            ..ExtractedSceneAtmosphere::default()
        };
        let (env, fog_real, _, _) = build_lab_environment(&atmo, "freeride");
        assert!(env.validate().is_ok());
        assert!(fog_real);
        assert!(env.fog_enabled);
        assert_eq!(env.fog_mode, FogMode::Exp);
        assert!((env.fog_density - 0.045).abs() < 1e-6);
        assert!(env.fog_start < env.fog_end);
        assert_eq!(env.fog_color, [0.22, 0.25, 0.30]);
    }

    #[test]
    fn point_fog_type_7_produces_exp2_fog_with_raw_density() {
        let fog = extract_fog_light_fields(7, [0.18, 0.14, 0.10], [0.032, 80.0], 0.00032, 0.8)
            .expect("type 7 fog light");
        assert_eq!(fog.light_type, 7);
        assert_eq!(fog.fog_mode, FogMode::Exp2);
        assert!((fog.density - 0.032).abs() < 1e-6);

        let atmo = ExtractedSceneAtmosphere {
            fog_light: Some(fog),
            camera_far: 200.0,
            ..ExtractedSceneAtmosphere::default()
        };
        let (env, fog_real, _, _) = build_lab_environment(&atmo, "freeride");
        assert!(env.validate().is_ok());
        assert!(fog_real);
        assert!(env.fog_enabled);
        assert_eq!(env.fog_mode, FogMode::Exp2);
        assert!((env.fog_density - 0.032).abs() < 1e-6);
        assert!(env.fog_start < env.fog_end);
        assert_eq!(env.fog_color, [0.18, 0.14, 0.10]);
    }

    #[test]
    fn interior_sector_fog_overrides_exterior_primary_sector_fog() {
        use lhr_engine::{
            model_loading::ModelArena, native_precision::Pc24PrecisionState,
            scene_resources::SceneScreen,
        };

        struct TestScreen;
        impl SceneScreen for TestScreen {
            type Error = ();
            fn screen_sy(&mut self) -> Result<i32, Self::Error> {
                Ok(600)
            }
            fn screen_sx(&mut self) -> Result<i32, Self::Error> {
                Ok(800)
            }
        }

        let exterior_fog =
            extract_fog_light_fields(5, [0.333, 0.376, 0.400], [30.0, 100.0], 0.30, 1.0)
                .expect("exterior fog");
        let interior_fog =
            extract_fog_light_fields(6, [0.14, 0.11, 0.08], [0.04, 100.0], 0.0004, 1.0)
                .expect("interior fog");

        Pc24PrecisionState::default().run(|| {
            let mut arena = ModelArena::default();
            let scene = arena.construct_scene_owner_prefix().unwrap();
            let primary = arena.scene(scene).unwrap().sectors[0];
            let interior = arena.create_scene_sector(scene).unwrap();
            arena
                .set_frame_bound_volume(interior.frame(), [[-5.0, -5.0, -5.0], [5.0, 5.0, 5.0]])
                .unwrap();

            let mut screen = TestScreen;
            let camera = arena.create_camera(&mut screen).unwrap();
            arena.scene_set_active_camera(scene, Some(camera)).unwrap();

            // Inside interior sector (e.g. `sector && hala`): camera sector overrides primary.
            arena.camera_set_position(camera, [0.0, 0.0, 0.0]).unwrap();
            arena.camera_update(camera).unwrap();
            let inside_sector = arena.camera(camera).unwrap().sector;
            assert_eq!(inside_sector, Some(interior));

            let inside_order = candidate_sector_order(inside_sector, primary);
            assert_eq!(inside_order, [Some(interior), Some(primary)]);

            let selected_inside = select_fog_light_for_sectors(inside_order, |sec| {
                if sec == interior {
                    Some(interior_fog)
                } else if sec == primary {
                    Some(exterior_fog)
                } else {
                    None
                }
            });
            assert_eq!(selected_inside, Some(interior_fog));

            let (inside_env, fog_real, _, _) = build_lab_environment(
                &ExtractedSceneAtmosphere {
                    fog_light: selected_inside,
                    camera_far: 280.0,
                    ..ExtractedSceneAtmosphere::default()
                },
                "freeride",
            );
            assert!(inside_env.validate().is_ok());
            assert!(fog_real);
            assert_eq!(inside_env.fog_mode, FogMode::Exp);
            assert_eq!(inside_env.fog_color, [0.14, 0.11, 0.08]);
            assert!((inside_env.fog_density - 0.04).abs() < 1e-6);

            // If an interior sector defines no fog light, fall back cleanly to primary sector.
            let fallback_inside = select_fog_light_for_sectors(inside_order, |sec| {
                if sec == primary {
                    Some(exterior_fog)
                } else {
                    None
                }
            });
            assert_eq!(fallback_inside, Some(exterior_fog));

            // Stepping back outside switches `cam.sector` to `primary`, restoring exterior fog.
            arena
                .camera_set_position(camera, [50.0, 0.0, 50.0])
                .unwrap();
            arena.camera_update(camera).unwrap();
            let outside_sector = arena.camera(camera).unwrap().sector;
            assert_eq!(outside_sector, Some(primary));

            let outside_order = candidate_sector_order(outside_sector, primary);
            assert_eq!(outside_order, [Some(primary), None]);
            let selected_outside = select_fog_light_for_sectors(outside_order, |sec| {
                if sec == interior {
                    Some(interior_fog)
                } else if sec == primary {
                    Some(exterior_fog)
                } else {
                    None
                }
            });
            assert_eq!(selected_outside, Some(exterior_fog));
        });
    }

    #[test]
    fn draw_distance_multiplier_halves_exp_and_exp2_fog_density_at_2x() {
        for (light_type, mode, base_density) in [
            (6u32, FogMode::Exp, 0.044_f32),
            (7u32, FogMode::Exp2, 0.032_f32),
        ] {
            let atmo = ExtractedSceneAtmosphere {
                fog_light: Some(ExtractedFogLight {
                    light_type,
                    color: [0.22, 0.25, 0.30],
                    near_frac: 0.2,
                    far_frac: 1.0,
                    fog_mode: mode,
                    density: base_density,
                }),
                camera_far: 240.0,
                ..ExtractedSceneAtmosphere::default()
            };
            let (env_1x, _, _, _) =
                build_lab_environment_with_draw_distance(&atmo, "freeride", 1.0);
            let (env_2x, _, _, _) =
                build_lab_environment_with_draw_distance(&atmo, "freeride", 2.0);
            let (env_half, _, _, _) =
                build_lab_environment_with_draw_distance(&atmo, "freeride", 0.5);
            assert!(env_1x.validate().is_ok());
            assert!(env_2x.validate().is_ok());
            assert!(env_half.validate().is_ok());
            assert_eq!(env_1x.fog_mode, mode);
            assert_eq!(env_2x.fog_mode, mode);
            assert!((env_1x.fog_density - base_density).abs() < 1e-6);
            assert!((env_2x.fog_density - base_density * 0.5).abs() < 1e-6);
            assert!((env_half.fog_density - base_density * 2.0).abs() < 1e-6);
        }
    }

    #[test]
    fn is_night_mission_matches_night_variants_and_suffixed_story_chapters() {
        for night in [
            "MISE01",
            "mise04-mesto",
            "mise07-sara",
            "mise10-letiste",
            "mise12-parkoviste",
            "mise15-pristav",
            "mise16-pristav",
            "mise18-vezeni",
            "freeridenoc",
            "freekrajinanoc",
            "city_night",
        ] {
            assert!(is_night_mission(night), "expected night mission: {night}");
        }
        for day in [
            "freeride",
            "freekrajina",
            "freeitaly",
            "mise02-mesto",
            "mise06-autodrom",
            "mise20-galery",
            "autosalon",
        ] {
            assert!(!is_night_mission(day), "expected daytime mission: {day}");
        }
    }

    #[test]
    fn autosalon_uses_bright_indoor_showroom_lighting_preset() {
        assert!(is_showroom_mission("autosalon"));
        assert!(is_showroom_mission("AUTOSALON"));
        assert!(!is_showroom_mission("freeride"));

        // Even if the indoor scene has dim ambient and no directional light,
        // the showroom preset keeps vehicles brightly and warmly lit.
        let dim_interior = ExtractedSceneAtmosphere {
            ambient_color: Some([0.08, 0.08, 0.08]),
            sun_light: None,
            ..ExtractedSceneAtmosphere::default()
        };
        let (env, _, _, _) = build_lab_environment(&dim_interior, "autosalon");
        assert!(env.validate().is_ok());
        assert!(env.dynamic_mesh_lighting);
        assert!((env.ambient - 0.72).abs() < 1e-6);
        assert!((env.sun_intensity - 0.75).abs() < 1e-6);
        assert!(env.sun_color[0] >= 0.95 && env.sun_color[1] >= 0.90);
        assert!(env.sun_elevation_degrees >= 40.0 && env.sun_elevation_degrees <= 60.0);
    }
}
