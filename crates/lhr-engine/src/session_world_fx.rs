//! Per-frame 3D dynamic lights (`DynamicLight`) and Z-buffered GPU world FX
//! billboards/beams (`WorldFxBatch`) derived from a live [`MissionLoadSession`].
//!
//! Converts all PC left-handed world coordinates (`+X` right, `+Y` up, `+Z`
//! forward) into GPU right-handed presentation space via
//! [`reflect_z`] (`[x, y, -z]`), matching `session_visual_environment::reflect_eye_to_gpu`
//! and `scene_render.rs`.
#![forbid(unsafe_code)]

use crate::actor_world::{ActorSource, ActorVtable};
use crate::collision_query::{CollisionLineOutputs, CollisionLineRequest, CollisionTraversalState};
use crate::frame_emitor::{I3dEmitorState, PARTF_ALPHA_MASK};
use crate::frame_light::{LIGHTMODE_DYNAMIC_LM, LIGHTMODE_LIGHTMAP};
use crate::frame_lookup::ModelFrameLookup;
use crate::frame_sector::sector_is_visible;
use crate::frame_transform::{frm_wmat_valid, FrameKey, FrameKind};
use crate::game_collision::{GameCollision, NoDynamicCollisionResolver};
use crate::grenade_explosions::ThrowableKind;
use crate::mission_load_session::{GameTickReport, MissionLoadSession};
use crate::model_loading::{ModelArena, ModelKey};
use crate::scene_ownership::{SceneKey, SectorKey};
use crate::session_effects::TexturedParticleVisual;
use glam::{Mat4, Vec3};
use lhr_render::{
    DynamicLight, ProjectorMode, Renderer, SceneProjector, Texture, WorldFxBatch, WorldFxBlend,
    WorldFxKind, MAX_DYNAMIC_LIGHTS, MAX_PROJECTORS,
};
use std::collections::HashSet;
use std::f32::consts::TAU;
use std::sync::Arc;

/// Maximum coordinate magnitude accepted for reflected GPU coordinates.
const MAX_WORLD_COORD: f32 = 1.0e8;
/// Maximum distance (meters) from the camera for ambient night traffic car headlight spots.
const MAX_TRAFFIC_HEADLIGHT_DIST_M: f32 = 65.0;
/// Maximum number of nearby night traffic cars that receive dynamic headlight spot lights.
const MAX_TRAFFIC_HEADLIGHT_CARS: usize = 12;
/// Default directional sun vector in PC space when no scene directional light is active.
const DEFAULT_SUN_DIR_PC: [f32; 3] = [-0.35, -0.85, -0.35];
/// Vertical lift (meters) applied to ground contact shadow quads to prevent Z-fighting.
const SHADOW_GROUND_LIFT_M: f32 = 0.035;
/// Vertical depth-bias lift (meters) applied to persistent ground decals
/// (tire skidmarks, bullet holes, 3D blood pools) so they sit cleanly above road geometry.
const PERSISTENT_DECAL_GROUND_LIFT_M: f32 = 0.025;
/// Upward start offset (meters) above camera/subject position for roof occlusion probes.
const ROOF_PROBE_START_Y_M: f32 = 0.5;
/// Upward end height (meters) above camera/subject position for roof occlusion probes (`+14.0 m`).
const ROOF_PROBE_END_Y_M: f32 = 14.0;
/// Near-black blue-charcoal tint for ground contact shadows.
const SHADOW_RGB: [f32; 3] = [0.02, 0.03, 0.05];
/// Maximum camera distances (meters) for projected ground contact shadows.
const MAX_TRAFFIC_SHADOW_DIST_M: f32 = 85.0;
const MAX_TRAM_SHADOW_DIST_M: f32 = 95.0;
const MAX_PEDESTRIAN_SHADOW_DIST_M: f32 = 70.0;
const MAX_HOSTILE_SHADOW_DIST_M: f32 = 80.0;

/// Per-frame player and camera pose context in PC left-handed world space used
/// to derive dynamic lights and Z-buffered 3D GPU world FX.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GameplayTickSummary {
    pub player_pos: [f32; 3],
    pub player_yaw: f32,
    pub camera_pos: [f32; 3],
    pub camera_target: [f32; 3],
}

impl GameplayTickSummary {
    /// Extract the player and camera pose context from a [`GameTickReport`].
    pub fn from_report(report: &GameTickReport) -> Self {
        Self {
            player_pos: report.player_pos,
            player_yaw: report.player_yaw,
            camera_pos: report.camera_pos,
            camera_target: report.camera_target,
        }
    }
}

/// Convert a PC left-handed position or direction `[x, y, z]` into GPU
/// right-handed presentation space `[x, y, -z]` with finite sanitization.
pub fn reflect_z(pc: [f32; 3]) -> [f32; 3] {
    let sanitize = |v: f32| {
        if v.is_finite() {
            v.clamp(-MAX_WORLD_COORD, MAX_WORLD_COORD)
        } else {
            0.0
        }
    };
    [sanitize(pc[0]), sanitize(pc[1]), sanitize(-pc[2])]
}

fn sanitize_finite(value: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

fn sanitize_vec3(v: [f32; 3]) -> [f32; 3] {
    [
        sanitize_finite(v[0]).clamp(-MAX_WORLD_COORD, MAX_WORLD_COORD),
        sanitize_finite(v[1]).clamp(-MAX_WORLD_COORD, MAX_WORLD_COORD),
        sanitize_finite(v[2]).clamp(-MAX_WORLD_COORD, MAX_WORLD_COORD),
    ]
}

fn flush_collision_coord(value: f32) -> f32 {
    if value.is_normal() {
        value.clamp(-MAX_WORLD_COORD, MAX_WORLD_COORD)
    } else {
        0.0
    }
}

/// Persistent 3D world-space ground decal in PC left-handed world coordinates
/// (reused for tire skidmarks, bullet impact holes, and 3D ground blood pools).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PersistentWorldDecal {
    pub pos: [f32; 3],
    pub yaw: f32,
    pub width: f32,
    pub length: f32,
    pub color: [f32; 4],
    pub age_ms: u32,
    pub max_age_ms: u32,
}

impl PersistentWorldDecal {
    /// Effective opacity after smooth fade-out during the final 25% of lifetime.
    pub fn fade_alpha(&self) -> f32 {
        if self.max_age_ms == 0 || self.age_ms >= self.max_age_ms {
            return 0.0;
        }
        let life_frac = (self.age_ms as f32 / self.max_age_ms as f32).clamp(0.0, 1.0);
        let fade = if life_frac > 0.75 {
            ((1.0 - life_frac) / 0.25).clamp(0.0, 1.0)
        } else {
            1.0
        };
        (sanitize_finite(self.color[3]).clamp(0.0, 1.0) * fade).clamp(0.0, 1.0)
    }
}

/// Emit persistent 3D ground decals (tire skidmarks, bullet holes, ground blood
/// pools) as depth-biased `WorldFxKind::Decal` ground quads in GPU RH space.
pub fn push_persistent_decals_to_batch(
    batch: &mut lhr_render::WorldFxBatch,
    decals: &[PersistentWorldDecal],
) {
    for decal in decals {
        if batch.len() >= lhr_render::MAX_WORLD_FX_QUADS {
            break;
        }
        if !is_finite_vec3(decal.pos)
            || !decal.yaw.is_finite()
            || !decal.width.is_finite()
            || !decal.length.is_finite()
            || decal.width <= 0.0
            || decal.length <= 0.0
        {
            continue;
        }
        let alpha = decal.fade_alpha();
        if alpha <= 0.005 {
            continue;
        }
        let (fwd_pc, right_pc) = horizontal_basis_pc(decal.yaw);
        let center_pc = [
            decal.pos[0],
            decal.pos[1] + PERSISTENT_DECAL_GROUND_LIFT_M,
            decal.pos[2],
        ];
        let half_w = (decal.width * 0.5).clamp(0.01, 20.0);
        let half_l = (decal.length * 0.5).clamp(0.01, 20.0);
        batch.push_ground_quad(
            reflect_z(center_pc),
            reflect_z(right_pc),
            reflect_z(fwd_pc),
            half_w,
            half_l,
            [
                sanitize_finite(decal.color[0]).clamp(0.0, 1.0),
                sanitize_finite(decal.color[1]).clamp(0.0, 1.0),
                sanitize_finite(decal.color[2]).clamp(0.0, 1.0),
                alpha,
            ],
            WorldFxKind::Decal,
            WorldFxBlend::Alpha,
            sanitize_finite(decal.yaw),
        );
    }
}

/// Check whether `pos` (in PC left-handed world coordinates) is covered by an
/// overhead roof, ceiling, or tunnel using an upward `GameCollision::test_line_v`
/// probe from `+0.5 m` to `+14.0 m` above `pos`.
///
/// Returns `false` when no static collision level is loaded or the upward probe
/// reaches open sky unobstructed, allowing rain/precipitation to be suppressed
/// cleanly inside interiors and tunnels.
pub fn is_camera_under_roof(collision: &GameCollision, pos: [f32; 3]) -> bool {
    if collision.level().is_none() || !is_finite_vec3(pos) {
        return false;
    }
    let origin = [
        flush_collision_coord(pos[0]),
        flush_collision_coord(pos[1] + ROOF_PROBE_START_Y_M),
        flush_collision_coord(pos[2]),
    ];
    let delta = [0.0, ROOF_PROBE_END_Y_M - ROOF_PROBE_START_Y_M, 0.0];
    let request = CollisionLineRequest {
        origin,
        delta,
        selector: -1,
        reject_mask: 0,
    };
    let mut outputs = CollisionLineOutputs::default();
    let mut traversal = CollisionTraversalState::default();
    let mut resolver = NoDynamicCollisionResolver;
    matches!(
        collision.test_line_v(&request, &mut outputs, &mut traversal, &mut resolver),
        Ok(Some(hit)) if hit.fraction.is_finite() && (0.0..=1.0).contains(&hit.fraction)
    )
}

/// Static line-of-sight occlusion check for `I3D_lensflare` billboards via
/// `GameCollision::test_line_v` (`selector = -1`, static level geometry only).
///
/// Both `cam_eye_pc` and `target_pc` are in PC left-handed world coordinates
/// (`+Z` forward). Returns `true` when no static collision level is loaded
/// (so synthetic tests without KLZ geometry never hide flares) or when no
/// static surface intersects the segment before `max_fraction`.
pub fn lensflare_has_line_of_sight(
    collision: &GameCollision,
    cam_eye_pc: [f32; 3],
    target_pc: [f32; 3],
    max_fraction: f32,
) -> bool {
    if collision.level().is_none() {
        return true;
    }
    if !is_finite_vec3(cam_eye_pc) || !is_finite_vec3(target_pc) {
        return true;
    }
    let origin = [
        flush_collision_coord(cam_eye_pc[0]),
        flush_collision_coord(cam_eye_pc[1]),
        flush_collision_coord(cam_eye_pc[2]),
    ];
    let delta = [
        flush_collision_coord(target_pc[0] - origin[0]),
        flush_collision_coord(target_pc[1] - origin[1]),
        flush_collision_coord(target_pc[2] - origin[2]),
    ];
    let len_sq = delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2];
    if !len_sq.is_finite() || len_sq < 1e-8 {
        return true;
    }
    let cutoff = if max_fraction.is_finite() {
        max_fraction.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let request = CollisionLineRequest {
        origin,
        delta,
        selector: -1,
        reject_mask: 0,
    };
    let mut outputs = CollisionLineOutputs::default();
    let mut traversal = CollisionTraversalState::default();
    let mut resolver = NoDynamicCollisionResolver;
    !matches!(
        collision.test_line_v(&request, &mut outputs, &mut traversal, &mut resolver),
        Ok(Some(hit)) if hit.fraction.is_finite() && hit.fraction >= 0.0 && hit.fraction < cutoff
    )
}

fn is_finite_vec3(v: [f32; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

fn sanitize_seconds(preview_seconds: f32) -> f32 {
    if preview_seconds.is_finite() && preview_seconds >= 0.0 {
        preview_seconds % 1.0e6
    } else {
        0.0
    }
}

fn horizontal_basis_pc(yaw_rad: f32) -> ([f32; 3], [f32; 3]) {
    let (sin_y, cos_y) = sanitize_finite(yaw_rad).sin_cos();
    let fwd = [sin_y, 0.0, cos_y];
    let right = [cos_y, 0.0, -sin_y];
    (fwd, right)
}

fn horizontal_basis_from_dir_pc(dir: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let fx = sanitize_finite(dir[0]);
    let fz = sanitize_finite(dir[2]);
    let len_sq = fx * fx + fz * fz;
    let fwd = if len_sq.is_finite() && len_sq > 1e-6 {
        let inv = len_sq.sqrt().recip();
        [fx * inv, 0.0, fz * inv]
    } else {
        [0.0, 0.0, 1.0]
    };
    let right = [fwd[2], 0.0, -fwd[0]];
    (fwd, right)
}

fn dist_sq_3d(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

fn shadow_distance_fade(dist_sq: f32, max_dist: f32) -> f32 {
    if !dist_sq.is_finite() || !max_dist.is_finite() || max_dist <= 0.0 {
        return 0.0;
    }
    let dist = dist_sq.sqrt();
    let fade_start = max_dist * 0.78;
    if dist <= fade_start {
        1.0
    } else if dist >= max_dist {
        0.0
    } else {
        ((max_dist - dist) / (max_dist - fade_start)).clamp(0.0, 1.0)
    }
}

/// Extract active scene directional sun vector in PC space (mirroring
/// `session_visual_environment::extract_scene_atmosphere(session).sun_light`),
/// defaulting to [`DEFAULT_SUN_DIR_PC`].
fn extract_sun_direction_pc(session: &MissionLoadSession) -> [f32; 3] {
    let mut best_dir: Option<[f32; 3]> = None;
    let mut best_score = 0.0_f32;

    if let Ok(Some(scene_key)) = session.scene() {
        let arena = session.arena();
        if let Ok(scene) = arena.scene(scene_key) {
            let primary_sector = scene.sectors[0];
            let camera_sector = arena
                .scene_active_camera(scene_key)
                .ok()
                .flatten()
                .and_then(|cam| arena.camera(cam).ok())
                .and_then(|cam| cam.sector);
            let candidate_sectors: [Option<SectorKey>; 2] = match camera_sector {
                Some(sec) if sec != primary_sector => [Some(sec), Some(primary_sector)],
                _ => [Some(primary_sector), None],
            };
            for sector_key in candidate_sectors.into_iter().flatten() {
                let Ok(sector) = arena.sector(sector_key) else {
                    continue;
                };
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
                    if light.light_type != 3 {
                        continue;
                    }
                    let r = sanitize_finite(light.color[0]).clamp(0.0, 1.0);
                    let g = sanitize_finite(light.color[1]).clamp(0.0, 1.0);
                    let b = sanitize_finite(light.color[2]).clamp(0.0, 1.0);
                    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    let intensity = if light.intensity.is_finite() {
                        light.intensity.clamp(0.0, 4.0)
                    } else {
                        1.0
                    };
                    let score = lum * intensity;
                    if score > best_score
                        && r.max(g).max(b) > 0.001
                        && is_finite_vec3(light.direction)
                    {
                        if let Some(norm) = Vec3::from_array(light.direction).try_normalize() {
                            best_score = score;
                            best_dir = Some(norm.to_array());
                        }
                    }
                }
            }
        }
    }

    let raw = best_dir.unwrap_or(DEFAULT_SUN_DIR_PC);
    let mut norm = Vec3::from_array(raw)
        .try_normalize()
        .unwrap_or_else(|| Vec3::from_array(DEFAULT_SUN_DIR_PC).normalize());
    // Ensure direction points downward toward ground so shadow projection offsets stay consistent.
    if norm.y > 0.05 {
        norm = -norm;
    }
    norm.to_array()
}

fn sun_shadow_offset_xz(sun_dir_pc: [f32; 3], caster_height_m: f32) -> [f32; 2] {
    let denom = (-sun_dir_pc[1]).max(0.35);
    let h = sanitize_finite(caster_height_m).max(0.0);
    [
        (sun_dir_pc[0] / denom).clamp(-0.65, 0.65) * h,
        (sun_dir_pc[2] / denom).clamp(-0.65, 0.65) * h,
    ]
}

fn push_human_shadow_quad(
    batch: &mut WorldFxBatch,
    pos_pc: [f32; 3],
    cam_pc: [f32; 3],
    max_dist_m: f32,
    radius_m: f32,
    base_alpha: f32,
    sun_offset_xz: [f32; 2],
    night_shadow_scale: f32,
) {
    if !is_finite_vec3(pos_pc) {
        return;
    }
    let d_sq = dist_sq_3d(pos_pc, cam_pc);
    if !d_sq.is_finite() || d_sq > max_dist_m * max_dist_m {
        return;
    }
    let fade = shadow_distance_fade(d_sq, max_dist_m);
    let alpha = (base_alpha * night_shadow_scale * fade).clamp(0.0, 0.85);
    if alpha <= 0.01 {
        return;
    }
    let center_pc = [
        pos_pc[0] + sun_offset_xz[0],
        pos_pc[1] + SHADOW_GROUND_LIFT_M,
        pos_pc[2] + sun_offset_xz[1],
    ];
    batch.push_ground_quad(
        reflect_z(center_pc),
        [1.0, 0.0, 0.0],
        [0.0, 0.0, -1.0],
        radius_m,
        radius_m,
        [SHADOW_RGB[0], SHADOW_RGB[1], SHADOW_RGB[2], alpha],
        WorldFxKind::Shadow,
        WorldFxBlend::Alpha,
        0.0,
    );
}

fn push_glass_shard_billboard(
    batch: &mut WorldFxBatch,
    pos: [f32; 3],
    rot_angle: f32,
    half_size: f32,
    age_ms: u32,
    lifetime_ms: u32,
    cam: &CameraBasisRh,
) {
    if !is_finite_vec3(pos) || lifetime_ms == 0 || age_ms >= lifetime_ms {
        return;
    }
    let life_frac = (age_ms as f32 / lifetime_ms as f32).clamp(0.0, 1.0);
    let fade = if life_frac > 0.70 {
        ((1.0 - life_frac) / 0.30).clamp(0.0, 1.0)
    } else {
        1.0
    };
    if fade <= 0.01 {
        return;
    }
    let half = if half_size.is_finite() {
        half_size.clamp(0.015, 0.28)
    } else {
        0.06
    };
    let angle = sanitize_finite(rot_angle);
    // Pass unrotated camera axes so the shader's `phase = angle` rotation
    // rotates the glass shard silhouette once instead of double-rotating it.
    batch.push_billboard(
        reflect_z(pos),
        cam.right,
        cam.up,
        half,
        half * 1.25,
        [0.84, 0.93, 1.0, (0.88 * fade).clamp(0.0, 0.95)],
        WorldFxKind::GlassShard,
        WorldFxBlend::Alpha,
        angle,
    );
}

fn push_punctured_rim_spark_quads(
    batch: &mut WorldFxBatch,
    wheel_positions: &[[f32; 3]],
    cam: &CameraBasisRh,
    safe_time: f32,
) {
    for (w_idx, &wheel_pos) in wheel_positions.iter().enumerate() {
        if !is_finite_vec3(wheel_pos) {
            continue;
        }
        let fi = w_idx as f32;
        let base_pc = [wheel_pos[0], wheel_pos[1] + 0.08, wheel_pos[2]];
        // Core bright orange contact spark at the grinding rim.
        let pulse = 0.80 + 0.20 * (safe_time * 31.0 + fi * 2.1).sin();
        batch.push_billboard(
            reflect_z(base_pc),
            cam.right,
            cam.up,
            0.14 * pulse,
            0.14 * pulse,
            [1.0, 0.64, 0.16, 0.94],
            WorldFxKind::Glow,
            WorldFxBlend::Additive,
            safe_time * 18.0 + fi,
        );
        // Two flickering trailing rim sparks spraying off the road surface.
        for s in 0..2 {
            let fs = s as f32;
            let phase = safe_time * 24.0 + fi * 3.7 + fs * 2.3;
            let ox = phase.sin() * 0.16;
            let oy = 0.06 + (phase * 1.3).sin().abs() * 0.22;
            let oz = phase.cos() * 0.16;
            let spark_pc = [base_pc[0] + ox, base_pc[1] + oy, base_pc[2] + oz];
            let half = 0.075 + 0.03 * (phase * 1.7).cos().abs();
            let color = if s == 0 {
                [1.0, 0.82, 0.30, 0.88]
            } else {
                [1.0, 0.46, 0.10, 0.80]
            };
            batch.push_billboard(
                reflect_z(spark_pc),
                cam.right,
                cam.up,
                half,
                half,
                color,
                WorldFxKind::Glow,
                WorldFxBlend::Additive,
                phase,
            );
        }
    }
}

fn add_scaled(base: [f32; 3], dir: [f32; 3], scale: f32) -> [f32; 3] {
    [
        base[0] + dir[0] * scale,
        base[1] + dir[1] * scale,
        base[2] + dir[2] * scale,
    ]
}

/// Resolve Tommy's 3D weapon muzzle position in PC left-handed world space.
fn resolve_player_muzzle_pos_pc(
    session: &MissionLoadSession,
    summary: &GameplayTickSummary,
) -> [f32; 3] {
    let gs = session.gameplay_tick_state();

    // Prefer the exact world start of the most recent player tracer so the
    // muzzle flash light, 3D muzzle star, and tracer beam align seamlessly.
    if let Some(ws) = gs
        .ballistics_fx
        .tracers
        .iter()
        .rev()
        .filter(|t| !t.is_enemy)
        .find_map(|t| t.world_start)
        .filter(|&p| is_finite_vec3(p))
    {
        return sanitize_vec3(ws);
    }

    let player_pos = sanitize_vec3(summary.player_pos);
    let aim_yaw = if !gs.weapons.holstered {
        sanitize_finite(summary.player_yaw) + sanitize_finite(gs.camera_yaw_offset)
    } else {
        sanitize_finite(summary.player_yaw)
    };
    let (fwd, right) = horizontal_basis_pc(aim_yaw);
    let is_long_gun = matches!(gs.weapons.active_slot, 1 | 2);

    // If the live attached 3D weapon model has a valid transform near Tommy,
    // place the muzzle just past its barrel tip along the aim direction.
    if let Some(wframe) = gs.weapon_visual.weapon_model_frame {
        if let Ok(state) = session.arena().state(wframe) {
            let m = if frm_wmat_valid(state.flags) {
                state.world.elements
            } else {
                state.local.elements
            };
            let wpos = [m[12], m[13], m[14]];
            if is_finite_vec3(wpos) {
                let dx = wpos[0] - player_pos[0];
                let dy = wpos[1] - player_pos[1];
                let dz = wpos[2] - player_pos[2];
                if dx * dx + dy * dy + dz * dz <= 9.0 {
                    let tip_fwd = if is_long_gun { 0.48 } else { 0.26 };
                    return sanitize_vec3([
                        wpos[0] + fwd[0] * tip_fwd,
                        wpos[1] + 0.06,
                        wpos[2] + fwd[2] * tip_fwd,
                    ]);
                }
            }
        }
    }

    let barrel_fwd = if is_long_gun { 0.95 } else { 0.72 };
    sanitize_vec3([
        player_pos[0] + fwd[0] * barrel_fwd + right[0] * 0.24,
        player_pos[1] + 1.42,
        player_pos[2] + fwd[2] * barrel_fwd + right[2] * 0.24,
    ])
}

fn push_light_capped(lights: &mut Vec<DynamicLight>, light: DynamicLight) {
    if lights.len() < MAX_DYNAMIC_LIGHTS && light.radius > 0.0 && light.intensity > 0.0 {
        lights.push(light);
    }
}

/// Host beacon effect. Both render passes read the same simulation clock and
/// live car frames. No model lights, materials or ambient traffic are mutated.
fn for_each_police_beacon(
    session: &MissionLoadSession,
    camera: [f32; 3],
    mut emit: impl FnMut([f32; 3], [f32; 3]),
) {
    let gs = session.gameplay_tick_state();
    if !gs.police.siren_active() || gs.combat.game_over {
        return;
    }
    let arena = session.arena();
    let patrols = gs.police_pursuers().map(|c| c.frame);
    for frame in patrols.chain(gs.police_roadblock_frames()) {
        let Ok(state) = arena.state(frame) else {
            continue;
        };
        if !crate::frame_transform::frame_is_on_flag(state.flags) || gs.vehicle_disabled(frame) {
            continue;
        }
        let m = if frm_wmat_valid(state.flags) {
            state.world.elements
        } else {
            state.local.elements
        };
        let pos = [m[12], m[13], m[14]];
        let dir = [m[8], m[9], m[10]];
        if !is_finite_vec3(pos) || !is_finite_vec3(dir) || dist_sq_3d(pos, camera) > 110.0 * 110.0 {
            continue;
        }
        let red = (gs.elapsed_ms / 200 + u64::from(frame.0)) & 1 == 0;
        let (lamp, side, color) = if red {
            (b"LIGHTLI09", -0.32, [1.0, 0.05, 0.025])
        } else {
            (b"LIGHTLI10", 0.32, [0.07, 0.29, 1.0])
        };
        // Some cruisers carry paired light frames directly under the root.
        // Models without these markers use a roof-mounted glow.
        let local = arena
            .model(ModelKey(frame))
            .ok()
            .and_then(|model| {
                model.frames.iter().find_map(|&child| {
                    let name = arena.frame_name_or_empty(child).ok()?;
                    let name = name
                        .split(|&c| c == 0)
                        .next()?
                        .rsplit(|&c| c == b'.')
                        .next()?;
                    if !name.eq_ignore_ascii_case(lamp)
                        || arena.links(child).ok()?.parent != Some(frame)
                    {
                        return None;
                    }
                    arena
                        .frame_local_position(child)
                        .ok()
                        .filter(|p| is_finite_vec3(*p))
                })
            })
            .unwrap_or([side, 1.88, 0.0]);
        let (forward, right) = horizontal_basis_from_dir_pc(dir);
        let mut light = add_scaled(add_scaled(pos, right, local[0]), forward, local[2]);
        light[1] += local[1] + 0.08;
        emit(reflect_z(light), color);
    }
}

/// Collect active non-baked `FrameKind::Light` point (`light_type == 1`) &
/// spot (`light_type == 2`) lights from visible/active sectors in `arena`,
/// sorted by ascending squared distance to `cam_pc` and truncated to
/// `remaining_slots`.
///
/// Baked static lightmap lights (`LIGHTMODE_LIGHTMAP` without
/// `LIGHTMODE_DYNAMIC_LM`) are strictly skipped so static lightmaps are never
/// double-lit.
fn collect_scene_dynamic_lights(
    arena: &ModelArena,
    scene_key: SceneKey,
    cam_pc: [f32; 3],
    remaining_slots: usize,
) -> Vec<DynamicLight> {
    if remaining_slots == 0 {
        return Vec::new();
    }
    let Ok(scene) = arena.scene(scene_key) else {
        return Vec::new();
    };

    let mut candidate_sectors: Vec<SectorKey> = Vec::with_capacity(16);
    let mut push_sector = |sk: SectorKey, require_visible: bool| {
        if candidate_sectors.contains(&sk) {
            return;
        }
        let Ok(st) = arena.state(sk.frame()) else {
            return;
        };
        if (st.flags & 1) == 0 {
            return;
        }
        let Ok(sec) = arena.sector(sk) else {
            return;
        };
        if require_visible && !sector_is_visible(sec.sector_flags) {
            return;
        }
        candidate_sectors.push(sk);
    };

    if let Some(cam_sec) = arena
        .scene_active_camera(scene_key)
        .ok()
        .flatten()
        .and_then(|cam| arena.camera(cam).ok())
        .and_then(|cam| cam.sector)
    {
        push_sector(cam_sec, false);
    }
    // Primary (0), Omni (2), and Near (3) retained sectors.
    for retained in [scene.sectors[0], scene.sectors[2], scene.sectors[3]] {
        push_sector(retained, false);
    }
    // Walk visible subsectors registered in the scene's sector ring.
    let mut cursor = scene.sector_head;
    for _ in 0..scene.sector_count {
        let Some(sk) = cursor else {
            break;
        };
        push_sector(sk, true);
        cursor = arena.sector(sk).ok().and_then(|s| s.geometry.next);
    }

    let mut seen_lights: HashSet<u32> = HashSet::new();
    let mut candidates: Vec<(f32, DynamicLight)> = Vec::new();

    for sector_key in candidate_sectors {
        let Ok(sector) = arena.sector(sector_key) else {
            continue;
        };
        for &light_key in &sector.lights {
            if !seen_lights.insert(light_key.0) {
                continue;
            }
            let Ok(st) = arena.state(light_key) else {
                continue;
            };
            if st.kind != FrameKind::Light || (st.flags & 1) == 0 {
                continue;
            }
            let Ok(light) = arena.light(light_key) else {
                continue;
            };
            if !matches!(light.light_type, 1 | 2) {
                continue;
            }
            // Skip static baked lightmap lights so baked lightmaps are never double-lit.
            let is_dynamic_candidate =
                (light.mode & LIGHTMODE_LIGHTMAP == 0) || (light.mode & LIGHTMODE_DYNAMIC_LM != 0);
            if !is_dynamic_candidate {
                continue;
            }

            let pos_pc = if frm_wmat_valid(st.flags) {
                [
                    st.world.elements[12],
                    st.world.elements[13],
                    st.world.elements[14],
                ]
            } else if is_finite_vec3(light.position)
                && (light.position[0] != 0.0
                    || light.position[1] != 0.0
                    || light.position[2] != 0.0)
            {
                light.position
            } else {
                [
                    st.local.elements[12],
                    st.local.elements[13],
                    st.local.elements[14],
                ]
            };
            if !is_finite_vec3(pos_pc) {
                continue;
            }

            let raw_radius = if light.far_scaled.is_finite() && light.far_scaled > 0.0 {
                light.far_scaled
            } else {
                light.range[1]
            };
            if !raw_radius.is_finite() || raw_radius <= 0.05 {
                continue;
            }
            let radius = raw_radius.clamp(0.1, 250.0);

            let dist_sq = dist_sq_3d(pos_pc, cam_pc);
            let max_cull = radius + 180.0;
            if !dist_sq.is_finite() || dist_sq > max_cull * max_cull {
                continue;
            }

            let r = sanitize_finite(light.color[0]).clamp(0.0, 4.0);
            let g = sanitize_finite(light.color[1]).clamp(0.0, 4.0);
            let b = sanitize_finite(light.color[2]).clamp(0.0, 4.0);
            if r.max(g).max(b) <= 0.001 {
                continue;
            }
            let intensity = sanitize_finite(light.intensity).clamp(0.0, 8.0);
            if intensity <= 0.005 {
                continue;
            }

            let dyn_light = if light.light_type == 1 {
                DynamicLight::point(reflect_z(pos_pc), radius, [r, g, b], intensity)
            } else {
                let raw_dir_pc = if is_finite_vec3(light.direction)
                    && Vec3::from_array(light.direction).length_squared() > 1e-6
                {
                    light.direction
                } else if frm_wmat_valid(st.flags) {
                    [
                        st.world.elements[8],
                        st.world.elements[9],
                        st.world.elements[10],
                    ]
                } else {
                    [
                        st.local.elements[8],
                        st.local.elements[9],
                        st.local.elements[10],
                    ]
                };
                let dir_pc = Vec3::from_array(raw_dir_pc)
                    .try_normalize()
                    .unwrap_or(Vec3::NEG_Y);
                let inner_half_deg = if light.cone[0].is_finite() && light.cone[0] > 0.0 {
                    (light.cone[0] * 0.5).to_degrees().clamp(1.0, 88.0)
                } else {
                    15.0
                };
                let outer_half_deg = if light.cone[1].is_finite() && light.cone[1] > 0.0 {
                    (light.cone[1] * 0.5)
                        .to_degrees()
                        .clamp(inner_half_deg + 0.5, 89.5)
                } else {
                    (inner_half_deg + 10.0).clamp(16.0, 89.5)
                };
                DynamicLight::spot(
                    reflect_z(pos_pc),
                    reflect_z(dir_pc.to_array()),
                    radius,
                    [r, g, b],
                    intensity,
                    inner_half_deg,
                    outer_half_deg,
                )
            };

            candidates.push((dist_sq, dyn_light));
        }
    }

    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
    candidates
        .into_iter()
        .take(remaining_slots)
        .map(|(_, light)| light)
        .collect()
}

/// Build prioritized dynamic world-space point & spot lights in GPU RH space
/// (`[x, y, -z]`), capped cleanly at [`MAX_DYNAMIC_LIGHTS`] (`64`).
///
/// Priority order:
/// 1. Active `NewExplosion` flash lights
/// 2. Gunfire muzzle flash
/// 3. Player vehicle headlights (left & right spots when in car & headlights active)
/// 4. Burning engines and Molotov fire zones (main pools before scatter fires)
/// 5. Active police beacons
/// 6. Nearby night traffic car headlights (up to 12 nearest within 65 m of camera)
/// 7. Active non-baked scene `FrameKind::Light` point & spot lights from visible/active sectors
pub fn build_session_dynamic_lights(
    session: &MissionLoadSession,
    summary: &GameplayTickSummary,
    preview_seconds: f32,
) -> Vec<DynamicLight> {
    let mut lights = Vec::with_capacity(MAX_DYNAMIC_LIGHTS);
    let gs = session.gameplay_tick_state();
    let safe_time = sanitize_seconds(preview_seconds);

    // 1. Active `NewExplosion` flash lights.
    for exp in &gs.grenade_explosions.explosions {
        if lights.len() >= MAX_DYNAMIC_LIGHTS {
            break;
        }
        let flash_alpha = exp.flash_alpha();
        if flash_alpha <= 0.01 || !is_finite_vec3(exp.pos) {
            continue;
        }
        let radius = if exp.flash_radius_m.is_finite() {
            exp.flash_radius_m.clamp(8.0, 20.0)
        } else {
            12.0
        };
        push_light_capped(
            &mut lights,
            DynamicLight::point(
                reflect_z(exp.pos),
                radius,
                [1.0, 0.78, 0.42],
                2.8 * flash_alpha,
            ),
        );
    }

    // 2. Gunfire muzzle flash.
    if lights.len() < MAX_DYNAMIC_LIGHTS {
        let muzzle_alpha = gs
            .combat
            .muzzle_flash_alpha()
            .max(gs.ballistics_fx.muzzle_star_alpha());
        if muzzle_alpha > 0.01 {
            let muzzle_rh = reflect_z(resolve_player_muzzle_pos_pc(session, summary));
            push_light_capped(
                &mut lights,
                DynamicLight::point(muzzle_rh, 9.5, [1.0, 0.72, 0.32], 2.0 * muzzle_alpha),
            );
        }
    }

    // 3. Player vehicle headlights (left & right forward spots).
    if lights.len() < MAX_DYNAMIC_LIGHTS && session.headlights_active() {
        let car_pos = sanitize_vec3(summary.player_pos);
        let (fwd_pc, right_pc) = horizontal_basis_pc(summary.player_yaw);
        let aim_pc = Vec3::new(fwd_pc[0], -0.14, fwd_pc[2])
            .try_normalize()
            .unwrap_or(Vec3::Z);
        let aim_rh = reflect_z(aim_pc.to_array());

        for side_sign in [-1.0_f32, 1.0_f32] {
            if lights.len() >= MAX_DYNAMIC_LIGHTS {
                break;
            }
            let lamp_pc = [
                car_pos[0] + fwd_pc[0] * 2.15 + right_pc[0] * (0.65 * side_sign),
                car_pos[1] + 0.78,
                car_pos[2] + fwd_pc[2] * 2.15 + right_pc[2] * (0.65 * side_sign),
            ];
            push_light_capped(
                &mut lights,
                DynamicLight::spot(
                    reflect_z(lamp_pc),
                    aim_rh,
                    34.0,
                    [1.0, 0.92, 0.72],
                    2.2,
                    16.0,
                    34.0,
                ),
            );
        }
    }

    // Engine fires remain in world space even after the player has escaped.
    for (pos, ms) in gs.vehicle_engine_fires() {
        if lights.len() >= MAX_DYNAMIC_LIGHTS {
            break;
        }
        let flicker = 0.94 + 0.06 * (safe_time * 11.0 + pos[0]).sin();
        push_light_capped(
            &mut lights,
            DynamicLight::point(
                reflect_z([pos[0], pos[1] + 0.42, pos[2]]),
                7.5,
                [1.0, 0.37, 0.09],
                1.8 * engine_fire_intensity(ms) * flicker,
            ),
        );
    }

    // 4. Active burning Molotov fire zones (prioritizing main pools `!is_small_fire`).
    if lights.len() < MAX_DYNAMIC_LIGHTS {
        for pass_small in [false, true] {
            for fz in &gs.grenade_explosions.fire_zones {
                if lights.len() >= MAX_DYNAMIC_LIGHTS {
                    break;
                }
                if fz.is_small_fire != pass_small || !is_finite_vec3(fz.pos) {
                    continue;
                }
                let base_intensity = fz.intensity();
                if base_intensity <= 0.01 {
                    continue;
                }
                let radius = if fz.radius_m.is_finite() {
                    (fz.radius_m * 3.2).clamp(6.0, 12.0)
                } else {
                    8.0
                };
                let live_flicker =
                    0.94 + 0.06 * (sanitize_finite(fz.flicker_phase) + safe_time * 8.5).sin();
                let pos_pc = [fz.pos[0], fz.pos[1] + 0.85, fz.pos[2]];
                push_light_capped(
                    &mut lights,
                    DynamicLight::point(
                        reflect_z(pos_pc),
                        radius,
                        [1.0, 0.44, 0.12],
                        1.65 * base_intensity * live_flicker,
                    ),
                );
            }
        }
    }

    // 5. Police beacons work in daylight too.
    if lights.len() < MAX_DYNAMIC_LIGHTS {
        for_each_police_beacon(session, summary.camera_pos, |pos, color| {
            push_light_capped(&mut lights, DynamicLight::point(pos, 7.5, color, 2.2));
        });
    }

    // 6. Nearby night traffic car headlights (up to 12 nearest within 65 m of camera).
    let cam_pc = sanitize_vec3(summary.camera_pos);
    if lights.len() < MAX_DYNAMIC_LIGHTS
        && session.city_traffic_visible()
        && session.game_state().night_mission()
    {
        let max_dist_sq = MAX_TRAFFIC_HEADLIGHT_DIST_M * MAX_TRAFFIC_HEADLIGHT_DIST_M;
        let mut nearest: Vec<(f32, usize)> = Vec::new();

        for (idx, car) in gs.city_tick.traffic_cars.iter().enumerate() {
            if (gs.in_car.is_some() && car.car_actor == gs.in_car)
                || gs.vehicle_disabled(car.frame)
                || !is_finite_vec3(car.pos)
                || !is_finite_vec3(car.dir)
            {
                continue;
            }
            let horiz_len_sq = car.dir[0] * car.dir[0] + car.dir[2] * car.dir[2];
            if !horiz_len_sq.is_finite() || horiz_len_sq < 1e-6 {
                continue;
            }
            let dx = car.pos[0] - cam_pc[0];
            let dy = car.pos[1] - cam_pc[1];
            let dz = car.pos[2] - cam_pc[2];
            let dist_sq = dx * dx + dy * dy + dz * dz;
            if !dist_sq.is_finite() || dist_sq > max_dist_sq {
                continue;
            }
            nearest.push((dist_sq, idx));
        }

        nearest.sort_by(|a, b| a.0.total_cmp(&b.0));
        nearest.truncate(MAX_TRAFFIC_HEADLIGHT_CARS);

        for (_, idx) in nearest {
            if lights.len() >= MAX_DYNAMIC_LIGHTS {
                break;
            }
            let car = &gs.city_tick.traffic_cars[idx];
            let inv_len = (car.dir[0] * car.dir[0] + car.dir[2] * car.dir[2])
                .sqrt()
                .recip();
            let fwd_x = car.dir[0] * inv_len;
            let fwd_z = car.dir[2] * inv_len;
            let pos_pc = [
                car.pos[0] + fwd_x * 2.1,
                car.pos[1] + 0.78,
                car.pos[2] + fwd_z * 2.1,
            ];
            let aim_pc = Vec3::new(fwd_x, -0.14, fwd_z)
                .try_normalize()
                .unwrap_or(Vec3::Z);
            push_light_capped(
                &mut lights,
                DynamicLight::spot(
                    reflect_z(pos_pc),
                    reflect_z(aim_pc.to_array()),
                    22.0,
                    [1.0, 0.90, 0.68],
                    1.3,
                    15.0,
                    30.0,
                ),
            );
        }
    }

    // 7. Active non-baked scene `FrameKind::Light` point & spot lights from visible/active sectors.
    if lights.len() < MAX_DYNAMIC_LIGHTS {
        if let Ok(Some(scene_key)) = session.scene() {
            let remaining = MAX_DYNAMIC_LIGHTS - lights.len();
            for scene_light in
                collect_scene_dynamic_lights(session.arena(), scene_key, cam_pc, remaining)
            {
                push_light_capped(&mut lights, scene_light);
            }
        }
    }

    lights
}

/// Extract orthonormal 3D world `(pos, right, up, fwd)` in PC LH space from a
/// live arena frame transform (`Row 0 = +X right`, `Row 1 = +Y up`,
/// `Row 2 = +Z fwd`, `Row 3 = translation`).
fn frame_world_basis_pc(arena: &ModelArena, frame: FrameKey) -> Option<(Vec3, Vec3, Vec3, Vec3)> {
    let state = arena.state(frame).ok()?;
    let m = if frm_wmat_valid(state.flags) {
        state.world.elements
    } else {
        state.local.elements
    };
    let pos = [m[12], m[13], m[14]];
    let right_raw = [m[0], m[1], m[2]];
    let up_raw = [m[4], m[5], m[6]];
    let fwd_raw = [m[8], m[9], m[10]];
    if !is_finite_vec3(pos)
        || !is_finite_vec3(right_raw)
        || !is_finite_vec3(up_raw)
        || !is_finite_vec3(fwd_raw)
    {
        return None;
    }
    let fwd = Vec3::from_array(fwd_raw).try_normalize()?;
    let up_hint = Vec3::from_array(up_raw)
        .try_normalize()
        .filter(|u| u.cross(fwd).length_squared() > 1e-6)
        .unwrap_or_else(|| if fwd.y.abs() < 0.99 { Vec3::Y } else { Vec3::Z });
    let right = up_hint
        .cross(fwd)
        .try_normalize()
        .or_else(|| Vec3::from_array(right_raw).try_normalize())?;
    let up = fwd.cross(right).try_normalize()?;
    Some((Vec3::from_array(sanitize_vec3(pos)), right, up, fwd))
}

/// Build orthonormal 3D `(right, up, fwd)` in PC LH space from yaw, nose-up
/// pitch (`+` uphill/squat, `-` downhill/dive), and roll around forward.
fn basis_from_yaw_pitch_roll_pc(yaw_rad: f32, pitch_rad: f32, roll_rad: f32) -> (Vec3, Vec3, Vec3) {
    let (fwd_h, right_h) = horizontal_basis_pc(yaw_rad);
    let fwd0 = Vec3::from_array(fwd_h);
    let right0 = Vec3::from_array(right_h);
    let up0 = Vec3::Y;

    let (sin_p, cos_p) = sanitize_finite(pitch_rad).clamp(-1.35, 1.35).sin_cos();
    let fwd1 = (fwd0 * cos_p + up0 * sin_p).try_normalize().unwrap_or(fwd0);
    let up1 = (up0 * cos_p - fwd0 * sin_p).try_normalize().unwrap_or(up0);

    let (sin_r, cos_r) = sanitize_finite(roll_rad).sin_cos();
    let right = (right0 * cos_r + up1 * sin_r)
        .try_normalize()
        .unwrap_or(right0);
    let up = (up1 * cos_r - right0 * sin_r)
        .try_normalize()
        .unwrap_or(up1);
    (right, up, fwd1)
}

/// Build orthonormal 3D `(right, up, fwd)` in PC LH space from a 3D forward vector.
fn basis_from_dir_3d_pc(dir: [f32; 3]) -> Option<(Vec3, Vec3, Vec3)> {
    if !is_finite_vec3(dir) {
        return None;
    }
    let fwd = Vec3::from_array(dir).try_normalize()?;
    let up_hint = if fwd.y.abs() < 0.99 { Vec3::Y } else { Vec3::Z };
    let right = up_hint.cross(fwd).try_normalize()?;
    let up = fwd.cross(right).try_normalize()?;
    Some((right, up, fwd))
}

fn resolve_player_car_frame(session: &MissionLoadSession) -> Option<FrameKey> {
    let gs = session.gameplay_tick_state();
    let car_actor = gs.in_car?;
    if let Some(loader) = session.loader() {
        if let Ok(base) = loader.content.actors.world.state(car_actor) {
            if let Some(frame_ref) = base.frame_id() {
                let key = FrameKey(frame_ref.identity());
                let lookup = ModelFrameLookup::borrow(session.arena(), true);
                if lookup.reference(key).ok() == Some(frame_ref) {
                    return Some(key);
                }
            }
        }
    }
    if let Some((car_frame, _)) = gs.active_car_brake_lights.as_ref() {
        if session.arena().frame(*car_frame).is_ok() {
            return Some(*car_frame);
        }
    }
    gs.city_tick
        .traffic_cars
        .iter()
        .find(|car| car.car_actor == Some(car_actor))
        .map(|car| car.frame)
        .filter(|&f| session.arena().frame(f).is_ok())
}

fn resolve_player_car_basis_pc(
    session: &MissionLoadSession,
    summary: &GameplayTickSummary,
) -> (Vec3, Vec3, Vec3, Vec3) {
    let summary_pos = Vec3::from_array(sanitize_vec3(summary.player_pos));
    if let Some(car_frame) = resolve_player_car_frame(session) {
        if let Some((frame_pos, right, up, fwd)) = frame_world_basis_pc(session.arena(), car_frame)
        {
            let pos = if (frame_pos - summary_pos).length_squared() <= 16.0 {
                frame_pos
            } else {
                summary_pos
            };
            return (pos, right, up, fwd);
        }
    }
    let gs = session.gameplay_tick_state();
    let (right, up, fwd) = basis_from_yaw_pitch_roll_pc(
        summary.player_yaw,
        gs.vehicle_drive.body_pitch_rad,
        gs.vehicle_drive.body_roll_rad + gs.vehicle_drive.rollover_angle_rad,
    );
    (summary_pos, right, up, fwd)
}

/// Pitch a PC-space `(fwd, up)` frame downward by `pitch_deg` (negative values
/// tilt the beam downward toward the road surface).
fn pitch_beam_pc(fwd_pc: Vec3, up_pc: Vec3, pitch_deg: f32) -> (Vec3, Vec3) {
    let (sin_p, cos_p) = pitch_deg.to_radians().sin_cos();
    let beam_dir = (fwd_pc * cos_p + up_pc * sin_p)
        .try_normalize()
        .unwrap_or(fwd_pc);
    let beam_up = (up_pc * cos_p - fwd_pc * sin_p)
        .try_normalize()
        .unwrap_or(up_pc);
    (beam_dir, beam_up)
}

fn player_car_braking_or_reversing(
    session: &MissionLoadSession,
    in_car: bool,
    car_gear: i32,
    brake_input: f32,
    handbrake: bool,
) -> (bool, bool) {
    let gs = session.gameplay_tick_state();
    if (!in_car && gs.in_car.is_none()) || gs.player_vehicle_disabled() {
        return (false, false);
    }
    let reversing = car_gear < 0
        || gs.car_gear < 0
        || gs.vehicle_drive.gear < 0
        || (gs.car_speed_mps.is_finite() && gs.car_speed_mps < -0.25);
    let brake_lights_on = gs
        .active_car_brake_lights
        .as_ref()
        .is_some_and(|(_, frames)| {
            frames
                .iter()
                .any(|&f| session.arena().graph.frame_is_on(f).unwrap_or(false))
        });
    let decelerating = gs.car_speed_mps.is_finite()
        && gs.prev_car_speed_mps.is_finite()
        && gs.car_speed_mps > 0.4
        && gs.car_speed_mps + 0.05 < gs.prev_car_speed_mps;
    let braking = (brake_input.is_finite() && brake_input > 0.05)
        || handbrake
        || brake_lights_on
        || decelerating
        || (gs.vehicle_drive.reverse_hold_s.is_finite() && gs.vehicle_drive.reverse_hold_s > 0.0)
        || (gs.vehicle_drive.body_pitch_rad.is_finite()
            && gs.vehicle_drive.body_pitch_rad < -0.015)
        || (gs.vehicle_drive.drift_slip.is_finite() && gs.vehicle_drive.drift_slip > 0.15);
    (braking, reversing)
}

fn push_projector_slot(
    out_projectors: &mut Vec<SceneProjector>,
    out_textures: &mut Vec<Option<Arc<Texture>>>,
    mut projector: SceneProjector,
    texture: Option<Arc<Texture>>,
) {
    if out_projectors.len() >= MAX_PROJECTORS {
        return;
    }
    if !projector.alpha.is_finite() || projector.alpha <= 0.0 {
        return;
    }
    let slot = out_projectors.len() as u32;
    projector.texture_layer = texture.as_ref().map(|_| slot);
    out_projectors.push(projector);
    out_textures.push(texture);
}

/// Build up to [`MAX_PROJECTORS`] (`8`) prioritized 3D GPU world-space
/// projectors and paired optional atlas textures for the current frame:
///
/// 1. Visible native `FrameKind::Projector` frames nearest camera from
///    `scene_projectors`.
/// 2. Player car headlights when [`MissionLoadSession::headlights_active`] is
///    true, using the car's full 3D pitch/roll/yaw orientation pitched down
///    `-7°`, perspective scale `(4.2, 2.6, 26.0)`, [`ProjectorMode::AddFade`],
///    and `default_headlight_tex` (or `analytic_shape = 0`).
/// 3. Player car rear brake/reverse projection when braking or reversing
///    (`analytic_shape = 1`, [`ProjectorMode::AddFade`]).
/// 4. Up to 4 nearest night traffic vehicles with headlights ON using their
///    real 3D orientation (`default_headlight_tex` or `analytic_shape = 0`).
pub fn build_session_projectors(
    session: &MissionLoadSession,
    summary: &GameTickReport,
    scene_projectors: &[(SceneProjector, Option<Arc<Texture>>)],
    default_headlight_tex: Option<&Arc<Texture>>,
) -> (Vec<SceneProjector>, Vec<Option<Arc<Texture>>>) {
    let fx_summary = GameplayTickSummary::from_report(summary);
    build_session_projectors_for_summary(
        session,
        &fx_summary,
        summary.in_car,
        summary.car_gear,
        summary.audio_input.brake_input,
        summary.audio_input.handbrake,
        scene_projectors,
        default_headlight_tex,
    )
}

/// Summary-based variant of [`build_session_projectors`] for host callers that
/// hold a [`GameplayTickSummary`] rather than a full [`GameTickReport`].
pub fn build_session_projectors_for_summary(
    session: &MissionLoadSession,
    summary: &GameplayTickSummary,
    in_car: bool,
    car_gear: i32,
    brake_input: f32,
    handbrake: bool,
    scene_projectors: &[(SceneProjector, Option<Arc<Texture>>)],
    default_headlight_tex: Option<&Arc<Texture>>,
) -> (Vec<SceneProjector>, Vec<Option<Arc<Texture>>>) {
    let mut out_projectors = Vec::with_capacity(MAX_PROJECTORS);
    let mut out_textures = Vec::with_capacity(MAX_PROJECTORS);
    let cam_pc = sanitize_vec3(summary.camera_pos);
    let cam_gpu = Vec3::from_array(reflect_z(cam_pc));

    // 1. Visible native `FrameKind::Projector` frames nearest camera.
    if !scene_projectors.is_empty() {
        let mut native_sorted: Vec<(f32, usize)> = Vec::with_capacity(scene_projectors.len());
        for (idx, (proj, _)) in scene_projectors.iter().enumerate() {
            if !proj.alpha.is_finite()
                || proj.alpha <= 0.0
                || !proj.reverse.is_finite()
                || proj.inv_world.iter().flatten().any(|v| !v.is_finite())
                || proj.direction.iter().any(|v| !v.is_finite())
                || proj.color.iter().any(|v| !v.is_finite())
            {
                continue;
            }
            let inv_world = Mat4::from_cols_array_2d(&proj.inv_world);
            let det = inv_world.determinant();
            if !det.is_finite() || det.abs() <= 1e-12 {
                continue;
            }
            let origin_gpu = inv_world.inverse().w_axis.truncate();
            if !origin_gpu.is_finite() {
                continue;
            }
            let dist_sq = (origin_gpu - cam_gpu).length_squared();
            if dist_sq.is_finite() {
                native_sorted.push((dist_sq, idx));
            }
        }
        native_sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, idx) in native_sorted {
            if out_projectors.len() >= MAX_PROJECTORS {
                break;
            }
            let (proj, tex) = &scene_projectors[idx];
            push_projector_slot(&mut out_projectors, &mut out_textures, *proj, tex.clone());
        }
    }

    // 2. Player car headlights when active (3D pitch/roll/yaw, -7° down, scale 4.2 x 2.6 x 26.0).
    let mut cached_player_basis: Option<(Vec3, Vec3, Vec3, Vec3)> = None;
    if out_projectors.len() < MAX_PROJECTORS && session.headlights_active() {
        let basis = resolve_player_car_basis_pc(session, summary);
        cached_player_basis = Some(basis);
        let (car_pos_pc, _right_pc, up_pc, fwd_pc) = basis;
        let origin_pc = car_pos_pc + fwd_pc * 2.15 + up_pc * 0.78;
        let (beam_dir_pc, beam_up_pc) = pitch_beam_pc(fwd_pc, up_pc, -7.0);
        let mut proj = SceneProjector::perspective(
            reflect_z(origin_pc.to_array()),
            reflect_z(beam_dir_pc.to_array()),
            reflect_z(beam_up_pc.to_array()),
            4.2 / 26.0,
            2.6 / 26.0,
            26.0,
            [1.0, 0.94, 0.76],
            0.85,
            ProjectorMode::AddFade,
            None,
            0,
        );
        proj.reverse = 0.05;
        push_projector_slot(
            &mut out_projectors,
            &mut out_textures,
            proj,
            default_headlight_tex.cloned(),
        );
    }

    // 3. Player car rear brake/reverse projection when braking or reversing.
    if out_projectors.len() < MAX_PROJECTORS {
        let (braking, reversing) =
            player_car_braking_or_reversing(session, in_car, car_gear, brake_input, handbrake);
        if braking || reversing {
            let (car_pos_pc, _right_pc, up_pc, fwd_pc) = cached_player_basis
                .unwrap_or_else(|| resolve_player_car_basis_pc(session, summary));
            let origin_pc = car_pos_pc - fwd_pc * 2.15 + up_pc * 0.72;
            let (beam_dir_pc, beam_up_pc) = pitch_beam_pc(-fwd_pc, up_pc, -18.0);
            let (color, alpha, half_w, half_h, range) = match (braking, reversing) {
                (true, true) => ([1.0, 0.32, 0.18], 0.78, 2.0, 1.5, 7.0),
                (true, false) => ([1.0, 0.08, 0.05], 0.72, 1.9, 1.4, 6.5),
                (false, true) => ([1.0, 0.94, 0.80], 0.68, 2.1, 1.5, 7.5),
                (false, false) => unreachable!(),
            };
            let mut proj = SceneProjector::perspective(
                reflect_z(origin_pc.to_array()),
                reflect_z(beam_dir_pc.to_array()),
                reflect_z(beam_up_pc.to_array()),
                half_w / range,
                half_h / range,
                range,
                color,
                alpha,
                ProjectorMode::AddFade,
                None,
                1,
            );
            proj.reverse = 0.05;
            push_projector_slot(&mut out_projectors, &mut out_textures, proj, None);
        }
    }

    // 4. Up to 4 nearest night traffic vehicles with headlights ON (real 3D orientation).
    let gs = session.gameplay_tick_state();
    if out_projectors.len() < MAX_PROJECTORS
        && session.city_traffic_visible()
        && session.game_state().night_mission()
    {
        let max_dist_sq = MAX_TRAFFIC_HEADLIGHT_DIST_M * MAX_TRAFFIC_HEADLIGHT_DIST_M;
        let mut nearest: Vec<(f32, usize)> = Vec::new();
        for (idx, car) in gs.city_tick.traffic_cars.iter().enumerate() {
            if (gs.in_car.is_some() && car.car_actor == gs.in_car)
                || gs.vehicle_disabled(car.frame)
                || !is_finite_vec3(car.pos)
                || !is_finite_vec3(car.dir)
            {
                continue;
            }
            if Vec3::from_array(car.dir).length_squared() < 1e-6 {
                continue;
            }
            let d_sq = dist_sq_3d(car.pos, cam_pc);
            if !d_sq.is_finite() || d_sq > max_dist_sq {
                continue;
            }
            nearest.push((d_sq, idx));
        }
        nearest.sort_by(|a, b| a.0.total_cmp(&b.0));
        nearest.truncate(4);

        let arena = session.arena();
        for (d_sq, idx) in nearest {
            if out_projectors.len() >= MAX_PROJECTORS {
                break;
            }
            let car = &gs.city_tick.traffic_cars[idx];
            let car_pos_fallback = Vec3::from_array(sanitize_vec3(car.pos));
            let basis = frame_world_basis_pc(arena, car.frame)
                .map(|(fpos, right, up, fwd)| {
                    let pos = if (fpos - car_pos_fallback).length_squared() <= 16.0 {
                        fpos
                    } else {
                        car_pos_fallback
                    };
                    (pos, right, up, fwd)
                })
                .or_else(|| {
                    basis_from_dir_3d_pc(car.dir).map(|(r, u, f)| (car_pos_fallback, r, u, f))
                });
            let Some((car_pos_pc, _right_pc, up_pc, fwd_pc)) = basis else {
                continue;
            };
            let fade = shadow_distance_fade(d_sq, MAX_TRAFFIC_HEADLIGHT_DIST_M);
            let alpha = (0.68 * fade).clamp(0.0, 0.75);
            if alpha <= 0.01 {
                continue;
            }
            let origin_pc = car_pos_pc + fwd_pc * 2.1 + up_pc * 0.76;
            let (beam_dir_pc, beam_up_pc) = pitch_beam_pc(fwd_pc, up_pc, -7.0);
            let mut proj = SceneProjector::perspective(
                reflect_z(origin_pc.to_array()),
                reflect_z(beam_dir_pc.to_array()),
                reflect_z(beam_up_pc.to_array()),
                3.4 / 20.0,
                2.1 / 20.0,
                20.0,
                [1.0, 0.90, 0.68],
                alpha,
                ProjectorMode::AddFade,
                None,
                0,
            );
            proj.reverse = 0.05;
            push_projector_slot(
                &mut out_projectors,
                &mut out_textures,
                proj,
                default_headlight_tex.cloned(),
            );
        }
    }

    (out_projectors, out_textures)
}

#[derive(Clone, Copy, Debug)]
struct CameraBasisRh {
    eye: [f32; 3],
    fwd: [f32; 3],
    right: [f32; 3],
    up: [f32; 3],
}

fn derive_camera_basis_rh(summary: &GameplayTickSummary) -> CameraBasisRh {
    let eye_v = Vec3::from_array(reflect_z(summary.camera_pos));
    let target_v = Vec3::from_array(reflect_z(summary.camera_target));
    let fwd_v = (target_v - eye_v).try_normalize().unwrap_or(Vec3::NEG_Z);
    let world_up = if fwd_v.y.abs() < 0.99 {
        Vec3::Y
    } else {
        Vec3::Z
    };
    let right_v = fwd_v.cross(world_up).try_normalize().unwrap_or(Vec3::X);
    let up_v = right_v.cross(fwd_v).try_normalize().unwrap_or(Vec3::Y);
    CameraBasisRh {
        eye: eye_v.to_array(),
        fwd: fwd_v.to_array(),
        right: right_v.to_array(),
        up: up_v.to_array(),
    }
}

fn rotated_billboard_axes(right: [f32; 3], up: [f32; 3], angle_rad: f32) -> ([f32; 3], [f32; 3]) {
    let (sin_a, cos_a) = sanitize_finite(angle_rad).sin_cos();
    let r = Vec3::from_array(right);
    let u = Vec3::from_array(up);
    let rot_r = (r * cos_a + u * sin_a).try_normalize().unwrap_or(Vec3::X);
    let rot_u = (u * cos_a - r * sin_a).try_normalize().unwrap_or(Vec3::Y);
    (rot_r.to_array(), rot_u.to_array())
}

// Host visualization of live `C_effects` (`effects.bin` static & script
// `C_Particle`) instances. Uses decoded static/animated sprite textures via
// `WorldFxBatch::push_textured_billboard` when available, falling back to
// procedural WorldFx shapes only when the template material carries no texture
// (mafia-re 2a0d9f5 ls3df/I3D/visuals/I3d_particle.h:7-13).
fn push_textured_particle_visuals(
    batch: &mut WorldFxBatch,
    visuals: impl IntoIterator<Item = TexturedParticleVisual>,
    cam: &CameraBasisRh,
    time: f32,
) {
    for visual in visuals {
        if batch.len() >= lhr_render::MAX_WORLD_FX_QUADS {
            break;
        }
        let alpha = (sanitize_finite(visual.color[3]) * sanitize_finite(visual.transparency))
            .clamp(0.0, 1.0);
        if alpha <= 0.0 || !is_finite_vec3(visual.pos) {
            continue;
        }
        let (right, up, x, y) = if visual.billboard {
            let (right, up) = rotated_billboard_axes(cam.right, cam.up, visual.roll_rad);
            (right, up, 0usize, 1usize)
        } else {
            // Project the two broad axes of a mesh in its own orientation.
            let q = visual.rot;
            let raw_rot = glam::Quat::from_xyzw(
                sanitize_finite(q.v.x),
                sanitize_finite(q.v.y),
                sanitize_finite(q.v.z),
                sanitize_finite(q.s),
            );
            let rotation = if raw_rot.length_squared() > 1e-12 {
                raw_rot.normalize()
            } else {
                glam::Quat::IDENTITY
            };
            let mut axes = [0usize, 1, 2];
            axes.sort_by(|&a, &b| visual.size[b].total_cmp(&visual.size[a]));
            let axis = |i: usize| reflect_z((rotation * Vec3::AXES[i]).to_array());
            (axis(axes[0]), axis(axes[1]), axes[0], axes[1])
        };
        let half_w = 0.5 * sanitize_finite(visual.size[x]) * sanitize_finite(visual.scale[x]);
        let half_h = 0.5 * sanitize_finite(visual.size[y]) * sanitize_finite(visual.scale[y]);
        if !half_w.is_finite() || !half_h.is_finite() || half_w <= 0.0 || half_h <= 0.0 {
            continue;
        }
        if let Some(texture) = visual.texture {
            let blend = if visual.additive {
                WorldFxBlend::Additive
            } else {
                WorldFxBlend::Alpha
            };
            batch.push_textured_billboard(
                reflect_z(visual.pos),
                right,
                up,
                half_w,
                half_h,
                [0.0, 0.0],
                [1.0, 1.0],
                [1.0, 1.0, 1.0, alpha],
                blend,
                texture,
            );
        } else {
            let color = [
                sanitize_finite(visual.color[0]).clamp(0.0, 1.0),
                sanitize_finite(visual.color[1]).clamp(0.0, 1.0),
                sanitize_finite(visual.color[2]).clamp(0.0, 1.0),
                alpha,
            ];
            let (blend, kind) = match visual.part_flags & 3 {
                0 if visual.animated => (WorldFxBlend::Additive, WorldFxKind::Flame),
                0 => (WorldFxBlend::Additive, WorldFxKind::Glow),
                2 if visual.billboard => (WorldFxBlend::Alpha, WorldFxKind::Smoke),
                _ => (WorldFxBlend::Alpha, WorldFxKind::Solid),
            };
            batch.push_billboard(
                reflect_z(visual.pos),
                right,
                up,
                half_w,
                half_h,
                color,
                kind,
                blend,
                time,
            );
        }
    }
}

fn push_script_particles(
    batch: &mut WorldFxBatch,
    session: &MissionLoadSession,
    cam: &CameraBasisRh,
    time: f32,
) {
    push_textured_particle_visuals(
        batch,
        session.effects().textured_particle_visuals(),
        cam,
        time,
    );
}

struct EmitorSpriteInfo {
    half_w: f32,
    half_h: f32,
    color: [f32; 4],
    additive: bool,
    texture: Option<Arc<Texture>>,
}

fn decode_emitor_texture(
    owner: &crate::loaded_visual_resources::LoadedVisualResources,
    tex_key: crate::visual_resources::TextureKey,
    material_flags: u32,
    effects: &crate::session_effects::SessionEffects,
) -> Option<Arc<Texture>> {
    const MATF_TXT_ALPHA: u32 = 0x4000_0000;
    const MATF_CKEY_ALPHA: u32 = 0x2000_0000;
    let preserve_color_alpha = (material_flags & (MATF_CKEY_ALPHA | MATF_TXT_ALPHA)) != 0;
    let cache_key = (tex_key.0, u32::from(preserve_color_alpha));
    effects.get_or_cache_emitor_texture(cache_key, || {
        let pixels = owner.inspection_texture_pixels(tex_key).ok()?;
        let color = &pixels.color;
        let width = color.width;
        let height = color.height;
        let size = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        if width == 0 || height == 0 || color.rgba.len() != size {
            return None;
        }
        let mut rgba = Vec::new();
        rgba.try_reserve_exact(size).ok()?;
        rgba.extend_from_slice(&color.rgba);
        if let Some(mask) = pixels.alpha.as_ref() {
            if (mask.width, mask.height) == (width, height) && mask.rgba.len() == size {
                let gray = mask
                    .rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|pixel| pixel[0] == pixel[1] && pixel[1] == pixel[2]);
                for (index, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    pixel[3] = if gray { mask.rgba[index * 4] } else { 255 };
                }
            }
        } else if !preserve_color_alpha {
            for pixel in rgba.as_chunks_mut::<4>().0.iter_mut() {
                pixel[3] = 255;
            }
        }
        Some(Arc::new(Texture {
            width,
            height,
            rgba,
            repeat: [false, false],
        }))
    })
}

fn resolve_emitor_sprite_info(
    arena: &ModelArena,
    emitor: &I3dEmitorState,
    effects: &crate::session_effects::SessionEffects,
) -> EmitorSpriteInfo {
    const MATF_ADD_MODE: u32 = 0x8000_0000;
    let scale = sanitize_finite(emitor.scale).abs().clamp(0.05, 10.0);
    let mut half_w = 0.35 * scale;
    let mut half_h = 0.35 * scale;
    let mut additive = (emitor.part_flags & PARTF_ALPHA_MASK) == 0;
    let mut alpha = 0.78_f32;
    let mut texture = None;

    if let (Some(mesh_handle), Some(owner)) = (emitor.mesh, arena.loaded_visual_resources()) {
        let resources = owner.objects().managed().resources();
        if let Some(level_key) = resources
            .mesh_object(mesh_handle.0)
            .ok()
            .and_then(|mesh| mesh.levels[0])
        {
            if let Ok(lod) = resources.mesh_level(level_key) {
                let sx = sanitize_finite(lod.bbox[1][0] - lod.bbox[0][0]).abs();
                let sy = sanitize_finite(lod.bbox[1][1] - lod.bbox[0][1]).abs();
                let sz = sanitize_finite(lod.bbox[1][2] - lod.bbox[0][2]).abs();
                let fallback = 0.5 * sx.max(sy).max(sz).max(0.25);
                half_w = if sx > 1e-4 { 0.5 * sx } else { fallback };
                half_h = if sy > 1e-4 { 0.5 * sy } else { fallback };

                if let Some(material) = lod
                    .fgroups
                    .and_then(|group| resources.face_group_material(group).ok().flatten())
                    .and_then(|mat_key| resources.material(mat_key).ok())
                {
                    if (material.flags & MATF_ADD_MODE) != 0 {
                        additive = true;
                    }
                    alpha = sanitize_finite(material.alpha).clamp(0.0, 1.0);
                    let tex_key = material.texture.or_else(|| {
                        material
                            .animation
                            .as_ref()
                            .and_then(|anim| anim.textures.iter().flatten().copied().next())
                    });
                    if let Some(tex_key) = tex_key {
                        texture = decode_emitor_texture(owner, tex_key, material.flags, effects);
                    }
                }
            }
        }
    }

    let color = [
        sanitize_finite(emitor.color[0]).clamp(0.0, 1.0),
        sanitize_finite(emitor.color[1]).clamp(0.0, 1.0),
        sanitize_finite(emitor.color[2]).clamp(0.0, 1.0),
        alpha,
    ];
    EmitorSpriteInfo {
        half_w,
        half_h,
        color,
        additive,
        texture,
    }
}

/// Emit live active element billboards for every ON `I3D_emitor` frame in
/// `arena` (frames with `loaded.emitor.is_some()`), using decoded sprite
/// textures cached on `effects` via [`WorldFxBatch::push_textured_billboard`]
/// when available and procedural smoke/glow fallback otherwise.
fn push_frame_emitor_particles_from_arena(
    batch: &mut WorldFxBatch,
    arena: &ModelArena,
    effects: &crate::session_effects::SessionEffects,
    cam: &CameraBasisRh,
    cam_pc: [f32; 3],
    safe_time: f32,
) {
    const MAX_EMITOR_DIST_SQ: f32 = 180.0 * 180.0;

    for loaded in &arena.frames {
        if batch.len() >= lhr_render::MAX_WORLD_FX_QUADS {
            break;
        }
        if !loaded.is_alive() {
            continue;
        }
        let Some(emitor) = loaded.emitor.as_ref() else {
            continue;
        };
        if emitor.elements.is_empty() {
            continue;
        }
        let Ok(emitor_state) = arena.state(loaded.key) else {
            continue;
        };
        if (emitor_state.flags & 1) == 0 {
            continue;
        }

        let sprite = resolve_emitor_sprite_info(arena, emitor, effects);
        if sprite.color[3] <= 0.01 {
            continue;
        }
        let blend = if sprite.additive {
            WorldFxBlend::Additive
        } else {
            WorldFxBlend::Alpha
        };

        for &elem_key in &emitor.elements {
            if batch.len() >= lhr_render::MAX_WORLD_FX_QUADS {
                break;
            }
            let Ok(elem_state) = arena.state(elem_key) else {
                continue;
            };
            if (elem_state.flags & 1) == 0 {
                continue;
            }
            let m = if frm_wmat_valid(elem_state.flags) {
                elem_state.world.elements
            } else {
                elem_state.local.elements
            };
            let pos_pc = [m[12], m[13], m[14]];
            if !is_finite_vec3(pos_pc) {
                continue;
            }
            let dist_sq = dist_sq_3d(pos_pc, cam_pc);
            if !dist_sq.is_finite() || dist_sq > MAX_EMITOR_DIST_SQ {
                continue;
            }

            let sx = Vec3::new(m[0], m[1], m[2]).length();
            let sy = Vec3::new(m[4], m[5], m[6]).length();
            let scale_x = if sx.is_finite() && sx > 1e-4 { sx } else { 1.0 };
            let scale_y = if sy.is_finite() && sy > 1e-4 { sy } else { 1.0 };
            let half_w = (sprite.half_w * scale_x).clamp(0.02, 25.0);
            let half_h = (sprite.half_h * scale_y).clamp(0.02, 25.0);

            let (right, up) = if emitor.billboard {
                (cam.right, cam.up)
            } else {
                let r_raw = [m[0], m[1], m[2]];
                let u_raw = [m[4], m[5], m[6]];
                let r = is_finite_vec3(r_raw)
                    .then(|| Vec3::from_array(reflect_z(r_raw)).try_normalize())
                    .flatten()
                    .map(|v| v.to_array())
                    .unwrap_or(cam.right);
                let u = is_finite_vec3(u_raw)
                    .then(|| Vec3::from_array(reflect_z(u_raw)).try_normalize())
                    .flatten()
                    .map(|v| v.to_array())
                    .unwrap_or(cam.up);
                (r, u)
            };

            if let Some(ref texture) = sprite.texture {
                batch.push_textured_billboard(
                    reflect_z(pos_pc),
                    right,
                    up,
                    half_w,
                    half_h,
                    [0.0, 0.0],
                    [1.0, 1.0],
                    sprite.color,
                    blend,
                    Arc::clone(texture),
                );
            } else {
                let kind = if sprite.additive {
                    WorldFxKind::Glow
                } else {
                    WorldFxKind::Smoke
                };
                batch.push_billboard(
                    reflect_z(pos_pc),
                    right,
                    up,
                    half_w,
                    half_h,
                    sprite.color,
                    kind,
                    blend,
                    safe_time + (elem_key.0 as f32) * 0.17,
                );
            }
        }
    }
}

fn push_frame_emitor_particles(
    batch: &mut WorldFxBatch,
    session: &MissionLoadSession,
    cam: &CameraBasisRh,
    cam_pc: [f32; 3],
    safe_time: f32,
) {
    push_frame_emitor_particles_from_arena(
        batch,
        session.arena(),
        session.effects(),
        cam,
        cam_pc,
        safe_time,
    );
}

/// Shared per-frame camera, sun, and timing context for world FX emission helpers.
#[derive(Clone, Copy)]
struct WorldFxContext {
    cam: CameraBasisRh,
    cam_pc: [f32; 3],
    cam_eye_pc: [f32; 3],
    flame_up: [f32; 3],
    sun_dir_pc: [f32; 3],
    night_shadow_scale: f32,
    safe_time: f32,
}

fn push_police_beacon_glows(
    batch: &mut WorldFxBatch,
    session: &MissionLoadSession,
    summary: &GameplayTickSummary,
    ctx: &WorldFxContext,
) {
    for_each_police_beacon(session, summary.camera_pos, |pos, [r, g, b]| {
        for (size, alpha) in [(0.23, 1.0), (0.83, 0.64)] {
            batch.push_billboard(
                pos,
                ctx.cam.right,
                ctx.cam.up,
                size,
                size,
                [r, g, b, alpha],
                WorldFxKind::Glow,
                WorldFxBlend::Additive,
                0.0,
            );
        }
    });
}

fn push_explosion_fireballs(
    batch: &mut WorldFxBatch,
    session: &MissionLoadSession,
    ctx: &WorldFxContext,
) {
    let gs = session.gameplay_tick_state();
    // 1. Active `NewExplosion` fireballs, layered flame tongues, and outer smoke shockwave.
    for exp in &gs.grenade_explosions.explosions {
        let alpha = exp.fireball_alpha();
        if alpha <= 0.01 || !is_finite_vec3(exp.pos) {
            continue;
        }
        let progress = exp.fireball_progress();
        let blast_r = if exp.radius_m.is_finite() {
            exp.radius_m.clamp(1.5, 30.0)
        } else {
            10.0
        };
        let center_rh = reflect_z(exp.pos);
        let max_core = (blast_r * 0.42).max(1.0);
        let core_r = 0.8 + (max_core - 0.8) * progress.sqrt();

        // Outer expanding shockwave / warm charcoal smoke ring.
        let smoke_r = (0.9 + blast_r * 0.48 * progress).clamp(0.9, 10.0);
        let smoke_alpha = (alpha * 0.62 * (0.35 + 0.65 * progress)).clamp(0.0, 0.75);
        batch.push_billboard(
            [center_rh[0], center_rh[1] + smoke_r * 0.42, center_rh[2]],
            ctx.cam.right,
            ctx.cam.up,
            smoke_r,
            smoke_r,
            [0.16, 0.14, 0.13, smoke_alpha],
            WorldFxKind::Smoke,
            WorldFxBlend::Alpha,
            progress * 2.4 + exp.pos[2] * 0.13,
        );

        // Core expanding white-yellow fireball glow.
        let core_color = [
            1.0,
            (0.95 - 0.35 * progress).clamp(0.45, 1.0),
            (0.78 - 0.62 * progress).clamp(0.12, 0.9),
            (alpha * 0.95).clamp(0.0, 1.0),
        ];
        batch.push_billboard(
            [center_rh[0], center_rh[1] + core_r * 0.35, center_rh[2]],
            ctx.cam.right,
            ctx.cam.up,
            core_r,
            core_r,
            core_color,
            WorldFxKind::Glow,
            WorldFxBlend::Additive,
            ctx.safe_time * 6.0,
        );

        // 3 layered flickering orange-red flame tongues around blast center.
        for i in 0..3 {
            let fi = i as f32;
            let ang = fi * (TAU / 3.0) + sanitize_finite(exp.pos[0]) * 0.37;
            let off = core_r * 0.36;
            let half_w = (core_r * (0.52 + 0.10 * (fi * 1.1).sin())).clamp(0.35, 6.0);
            let half_h =
                (core_r * (0.78 + 0.14 * (fi * 1.7 + ctx.safe_time * 9.0).sin())).clamp(0.45, 7.5);
            let tongue_pos = [
                center_rh[0] + ang.cos() * off,
                center_rh[1] + half_h * 0.72,
                center_rh[2] + ang.sin() * off,
            ];
            batch.push_billboard(
                tongue_pos,
                ctx.cam.right,
                ctx.flame_up,
                half_w,
                half_h,
                [
                    1.0,
                    (0.56 - 0.08 * fi).clamp(0.25, 0.8),
                    0.16,
                    (alpha * 0.88).clamp(0.0, 1.0),
                ],
                WorldFxKind::Flame,
                WorldFxBlend::Additive,
                ctx.safe_time * 8.0 + fi * 2.1,
            );
        }
    }
}

fn push_fire_zones_and_engine_fires(
    batch: &mut WorldFxBatch,
    session: &MissionLoadSession,
    ctx: &WorldFxContext,
) {
    let gs = session.gameplay_tick_state();
    // 2. Share the flame renderer without creating a gameplay Molotov pool
    // beneath the engine or applying continuous damage to the escaping driver.
    let engines = gs
        .vehicle_engine_fires()
        .map(|(pos, ms)| (pos, 0.98, engine_fire_intensity(ms), false, pos[2] * 0.3));
    let pools = gs.grenade_explosions.fire_zones.iter().map(|fz| {
        (
            fz.pos,
            fz.radius_m,
            fz.intensity(),
            fz.is_small_fire,
            fz.flicker_phase,
        )
    });
    for (pos, radius_m, intensity, small, phase) in engines.chain(pools) {
        if intensity <= 0.01 || !is_finite_vec3(pos) {
            continue;
        }
        let radius = if radius_m.is_finite() {
            radius_m.clamp(0.25, 8.0)
        } else {
            1.5
        };
        let center_rh = reflect_z(pos);
        let flicker_phase = sanitize_finite(phase) + ctx.safe_time * 7.5;

        // Ground radial fire glow.
        batch.push_billboard(
            [center_rh[0], center_rh[1] + 0.22, center_rh[2]],
            ctx.cam.right,
            ctx.cam.up,
            (radius * 0.95).clamp(0.45, 3.5),
            (radius * 0.55).clamp(0.30, 1.8),
            [1.0, 0.48, 0.12, (0.55 * intensity).clamp(0.0, 0.85)],
            WorldFxKind::Glow,
            WorldFxBlend::Additive,
            flicker_phase,
        );

        // 3 (small fire) or 5 (main pool) staggered flickering 3D flame tongues.
        let tongue_count: usize = if small { 3 } else { 5 };
        for i in 0..tongue_count {
            let fi = i as f32;
            let (ox, oz) = if i == 0 {
                (0.0, 0.0)
            } else {
                let ring_count = (tongue_count - 1) as f32;
                let ang = (fi - 1.0) * (TAU / ring_count) + sanitize_finite(phase);
                let dist = radius * (0.36 + 0.22 * ((i % 2) as f32));
                (ang.cos() * dist, ang.sin() * dist)
            };
            let osc = 0.82 + 0.26 * (flicker_phase + fi * 1.45).sin();
            let base_h = if small { 0.48 } else { 0.78 };
            let scale_i = if i == 0 { 1.15 } else { 0.88 };
            let half_h = (base_h * osc * scale_i).clamp(0.22, 1.6);
            let half_w = (half_h * 0.62).clamp(0.18, 1.1);
            batch.push_billboard(
                [
                    center_rh[0] + ox,
                    center_rh[1] + half_h * 0.92,
                    center_rh[2] + oz,
                ],
                ctx.cam.right,
                ctx.flame_up,
                half_w,
                half_h,
                [
                    1.0,
                    (0.62 - 0.06 * ((i % 3) as f32)).clamp(0.35, 0.8),
                    0.14,
                    (0.90 * intensity).clamp(0.0, 1.0),
                ],
                WorldFxKind::Flame,
                WorldFxBlend::Additive,
                flicker_phase + fi * 1.3,
            );
        }

        // Rising dark smoke plume above main burning pools.
        if !small {
            for k in 0..2 {
                let fk = k as f32;
                let rise =
                    (ctx.safe_time * 0.55 + sanitize_finite(phase) * 0.17 + fk * 0.5).fract();
                let sway = (ctx.safe_time * 1.5 + fk * 2.3).sin() * 0.25 * rise;
                let smoke_r = 0.55 + rise * 0.65;
                let smoke_a = (0.42 * intensity * (1.0 - rise * 0.75)).clamp(0.0, 0.55);
                batch.push_billboard(
                    [
                        center_rh[0] + sway,
                        center_rh[1] + 0.95 + rise * 2.4,
                        center_rh[2],
                    ],
                    ctx.cam.right,
                    ctx.cam.up,
                    smoke_r,
                    smoke_r,
                    [0.14, 0.13, 0.12, smoke_a],
                    WorldFxKind::Smoke,
                    WorldFxBlend::Alpha,
                    ctx.safe_time * 1.4 + fk * 3.1,
                );
            }
        }
    }
}

fn push_explosion_smoke_and_projectiles(
    batch: &mut WorldFxBatch,
    session: &MissionLoadSession,
    ctx: &WorldFxContext,
) {
    let gs = session.gameplay_tick_state();
    // 3. Rising `ExplosionSmokeTrail` puffs.
    for st in &gs.grenade_explosions.smoke_trails {
        let alpha = st.alpha();
        if alpha <= 0.01 || !is_finite_vec3(st.pos) {
            continue;
        }
        let scale = if st.scale.is_finite() {
            st.scale.clamp(0.1, 4.0)
        } else {
            1.0
        };
        let half_size = (0.35 + scale * 0.55).clamp(0.25, 3.0);
        let pos_rh = reflect_z(st.pos);
        batch.push_billboard(
            pos_rh,
            ctx.cam.right,
            ctx.cam.up,
            half_size,
            half_size,
            [0.22, 0.21, 0.20, (alpha * 0.65).clamp(0.0, 0.75)],
            WorldFxKind::Smoke,
            WorldFxBlend::Alpha,
            st.age_ms as f32 * 0.002 + sanitize_finite(st.pos[0]) * 0.19,
        );
    }

    // 4. Flying/resting `ThrownProjectile`s (Molotov bottles + rag wick flame, Frag Grenades).
    for proj in &gs.grenade_explosions.projectiles {
        if !is_finite_vec3(proj.pos) {
            continue;
        }
        let pos_rh = reflect_z(proj.pos);
        let spin = sanitize_finite(proj.spin_angle_rad);
        let (rot_r, rot_u) = rotated_billboard_axes(ctx.cam.right, ctx.cam.up, spin);
        match proj.kind {
            ThrowableKind::Molotov => {
                // Amber glass Molotov bottle silhouette.
                batch.push_billboard(
                    pos_rh,
                    rot_r,
                    rot_u,
                    0.09,
                    0.18,
                    [0.68, 0.36, 0.10, 0.96],
                    WorldFxKind::Solid,
                    WorldFxBlend::Alpha,
                    0.0,
                );
                // Flickering burning rag wick flame above the bottle.
                batch.push_billboard(
                    [pos_rh[0], pos_rh[1] + 0.20, pos_rh[2]],
                    ctx.cam.right,
                    ctx.flame_up,
                    0.11,
                    0.20,
                    [1.0, 0.68, 0.16, 0.95],
                    WorldFxKind::Flame,
                    WorldFxBlend::Additive,
                    ctx.safe_time * 12.0 + spin,
                );
            }
            ThrowableKind::FragGrenade => {
                // Spinning olive-drab Frag Grenade.
                batch.push_billboard(
                    pos_rh,
                    rot_r,
                    rot_u,
                    0.11,
                    0.13,
                    [0.30, 0.38, 0.24, 1.0],
                    WorldFxKind::Solid,
                    WorldFxBlend::Alpha,
                    0.0,
                );
            }
        }
    }
}

fn push_ballistics_fx(
    batch: &mut WorldFxBatch,
    session: &MissionLoadSession,
    summary: &GameplayTickSummary,
    ctx: &WorldFxContext,
) {
    let gs = session.gameplay_tick_state();
    // 5. Gunfire `BallisticsFxState` (3D muzzle star, 3D tracer beams, casings, impact sparks).
    let bfx = &gs.ballistics_fx;
    let star_alpha = bfx.muzzle_star_alpha();
    if star_alpha > 0.01 {
        let muzzle_rh = reflect_z(resolve_player_muzzle_pos_pc(session, summary));
        let scale = if bfx.muzzle_star_scale.is_finite() {
            bfx.muzzle_star_scale.clamp(0.5, 2.5)
        } else {
            1.0
        };
        let half_size = 0.22 * scale * (0.65 + 0.35 * star_alpha);
        let phase = ctx.safe_time * 19.0 + bfx.muzzle_star_ms as f32 * 0.17;
        batch.push_billboard(
            muzzle_rh,
            ctx.cam.right,
            ctx.cam.up,
            half_size,
            half_size,
            [1.0, 0.80, 0.36, (star_alpha * 0.95).clamp(0.0, 1.0)],
            WorldFxKind::MuzzleStar,
            WorldFxBlend::Additive,
            phase,
        );
        batch.push_billboard(
            muzzle_rh,
            ctx.cam.right,
            ctx.cam.up,
            half_size * 0.72,
            half_size * 0.72,
            [1.0, 0.90, 0.55, (star_alpha * 0.62).clamp(0.0, 1.0)],
            WorldFxKind::Glow,
            WorldFxBlend::Additive,
            phase,
        );
    }

    for tracer in &bfx.tracers {
        let alpha = tracer.alpha();
        if alpha <= 0.01 {
            continue;
        }
        let (Some(ws), Some(we)) = (tracer.world_start, tracer.world_end) else {
            continue;
        };
        if !is_finite_vec3(ws) || !is_finite_vec3(we) {
            continue;
        }
        let (color, half_width) = if tracer.is_enemy {
            ([1.0, 0.28, 0.12, (alpha * 0.95).clamp(0.0, 1.0)], 0.045)
        } else if tracer.is_pellet {
            ([1.0, 0.92, 0.68, (alpha * 0.85).clamp(0.0, 1.0)], 0.022)
        } else {
            ([1.0, 0.95, 0.74, (alpha * 0.95).clamp(0.0, 1.0)], 0.032)
        };
        batch.push_beam(
            reflect_z(ws),
            reflect_z(we),
            ctx.cam.eye,
            half_width,
            color,
            WorldFxBlend::Additive,
        );
    }

    for casing in &bfx.casings {
        let alpha = casing.alpha();
        if alpha <= 0.01 {
            continue;
        }
        let Some(wp) = casing.world_pos else {
            continue;
        };
        if !is_finite_vec3(wp) {
            continue;
        }
        let vel_speed = casing
            .world_vel
            .filter(|&v| is_finite_vec3(v))
            .map(|v| {
                (v[0] * v[0] + v[1] * v[1] + v[2] * v[2])
                    .sqrt()
                    .clamp(0.0, 20.0)
            })
            .unwrap_or(2.0);
        let spin = (casing.age_ms as f32 * 0.001) * (14.0 + vel_speed * 3.0) + wp[0] * 3.1;
        let (rot_r, rot_u) = rotated_billboard_axes(ctx.cam.right, ctx.cam.up, spin);
        let (color, half_w, half_h) = if casing.is_shotgun_hull {
            ([0.78, 0.14, 0.12, alpha], 0.018, 0.042)
        } else {
            ([0.86, 0.70, 0.28, alpha], 0.014, 0.028)
        };
        batch.push_billboard(
            reflect_z(wp),
            rot_r,
            rot_u,
            half_w,
            half_h,
            color,
            WorldFxKind::Solid,
            WorldFxBlend::Alpha,
            0.0,
        );
    }

    for spark in &bfx.sparks {
        let alpha = spark.alpha();
        if alpha <= 0.01 {
            continue;
        }
        let Some(wp) = spark.world_pos else {
            continue;
        };
        if !is_finite_vec3(wp) {
            continue;
        }
        let half_size = 0.06 + 0.05 * alpha;
        batch.push_billboard(
            reflect_z(wp),
            ctx.cam.right,
            ctx.cam.up,
            half_size,
            half_size,
            [1.0, 0.78, 0.28, (alpha * 0.95).clamp(0.0, 1.0)],
            WorldFxKind::Glow,
            WorldFxBlend::Additive,
            0.0,
        );
    }
}

fn push_vehicle_smoke_fx(
    batch: &mut WorldFxBatch,
    session: &MissionLoadSession,
    summary: &GameplayTickSummary,
    ctx: &WorldFxContext,
) {
    let gs = session.gameplay_tick_state();
    // 6. Vehicle engine-damage smoke & exhaust smoke when driving.
    if gs.in_car.is_none() || gs.player_vehicle_disabled() {
        return;
    }
    let car_pos = sanitize_vec3(summary.player_pos);
    let (fwd_pc, right_pc) = horizontal_basis_pc(summary.player_yaw);

    let eng_alpha = sanitize_finite(gs.engine_smoke_alpha).clamp(0.0, 1.0);
    if eng_alpha > 0.02 {
        let hood_pc = [
            car_pos[0] + fwd_pc[0] * 1.7,
            car_pos[1] + 1.0,
            car_pos[2] + fwd_pc[2] * 1.7,
        ];
        for k in 0..3 {
            let fk = k as f32;
            let cycle = (ctx.safe_time * 0.85 + fk / 3.0).fract();
            let drift_lat = (ctx.safe_time * 2.1 + fk * 2.0).sin() * 0.18;
            let puff_pc = add_scaled(
                add_scaled(hood_pc, fwd_pc, -cycle * 0.55),
                right_pc,
                drift_lat,
            );
            let puff_pc = [puff_pc[0], puff_pc[1] + cycle * 1.65, puff_pc[2]];
            let r = 0.28 + cycle * 0.58;
            let a = (eng_alpha * 0.65 * (1.0 - cycle * 0.85)).clamp(0.0, 0.75);
            batch.push_billboard(
                reflect_z(puff_pc),
                ctx.cam.right,
                ctx.cam.up,
                r,
                r,
                [0.12, 0.12, 0.13, a],
                WorldFxKind::Smoke,
                WorldFxBlend::Alpha,
                ctx.safe_time * 1.2 + fk * 2.1,
            );
        }
    }

    let exh_alpha = sanitize_finite(gs.weather_particles.exhaust_smoke_alpha).clamp(0.0, 1.0);
    if exh_alpha > 0.02 {
        let pipe_pc = [
            car_pos[0] - fwd_pc[0] * 2.1,
            car_pos[1] + 0.35,
            car_pos[2] - fwd_pc[2] * 2.1,
        ];
        for k in 0..2 {
            let fk = k as f32;
            let cycle = (ctx.safe_time * 1.25 + fk * 0.5).fract();
            let puff_pc = add_scaled(pipe_pc, fwd_pc, -cycle * 0.85);
            let puff_pc = [puff_pc[0], puff_pc[1] + cycle * 0.55, puff_pc[2]];
            let r = 0.16 + cycle * 0.32;
            let a = (exh_alpha * 0.38 * (1.0 - cycle * 0.85)).clamp(0.0, 0.45);
            batch.push_billboard(
                reflect_z(puff_pc),
                ctx.cam.right,
                ctx.cam.up,
                r,
                r,
                [0.66, 0.67, 0.69, a],
                WorldFxKind::Smoke,
                WorldFxBlend::Alpha,
                ctx.safe_time * 1.8 + fk * 3.1,
            );
        }
    }
}

fn push_vehicle_shadows(
    batch: &mut WorldFxBatch,
    session: &MissionLoadSession,
    summary: &GameplayTickSummary,
    ctx: &WorldFxContext,
) {
    let gs = session.gameplay_tick_state();
    // 7a. Player car shadow (`phase = 1.0`, rounded-rect `1.08 x 2.38 m` aligned to car yaw + sun offset).
    if gs.in_car.is_some() {
        let car_pos = sanitize_vec3(summary.player_pos);
        let (fwd_pc, right_pc) = horizontal_basis_pc(summary.player_yaw);
        let sun_off = sun_shadow_offset_xz(ctx.sun_dir_pc, 0.45);
        let center_pc = [
            car_pos[0] + sun_off[0],
            car_pos[1] + SHADOW_GROUND_LIFT_M,
            car_pos[2] + sun_off[1],
        ];
        let alpha = (0.64 * ctx.night_shadow_scale).clamp(0.0, 0.85);
        batch.push_ground_quad(
            reflect_z(center_pc),
            reflect_z(right_pc),
            reflect_z(fwd_pc),
            1.08,
            2.38,
            [SHADOW_RGB[0], SHADOW_RGB[1], SHADOW_RGB[2], alpha],
            WorldFxKind::Shadow,
            WorldFxBlend::Alpha,
            1.0,
        );
    }

    // 7b. Active traffic car shadows within `85 m` (`phase = 1.0`, aligned to `car.dir`).
    let max_traffic_sq = MAX_TRAFFIC_SHADOW_DIST_M * MAX_TRAFFIC_SHADOW_DIST_M;
    let car_sun_off = sun_shadow_offset_xz(ctx.sun_dir_pc, 0.45);
    for car in session
        .visible_traffic_cars()
        .iter()
        .map(crate::mission_load_session::collision_response::MovingCar::from)
        .chain(gs.race_opponents())
    {
        if !is_finite_vec3(car.pos) {
            continue;
        }
        let d_sq = dist_sq_3d(car.pos, ctx.cam_pc);
        if !d_sq.is_finite() || d_sq > max_traffic_sq {
            continue;
        }
        let fade = shadow_distance_fade(d_sq, MAX_TRAFFIC_SHADOW_DIST_M);
        let alpha = (0.60 * ctx.night_shadow_scale * fade).clamp(0.0, 0.85);
        if alpha <= 0.01 {
            continue;
        }
        let (fwd_pc, right_pc) = horizontal_basis_from_dir_pc(car.dir);
        let center_pc = [
            car.pos[0] + car_sun_off[0],
            car.pos[1] + SHADOW_GROUND_LIFT_M,
            car.pos[2] + car_sun_off[1],
        ];
        batch.push_ground_quad(
            reflect_z(center_pc),
            reflect_z(right_pc),
            reflect_z(fwd_pc),
            1.04,
            2.28,
            [SHADOW_RGB[0], SHADOW_RGB[1], SHADOW_RGB[2], alpha],
            WorldFxKind::Shadow,
            WorldFxBlend::Alpha,
            1.0,
        );
    }
}

fn push_railway_tram_shadows(
    batch: &mut WorldFxBatch,
    session: &MissionLoadSession,
    ctx: &WorldFxContext,
) {
    // 7c. Active railway tram shadows (`ActorVtable::Railway` within `95 m`, `1.35 x 5.2 m`).
    let Some(loader) = session.loader() else {
        return;
    };
    let world = &loader.content.actors.world;
    let arena = session.arena();
    let lookup = ModelFrameLookup::borrow(arena, true);
    let max_tram_sq = MAX_TRAM_SHADOW_DIST_M * MAX_TRAM_SHADOW_DIST_M;
    let tram_sun_off = sun_shadow_offset_xz(ctx.sun_dir_pc, 0.55);
    let mut seen_railways = std::collections::HashSet::new();
    for source in [ActorSource::Primary, ActorSource::Static] {
        for slot in world.source(source) {
            let Some(actor) = *slot else {
                continue;
            };
            let Ok(base) = world.state(actor) else {
                continue;
            };
            if base.vtable != ActorVtable::Railway {
                continue;
            }
            if !seen_railways.insert(actor) {
                continue;
            }

            let mut pos_dir: Option<([f32; 3], [f32; 3])> = None;
            if let Some(frame_ref) = base.frame_id() {
                let key = FrameKey(frame_ref.identity());
                if lookup.reference(key).ok() == Some(frame_ref) {
                    if let Ok(frame_state) = arena.state(key) {
                        let m = if frm_wmat_valid(frame_state.flags) {
                            frame_state.world.elements
                        } else {
                            frame_state.local.elements
                        };
                        let p = [m[12], m[13], m[14]];
                        let d = [m[8], m[9], m[10]];
                        if is_finite_vec3(p) && is_finite_vec3(d) {
                            pos_dir = Some((p, d));
                        }
                    }
                }
            }
            let (tram_pos, tram_dir) = pos_dir
                .or_else(|| {
                    world.railway(actor).ok().and_then(|r| {
                        let rt = r.runtime()?;
                        (is_finite_vec3(rt.pos) && is_finite_vec3(rt.node_dir))
                            .then_some((rt.pos, rt.node_dir))
                    })
                })
                .unwrap_or_else(|| (base.pos(), base.dir()));
            if !is_finite_vec3(tram_pos) {
                continue;
            }
            let d_sq = dist_sq_3d(tram_pos, ctx.cam_pc);
            if !d_sq.is_finite() || d_sq > max_tram_sq {
                continue;
            }
            let fade = shadow_distance_fade(d_sq, MAX_TRAM_SHADOW_DIST_M);
            let alpha = (0.66 * ctx.night_shadow_scale * fade).clamp(0.0, 0.85);
            if alpha <= 0.01 {
                continue;
            }
            let (fwd_pc, right_pc) = horizontal_basis_from_dir_pc(tram_dir);
            let center_pc = [
                tram_pos[0] + tram_sun_off[0],
                tram_pos[1] + SHADOW_GROUND_LIFT_M,
                tram_pos[2] + tram_sun_off[1],
            ];
            batch.push_ground_quad(
                reflect_z(center_pc),
                reflect_z(right_pc),
                reflect_z(fwd_pc),
                1.35,
                5.2,
                [SHADOW_RGB[0], SHADOW_RGB[1], SHADOW_RGB[2], alpha],
                WorldFxKind::Shadow,
                WorldFxBlend::Alpha,
                1.0,
            );
        }
    }
}

fn push_character_shadows(
    batch: &mut WorldFxBatch,
    session: &MissionLoadSession,
    summary: &GameplayTickSummary,
    ctx: &WorldFxContext,
) {
    let gs = session.gameplay_tick_state();
    // 7d. Tommy on foot (`gs.in_car.is_none() && !gs.is_in_tram()`, circular `r = 0.45 m`, shrinking smoothly when airborne).
    if gs.in_car.is_none() && !gs.is_in_tram() {
        let player_pos = sanitize_vec3(summary.player_pos);
        let (ground_y, height_above) = if gs.airborne && gs.jump_ground_y.is_finite() {
            let gy = gs.jump_ground_y.min(player_pos[1]);
            (gy, (player_pos[1] - gy).max(0.0))
        } else {
            (player_pos[1], 0.0)
        };
        let air_scale = (1.0 - height_above * 0.25).clamp(0.45, 1.0);
        let air_alpha = (1.0 - height_above * 0.30).clamp(0.35, 1.0);
        let r = 0.45 * air_scale;
        let sun_off = sun_shadow_offset_xz(ctx.sun_dir_pc, 0.25 + height_above * 0.45);
        let center_pc = [
            player_pos[0] + sun_off[0],
            ground_y + SHADOW_GROUND_LIFT_M,
            player_pos[2] + sun_off[1],
        ];
        let alpha = (0.58 * ctx.night_shadow_scale * air_alpha).clamp(0.0, 0.85);
        batch.push_ground_quad(
            reflect_z(center_pc),
            [1.0, 0.0, 0.0],
            [0.0, 0.0, -1.0],
            r,
            r,
            [SHADOW_RGB[0], SHADOW_RGB[1], SHADOW_RGB[2], alpha],
            WorldFxKind::Shadow,
            WorldFxBlend::Alpha,
            0.0,
        );
    }

    // 7e. Active pedestrians within `70 m` (`phase = 0.0`, circular `r = 0.42 m`).
    let ped_sun_off = sun_shadow_offset_xz(ctx.sun_dir_pc, 0.22);
    for ped in gs
        .city_tick
        .pedestrians
        .iter()
        .filter(|_| session.city_traffic_visible())
    {
        push_human_shadow_quad(
            batch,
            ped.pos,
            ctx.cam_pc,
            MAX_PEDESTRIAN_SHADOW_DIST_M,
            0.42,
            0.54,
            ped_sun_off,
            ctx.night_shadow_scale,
        );
    }

    // 7f. Active 3D hostile NPCs within `80 m` (`phase = 0.0`, circular `r = 0.45 m`).
    let hostile_sun_off = sun_shadow_offset_xz(ctx.sun_dir_pc, 0.25);
    let arena = session.arena();
    for hv in &gs.hostile_visuals {
        let pos = arena
            .state(hv.frame)
            .ok()
            .map(|st| {
                let m = if frm_wmat_valid(st.flags) {
                    st.world.elements
                } else {
                    st.local.elements
                };
                [m[12], m[13], m[14]]
            })
            .filter(|&p| is_finite_vec3(p))
            .unwrap_or(hv.last_pos);
        push_human_shadow_quad(
            batch,
            pos,
            ctx.cam_pc,
            MAX_HOSTILE_SHADOW_DIST_M,
            0.45,
            0.56,
            hostile_sun_off,
            ctx.night_shadow_scale,
        );
    }
}

fn push_scorch_decals(batch: &mut WorldFxBatch, session: &MissionLoadSession) {
    let gs = session.gameplay_tick_state();
    // 10. Ground-projected scorch decals (`WorldFxKind::Decal`) under active fire zones & recent explosions.
    for exp in &gs.grenade_explosions.explosions {
        if !is_finite_vec3(exp.pos) {
            continue;
        }
        let decal_r = if exp.radius_m.is_finite() {
            (exp.radius_m * 0.45).clamp(1.2, 5.5)
        } else {
            2.4
        };
        let center_pc = [exp.pos[0], exp.pos[1] + 0.03, exp.pos[2]];
        batch.push_ground_quad(
            reflect_z(center_pc),
            [1.0, 0.0, 0.0],
            [0.0, 0.0, -1.0],
            decal_r,
            decal_r,
            [0.05, 0.04, 0.035, 0.72],
            WorldFxKind::Decal,
            WorldFxBlend::Alpha,
            sanitize_finite(exp.pos[0]) * 0.37,
        );
    }
    for fz in &gs.grenade_explosions.fire_zones {
        let intensity = fz.intensity();
        if intensity <= 0.01 || !is_finite_vec3(fz.pos) {
            continue;
        }
        let radius = if fz.radius_m.is_finite() {
            (fz.radius_m * 1.15).clamp(0.45, 5.0)
        } else {
            1.6
        };
        let center_pc = [fz.pos[0], fz.pos[1] + 0.03, fz.pos[2]];
        batch.push_ground_quad(
            reflect_z(center_pc),
            [1.0, 0.0, 0.0],
            [0.0, 0.0, -1.0],
            radius,
            radius,
            [0.06, 0.05, 0.04, (0.65 * intensity).clamp(0.15, 0.75)],
            WorldFxKind::Decal,
            WorldFxBlend::Alpha,
            sanitize_finite(fz.flicker_phase),
        );
    }
}

fn push_raindrop_streaks(
    batch: &mut WorldFxBatch,
    session: &MissionLoadSession,
    ctx: &WorldFxContext,
) {
    let gs = session.gameplay_tick_state();
    let collision = session.collision();
    // 10c. Roof-occluded 3D world-space raindrop streaks (suppressed indoors / under tunnels).
    let rain_alpha = sanitize_finite(gs.weather_particles.rain_intensity).clamp(0.0, 1.0);
    if gs.rain_effects_enabled
        && rain_alpha > 0.02
        && !is_camera_under_roof(collision, ctx.cam_eye_pc)
    {
        let drop_count = ((rain_alpha * 14.0).round() as usize).clamp(4, 14);
        for i in 0..drop_count {
            let fi = i as f32;
            let angle = fi * 2.399_963 + ctx.safe_time * 0.25;
            let dist = 2.8 + ((fi * 1.73).fract()) * 8.5;
            let fall = (ctx.safe_time * 5.2 + fi * 0.37).fract();
            let drop_pc = [
                ctx.cam_eye_pc[0] + angle.cos() * dist,
                ctx.cam_eye_pc[1] + 3.8 - fall * 6.8,
                ctx.cam_eye_pc[2] + angle.sin() * dist,
            ];
            batch.push_billboard(
                reflect_z(drop_pc),
                ctx.cam.right,
                ctx.flame_up,
                0.014,
                0.28,
                [0.72, 0.80, 0.90, (0.34 * rain_alpha).clamp(0.05, 0.45)],
                WorldFxKind::Solid,
                WorldFxBlend::Alpha,
                0.0,
            );
        }
    }
}

fn push_headlight_lensflares(
    batch: &mut WorldFxBatch,
    session: &MissionLoadSession,
    summary: &GameplayTickSummary,
    ctx: &WorldFxContext,
) {
    let gs = session.gameplay_tick_state();
    let collision = session.collision();
    // 11. Headlight lensflares (ground headlight beams use real 3D `SceneProjector`s via `build_session_projectors`).
    if session.headlights_active() {
        let car_pos = sanitize_vec3(summary.player_pos);
        let (fwd_pc, right_pc) = horizontal_basis_pc(summary.player_yaw);
        // Subtle twin headlight lensflares on the player car lamps.
        for side_sign in [-1.0_f32, 1.0_f32] {
            let lamp_pc = [
                car_pos[0] + fwd_pc[0] * 2.15 + right_pc[0] * (0.65 * side_sign),
                car_pos[1] + 0.78,
                car_pos[2] + fwd_pc[2] * 2.15 + right_pc[2] * (0.65 * side_sign),
            ];
            if !lensflare_has_line_of_sight(collision, ctx.cam_eye_pc, lamp_pc, 0.96) {
                continue;
            }
            let lamp_rh = reflect_z(lamp_pc);
            let to_cam = Vec3::from_array(ctx.cam.eye) - Vec3::from_array(lamp_rh);
            let fwd_rh = Vec3::from_array(reflect_z(fwd_pc));
            let facing = to_cam
                .try_normalize()
                .map(|dir| dir.dot(fwd_rh).max(0.0))
                .unwrap_or(0.0);
            let alpha = (0.28 + 0.52 * facing).clamp(0.0, 0.85);
            batch.push_billboard(
                lamp_rh,
                ctx.cam.right,
                ctx.cam.up,
                0.32 + 0.22 * facing,
                0.32 + 0.22 * facing,
                [1.0, 0.94, 0.78, alpha],
                WorldFxKind::Lensflare,
                WorldFxBlend::Additive,
                ctx.safe_time * 0.4 + side_sign,
            );
        }
    }

    // Nearest night traffic cars receive front-facing lamp lensflares
    // (ground beams are emitted by `build_session_projectors`).
    if session.city_traffic_visible() && session.game_state().night_mission() {
        let max_dist_sq = MAX_TRAFFIC_HEADLIGHT_DIST_M * MAX_TRAFFIC_HEADLIGHT_DIST_M;
        let mut nearest: [Option<(f32, usize)>; 4] = [None; 4];
        for (idx, car) in gs.city_tick.traffic_cars.iter().enumerate() {
            if (gs.in_car.is_some() && car.car_actor == gs.in_car)
                || gs.vehicle_disabled(car.frame)
                || !is_finite_vec3(car.pos)
                || !is_finite_vec3(car.dir)
            {
                continue;
            }
            let horiz_len_sq = car.dir[0] * car.dir[0] + car.dir[2] * car.dir[2];
            if !horiz_len_sq.is_finite() || horiz_len_sq < 1e-6 {
                continue;
            }
            let d_sq = dist_sq_3d(car.pos, ctx.cam_pc);
            if !d_sq.is_finite() || d_sq > max_dist_sq {
                continue;
            }
            for slot in 0..nearest.len() {
                if nearest[slot].is_none_or(|(d, _)| d_sq < d) {
                    for shift in (slot + 1..nearest.len()).rev() {
                        nearest[shift] = nearest[shift - 1];
                    }
                    nearest[slot] = Some((d_sq, idx));
                    break;
                }
            }
        }
        for (d_sq, idx) in nearest.into_iter().flatten() {
            let car = &gs.city_tick.traffic_cars[idx];
            let (fwd_pc, right_pc) = horizontal_basis_from_dir_pc(car.dir);
            let fade = shadow_distance_fade(d_sq, MAX_TRAFFIC_HEADLIGHT_DIST_M);
            let fwd_rh = Vec3::from_array(reflect_z(fwd_pc));
            for side_sign in [-1.0_f32, 1.0_f32] {
                let lamp_pc = [
                    car.pos[0] + fwd_pc[0] * 2.05 + right_pc[0] * (0.60 * side_sign),
                    car.pos[1] + 0.76,
                    car.pos[2] + fwd_pc[2] * 2.05 + right_pc[2] * (0.60 * side_sign),
                ];
                let lamp_rh = reflect_z(lamp_pc);
                let to_cam = Vec3::from_array(ctx.cam.eye) - Vec3::from_array(lamp_rh);
                let facing = to_cam
                    .try_normalize()
                    .map(|dir| dir.dot(fwd_rh))
                    .unwrap_or(0.0);
                if facing > 0.15
                    && lensflare_has_line_of_sight(collision, ctx.cam_eye_pc, lamp_pc, 0.96)
                {
                    batch.push_billboard(
                        lamp_rh,
                        ctx.cam.right,
                        ctx.cam.up,
                        0.36 * facing,
                        0.36 * facing,
                        [1.0, 0.92, 0.72, (0.72 * facing * fade).clamp(0.0, 0.85)],
                        WorldFxKind::Lensflare,
                        WorldFxBlend::Additive,
                        ctx.safe_time * 0.35 + side_sign,
                    );
                }
            }
        }
    }
}

fn push_scene_and_sun_lensflares(
    batch: &mut WorldFxBatch,
    session: &MissionLoadSession,
    ctx: &WorldFxContext,
) {
    let arena = session.arena();
    let collision = session.collision();
    // 12. Scene `FrameKind::Lensflare` billboards & subtle daytime sun corona.
    if let Ok(Some(scene_key)) = session.scene() {
        if let Ok(owned) = arena.scene_owned_frames(scene_key) {
            let max_flare_dist_sq = 180.0_f32 * 180.0_f32;
            let cam_fwd_v = Vec3::from_array(ctx.cam.fwd);
            let cam_eye_v = Vec3::from_array(ctx.cam.eye);
            for &frame in owned {
                let Ok(st) = arena.state(frame) else {
                    continue;
                };
                if st.kind != FrameKind::Lensflare || (st.flags & 1) == 0 {
                    continue;
                }
                let m = if frm_wmat_valid(st.flags) {
                    st.world.elements
                } else {
                    st.local.elements
                };
                let pos_pc = [m[12], m[13], m[14]];
                if !is_finite_vec3(pos_pc) {
                    continue;
                }
                let d_sq = dist_sq_3d(pos_pc, ctx.cam_pc);
                if !d_sq.is_finite() || d_sq > max_flare_dist_sq || d_sq < 0.25 {
                    continue;
                }
                let pos_rh = reflect_z(pos_pc);
                let to_flare = Vec3::from_array(pos_rh) - cam_eye_v;
                if to_flare.dot(cam_fwd_v) <= 0.1 {
                    continue;
                }
                if !lensflare_has_line_of_sight(collision, ctx.cam_eye_pc, pos_pc, 0.96) {
                    continue;
                }
                let fade = shadow_distance_fade(d_sq, 180.0);
                batch.push_billboard(
                    pos_rh,
                    ctx.cam.right,
                    ctx.cam.up,
                    0.85,
                    0.85,
                    [1.0, 0.92, 0.78, (0.65 * fade).clamp(0.0, 0.80)],
                    WorldFxKind::Lensflare,
                    WorldFxBlend::Additive,
                    ctx.safe_time * 0.25 + (frame.0 as f32) * 0.31,
                );
            }
        }
    }
    if !session.game_state().night_mission() {
        let to_sun_pc = [-ctx.sun_dir_pc[0], -ctx.sun_dir_pc[1], -ctx.sun_dir_pc[2]];
        if let Some(to_sun_rh) = Vec3::from_array(reflect_z(to_sun_pc)).try_normalize() {
            let sun_dot = Vec3::from_array(ctx.cam.fwd).dot(to_sun_rh);
            if sun_dot > 0.65 {
                let to_sun_dir_pc = reflect_z(to_sun_rh.to_array());
                let sun_target_pc = add_scaled(ctx.cam_eye_pc, to_sun_dir_pc, 180.0);
                if lensflare_has_line_of_sight(collision, ctx.cam_eye_pc, sun_target_pc, 1.0) {
                    let strength = ((sun_dot - 0.65) / 0.35).clamp(0.0, 1.0);
                    let sun_pos_rh = (Vec3::from_array(ctx.cam.eye) + to_sun_rh * 90.0).to_array();
                    batch.push_billboard(
                        sun_pos_rh,
                        ctx.cam.right,
                        ctx.cam.up,
                        9.5,
                        9.5,
                        [1.0, 0.94, 0.78, (strength * 0.55).clamp(0.0, 0.60)],
                        WorldFxKind::Lensflare,
                        WorldFxBlend::Additive,
                        ctx.safe_time * 0.12,
                    );
                }
            }
        }
    }
}

/// Build the Z-buffered 3D GPU world FX quad batch in RH render space
/// (`[x, y, -z]`) for explosions, Molotov fire pools, smoke trails, thrown
/// projectiles, gunfire ballistics, and vehicle engine/exhaust smoke.
pub fn build_session_world_fx(
    session: &MissionLoadSession,
    summary: &GameplayTickSummary,
    preview_seconds: f32,
) -> WorldFxBatch {
    let mut batch = WorldFxBatch::new();
    let gs = session.gameplay_tick_state();
    let cam = derive_camera_basis_rh(summary);
    // Keep upright fire tongues vertical unless looking nearly straight down.
    let flame_up = if cam.fwd[1].abs() < 0.85 {
        [0.0, 1.0, 0.0]
    } else {
        cam.up
    };
    let ctx = WorldFxContext {
        cam,
        cam_pc: sanitize_vec3(summary.camera_pos),
        cam_eye_pc: reflect_z(cam.eye),
        flame_up,
        sun_dir_pc: extract_sun_direction_pc(session),
        night_shadow_scale: if session.game_state().night_mission() {
            0.58_f32
        } else {
            1.0_f32
        },
        safe_time: sanitize_seconds(preview_seconds),
    };

    push_police_beacon_glows(&mut batch, session, summary, &ctx);
    push_explosion_fireballs(&mut batch, session, &ctx);
    push_fire_zones_and_engine_fires(&mut batch, session, &ctx);
    push_explosion_smoke_and_projectiles(&mut batch, session, &ctx);
    push_ballistics_fx(&mut batch, session, summary, &ctx);
    push_vehicle_smoke_fx(&mut batch, session, summary, &ctx);
    push_vehicle_shadows(&mut batch, session, summary, &ctx);
    push_railway_tram_shadows(&mut batch, session, &ctx);
    push_character_shadows(&mut batch, session, summary, &ctx);

    // 8. 3D tumbling reflective glass shards (`gs.glass_shards()`).
    for shard in gs.glass_shards() {
        push_glass_shard_billboard(
            &mut batch,
            shard.pos,
            shard.rot_angle,
            shard.half_size,
            shard.age_ms,
            shard.lifetime_ms,
            &ctx.cam,
        );
    }

    // 9. Bright orange rim-grinding sparks (`gs.punctured_wheel_world_positions()`).
    push_punctured_rim_spark_quads(
        &mut batch,
        gs.punctured_wheel_world_positions(),
        &ctx.cam,
        ctx.safe_time,
    );

    push_scorch_decals(&mut batch, session);

    // 10b. Persistent 3D world decals (tire skidmarks, bullet holes, 3D ground blood pools).
    push_persistent_decals_to_batch(&mut batch, &gs.world_decals);

    push_raindrop_streaks(&mut batch, session, &ctx);
    push_headlight_lensflares(&mut batch, session, summary, &ctx);
    push_scene_and_sun_lensflares(&mut batch, session, &ctx);
    push_script_particles(&mut batch, session, &ctx.cam, ctx.safe_time);
    push_frame_emitor_particles(&mut batch, session, &ctx.cam, ctx.cam_pc, ctx.safe_time);

    batch
}

fn engine_fire_intensity(remaining_ms: u32) -> f32 {
    let duration = crate::combat_gameplay::VEHICLE_ESCAPE_MS as f32;
    1.0 - 0.45 * (remaining_ms as f32 / duration).clamp(0.0, 1.0)
}

/// Derive and upload this frame's dynamic point/spot lights and Z-buffered 3D
/// GPU world FX batch to `renderer`.
pub fn apply_session_world_fx_and_lights(
    renderer: &mut Renderer,
    session: &MissionLoadSession,
    summary: &GameplayTickSummary,
    preview_seconds: f32,
) -> Result<(), String> {
    let lights = build_session_dynamic_lights(session, summary, preview_seconds);
    let batch = build_session_world_fx(session, summary, preview_seconds);
    renderer.set_dynamic_lights(&lights)?;
    renderer.set_world_fx(&batch)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame_transform::FrameKey;
    use crate::native_precision::Pc24PrecisionState;
    use crate::script_scheduler::ActorReferenceId;
    use crate::session_city_tick::ActiveTrafficCarState;
    use std::path::PathBuf;

    fn make_empty_session(tag: &str) -> (MissionLoadSession, PathBuf) {
        let root =
            std::env::temp_dir().join(format!("lhr-world-fx-test-{}-{}", std::process::id(), tag));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let installation = lhr_assets::Installation::open(&root).unwrap();
        let session =
            MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
        (session, root)
    }

    fn default_summary() -> GameplayTickSummary {
        GameplayTickSummary {
            player_pos: [10.0, 1.0, 20.0],
            player_yaw: 0.0,
            camera_pos: [10.0, 3.0, 14.0],
            camera_target: [10.0, 2.0, 24.0],
        }
    }

    #[test]
    fn reflect_z_negates_z_and_sanitizes_nonfinite_inputs() {
        assert_eq!(reflect_z([12.5, 3.0, 45.25]), [12.5, 3.0, -45.25]);
        assert_eq!(reflect_z([-4.0, 0.0, -8.0]), [-4.0, 0.0, 8.0]);
        assert_eq!(
            reflect_z([f32::NAN, f32::INFINITY, f32::NEG_INFINITY]),
            [0.0, 0.0, 0.0]
        );
    }

    #[test]
    fn dynamic_lights_respect_cap_priority_and_night_headlights() {
        let (mut session, root) = make_empty_session("lights-cap");
        let summary = default_summary();
        session.game_inline_mut().set_night_mission(true);

        {
            let gs = session.gameplay_tick_state_mut();
            gs.in_car = Some(ActorReferenceId::from_existing(1));
            gs.combat.muzzle_flash_ms = 60;

            // Add 2 explosions (priority 1), Molotov fire zones (priority 4) exceeding the 64 cap,
            // and 14 traffic cars (priority 6).
            let _ = gs
                .grenade_explosions
                .trigger_explosion([10.0, 1.0, 30.0], 15.0, 400.0);
            let _ = gs
                .grenade_explosions
                .trigger_explosion([14.0, 1.0, 32.0], 10.0, 200.0);
            let _ = gs.grenade_explosions.trigger_molotov_fire([8.0, 1.0, 28.0]);
            let base_fire = gs.grenade_explosions.fire_zones[0];
            for i in 0..70 {
                let mut extra = base_fire;
                extra.pos = [8.0 + (i as f32) * 0.5, 1.0, 28.0 + (i as f32) * 0.25];
                extra.is_small_fire = i % 2 == 1;
                gs.grenade_explosions.fire_zones.push(extra);
            }
            for i in 0..14 {
                gs.city_tick.traffic_cars.push(ActiveTrafficCarState {
                    pool_index: i,
                    frame: FrameKey(i as u32 + 1),
                    car_actor: None,
                    from_id: 0,
                    to_id: 1,
                    seg_progress: 0.0,
                    seg_length: 20.0,
                    pos: [10.0 + (i as f32) * 2.0, 1.0, 25.0 + (i as f32) * 2.0],
                    dir: [0.0, 0.0, 1.0],
                    speed_mps: 8.0,
                    target_speed_mps: 8.0,
                    lane_offset_m: 0.0,
                    wheel_spin_rad: 0.0,
                    wheel_frames: Vec::new(),
                });
            }
        }

        let lights = build_session_dynamic_lights(&session, &summary, 1.25);
        assert_eq!(MAX_DYNAMIC_LIGHTS, 64);
        assert_eq!(lights.len(), MAX_DYNAMIC_LIGHTS);
        // Priority 1: first three lights are explosion point lights (2 frag + 1 Molotov impact burst).
        assert!(lights[0].spot_outer_cos <= -1.0);
        assert_eq!(lights[0].position, reflect_z([10.0, 1.0, 30.0]));
        assert!(lights[1].spot_outer_cos <= -1.0);
        assert_eq!(lights[1].position, reflect_z([14.0, 1.0, 32.0]));
        assert!(lights[2].spot_outer_cos <= -1.0);
        assert_eq!(lights[2].position, reflect_z([8.0, 1.0, 28.0]));
        // Priority 2: muzzle flash point light.
        assert!(lights[3].spot_outer_cos <= -1.0);
        assert_eq!(lights[3].radius, 9.5);
        // Priority 3: left & right player vehicle headlight spot lights.
        assert!(lights[4].spot_outer_cos > -1.0);
        assert!(lights[5].spot_outer_cos > -1.0);
        assert_eq!(lights[4].radius, 34.0);
        assert_eq!(lights[5].radius, 34.0);
        assert!(
            lights[4].direction[2] < -0.9 && lights[4].direction[1] < 0.0,
            "headlights should aim forward (-Z in RH) and slightly downward: {:?}",
            lights[4].direction
        );
        // Remaining 58 slots filled by fire zones (main fire pools prioritized before small fires).
        assert!(lights[6].spot_outer_cos <= -1.0);
        assert_eq!(lights[6].color, [1.0, 0.44, 0.12]);
        assert!(lights[63].spot_outer_cos <= -1.0);
        assert_eq!(lights[63].color, [1.0, 0.44, 0.12]);

        // Verify all fields are strictly finite.
        for light in &lights {
            assert!(light.position.iter().all(|v| v.is_finite()));
            assert!(light.direction.iter().all(|v| v.is_finite()));
            assert!(light.color.iter().all(|v| v.is_finite()));
            assert!(light.radius.is_finite() && light.intensity.is_finite());
            assert!(light.spot_inner_cos.is_finite() && light.spot_outer_cos.is_finite());
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn night_traffic_headlights_select_two_nearest_within_range() {
        let (mut session, root) = make_empty_session("traffic-spots");
        let summary = default_summary();
        session.game_inline_mut().set_night_mission(true);

        // Camera is at [10, 3, 14]; MAX_TRAFFIC_HEADLIGHT_DIST_M = 65 m -> z up to ~78.9 m.
        // Push 16 cars out of order: 14 within 65 m (including several between 45 m and 65 m)
        // plus 2 out of range (z = 95 m and z = 120 m).
        let z_coords: [f32; 16] = [
            95.0, 62.0, 22.0, 74.0, 34.0, 120.0, 46.0, 18.0, 68.0, 26.0, 54.0, 38.0, 70.0, 30.0,
            50.0, 42.0,
        ];
        {
            let gs = session.gameplay_tick_state_mut();
            for (idx, z) in z_coords.into_iter().enumerate() {
                gs.city_tick.traffic_cars.push(ActiveTrafficCarState {
                    pool_index: idx,
                    frame: FrameKey(idx as u32 + 10),
                    car_actor: None,
                    from_id: 0,
                    to_id: 1,
                    seg_progress: 0.0,
                    seg_length: 20.0,
                    pos: [10.0, 1.0, z],
                    dir: [0.0, 0.0, 1.0],
                    speed_mps: 10.0,
                    target_speed_mps: 10.0,
                    lane_offset_m: 0.0,
                    wheel_spin_rad: 0.0,
                    wheel_frames: Vec::new(),
                });
            }
        }

        let lights = build_session_dynamic_lights(&session, &summary, 0.5);
        assert_eq!(MAX_TRAFFIC_HEADLIGHT_CARS, 12);
        assert_eq!(lights.len(), MAX_TRAFFIC_HEADLIGHT_CARS);
        // Expected 12 nearest z coords: 18, 22, 26, 30, 34, 38, 42, 46, 50, 54, 62, 68
        // (70 & 74 are 13th/14th closest; 95 & 120 are beyond 65 m).
        // Each spot is shifted +2.1 m forward (+Z) and reflected to RH (-Z).
        let expected_z: [f32; 12] = [
            18.0, 22.0, 26.0, 30.0, 34.0, 38.0, 42.0, 46.0, 50.0, 54.0, 62.0, 68.0,
        ];
        for (i, z) in expected_z.into_iter().enumerate() {
            let expected_rh_z = -(z + 2.1);
            assert!(
                (lights[i].position[2] - expected_rh_z).abs() < 1e-3,
                "slot {i}: expected RH z={expected_rh_z}, got {}",
                lights[i].position[2]
            );
            assert!(lights[i].spot_outer_cos > -1.0);
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn scene_dynamic_lights_collect_non_baked_point_and_spot_sorted_nearest_first() {
        use crate::frame_light::{LIGHTMODE_DEFAULT, LIGHTMODE_VERTEX};

        let mut arena = ModelArena::default();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let primary = arena.scene_primary_sector(scene).unwrap();
        let subsector = arena.create_scene_sector(scene).unwrap();

        // 1. Baked static lightmap point light (LIGHTMODE_DEFAULT has LIGHTMODE_LIGHTMAP without
        //    LIGHTMODE_DYNAMIC_LM) right next to the camera: must NEVER be double-lit.
        let baked = arena.create_light().unwrap();
        arena.graph.set_light_type(baked, 1).unwrap();
        arena
            .graph
            .set_light_mode(baked, LIGHTMODE_DEFAULT)
            .unwrap();
        arena
            .graph
            .set_light_diffuse(baked, [1.0, 1.0, 1.0])
            .unwrap();
        arena.graph.set_light_range(baked, 1.0, 25.0).unwrap();
        arena.set_frame_position(baked, [10.0, 3.0, 16.0]).unwrap();
        arena.graph.update_light_v(baked).unwrap();
        arena.sector_add_light(primary, baked).unwrap();

        // 2. Disabled dynamic point light: must be ignored.
        let off_light = arena.create_light().unwrap();
        arena.graph.set_light_type(off_light, 1).unwrap();
        arena
            .graph
            .set_light_mode(off_light, LIGHTMODE_VERTEX)
            .unwrap();
        arena.graph.set_light_range(off_light, 1.0, 20.0).unwrap();
        arena
            .set_frame_position(off_light, [10.0, 3.0, 17.0])
            .unwrap();
        arena.set_light_on(off_light, false).unwrap();
        arena.sector_add_light(primary, off_light).unwrap();

        // 3. Directional sun light: must be ignored (only point & spot).
        let sun = arena.create_light().unwrap();
        arena.graph.set_light_type(sun, 3).unwrap();
        arena.graph.set_light_mode(sun, LIGHTMODE_VERTEX).unwrap();
        arena.graph.update_light_v(sun).unwrap();
        arena.sector_add_light(primary, sun).unwrap();

        // 4. Active non-baked dynamic point light (farther: z = 30 -> dist 16 m).
        let dyn_point = arena.create_light().unwrap();
        arena.graph.set_light_type(dyn_point, 1).unwrap();
        arena
            .graph
            .set_light_mode(dyn_point, LIGHTMODE_VERTEX)
            .unwrap();
        arena
            .graph
            .set_light_diffuse(dyn_point, [1.0, 0.72, 0.35])
            .unwrap();
        arena.graph.set_light_diffuse_power(dyn_point, 1.4).unwrap();
        arena.graph.set_light_range(dyn_point, 1.0, 18.0).unwrap();
        arena
            .set_frame_position(dyn_point, [10.0, 4.0, 30.0])
            .unwrap();
        arena.graph.update_light_v(dyn_point).unwrap();
        // Add to BOTH primary and visible subsector to verify deduplication.
        arena.sector_add_light(primary, dyn_point).unwrap();
        arena.sector_add_light(subsector, dyn_point).unwrap();

        // 5. Active DYNAMIC_LM spot light in visible subsector (closer: z = 22 -> dist ~8.2 m).
        let dyn_spot = arena.create_light().unwrap();
        arena.graph.set_light_type(dyn_spot, 2).unwrap();
        arena
            .graph
            .set_light_mode(dyn_spot, LIGHTMODE_LIGHTMAP | LIGHTMODE_DYNAMIC_LM)
            .unwrap();
        arena
            .graph
            .set_light_diffuse(dyn_spot, [0.8, 0.9, 1.0])
            .unwrap();
        arena.graph.set_light_diffuse_power(dyn_spot, 2.0).unwrap();
        arena.graph.set_light_range(dyn_spot, 1.0, 24.0).unwrap();
        arena.graph.set_light_cone(dyn_spot, 0.4, 0.9).unwrap();
        arena
            .set_frame_position(dyn_spot, [10.0, 5.0, 22.0])
            .unwrap();
        arena
            .set_frame_direction(dyn_spot, [0.0, -0.8, 0.6], 0.0)
            .unwrap();
        arena.graph.update_light_v(dyn_spot).unwrap();
        arena.sector_add_light(subsector, dyn_spot).unwrap();

        let cam_pc = [10.0, 3.0, 14.0];
        let collected = collect_scene_dynamic_lights(&arena, scene, cam_pc, MAX_DYNAMIC_LIGHTS);
        assert_eq!(
            collected.len(),
            2,
            "expected exactly 2 dynamic scene lights (spot + point), got {}",
            collected.len()
        );

        // Closest first: spot light at [10, 5, 22] -> RH [10, 5, -22].
        assert_eq!(collected[0].position, reflect_z([10.0, 5.0, 22.0]));
        assert!(collected[0].spot_outer_cos > -1.0);
        assert!(collected[0].spot_inner_cos > collected[0].spot_outer_cos);
        assert!(
            collected[0].direction[1] < -0.5 && collected[0].direction[2] < -0.3,
            "spot direction should reflect PC +Z into GPU RH -Z: {:?}",
            collected[0].direction
        );
        assert!((collected[0].radius - 24.0).abs() < 1e-3);
        assert!((collected[0].intensity - 2.0).abs() < 1e-3);

        // Second closest: point light at [10, 4, 30] -> RH [10, 4, -30] (deduplicated).
        assert_eq!(collected[1].position, reflect_z([10.0, 4.0, 30.0]));
        assert!(collected[1].spot_outer_cos <= -1.0);
        assert!((collected[1].radius - 18.0).abs() < 1e-3);
        assert!((collected[1].intensity - 1.4).abs() < 1e-3);

        // Remaining slot cap truncates cleanly to nearest lights only.
        let capped = collect_scene_dynamic_lights(&arena, scene, cam_pc, 1);
        assert_eq!(capped.len(), 1);
        assert_eq!(capped[0].position, reflect_z([10.0, 5.0, 22.0]));
    }

    #[test]
    fn world_fx_emits_all_categories_with_reflected_finite_geometry() {
        let (mut session, root) = make_empty_session("world-fx-all");
        let summary = default_summary();

        {
            let gs = session.gameplay_tick_state_mut();
            gs.in_car = Some(ActorReferenceId::from_existing(7));
            gs.engine_smoke_alpha = 0.85;
            gs.weather_particles.exhaust_smoke_alpha = 0.55;

            // Explosion + smoke trails.
            let _ = gs
                .grenade_explosions
                .trigger_explosion([10.0, 1.0, 32.0], 15.0, 400.0);
            // Molotov fire zone (main + small fires).
            let _ = gs.grenade_explosions.trigger_molotov_fire([6.0, 1.0, 26.0]);
            // Thrown Molotov & Frag Grenade.
            assert!(gs.grenade_explosions.throw_projectile(
                ThrowableKind::Molotov,
                [11.0, 2.5, 24.0],
                [0.0, 0.0, 1.0],
                0.0,
            ));
            assert!(gs.grenade_explosions.throw_projectile(
                ThrowableKind::FragGrenade,
                [9.0, 2.2, 23.0],
                [0.0, 0.0, 1.0],
                0.0,
            ));
            // Gunfire ballistics with 3D world-space fields populated.
            gs.ballistics_fx.spawn_gunshot(0, true);
            if let Some(t) = gs.ballistics_fx.tracers.last_mut() {
                t.world_start = Some([10.2, 2.4, 20.8]);
                t.world_end = Some([10.0, 2.4, 42.0]);
            }
            if let Some(c) = gs.ballistics_fx.casings.last_mut() {
                c.world_pos = Some([10.4, 2.45, 20.6]);
                c.world_vel = Some([1.2, 1.6, -0.3]);
            }
            if let Some(s) = gs.ballistics_fx.sparks.last_mut() {
                s.world_pos = Some([10.0, 2.4, 42.0]);
                s.world_vel = Some([2.0, 1.2, -1.5]);
            }
            // Enemy incoming tracer.
            gs.ballistics_fx
                .spawn_enemy_tracer([16.0, 2.2, 36.0], [10.0, 2.1, 20.0]);
            if let Some(t) = gs.ballistics_fx.tracers.last_mut() {
                t.world_start = Some([16.0, 2.2, 36.0]);
                t.world_end = Some([10.0, 2.1, 20.0]);
            }
        }

        let batch = build_session_world_fx(&session, &summary, 2.5);
        assert!(!batch.is_empty());

        let has_kind = |kind: WorldFxKind| batch.quads.iter().any(|q| q.kind == kind);
        assert!(has_kind(WorldFxKind::Glow), "expected Glow quads");
        assert!(has_kind(WorldFxKind::Flame), "expected Flame quads");
        assert!(has_kind(WorldFxKind::Smoke), "expected Smoke quads");
        assert!(
            has_kind(WorldFxKind::MuzzleStar),
            "expected MuzzleStar quad"
        );
        assert!(has_kind(WorldFxKind::Tracer), "expected Tracer beams");
        assert!(
            has_kind(WorldFxKind::Solid),
            "expected Solid projectiles/casings"
        );

        // Verify enemy crimson tracer vs golden-white player tracer colors.
        let tracers: Vec<_> = batch
            .quads
            .iter()
            .filter(|q| q.kind == WorldFxKind::Tracer)
            .collect();
        assert_eq!(tracers.len(), 2);
        assert!(tracers.iter().any(|q| q.color[1] > 0.85)); // player golden-white
        assert!(tracers
            .iter()
            .any(|q| q.color[1] < 0.35 && q.color[0] > 0.9)); // enemy crimson-orange

        // Every emitted quad must have strictly finite corners, color, and phase,
        // and reflected negative-Z coordinates for positive-Z PC positions.
        for quad in &batch.quads {
            assert!(quad.corners.iter().flatten().all(|v| v.is_finite()));
            assert!(quad.color.iter().all(|v| v.is_finite()));
            assert!(quad.phase.is_finite());
            assert!(
                quad.corners[0][2] < 0.0,
                "PC +Z world effects must reflect into RH -Z: {:?}",
                quad.corners[0]
            );
        }

        // Degenerate / non-finite summary and preview time must stay finite and panic-free.
        let broken_summary = GameplayTickSummary {
            player_pos: [f32::NAN, f32::INFINITY, 0.0],
            player_yaw: f32::NAN,
            camera_pos: [f32::NAN; 3],
            camera_target: [f32::INFINITY; 3],
        };
        let safe_batch = build_session_world_fx(&session, &broken_summary, f32::NAN);
        for quad in &safe_batch.quads {
            assert!(quad.corners.iter().flatten().all(|v| v.is_finite()));
            assert!(quad.color.iter().all(|v| v.is_finite()));
            assert!(quad.phase.is_finite());
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn world_fx_emits_ground_contact_shadows_for_cars_humans_and_hostiles() {
        use crate::session_city_tick::ActivePedestrianState;

        let (mut session, root) = make_empty_session("ground-shadows");
        let summary = default_summary();

        // 1. Tommy on foot + nearby/far pedestrian + nearby/far traffic car.
        {
            let gs = session.gameplay_tick_state_mut();
            gs.in_car = None;
            gs.city_tick.traffic_cars.push(ActiveTrafficCarState {
                pool_index: 0,
                frame: FrameKey(10),
                car_actor: None,
                from_id: 0,
                to_id: 1,
                seg_progress: 0.0,
                seg_length: 20.0,
                pos: [12.0, 1.0, 30.0],
                dir: [0.0, 0.0, 1.0],
                speed_mps: 10.0,
                target_speed_mps: 10.0,
                lane_offset_m: 0.0,
                wheel_spin_rad: 0.0,
                wheel_frames: Vec::new(),
            });
            // Out of 85 m range: should be culled.
            gs.city_tick.traffic_cars.push(ActiveTrafficCarState {
                pool_index: 1,
                frame: FrameKey(11),
                car_actor: None,
                from_id: 0,
                to_id: 1,
                seg_progress: 0.0,
                seg_length: 20.0,
                pos: [12.0, 1.0, 150.0],
                dir: [0.0, 0.0, 1.0],
                speed_mps: 10.0,
                target_speed_mps: 10.0,
                lane_offset_m: 0.0,
                wheel_spin_rad: 0.0,
                wheel_frames: Vec::new(),
            });
            gs.city_tick.pedestrians.push(ActivePedestrianState {
                generator: ActorReferenceId::from_existing(1),
                element_index: 0,
                frame: FrameKey(20),
                origin: [14.0, 1.0, 24.0],
                waypoints: Vec::new(),
                waypoint_idx: 0,
                pos: [14.0, 1.0, 24.0],
                yaw: 0.0,
                speed_mps: 1.4,
                is_walking_anim: true,
                defeated: false,
                hit_anim_ms: 0,
            });
            // Out of 70 m range: should be culled.
            gs.city_tick.pedestrians.push(ActivePedestrianState {
                generator: ActorReferenceId::from_existing(1),
                element_index: 1,
                frame: FrameKey(21),
                origin: [14.0, 1.0, 110.0],
                waypoints: Vec::new(),
                waypoint_idx: 0,
                pos: [14.0, 1.0, 110.0],
                yaw: 0.0,
                speed_mps: 1.4,
                is_walking_anim: true,
                defeated: false,
                hit_anim_ms: 0,
            });
        }

        let batch = build_session_world_fx(&session, &summary, 1.0);
        let shadows: Vec<_> = batch
            .quads
            .iter()
            .filter(|q| q.kind == WorldFxKind::Shadow)
            .collect();
        // 1 traffic car + 1 Tommy + 1 pedestrian = 3 shadows.
        assert_eq!(shadows.len(), 3);
        let vehicle_shadows: Vec<_> = shadows.iter().filter(|q| q.phase == 1.0).collect();
        let human_shadows: Vec<_> = shadows.iter().filter(|q| q.phase == 0.0).collect();
        assert_eq!(vehicle_shadows.len(), 1);
        assert_eq!(human_shadows.len(), 2);
        for q in &shadows {
            assert_eq!(q.blend, WorldFxBlend::Alpha);
            assert!((q.corners[0][1] - (1.0 + SHADOW_GROUND_LIFT_M)).abs() < 1e-4);
            assert!(q.color[0] < 0.05 && q.color[3] > 0.2);
        }

        // Verify hostile NPC ground shadow helper (r = 0.45 m within 80 m, culled beyond 80 m).
        let mut hostile_batch = WorldFxBatch::new();
        let sun_off = sun_shadow_offset_xz(DEFAULT_SUN_DIR_PC, 0.25);
        push_human_shadow_quad(
            &mut hostile_batch,
            [8.0, 1.0, 28.0],
            summary.camera_pos,
            MAX_HOSTILE_SHADOW_DIST_M,
            0.45,
            0.56,
            sun_off,
            1.0,
        );
        push_human_shadow_quad(
            &mut hostile_batch,
            [8.0, 1.0, 140.0],
            summary.camera_pos,
            MAX_HOSTILE_SHADOW_DIST_M,
            0.45,
            0.56,
            sun_off,
            1.0,
        );
        assert_eq!(hostile_batch.quads.len(), 1);
        let hostile_q = hostile_batch.quads[0];
        assert_eq!(hostile_q.kind, WorldFxKind::Shadow);
        assert_eq!(hostile_q.phase, 0.0);
        let hostile_half_r = (hostile_q.corners[1][0] - hostile_q.corners[0][0]).abs() * 0.5;
        assert!((hostile_half_r - 0.45).abs() < 1e-3);

        // 2. Airborne Tommy shrinks his contact shadow cleanly.
        let tommy_grounded_span =
            (human_shadows[0].corners[1][0] - human_shadows[0].corners[0][0]).abs();
        {
            let gs = session.gameplay_tick_state_mut();
            gs.airborne = true;
            gs.jump_ground_y = 1.0;
        }
        let mut airborne_summary = summary;
        airborne_summary.player_pos[1] = 2.6;
        let air_batch = build_session_world_fx(&session, &airborne_summary, 1.0);
        let air_tommy = air_batch
            .quads
            .iter()
            .find(|q| q.kind == WorldFxKind::Shadow && q.phase == 0.0)
            .unwrap();
        let tommy_air_span = (air_tommy.corners[1][0] - air_tommy.corners[0][0]).abs();
        assert!(
            tommy_air_span < tommy_grounded_span * 0.85,
            "airborne shadow should shrink: grounded={tommy_grounded_span}, airborne={tommy_air_span}"
        );
        assert!(
            (air_tommy.corners[0][1] - (1.0 + SHADOW_GROUND_LIFT_M)).abs() < 1e-4,
            "airborne shadow must stay pinned to jump_ground_y + 0.035"
        );

        // 3. Player in car replaces Tommy shadow with rounded-rect car shadow (1.08 x 2.38 m),
        //    and nighttime softens shadow opacity.
        let day_alpha = shadows[0].color[3];
        session.game_inline_mut().set_night_mission(true);
        session.gameplay_tick_state_mut().in_car = Some(ActorReferenceId::from_existing(5));
        let night_car_batch = build_session_world_fx(&session, &summary, 1.0);
        let night_vehicles: Vec<_> = night_car_batch
            .quads
            .iter()
            .filter(|q| q.kind == WorldFxKind::Shadow && q.phase == 1.0)
            .collect();
        // Player car + 1 nearby traffic car = 2 vehicle shadows.
        assert_eq!(night_vehicles.len(), 2);
        let player_car_shadow = night_vehicles[0];
        let half_w =
            (player_car_shadow.corners[1][0] - player_car_shadow.corners[0][0]).abs() * 0.5;
        let half_l =
            (player_car_shadow.corners[2][2] - player_car_shadow.corners[1][2]).abs() * 0.5;
        assert!((half_w - 1.08).abs() < 1e-3);
        assert!((half_l - 2.38).abs() < 1e-3);
        assert!(
            night_vehicles[1].color[3] < day_alpha * 0.75,
            "nighttime should soften shadow alpha"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn world_fx_emits_glass_shards_with_fade_and_punctured_rim_sparks() {
        let summary = default_summary();
        let cam = derive_camera_basis_rh(&summary);
        let mut batch = WorldFxBatch::new();

        // Fresh glass shard (age 200 / 1000 ms -> full alpha).
        push_glass_shard_billboard(&mut batch, [10.0, 2.0, 22.0], 0.75, 0.08, 200, 1000, &cam);
        // Late-life glass shard (age 850 / 1000 ms -> fading in last 30%).
        push_glass_shard_billboard(&mut batch, [10.5, 1.8, 22.5], 1.4, 0.08, 850, 1000, &cam);
        // Expired and non-finite shards are cleanly skipped.
        push_glass_shard_billboard(&mut batch, [10.0, 1.0, 22.0], 0.0, 0.08, 1000, 1000, &cam);
        push_glass_shard_billboard(
            &mut batch,
            [f32::NAN, 1.0, 22.0],
            0.0,
            0.08,
            100,
            1000,
            &cam,
        );

        let shards: Vec<_> = batch
            .quads
            .iter()
            .filter(|q| q.kind == WorldFxKind::GlassShard)
            .collect();
        assert_eq!(shards.len(), 2);
        assert_eq!(shards[0].blend, WorldFxBlend::Alpha);
        assert_eq!(shards[1].blend, WorldFxBlend::Alpha);
        assert!(
            shards[1].color[3] < shards[0].color[3] * 0.6,
            "glass shard in final 30% of lifetime must fade smoothly: fresh={}, late={}",
            shards[0].color[3],
            shards[1].color[3]
        );
        assert!(shards[0].corners[0][2] < 0.0);
        // Verify glass shard quad uses unrotated camera basis (shader rotates via `phase`).
        let right_edge =
            Vec3::from_array(shards[0].corners[1]) - Vec3::from_array(shards[0].corners[0]);
        let right_dir = right_edge.normalize();
        assert!(
            right_dir.dot(Vec3::from_array(cam.right)) > 0.999,
            "glass shard billboard must use unrotated cam.right; dot={}",
            right_dir.dot(Vec3::from_array(cam.right))
        );
        assert!((shards[0].phase - 0.75).abs() < 1e-6);

        // Punctured rim-grinding sparks at wheel contact positions.
        push_punctured_rim_spark_quads(
            &mut batch,
            &[[11.0, 1.0, 23.0], [f32::INFINITY, 1.0, 23.0]],
            &cam,
            1.25,
        );
        let sparks: Vec<_> = batch
            .quads
            .iter()
            .filter(|q| q.kind == WorldFxKind::Glow)
            .collect();
        assert_eq!(sparks.len(), 3);
        for spark in &sparks {
            assert_eq!(spark.blend, WorldFxBlend::Additive);
            assert!(spark.color[0] >= 0.95 && spark.color[1] >= 0.40 && spark.color[2] <= 0.35);
            assert!(spark.corners.iter().flatten().all(|v| v.is_finite()));
            assert!(spark.corners[0][2] < 0.0);
        }
    }

    #[test]
    fn world_fx_emits_headlight_cones_scorch_decals_and_lensflares() {
        let (mut session, root) = make_empty_session("m48-cones-decals-flares");
        let summary = default_summary();
        session.game_inline_mut().set_night_mission(true);

        {
            let gs = session.gameplay_tick_state_mut();
            gs.in_car = Some(ActorReferenceId::from_existing(3));
            let _ = gs
                .grenade_explosions
                .trigger_explosion([10.0, 1.0, 30.0], 12.0, 300.0);
            let _ = gs
                .grenade_explosions
                .trigger_molotov_fire([12.0, 1.0, 26.0]);
            gs.city_tick.traffic_cars.push(ActiveTrafficCarState {
                pool_index: 0,
                frame: FrameKey(30),
                car_actor: None,
                from_id: 0,
                to_id: 1,
                seg_progress: 0.0,
                seg_length: 20.0,
                pos: [10.0, 1.0, 32.0],
                dir: [0.0, 0.0, -1.0], // oncoming toward camera
                speed_mps: 8.0,
                target_speed_mps: 8.0,
                lane_offset_m: 0.0,
                wheel_spin_rad: 0.0,
                wheel_frames: Vec::new(),
            });
        }

        let batch = build_session_world_fx(&session, &summary, 1.5);
        let cones: Vec<_> = batch
            .quads
            .iter()
            .filter(|q| q.kind == WorldFxKind::HeadlightCone)
            .collect();
        let decals: Vec<_> = batch
            .quads
            .iter()
            .filter(|q| q.kind == WorldFxKind::Decal)
            .collect();
        let flares: Vec<_> = batch
            .quads
            .iter()
            .filter(|q| q.kind == WorldFxKind::Lensflare)
            .collect();
        assert!(
            cones.is_empty(),
            "flat horizontal HeadlightCone quads must be replaced by real 3D projectors, got {}",
            cones.len()
        );
        let tick_report = GameTickReport {
            player_pos: summary.player_pos,
            player_yaw: summary.player_yaw,
            in_car: true,
            camera_pos: summary.camera_pos,
            camera_target: summary.camera_target,
            ..Default::default()
        };
        let (projectors, projector_textures) =
            build_session_projectors(&session, &tick_report, &[], None);
        assert_eq!(projectors.len(), projector_textures.len());
        assert_eq!(
            projectors.len(),
            2,
            "expected player + traffic headlight projectors, got {}",
            projectors.len()
        );
        assert!(projectors
            .iter()
            .all(|p| p.mode == ProjectorMode::AddFade && p.analytic_shape == 0));
        assert!(
            !decals.is_empty(),
            "expected scorch decals under explosion & fire zones"
        );
        assert!(
            flares.len() >= 4,
            "expected player + oncoming traffic headlight lensflares, got {}",
            flares.len()
        );

        // Daytime sun corona when looking toward -DEFAULT_SUN_DIR_PC.
        session.game_inline_mut().set_night_mission(false);
        session.gameplay_tick_state_mut().in_car = None;
        let sun_look = GameplayTickSummary {
            player_pos: [0.0, 0.0, 0.0],
            player_yaw: 0.0,
            camera_pos: [0.0, 2.0, 0.0],
            camera_target: [3.5, 10.5, 3.5],
        };
        let day_batch = build_session_world_fx(&session, &sun_look, 2.0);
        assert!(
            day_batch
                .quads
                .iter()
                .any(|q| q.kind == WorldFxKind::Lensflare),
            "expected daytime sun corona lensflare when looking toward the sun"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn lensflare_los_occludes_behind_static_wall_and_passes_unobstructed() {
        use crate::game_collision::{
            CollisionLevelScene, LoadCollisionOutcome, LodVertexBuffer, KLZ_LEVEL_VERTICES,
            KLZ_MAGIC,
        };
        use lhr_assets::klz::PrimitiveKind;
        use std::convert::Infallible;

        struct StaticKlzScene {
            bytes: Vec<u8>,
        }
        impl CollisionLevelScene for StaticKlzScene {
            type Error = Infallible;
            fn read_source(&mut self, _name: &str) -> Result<Option<Vec<u8>>, Self::Error> {
                Ok(Some(self.bytes.clone()))
            }
            fn find_frame_fast(&mut self, _name: &[u8]) -> Result<Option<FrameKey>, Self::Error> {
                Ok(None)
            }
            fn frame_type(&mut self, _frame: FrameKey) -> Result<u32, Self::Error> {
                Ok(0)
            }
            fn set_visual_space_world(&mut self, _frame: FrameKey) -> Result<(), Self::Error> {
                Ok(())
            }
            fn lock_lod0_vertices(
                &mut self,
                _frame: FrameKey,
            ) -> Result<Option<LodVertexBuffer>, Self::Error> {
                Ok(None)
            }
        }

        // Empty collision without a loaded tree always permits lensflares.
        let empty = GameCollision::default();
        assert!(lensflare_has_line_of_sight(
            &empty,
            [0.0, 2.0, 0.0],
            [0.0, 2.0, 20.0],
            0.96,
        ));

        // Build a synthetic static wall at z = 10.0 spanning x in [-5, 5], y in [0, 8].
        let raw_tris = [
            (
                [[-5.0_f32, 0.0, 10.0], [5.0, 0.0, 10.0], [5.0, 8.0, 10.0]],
                [0.0_f32, 0.0, -1.0],
            ),
            (
                [[-5.0_f32, 0.0, 10.0], [5.0, 8.0, 10.0], [-5.0, 8.0, 10.0]],
                [0.0_f32, 0.0, -1.0],
            ),
        ];
        let mut tris: Vec<([[f32; 3]; 3], [f32; 3])> = raw_tris
            .into_iter()
            .map(|(mut verts, normal)| {
                verts.sort_by(|a, b| a[0].total_cmp(&b[0]));
                (verts, normal)
            })
            .collect();
        tris.sort_by(|a, b| a.0[0][0].total_cmp(&b.0[0][0]));

        let push_u32 = |buf: &mut Vec<u8>, v: u32| buf.extend_from_slice(&v.to_le_bytes());
        let push_f32 = |buf: &mut Vec<u8>, v: f32| buf.extend_from_slice(&v.to_le_bytes());

        let face_count = tris.len() as u32;
        let vertex_count = face_count * 3;
        let mut data = Vec::new();
        push_f32(&mut data, -50.0); // min_x
        push_f32(&mut data, -50.0); // min_z
        push_f32(&mut data, 50.0); // max_x
        push_f32(&mut data, 50.0); // max_z
        push_f32(&mut data, 100.0); // cell_size_x
        push_f32(&mut data, 100.0); // cell_size_z
        push_u32(&mut data, 1); // width
        push_u32(&mut data, 1); // height
        push_f32(&mut data, 100.0); // dyn_cell_size
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, face_count);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, vertex_count);
        push_u32(&mut data, 0);
        assert_eq!(data.len(), 0x68);

        data.resize(data.len() + 20, 0);
        for (idx, (verts, outward_n)) in tris.iter().enumerate() {
            let v_base = (idx * 3) as u32;
            let stored_n = [-outward_n[0], -outward_n[1], -outward_n[2]];
            let p0 = verts[0];
            let d = -(stored_n[0] * p0[0] + stored_n[1] * p0[1] + stored_n[2] * p0[2]);
            push_u32(&mut data, 0);
            push_u32(&mut data, (u32::from(KLZ_LEVEL_VERTICES) << 16) | v_base);
            push_u32(&mut data, v_base + 1);
            push_u32(&mut data, v_base + 2);
            push_f32(&mut data, stored_n[0]);
            push_f32(&mut data, stored_n[1]);
            push_f32(&mut data, stored_n[2]);
            push_f32(&mut data, d);
        }
        for (verts, _) in &tris {
            for v in verts {
                push_f32(&mut data, v[0]);
                push_f32(&mut data, v[1]);
                push_f32(&mut data, v[2]);
            }
        }
        push_u32(&mut data, 0); // sentinel
        push_u32(&mut data, face_count);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_f32(&mut data, 20.0); // max_y
        for idx in 0..tris.len() {
            let offset = (idx * 32) as u32;
            push_u32(
                &mut data,
                (u32::from(PrimitiveKind::Triangle.tag()) << 24) | offset,
            );
        }
        let pad = face_count as usize + (((4 - (face_count & 3)) & 3) as usize);
        data.resize(data.len() + pad, 0);

        let mut file = Vec::new();
        push_u32(&mut file, KLZ_MAGIC);
        push_u32(&mut file, 5);
        push_u32(&mut file, 0x18);
        push_u32(&mut file, 0);
        push_u32(&mut file, 0);
        push_u32(&mut file, 0);
        file.extend_from_slice(&data);

        let mut collision = GameCollision::default();
        let mut scene = StaticKlzScene { bytes: file };
        assert_eq!(
            collision.load_collision("wall.klz", false, &mut scene),
            Ok(LoadCollisionOutcome::Installed)
        );

        let cam_eye = [0.0, 2.0, 0.0];
        // Unobstructed lamp in front of the wall (z = 5) and open sky above the wall (at z = 10, y = 11.5 > 8).
        assert!(lensflare_has_line_of_sight(
            &collision,
            cam_eye,
            [0.0, 2.0, 5.0],
            0.96,
        ));
        assert!(lensflare_has_line_of_sight(
            &collision,
            cam_eye,
            [0.0, 40.0, 40.0],
            1.0,
        ));
        // Wall at z = 10 sits directly between camera (z = 0) and lamp behind wall (z = 20).
        assert!(!lensflare_has_line_of_sight(
            &collision,
            cam_eye,
            [0.0, 2.0, 20.0],
            0.96,
        ));
        // Sun ray passing through the wall at z = 10 is occluded (max_fraction = 1.0).
        assert!(!lensflare_has_line_of_sight(
            &collision,
            cam_eye,
            [0.0, 4.0, 180.0],
            1.0,
        ));
        // Lamp mounted flush on the wall housing (wall at 10.0 / 10.1 = 0.990 >= 0.96) does not self-occlude.
        assert!(lensflare_has_line_of_sight(
            &collision,
            cam_eye,
            [0.0, 2.0, 10.1],
            0.96,
        ));
    }

    #[test]
    fn push_persistent_decals_emits_skidmarks_bullets_blood_with_fade_and_depth_bias() {
        let mut batch = WorldFxBatch::new();
        let decals = [
            // Fresh tire skidmark aligned along +Z (yaw = 0).
            PersistentWorldDecal {
                pos: [10.0, 1.0, 20.0],
                yaw: 0.0,
                width: 0.28,
                length: 1.60,
                color: [0.04, 0.04, 0.04, 0.80],
                age_ms: 1000,
                max_age_ms: 10_000,
            },
            // Late-life 3D ground blood pool (90% of max age -> faded opacity).
            PersistentWorldDecal {
                pos: [12.0, 1.0, 22.0],
                yaw: std::f32::consts::FRAC_PI_4,
                width: 0.90,
                length: 0.90,
                color: [0.42, 0.02, 0.02, 0.85],
                age_ms: 9000,
                max_age_ms: 10_000,
            },
            // Small bullet hole decal.
            PersistentWorldDecal {
                pos: [8.0, 1.0, 18.0],
                yaw: 0.0,
                width: 0.10,
                length: 0.10,
                color: [0.08, 0.07, 0.06, 0.90],
                age_ms: 500,
                max_age_ms: 15_000,
            },
            // Expired decal -> skipped.
            PersistentWorldDecal {
                pos: [5.0, 1.0, 15.0],
                yaw: 0.0,
                width: 0.5,
                length: 0.5,
                color: [0.1, 0.1, 0.1, 0.8],
                age_ms: 5000,
                max_age_ms: 5000,
            },
            // Non-finite decal -> skipped safely.
            PersistentWorldDecal {
                pos: [f32::NAN, 1.0, 15.0],
                yaw: 0.0,
                width: 0.5,
                length: 0.5,
                color: [0.1, 0.1, 0.1, 0.8],
                age_ms: 0,
                max_age_ms: 5000,
            },
        ];

        push_persistent_decals_to_batch(&mut batch, &decals);
        assert_eq!(batch.quads.len(), 3);

        for q in &batch.quads {
            assert_eq!(q.kind, WorldFxKind::Decal);
            assert_eq!(q.blend, WorldFxBlend::Alpha);
            assert!(
                (q.corners[0][1] - (1.0 + PERSISTENT_DECAL_GROUND_LIFT_M)).abs() < 1e-4,
                "decal quad must be depth-biased above ground: y={}",
                q.corners[0][1]
            );
            assert!(q.corners[0][2] < 0.0, "PC +Z must reflect into RH -Z");
            assert!(q.corners.iter().flatten().all(|v| v.is_finite()));
        }

        // Verify skidmark width & length match requested dimensions.
        let skid = batch.quads[0];
        let w = (skid.corners[1][0] - skid.corners[0][0]).abs();
        let l = (skid.corners[2][2] - skid.corners[1][2]).abs();
        assert!((w - 0.28).abs() < 1e-3, "expected width 0.28, got {w}");
        assert!((l - 1.60).abs() < 1e-3, "expected length 1.60, got {l}");
        assert!((skid.color[3] - 0.80).abs() < 1e-3);

        // Late-life blood pool must fade significantly in final 25% of lifetime.
        let blood = batch.quads[1];
        assert!(
            blood.color[0] > 0.35 && blood.color[1] < 0.05,
            "blood decal should keep crimson tint"
        );
        assert!(
            blood.color[3] < 0.40 && blood.color[3] > 0.20,
            "90%-aged decal should fade smoothly: alpha={}",
            blood.color[3]
        );
    }

    #[test]
    fn is_camera_under_roof_detects_overhead_ceiling_and_passes_open_sky() {
        use crate::mission_load_session::collision_response::ceiling_at;

        // No collision tree -> open sky fallback (`false`).
        let empty = GameCollision::default();
        assert!(!is_camera_under_roof(&empty, [0.0, 1.5, 0.0]));

        // Overhead ceiling at y = 5.0 covering x,z in [-10, 10]:
        // camera under ceiling at (0, 1.5, 0) is +3.5 m below ceiling (inside [+0.5, +14.0]) -> true!
        let roof = ceiling_at(5.0);
        assert!(
            is_camera_under_roof(&roof, [0.0, 1.5, 0.0]),
            "camera under ceiling at y=5.0 must be detected as under roof"
        );
        // Camera outside roof footprint at (20, 1.5, 20) sees open sky -> false!
        assert!(
            !is_camera_under_roof(&roof, [20.0, 1.5, 20.0]),
            "camera outside roof footprint must see open sky"
        );
        // Camera already above roof at (0, 6.0, 0) sees open sky -> false!
        assert!(
            !is_camera_under_roof(&roof, [0.0, 6.0, 0.0]),
            "camera above roof must see open sky"
        );

        // Very high structure at y = 20.0 (18.5 m above camera, beyond +14.0 m probe) -> false!
        let high_bridge = ceiling_at(20.0);
        assert!(
            !is_camera_under_roof(&high_bridge, [0.0, 1.5, 0.0]),
            "structure above +14.0 m probe should not occlude rain"
        );

        // Non-finite camera coordinates fail safely to `false`.
        assert!(!is_camera_under_roof(&roof, [f32::NAN, 1.5, 0.0]));
    }

    #[test]
    fn session_projectors_respect_priority_cap_and_3d_slope_orientation() {
        let (mut session, root) = make_empty_session("m67-projectors-priority-slope");
        let summary = default_summary();
        session.game_inline_mut().set_night_mission(true);

        let uphill_rad = 15.0_f32.to_radians();
        {
            let gs = session.gameplay_tick_state_mut();
            gs.in_car = Some(ActorReferenceId::from_existing(7));
            gs.vehicle_drive.body_pitch_rad = uphill_rad;
            // Push 5 night traffic cars out of order; only the 4 nearest should fit.
            let traffic_specs: [(f32, [f32; 3]); 5] = [
                (55.0, [0.0, 0.0, 1.0]),
                (25.0, [0.0, uphill_rad.sin(), uphill_rad.cos()]), // nearest, climbing +15° hill
                (45.0, [0.0, 0.0, 1.0]),
                (30.0, [0.0, 0.0, 1.0]),
                (35.0, [0.0, 0.0, 1.0]),
            ];
            for (idx, (z, dir)) in traffic_specs.into_iter().enumerate() {
                gs.city_tick.traffic_cars.push(ActiveTrafficCarState {
                    pool_index: idx,
                    frame: FrameKey(200 + idx as u32),
                    car_actor: None,
                    from_id: 0,
                    to_id: 1,
                    seg_progress: 0.0,
                    seg_length: 20.0,
                    pos: [10.0, 1.0, z],
                    dir,
                    speed_mps: 8.0,
                    target_speed_mps: 8.0,
                    lane_offset_m: 0.0,
                    wheel_spin_rad: 0.0,
                    wheel_frames: Vec::new(),
                });
            }
        }

        let native_tex = Arc::new(Texture {
            width: 2,
            height: 2,
            rgba: vec![255; 16],
            repeat: [false, false],
        });
        let headlight_tex = Arc::new(Texture {
            width: 2,
            height: 2,
            rgba: [255, 240, 200, 255].repeat(4),
            repeat: [false, false],
        });

        let far_native = SceneProjector::orthographic(
            [10.0, 3.0, -40.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, -1.0],
            2.0,
            2.0,
            10.0,
            [0.2, 0.4, 1.0],
            0.9,
            ProjectorMode::Blend,
            None,
            2,
        );
        let near_native = SceneProjector::orthographic(
            [10.0, 3.0, -20.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, -1.0],
            2.0,
            2.0,
            10.0,
            [1.0, 0.8, 0.2],
            0.95,
            ProjectorMode::Add,
            None,
            1,
        );
        let scene_projectors = [
            (far_native, None),
            (near_native, Some(Arc::clone(&native_tex))),
        ];

        let mut report = GameTickReport {
            player_pos: summary.player_pos,
            player_yaw: summary.player_yaw,
            in_car: true,
            camera_pos: summary.camera_pos,
            camera_target: summary.camera_target,
            ..Default::default()
        };
        report.audio_input.brake_input = 0.85;

        let (projectors, textures) =
            build_session_projectors(&session, &report, &scene_projectors, Some(&headlight_tex));
        assert_eq!(projectors.len(), MAX_PROJECTORS);
        assert_eq!(textures.len(), MAX_PROJECTORS);

        // Priority 1: nearest native projector first (with texture_layer = Some(0)), then farther native.
        assert_eq!(projectors[0].mode, ProjectorMode::Add);
        assert_eq!(projectors[0].color, [1.0, 0.8, 0.2]);
        assert_eq!(projectors[0].texture_layer, Some(0));
        assert!(Arc::ptr_eq(textures[0].as_ref().unwrap(), &native_tex));
        assert_eq!(projectors[1].mode, ProjectorMode::Blend);
        assert_eq!(projectors[1].texture_layer, None);
        assert!(textures[1].is_none());

        // Priority 2: player headlights with +15° uphill slope pitched down -7° => net +8° elevation!
        let player_hl = &projectors[2];
        assert_eq!(player_hl.mode, ProjectorMode::AddFade);
        assert_eq!(player_hl.analytic_shape, 0);
        assert_eq!(player_hl.texture_layer, Some(2));
        assert!(Arc::ptr_eq(textures[2].as_ref().unwrap(), &headlight_tex));
        let expected_pitch = 8.0_f32.to_radians();
        assert!(
            (player_hl.direction[1] - expected_pitch.sin()).abs() < 1e-3,
            "expected +8° uphill beam y={}, got {:?}",
            expected_pitch.sin(),
            player_hl.direction
        );
        assert!(
            (player_hl.direction[2] - (-expected_pitch.cos())).abs() < 1e-3,
            "expected RH forward -Z beam component, got {:?}",
            player_hl.direction
        );
        // Verify perspective scale (4.2, 2.6, 26.0): far-right-top frustum corner maps to (1, 1, 1).
        let inv_w = Mat4::from_cols_array_2d(&player_hl.inv_world);
        let origin_gpu = inv_w.inverse().w_axis.truncate();
        let fwd_gpu = Vec3::from_array(player_hl.direction).normalize();
        let right_gpu = fwd_gpu.cross(Vec3::Y).normalize();
        let up_gpu = right_gpu.cross(fwd_gpu).normalize();
        let corner = origin_gpu + fwd_gpu * 26.0 + right_gpu * 4.2 + up_gpu * 2.6;
        let corner_local = inv_w.transform_point3(corner);
        assert!(
            (corner_local - Vec3::ONE).length() < 1e-3,
            "expected perspective corner (4.2, 2.6, 26.0) -> (1, 1, 1), got {corner_local:?}"
        );

        // Priority 3: player rear brake projection (`analytic_shape = 1`, red, backward +Z in RH).
        let brake_proj = &projectors[3];
        assert_eq!(brake_proj.mode, ProjectorMode::AddFade);
        assert_eq!(brake_proj.analytic_shape, 1);
        assert_eq!(brake_proj.texture_layer, None);
        assert!(textures[3].is_none());
        assert!(brake_proj.color[0] > 0.9 && brake_proj.color[1] < 0.2);
        assert!(
            brake_proj.direction[2] > 0.7,
            "rear brake projector must face backward (+Z in RH), got {:?}",
            brake_proj.direction
        );

        // Priority 4: 4 nearest night traffic cars (z = 25, 30, 35, 45; z = 55 excluded).
        // Nearest traffic car (slot 4) climbs +15° hill -> net +8° beam elevation.
        let nearest_traffic = &projectors[4];
        assert_eq!(nearest_traffic.mode, ProjectorMode::AddFade);
        assert_eq!(nearest_traffic.analytic_shape, 0);
        assert_eq!(nearest_traffic.texture_layer, Some(4));
        assert!(Arc::ptr_eq(textures[4].as_ref().unwrap(), &headlight_tex));
        assert!(
            (nearest_traffic.direction[1] - expected_pitch.sin()).abs() < 1e-3,
            "traffic uphill beam should track 3D slope (+8°), got {:?}",
            nearest_traffic.direction
        );
        for (slot, proj) in projectors.iter().enumerate().take(8).skip(4) {
            assert_eq!(proj.texture_layer, Some(slot as u32));
            let origin = Mat4::from_cols_array_2d(&proj.inv_world)
                .inverse()
                .w_axis
                .truncate();
            assert!(
                origin.z > -50.0,
                "farthest traffic car at z=55 must be excluded, slot {slot} origin={origin:?}"
            );
        }

        // Strict MAX_PROJECTORS cap when 10 native projectors are supplied.
        let ten_native: Vec<_> = (0..10)
            .map(|i| {
                (
                    SceneProjector::orthographic(
                        [10.0, 3.0, -(15.0 + i as f32 * 3.0)],
                        [0.0, -1.0, 0.0],
                        [0.0, 0.0, -1.0],
                        1.5,
                        1.5,
                        8.0,
                        [1.0, 1.0, 1.0],
                        0.5,
                        ProjectorMode::Add,
                        None,
                        1,
                    ),
                    None,
                )
            })
            .collect();
        let (capped, capped_tex) =
            build_session_projectors(&session, &report, &ten_native, Some(&headlight_tex));
        assert_eq!(capped.len(), MAX_PROJECTORS);
        assert_eq!(capped_tex.len(), MAX_PROJECTORS);

        // Reversing without braking emits warm-white rear projection and falls back to analytic_shape = 0 when default_headlight_tex is None.
        report.audio_input.brake_input = 0.0;
        report.car_gear = -1;
        let (rev_projs, rev_texs) = build_session_projectors(&session, &report, &[], None);
        assert_eq!(rev_projs[0].texture_layer, None);
        assert!(rev_texs[0].is_none());
        assert_eq!(rev_projs[0].analytic_shape, 0);
        assert_eq!(rev_projs[1].analytic_shape, 1);
        assert_eq!(rev_projs[1].mode, ProjectorMode::AddFade);
        assert!(
            rev_projs[1].color[0] > 0.9
                && rev_projs[1].color[1] > 0.85
                && rev_projs[1].color[2] > 0.7,
            "reverse lamp should emit warm white, got {:?}",
            rev_projs[1].color
        );

        // Direct 3D matrix extraction on a live sloped & rolled arena frame.
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let car_frame = model.root();
        arena
            .set_frame_position(car_frame, [5.0, 2.0, 12.0])
            .unwrap();
        arena
            .set_frame_direction(car_frame, [0.0, uphill_rad.sin(), uphill_rad.cos()], 0.2)
            .unwrap();
        arena.update_frame(car_frame).unwrap();
        let _ = arena.world_matrix(car_frame).unwrap();
        let (pos, right, _up, fwd) = frame_world_basis_pc(&arena, car_frame).unwrap();
        assert!((pos - Vec3::new(5.0, 2.0, 12.0)).length() < 1e-4);
        assert!((fwd.y - uphill_rad.sin()).abs() < 1e-3);
        assert!(right.y.abs() > 0.1, "rolled frame must tilt right vector");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn world_fx_emits_textured_effects_bin_particles_and_frame_emitor_elements() {
        use crate::effects_table::{Effect, EffectPart, EffectSubpart};
        use crate::frame_emitor::EmitorMeshHandle;
        use crate::game_housekeeping::GameInlineState;
        use crate::mission_effects::EffectsTableBackend;
        use crate::session_effects::SessionEffects;

        struct StaticTable(Vec<Effect>);
        impl EffectsTableBackend<Effect> for StaticTable {
            type Error = String;
            fn load_effects_table(&mut self, effects: &mut Vec<Effect>) -> Result<(), String> {
                *effects = self.0.clone();
                Ok(())
            }
        }

        fn make_bmp_24(rgb: [u8; 3]) -> Vec<u8> {
            let mut bytes = vec![0u8; 70];
            bytes[..2].copy_from_slice(b"BM");
            bytes[2..6].copy_from_slice(&70u32.to_le_bytes());
            bytes[10..14].copy_from_slice(&54u32.to_le_bytes());
            bytes[14..18].copy_from_slice(&40u32.to_le_bytes());
            bytes[18..22].copy_from_slice(&2i32.to_le_bytes());
            bytes[22..26].copy_from_slice(&2i32.to_le_bytes());
            bytes[26..28].copy_from_slice(&1u16.to_le_bytes());
            bytes[28..30].copy_from_slice(&24u16.to_le_bytes());
            let bgr = [rgb[2], rgb[1], rgb[0]];
            for row in 0..2 {
                let base = 54 + row * 8;
                bytes[base..base + 3].copy_from_slice(&bgr);
                bytes[base + 3..base + 6].copy_from_slice(&bgr);
            }
            bytes
        }

        fn make_material(
            flags: u32,
            emission: [f32; 3],
            texture: &str,
            alpha_tex: Option<&str>,
            anim: Option<(u8, u32, u32)>,
        ) -> Vec<u8> {
            let mut out = Vec::new();
            out.extend(flags.to_le_bytes());
            for v in [
                1.0f32,
                1.0,
                1.0,
                1.0,
                1.0,
                1.0,
                emission[0],
                emission[1],
                emission[2],
                1.0,
            ] {
                out.extend(v.to_le_bytes());
            }
            out.push(u8::try_from(texture.len()).unwrap());
            out.extend_from_slice(texture.as_bytes());
            if let Some(a) = alpha_tex {
                out.push(u8::try_from(a.len()).unwrap());
                out.extend_from_slice(a.as_bytes());
            }
            if let Some((num_frames, loop_frame, delay)) = anim {
                out.push(num_frames);
                out.push(0);
                out.extend(loop_frame.to_le_bytes());
                out.extend(delay.to_le_bytes());
                out.extend(0u32.to_le_bytes());
                out.extend(0u32.to_le_bytes());
            }
            out
        }

        fn make_mesh_frame(name: &[u8], mat_id: u16) -> Vec<u8> {
            let verts = [[-1.0f32, -0.5, 0.0], [1.0, -0.5, 0.0], [0.0, 0.5, 0.0]];
            let mut b = vec![1u8, 0, 0, 0];
            b.extend(0u16.to_le_bytes());
            for v in [0.0f32, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0] {
                b.extend(v.to_le_bytes());
            }
            b.push(0x11);
            b.push(u8::try_from(name.len()).unwrap());
            b.extend_from_slice(name);
            b.push(0);
            b.extend(0u16.to_le_bytes());
            b.push(1);
            b.extend(0.0f32.to_le_bytes());
            b.extend(3u16.to_le_bytes());
            for v in verts {
                for c in [v[0], v[1], v[2], 0.0, 1.0, 0.0, 0.0, 0.0] {
                    b.extend(c.to_le_bytes());
                }
            }
            b.push(1);
            b.extend(1u16.to_le_bytes());
            for idx in [0u16, 1, 2] {
                b.extend(idx.to_le_bytes());
            }
            b.extend(mat_id.to_le_bytes());
            b
        }

        fn make_4ds(materials: &[Vec<u8>], frames: &[Vec<u8>]) -> Vec<u8> {
            let mut out = b"4DS\0".to_vec();
            out.extend(29u16.to_le_bytes());
            out.extend([0u8; 8]);
            out.extend(u16::try_from(materials.len()).unwrap().to_le_bytes());
            for m in materials {
                out.extend_from_slice(m);
            }
            out.extend(u16::try_from(frames.len()).unwrap().to_le_bytes());
            for f in frames {
                out.extend_from_slice(f);
            }
            out.push(0);
            out
        }

        fn make_chunk(kind: u16, body: &[u8]) -> Vec<u8> {
            let mut out = kind.to_le_bytes().to_vec();
            out.extend(((body.len() + 6) as i32).to_le_bytes());
            out.extend_from_slice(body);
            out
        }

        fn make_effect_chunk(effect_id: i32, pos: [f32; 3]) -> Vec<u8> {
            let mut m = [0.0f32; 16];
            m[0] = 1.0;
            m[5] = 1.0;
            m[10] = 1.0;
            m[12] = pos[0];
            m[13] = pos[1];
            m[14] = pos[2];
            m[15] = 1.0;
            let mut body = Vec::with_capacity(0x44);
            for v in m {
                body.extend(v.to_le_bytes());
            }
            body.extend(effect_id.to_le_bytes());
            make_chunk(0x3e8, &body)
        }

        fn make_effect(frame: &[u8], blend: u32) -> Effect {
            let mut sub = EffectSubpart::default();
            sub.parameter_words[9] = 3000;
            sub.parameter_words[17] = 1.0f32.to_bits();
            sub.parameter_words[21] = 0x20;
            let mut part = EffectPart {
                frame: frame.to_vec(),
                ..EffectPart::default()
            };
            part.parameter_words[12] = 0.0f32.to_bits();
            part.parameter_words[20] = 1.0f32.to_bits();
            part.parameter_words[22] = 0.0f32.to_bits();
            part.parameter_words[23] = 1;
            part.parameter_words[26] = 0.0f32.to_bits();
            part.parameter_words[28] = blend;
            part.parameter_words[30] = 1;
            part.subparts.push(sub);
            Effect {
                model: b"fx_tex.i3d".to_vec(),
                parts: vec![part],
                ..Effect::default()
            }
        }

        let root = std::env::temp_dir().join(format!(
            "lhr-world-fx-textured-particles-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("maps")).unwrap();
        std::fs::create_dir_all(root.join("models")).unwrap();
        std::fs::write(
            root.join("maps/FLAME_0000.bmp"),
            make_bmp_24([240, 120, 20]),
        )
        .unwrap();
        std::fs::write(
            root.join("maps/FLAME_0001.bmp"),
            make_bmp_24([255, 220, 60]),
        )
        .unwrap();
        std::fs::write(root.join("maps/smoke.bmp"), make_bmp_24([160, 160, 160])).unwrap();
        std::fs::write(root.join("maps/smoke+.bmp"), make_bmp_24([128, 128, 128])).unwrap();

        let flame_mat = make_material(
            0x8404_0000,
            [0.6, 0.2, 0.0],
            "FLAME_0000.bmp",
            None,
            Some((2, 0, 180)),
        );
        let smoke_mat = make_material(
            0x4004_0000,
            [0.0, 0.0, 0.0],
            "smoke.bmp",
            Some("smoke+.bmp"),
            None,
        );
        std::fs::write(
            root.join("models/fx_tex.4ds"),
            make_4ds(
                &[flame_mat, smoke_mat],
                &[make_mesh_frame(b"Flame", 1), make_mesh_frame(b"Smoke", 2)],
            ),
        )
        .unwrap();

        let installation = lhr_assets::Installation::open(&root).unwrap();
        let mut arena = ModelArena::default();
        let mut effects = SessionEffects::construct_with(&mut StaticTable(vec![
            make_effect(b"flame", 2),
            make_effect(b"smoke", 1),
        ]))
        .unwrap();
        assert!(effects
            .mission_start_with(&mut StaticTable(Vec::new()))
            .unwrap());

        let mut bin_body = make_effect_chunk(0, [10.0, 2.0, 22.0]);
        bin_body.extend(make_effect_chunk(1, [12.0, 2.0, 24.0]));
        let effects_bin = make_chunk(0x64, &bin_body);
        effects
            .load_static_particles_with_permissive(Some(&effects_bin), |_| Ok(None), true)
            .unwrap();
        assert_eq!(
            effects.hydrate_static_emitters(&mut arena, &installation),
            2
        );

        let mut game = GameInlineState::default();
        game.seed_random(7);
        effects.tick_particles(&mut arena, &game, 16).unwrap();

        let summary = default_summary();
        let cam = derive_camera_basis_rh(&summary);
        let mut batch = WorldFxBatch::new();
        push_textured_particle_visuals(&mut batch, effects.textured_particle_visuals(), &cam, 0.0);

        // Both textured particles must emit into `batch.textured_quads` with zero procedural fallbacks.
        assert!(
            batch.quads.is_empty(),
            "textured effects.bin particles must not emit procedural fallback quads"
        );
        assert_eq!(batch.textured_quads.len(), 2);
        let q_flame = &batch.textured_quads[0];
        let q_smoke = &batch.textured_quads[1];
        assert_eq!(q_flame.blend, WorldFxBlend::Additive);
        assert_eq!(q_flame.color, [1.0, 1.0, 1.0, 1.0]);
        assert_eq!(&q_flame.texture.rgba[..4], &[240, 120, 20, 255]);
        assert_eq!(q_smoke.blend, WorldFxBlend::Alpha);
        assert_eq!(&q_smoke.texture.rgba[..4], &[160, 160, 160, 128]);

        // Advance 180 ms -> flame swaps to frame 1 texture!
        effects.tick_particles(&mut arena, &game, 180).unwrap();
        let mut batch_t1 = WorldFxBatch::new();
        push_textured_particle_visuals(
            &mut batch_t1,
            effects.textured_particle_visuals(),
            &cam,
            0.18,
        );
        assert_eq!(batch_t1.textured_quads.len(), 2);
        assert_eq!(
            &batch_t1.textured_quads[0].texture.rgba[..4],
            &[255, 220, 60, 255]
        );

        // Verify live `I3D_emitor` elements in `ModelArena`: textured emitor emits textured
        // billboards for ON elements only, and untextured emitor falls back to procedural Smoke.
        arena.set_permissive_original_data(true);
        if let Ok(visuals) = arena.visual_resource_owner_mut() {
            let _ = visuals.enable_inspection_rgba8_color_key();
        }
        let model = arena.create_model().unwrap();
        arena
            .open_original_cache_model(model, &installation, "models/fx_tex.i3d")
            .unwrap();
        let smoke_mesh_frame = arena
            .model(model)
            .unwrap()
            .frames
            .iter()
            .copied()
            .find(|&f| {
                arena
                    .frame_orig_name_or_empty(f)
                    .ok()
                    .is_some_and(|n| n.eq_ignore_ascii_case(b"Smoke"))
            })
            .unwrap();
        let obj_key = arena
            .frame_object_resources(smoke_mesh_frame)
            .unwrap()
            .unwrap();
        let mesh_key = arena
            .loaded_visual_resources()
            .unwrap()
            .objects()
            .object(obj_key)
            .unwrap()
            .mesh
            .unwrap();

        let tex_emitor = arena.create_emitor_frame_with_id(|| 1).unwrap();
        arena
            .emitor_set_mesh(tex_emitor, Some(EmitorMeshHandle(mesh_key)))
            .unwrap();
        arena.emitor_set_on(tex_emitor, true).unwrap();
        let elem_on = arena.create_model().unwrap().root();
        let elem_off = arena.create_model().unwrap().root();
        arena
            .set_frame_position(elem_on, [11.0, 2.0, 21.0])
            .unwrap();
        arena
            .set_frame_position(elem_off, [13.0, 2.0, 21.0])
            .unwrap();
        arena.set_frame_on(elem_on, 1).unwrap();
        arena.set_frame_on(elem_off, 0).unwrap();
        arena.update_frame(elem_on).unwrap();
        arena.update_frame(elem_off).unwrap();
        arena
            .frames
            .iter_mut()
            .find(|f| f.is_alive() && f.key == tex_emitor)
            .unwrap()
            .emitor
            .as_mut()
            .unwrap()
            .elements
            .extend([elem_on, elem_off]);

        let fallback_emitor = arena.create_emitor_frame_with_id(|| 2).unwrap();
        arena.emitor_set_on(fallback_emitor, true).unwrap();
        let elem_fallback = arena.create_model().unwrap().root();
        arena
            .set_frame_position(elem_fallback, [9.0, 2.0, 21.0])
            .unwrap();
        arena.set_frame_on(elem_fallback, 1).unwrap();
        arena.update_frame(elem_fallback).unwrap();
        {
            let em = arena
                .frames
                .iter_mut()
                .find(|f| f.is_alive() && f.key == fallback_emitor)
                .unwrap()
                .emitor
                .as_mut()
                .unwrap();
            em.part_flags |= crate::frame_emitor::PARTF_ALPHA;
            em.elements.push(elem_fallback);
        }

        let mut emitor_batch = WorldFxBatch::new();
        push_frame_emitor_particles_from_arena(
            &mut emitor_batch,
            &arena,
            &effects,
            &cam,
            summary.camera_pos,
            0.5,
        );
        assert_eq!(
            emitor_batch.textured_quads.len(),
            1,
            "textured emitor must emit only the ON element"
        );
        assert_eq!(
            &emitor_batch.textured_quads[0].texture.rgba[..4],
            &[160, 160, 160, 128]
        );
        assert_eq!(emitor_batch.quads.len(), 1);
        assert_eq!(emitor_batch.quads[0].kind, WorldFxKind::Smoke);
        assert_eq!(effects.cached_emitor_texture_count(), 1);

        // Second frame must reuse the cached Arc<Texture> with stable Arc::as_ptr.
        let mut emitor_batch_2 = WorldFxBatch::new();
        push_frame_emitor_particles_from_arena(
            &mut emitor_batch_2,
            &arena,
            &effects,
            &cam,
            summary.camera_pos,
            0.516,
        );
        assert_eq!(emitor_batch_2.textured_quads.len(), 1);
        assert!(
            Arc::ptr_eq(
                &emitor_batch.textured_quads[0].texture,
                &emitor_batch_2.textured_quads[0].texture
            ),
            "emitor billboard texture Arc pointer must remain stable across frames"
        );

        // Mission teardown clears cached emitor billboard textures cleanly.
        assert!(effects.mission_done());
        assert_eq!(effects.cached_emitor_texture_count(), 0);
        assert_eq!(effects.live_mission_entries(), 0);

        let _ = std::fs::remove_dir_all(&root);
    }
}
