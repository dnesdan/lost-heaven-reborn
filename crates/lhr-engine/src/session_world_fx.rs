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
use crate::frame_lookup::ModelFrameLookup;
use crate::frame_transform::{frm_wmat_valid, FrameKey, FrameKind};
use crate::game_collision::{GameCollision, NoDynamicCollisionResolver};
use crate::grenade_explosions::ThrowableKind;
use crate::mission_load_session::{GameTickReport, MissionLoadSession};
use crate::model_loading::ModelKey;
use crate::scene_ownership::SectorKey;
use glam::Vec3;
use lhr_render::{
    DynamicLight, Renderer, WorldFxBatch, WorldFxBlend, WorldFxKind, MAX_DYNAMIC_LIGHTS,
};
use std::f32::consts::TAU;

/// Maximum coordinate magnitude accepted for reflected GPU coordinates.
const MAX_WORLD_COORD: f32 = 1.0e8;
/// Maximum distance (meters) from the camera for ambient night traffic car headlight spots.
const MAX_TRAFFIC_HEADLIGHT_DIST_M: f32 = 45.0;
/// Maximum number of nearby night traffic cars that receive dynamic headlight spot lights.
const MAX_TRAFFIC_HEADLIGHT_CARS: usize = 2;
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

#[allow(clippy::too_many_arguments)]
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

/// Build prioritized dynamic world-space point & spot lights in GPU RH space
/// (`[x, y, -z]`), capped cleanly at [`MAX_DYNAMIC_LIGHTS`] (`8`).
///
/// Priority order:
/// 1. Active `NewExplosion` flash lights
/// 2. Gunfire muzzle flash
/// 3. Player vehicle headlights (left & right spots when in car & headlights active)
/// 4. Burning engines and Molotov fire zones (main pools before scatter fires)
/// 5. Active police beacons
/// 6. Nearby night traffic car headlights (up to 2 nearest within 45 m of camera)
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

    // 6. Nearby night traffic car headlights (up to 2 nearest within 45 m of camera).
    if lights.len() < MAX_DYNAMIC_LIGHTS
        && session.city_traffic_visible()
        && session.game_state().night_mission()
    {
        let cam_pc = sanitize_vec3(summary.camera_pos);
        let max_dist_sq = MAX_TRAFFIC_HEADLIGHT_DIST_M * MAX_TRAFFIC_HEADLIGHT_DIST_M;
        let mut nearest: [Option<(f32, usize)>; MAX_TRAFFIC_HEADLIGHT_CARS] = [None; 2];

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
            if nearest[0].is_none_or(|(d0, _)| dist_sq < d0) {
                nearest[1] = nearest[0];
                nearest[0] = Some((dist_sq, idx));
            } else if nearest[1].is_none_or(|(d1, _)| dist_sq < d1) {
                nearest[1] = Some((dist_sq, idx));
            }
        }

        for (_, idx) in nearest.into_iter().flatten() {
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

    lights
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

// Host visualization of the live C_Particle instances. WorldFx supplies
// procedural shapes. LS3DF mesh and material animation remain outside it.
// Preserve world position, scale, facing, opacity and the blend family
// (mafia-re 2a0d9f5 ls3df/I3D/visuals/I3d_particle.h:7-13).
fn push_script_particles(
    batch: &mut WorldFxBatch,
    session: &MissionLoadSession,
    cam: &CameraBasisRh,
    time: f32,
) {
    for (visual, sprite) in session.effects().particle_visuals() {
        if batch.len() >= lhr_render::MAX_WORLD_FX_QUADS {
            break;
        }
        let pos = [visual.pos.x, visual.pos.y, visual.pos.z];
        let mut color = sprite.color;
        color[3] = (color[3] * visual.transparency).clamp(0.0, 1.0);
        if color[3] <= 0.0 || !is_finite_vec3(pos) {
            continue;
        }
        let q = visual.rot;
        let (right, up, x, y) = if visual.billboard {
            let roll = 2.0 * q.v.z.atan2(q.s);
            let (right, up) = rotated_billboard_axes(cam.right, cam.up, roll);
            (right, up, 0, 1)
        } else {
            // Project the two broad axes of a mesh in its own orientation.
            let rotation = glam::Quat::from_xyzw(q.v.x, q.v.y, q.v.z, q.s);
            let mut axes = [0, 1, 2];
            axes.sort_by(|&a, &b| sprite.size[b].total_cmp(&sprite.size[a]));
            let axis = |i: usize| reflect_z((rotation * Vec3::AXES[i]).to_array());
            (axis(axes[0]), axis(axes[1]), axes[0], axes[1])
        };
        let (blend, kind) = match visual.part_flags & 3 {
            0 if sprite.animated => (WorldFxBlend::Additive, WorldFxKind::Flame),
            0 => (WorldFxBlend::Additive, WorldFxKind::Glow),
            2 if visual.billboard => (WorldFxBlend::Alpha, WorldFxKind::Smoke),
            _ => (WorldFxBlend::Alpha, WorldFxKind::Solid),
        };
        batch.push_billboard(
            reflect_z(pos),
            right,
            up,
            0.5 * sprite.size[x] * visual.scale.component(x),
            0.5 * sprite.size[y] * visual.scale.component(y),
            color,
            kind,
            blend,
            time,
        );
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
    let safe_time = sanitize_seconds(preview_seconds);
    let cam = derive_camera_basis_rh(summary);
    for_each_police_beacon(session, summary.camera_pos, |pos, [r, g, b]| {
        for (size, alpha) in [(0.23, 1.0), (0.83, 0.64)] {
            batch.push_billboard(
                pos,
                cam.right,
                cam.up,
                size,
                size,
                [r, g, b, alpha],
                WorldFxKind::Glow,
                WorldFxBlend::Additive,
                0.0,
            );
        }
    });
    // Keep upright fire tongues vertical unless looking nearly straight down.
    let flame_up = if cam.fwd[1].abs() < 0.85 {
        [0.0, 1.0, 0.0]
    } else {
        cam.up
    };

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
            cam.right,
            cam.up,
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
            cam.right,
            cam.up,
            core_r,
            core_r,
            core_color,
            WorldFxKind::Glow,
            WorldFxBlend::Additive,
            safe_time * 6.0,
        );

        // 3 layered flickering orange-red flame tongues around blast center.
        for i in 0..3 {
            let fi = i as f32;
            let ang = fi * (TAU / 3.0) + sanitize_finite(exp.pos[0]) * 0.37;
            let off = core_r * 0.36;
            let half_w = (core_r * (0.52 + 0.10 * (fi * 1.1).sin())).clamp(0.35, 6.0);
            let half_h =
                (core_r * (0.78 + 0.14 * (fi * 1.7 + safe_time * 9.0).sin())).clamp(0.45, 7.5);
            let tongue_pos = [
                center_rh[0] + ang.cos() * off,
                center_rh[1] + half_h * 0.72,
                center_rh[2] + ang.sin() * off,
            ];
            batch.push_billboard(
                tongue_pos,
                cam.right,
                flame_up,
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
                safe_time * 8.0 + fi * 2.1,
            );
        }
    }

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
        let flicker_phase = sanitize_finite(phase) + safe_time * 7.5;

        // Ground radial fire glow.
        batch.push_billboard(
            [center_rh[0], center_rh[1] + 0.22, center_rh[2]],
            cam.right,
            cam.up,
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
                cam.right,
                flame_up,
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
                let rise = (safe_time * 0.55 + sanitize_finite(phase) * 0.17 + fk * 0.5).fract();
                let sway = (safe_time * 1.5 + fk * 2.3).sin() * 0.25 * rise;
                let smoke_r = 0.55 + rise * 0.65;
                let smoke_a = (0.42 * intensity * (1.0 - rise * 0.75)).clamp(0.0, 0.55);
                batch.push_billboard(
                    [
                        center_rh[0] + sway,
                        center_rh[1] + 0.95 + rise * 2.4,
                        center_rh[2],
                    ],
                    cam.right,
                    cam.up,
                    smoke_r,
                    smoke_r,
                    [0.14, 0.13, 0.12, smoke_a],
                    WorldFxKind::Smoke,
                    WorldFxBlend::Alpha,
                    safe_time * 1.4 + fk * 3.1,
                );
            }
        }
    }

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
            cam.right,
            cam.up,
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
        let (rot_r, rot_u) = rotated_billboard_axes(cam.right, cam.up, spin);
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
                    cam.right,
                    flame_up,
                    0.11,
                    0.20,
                    [1.0, 0.68, 0.16, 0.95],
                    WorldFxKind::Flame,
                    WorldFxBlend::Additive,
                    safe_time * 12.0 + spin,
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
        let phase = safe_time * 19.0 + bfx.muzzle_star_ms as f32 * 0.17;
        batch.push_billboard(
            muzzle_rh,
            cam.right,
            cam.up,
            half_size,
            half_size,
            [1.0, 0.80, 0.36, (star_alpha * 0.95).clamp(0.0, 1.0)],
            WorldFxKind::MuzzleStar,
            WorldFxBlend::Additive,
            phase,
        );
        batch.push_billboard(
            muzzle_rh,
            cam.right,
            cam.up,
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
            cam.eye,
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
        let (rot_r, rot_u) = rotated_billboard_axes(cam.right, cam.up, spin);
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
            cam.right,
            cam.up,
            half_size,
            half_size,
            [1.0, 0.78, 0.28, (alpha * 0.95).clamp(0.0, 1.0)],
            WorldFxKind::Glow,
            WorldFxBlend::Additive,
            0.0,
        );
    }

    // 6. Vehicle engine-damage smoke & exhaust smoke when driving.
    if gs.in_car.is_some() && !gs.player_vehicle_disabled() {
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
                let cycle = (safe_time * 0.85 + fk / 3.0).fract();
                let drift_lat = (safe_time * 2.1 + fk * 2.0).sin() * 0.18;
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
                    cam.right,
                    cam.up,
                    r,
                    r,
                    [0.12, 0.12, 0.13, a],
                    WorldFxKind::Smoke,
                    WorldFxBlend::Alpha,
                    safe_time * 1.2 + fk * 2.1,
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
                let cycle = (safe_time * 1.25 + fk * 0.5).fract();
                let puff_pc = add_scaled(pipe_pc, fwd_pc, -cycle * 0.85);
                let puff_pc = [puff_pc[0], puff_pc[1] + cycle * 0.55, puff_pc[2]];
                let r = 0.16 + cycle * 0.32;
                let a = (exh_alpha * 0.38 * (1.0 - cycle * 0.85)).clamp(0.0, 0.45);
                batch.push_billboard(
                    reflect_z(puff_pc),
                    cam.right,
                    cam.up,
                    r,
                    r,
                    [0.66, 0.67, 0.69, a],
                    WorldFxKind::Smoke,
                    WorldFxBlend::Alpha,
                    safe_time * 1.8 + fk * 3.1,
                );
            }
        }
    }

    // 7. 3D projected ground contact shadows (`WorldFxKind::Shadow`).
    let sun_dir_pc = extract_sun_direction_pc(session);
    let night_shadow_scale = if session.game_state().night_mission() {
        0.58_f32
    } else {
        1.0_f32
    };
    let cam_pc = sanitize_vec3(summary.camera_pos);

    // 7a. Player car shadow (`phase = 1.0`, rounded-rect `1.08 x 2.38 m` aligned to car yaw + sun offset).
    if gs.in_car.is_some() {
        let car_pos = sanitize_vec3(summary.player_pos);
        let (fwd_pc, right_pc) = horizontal_basis_pc(summary.player_yaw);
        let sun_off = sun_shadow_offset_xz(sun_dir_pc, 0.45);
        let center_pc = [
            car_pos[0] + sun_off[0],
            car_pos[1] + SHADOW_GROUND_LIFT_M,
            car_pos[2] + sun_off[1],
        ];
        let alpha = (0.64 * night_shadow_scale).clamp(0.0, 0.85);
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
    let car_sun_off = sun_shadow_offset_xz(sun_dir_pc, 0.45);
    for car in session
        .visible_traffic_cars()
        .iter()
        .map(crate::mission_load_session::collision_response::MovingCar::from)
        .chain(gs.race_opponents())
    {
        if !is_finite_vec3(car.pos) {
            continue;
        }
        let d_sq = dist_sq_3d(car.pos, cam_pc);
        if !d_sq.is_finite() || d_sq > max_traffic_sq {
            continue;
        }
        let fade = shadow_distance_fade(d_sq, MAX_TRAFFIC_SHADOW_DIST_M);
        let alpha = (0.60 * night_shadow_scale * fade).clamp(0.0, 0.85);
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

    // 7c. Active railway tram shadows (`ActorVtable::Railway` within `95 m`, `1.35 x 5.2 m`).
    if let Some(loader) = session.loader() {
        let world = &loader.content.actors.world;
        let arena = session.arena();
        let lookup = ModelFrameLookup::borrow(arena, true);
        let max_tram_sq = MAX_TRAM_SHADOW_DIST_M * MAX_TRAM_SHADOW_DIST_M;
        let tram_sun_off = sun_shadow_offset_xz(sun_dir_pc, 0.55);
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
                let d_sq = dist_sq_3d(tram_pos, cam_pc);
                if !d_sq.is_finite() || d_sq > max_tram_sq {
                    continue;
                }
                let fade = shadow_distance_fade(d_sq, MAX_TRAM_SHADOW_DIST_M);
                let alpha = (0.66 * night_shadow_scale * fade).clamp(0.0, 0.85);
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
        let sun_off = sun_shadow_offset_xz(sun_dir_pc, 0.25 + height_above * 0.45);
        let center_pc = [
            player_pos[0] + sun_off[0],
            ground_y + SHADOW_GROUND_LIFT_M,
            player_pos[2] + sun_off[1],
        ];
        let alpha = (0.58 * night_shadow_scale * air_alpha).clamp(0.0, 0.85);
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
    let ped_sun_off = sun_shadow_offset_xz(sun_dir_pc, 0.22);
    for ped in gs
        .city_tick
        .pedestrians
        .iter()
        .filter(|_| session.city_traffic_visible())
    {
        push_human_shadow_quad(
            &mut batch,
            ped.pos,
            cam_pc,
            MAX_PEDESTRIAN_SHADOW_DIST_M,
            0.42,
            0.54,
            ped_sun_off,
            night_shadow_scale,
        );
    }

    // 7f. Active 3D hostile NPCs within `80 m` (`phase = 0.0`, circular `r = 0.45 m`).
    let hostile_sun_off = sun_shadow_offset_xz(sun_dir_pc, 0.25);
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
            &mut batch,
            pos,
            cam_pc,
            MAX_HOSTILE_SHADOW_DIST_M,
            0.45,
            0.56,
            hostile_sun_off,
            night_shadow_scale,
        );
    }

    // 8. 3D tumbling reflective glass shards (`gs.glass_shards()`).
    for shard in gs.glass_shards() {
        push_glass_shard_billboard(
            &mut batch,
            shard.pos,
            shard.rot_angle,
            shard.half_size,
            shard.age_ms,
            shard.lifetime_ms,
            &cam,
        );
    }

    // 9. Bright orange rim-grinding sparks (`gs.punctured_wheel_world_positions()`).
    push_punctured_rim_spark_quads(
        &mut batch,
        gs.punctured_wheel_world_positions(),
        &cam,
        safe_time,
    );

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

    // 10b. Persistent 3D world decals (tire skidmarks, bullet holes, 3D ground blood pools).
    push_persistent_decals_to_batch(&mut batch, &gs.world_decals);

    // 11. Projective ground headlight cones (`WorldFxKind::HeadlightCone`) & headlight lensflares.
    let collision = session.collision();
    let cam_eye_pc = reflect_z(cam.eye);
    // 10c. Roof-occluded 3D world-space raindrop streaks (suppressed indoors / under tunnels).
    let rain_alpha = sanitize_finite(gs.weather_particles.rain_intensity).clamp(0.0, 1.0);
    if gs.rain_effects_enabled && rain_alpha > 0.02 && !is_camera_under_roof(collision, cam_eye_pc)
    {
        let drop_count = ((rain_alpha * 14.0).round() as usize).clamp(4, 14);
        for i in 0..drop_count {
            let fi = i as f32;
            let angle = fi * 2.399_963 + safe_time * 0.25;
            let dist = 2.8 + ((fi * 1.73).fract()) * 8.5;
            let fall = (safe_time * 5.2 + fi * 0.37).fract();
            let drop_pc = [
                cam_eye_pc[0] + angle.cos() * dist,
                cam_eye_pc[1] + 3.8 - fall * 6.8,
                cam_eye_pc[2] + angle.sin() * dist,
            ];
            batch.push_billboard(
                reflect_z(drop_pc),
                cam.right,
                flame_up,
                0.014,
                0.28,
                [0.72, 0.80, 0.90, (0.34 * rain_alpha).clamp(0.05, 0.45)],
                WorldFxKind::Solid,
                WorldFxBlend::Alpha,
                0.0,
            );
        }
    }
    if session.headlights_active() {
        let car_pos = sanitize_vec3(summary.player_pos);
        let (fwd_pc, right_pc) = horizontal_basis_pc(summary.player_yaw);
        let half_len = 8.5_f32;
        let cone_center_pc = [
            car_pos[0] + fwd_pc[0] * (2.2 + half_len),
            car_pos[1] + 0.045,
            car_pos[2] + fwd_pc[2] * (2.2 + half_len),
        ];
        batch.push_ground_quad(
            reflect_z(cone_center_pc),
            reflect_z(right_pc),
            reflect_z(fwd_pc),
            2.6,
            half_len,
            [1.0, 0.93, 0.74, 0.34],
            WorldFxKind::HeadlightCone,
            WorldFxBlend::Additive,
            0.0,
        );
        // Subtle twin headlight lensflares on the player car lamps.
        for side_sign in [-1.0_f32, 1.0_f32] {
            let lamp_pc = [
                car_pos[0] + fwd_pc[0] * 2.15 + right_pc[0] * (0.65 * side_sign),
                car_pos[1] + 0.78,
                car_pos[2] + fwd_pc[2] * 2.15 + right_pc[2] * (0.65 * side_sign),
            ];
            if !lensflare_has_line_of_sight(collision, cam_eye_pc, lamp_pc, 0.96) {
                continue;
            }
            let lamp_rh = reflect_z(lamp_pc);
            let to_cam = Vec3::from_array(cam.eye) - Vec3::from_array(lamp_rh);
            let fwd_rh = Vec3::from_array(reflect_z(fwd_pc));
            let facing = to_cam
                .try_normalize()
                .map(|dir| dir.dot(fwd_rh).max(0.0))
                .unwrap_or(0.0);
            let alpha = (0.28 + 0.52 * facing).clamp(0.0, 0.85);
            batch.push_billboard(
                lamp_rh,
                cam.right,
                cam.up,
                0.32 + 0.22 * facing,
                0.32 + 0.22 * facing,
                [1.0, 0.94, 0.78, alpha],
                WorldFxKind::Lensflare,
                WorldFxBlend::Additive,
                safe_time * 0.4 + side_sign,
            );
        }
    }

    // Nearest night traffic cars receive ground headlight cones and front-facing lamp lensflares.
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
            let d_sq = dist_sq_3d(car.pos, cam_pc);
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
            let half_len = 6.5_f32;
            let cone_center_pc = [
                car.pos[0] + fwd_pc[0] * (2.1 + half_len),
                car.pos[1] + 0.045,
                car.pos[2] + fwd_pc[2] * (2.1 + half_len),
            ];
            batch.push_ground_quad(
                reflect_z(cone_center_pc),
                reflect_z(right_pc),
                reflect_z(fwd_pc),
                2.1,
                half_len,
                [1.0, 0.90, 0.68, (0.26 * fade).clamp(0.0, 0.35)],
                WorldFxKind::HeadlightCone,
                WorldFxBlend::Additive,
                0.0,
            );
            let fwd_rh = Vec3::from_array(reflect_z(fwd_pc));
            for side_sign in [-1.0_f32, 1.0_f32] {
                let lamp_pc = [
                    car.pos[0] + fwd_pc[0] * 2.05 + right_pc[0] * (0.60 * side_sign),
                    car.pos[1] + 0.76,
                    car.pos[2] + fwd_pc[2] * 2.05 + right_pc[2] * (0.60 * side_sign),
                ];
                let lamp_rh = reflect_z(lamp_pc);
                let to_cam = Vec3::from_array(cam.eye) - Vec3::from_array(lamp_rh);
                let facing = to_cam
                    .try_normalize()
                    .map(|dir| dir.dot(fwd_rh))
                    .unwrap_or(0.0);
                if facing > 0.15
                    && lensflare_has_line_of_sight(collision, cam_eye_pc, lamp_pc, 0.96)
                {
                    batch.push_billboard(
                        lamp_rh,
                        cam.right,
                        cam.up,
                        0.36 * facing,
                        0.36 * facing,
                        [1.0, 0.92, 0.72, (0.72 * facing * fade).clamp(0.0, 0.85)],
                        WorldFxKind::Lensflare,
                        WorldFxBlend::Additive,
                        safe_time * 0.35 + side_sign,
                    );
                }
            }
        }
    }

    // 12. Scene `FrameKind::Lensflare` billboards & subtle daytime sun corona.
    if let Ok(Some(scene_key)) = session.scene() {
        if let Ok(owned) = arena.scene_owned_frames(scene_key) {
            let max_flare_dist_sq = 180.0_f32 * 180.0_f32;
            let cam_fwd_v = Vec3::from_array(cam.fwd);
            let cam_eye_v = Vec3::from_array(cam.eye);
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
                let d_sq = dist_sq_3d(pos_pc, cam_pc);
                if !d_sq.is_finite() || d_sq > max_flare_dist_sq || d_sq < 0.25 {
                    continue;
                }
                let pos_rh = reflect_z(pos_pc);
                let to_flare = Vec3::from_array(pos_rh) - cam_eye_v;
                if to_flare.dot(cam_fwd_v) <= 0.1 {
                    continue;
                }
                if !lensflare_has_line_of_sight(collision, cam_eye_pc, pos_pc, 0.96) {
                    continue;
                }
                let fade = shadow_distance_fade(d_sq, 180.0);
                batch.push_billboard(
                    pos_rh,
                    cam.right,
                    cam.up,
                    0.85,
                    0.85,
                    [1.0, 0.92, 0.78, (0.65 * fade).clamp(0.0, 0.80)],
                    WorldFxKind::Lensflare,
                    WorldFxBlend::Additive,
                    safe_time * 0.25 + (frame.0 as f32) * 0.31,
                );
            }
        }
    }
    if !session.game_state().night_mission() {
        let to_sun_pc = [-sun_dir_pc[0], -sun_dir_pc[1], -sun_dir_pc[2]];
        if let Some(to_sun_rh) = Vec3::from_array(reflect_z(to_sun_pc)).try_normalize() {
            let sun_dot = Vec3::from_array(cam.fwd).dot(to_sun_rh);
            if sun_dot > 0.65 {
                let to_sun_dir_pc = reflect_z(to_sun_rh.to_array());
                let sun_target_pc = add_scaled(cam_eye_pc, to_sun_dir_pc, 180.0);
                if lensflare_has_line_of_sight(collision, cam_eye_pc, sun_target_pc, 1.0) {
                    let strength = ((sun_dot - 0.65) / 0.35).clamp(0.0, 1.0);
                    let sun_pos_rh = (Vec3::from_array(cam.eye) + to_sun_rh * 90.0).to_array();
                    batch.push_billboard(
                        sun_pos_rh,
                        cam.right,
                        cam.up,
                        9.5,
                        9.5,
                        [1.0, 0.94, 0.78, (strength * 0.55).clamp(0.0, 0.60)],
                        WorldFxKind::Lensflare,
                        WorldFxBlend::Additive,
                        safe_time * 0.12,
                    );
                }
            }
        }
    }

    push_script_particles(&mut batch, session, &cam, safe_time);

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

            // Add 2 explosions (priority 1), 6 fire zones (priority 4), and 4 traffic cars (priority 5).
            let _ = gs
                .grenade_explosions
                .trigger_explosion([10.0, 1.0, 30.0], 15.0, 400.0);
            let _ = gs
                .grenade_explosions
                .trigger_explosion([14.0, 1.0, 32.0], 10.0, 200.0);
            let _ = gs.grenade_explosions.trigger_molotov_fire([8.0, 1.0, 28.0]);
            for i in 0..4 {
                gs.city_tick.traffic_cars.push(ActiveTrafficCarState {
                    pool_index: i,
                    frame: FrameKey(i as u32 + 1),
                    car_actor: None,
                    from_id: 0,
                    to_id: 1,
                    seg_progress: 0.0,
                    seg_length: 20.0,
                    pos: [10.0 + (i as f32) * 5.0, 1.0, 25.0 + (i as f32) * 4.0],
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
        // Remaining 2 slots filled by fire zones (main fire first).
        assert!(lights[6].spot_outer_cos <= -1.0);
        assert_eq!(lights[6].color, [1.0, 0.44, 0.12]);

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

        {
            let gs = session.gameplay_tick_state_mut();
            for (idx, z) in [(0, 100.0_f32), (1, 30.0), (2, 22.0), (3, 40.0)] {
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
        assert_eq!(lights.len(), 2);
        // Closest car is at z = 22 (+ 2.1m front offset -> z = 24.1 -> RH -24.1).
        assert!((lights[0].position[2] - (-24.1)).abs() < 1e-3);
        // Second closest is at z = 30 (+ 2.1m -> RH -32.1).
        assert!((lights[1].position[2] - (-32.1)).abs() < 1e-3);
        assert!(lights[0].spot_outer_cos > -1.0);
        assert!(lights[1].spot_outer_cos > -1.0);

        let _ = std::fs::remove_dir_all(&root);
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
            cones.len() >= 2,
            "expected player + traffic headlight cones, got {}",
            cones.len()
        );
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
}
