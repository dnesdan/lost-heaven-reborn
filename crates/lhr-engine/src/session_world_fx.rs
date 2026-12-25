//! Per-frame 3D dynamic lights (`DynamicLight`) and Z-buffered GPU world FX
//! billboards/beams (`WorldFxBatch`) derived from a live [`MissionLoadSession`].
//!
//! Converts all PC left-handed world coordinates (`+X` right, `+Y` up, `+Z`
//! forward) into GPU right-handed presentation space via
//! [`reflect_z`] (`[x, y, -z]`), matching `session_visual_environment::reflect_eye_to_gpu`
//! and `scene_render.rs`.
#![forbid(unsafe_code)]

use crate::frame_transform::frm_wmat_valid;
use crate::grenade_explosions::ThrowableKind;
use crate::mission_load_session::{GameTickReport, MissionLoadSession};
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

/// Build prioritized dynamic world-space point & spot lights in GPU RH space
/// (`[x, y, -z]`), capped cleanly at [`MAX_DYNAMIC_LIGHTS`] (`8`).
///
/// Priority order:
/// 1. Active `NewExplosion` flash lights
/// 2. Gunfire muzzle flash
/// 3. Player vehicle headlights (left & right spots when in car & headlights active)
/// 4. Active burning Molotov fire zones (main pools prioritized over small scatter fires)
/// 5. Nearby night traffic car headlights (up to 2 nearest within 45 m of camera)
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
    let headlights_active = session.headlights_active();
    if lights.len() < MAX_DYNAMIC_LIGHTS && gs.in_car.is_some() && headlights_active {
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

    // 5. Nearby night traffic car headlights (up to 2 nearest within 45 m of camera).
    if lights.len() < MAX_DYNAMIC_LIGHTS && headlights_active {
        let cam_pc = sanitize_vec3(summary.camera_pos);
        let max_dist_sq = MAX_TRAFFIC_HEADLIGHT_DIST_M * MAX_TRAFFIC_HEADLIGHT_DIST_M;
        let mut nearest: [Option<(f32, usize)>; MAX_TRAFFIC_HEADLIGHT_CARS] = [None; 2];

        for (idx, car) in gs.city_tick.traffic_cars.iter().enumerate() {
            if !is_finite_vec3(car.pos) || !is_finite_vec3(car.dir) {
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

    // 2. Active burning Molotov fire zones & scatter flames.
    for fz in &gs.grenade_explosions.fire_zones {
        let intensity = fz.intensity();
        if intensity <= 0.01 || !is_finite_vec3(fz.pos) {
            continue;
        }
        let radius = if fz.radius_m.is_finite() {
            fz.radius_m.clamp(0.25, 8.0)
        } else {
            1.5
        };
        let center_rh = reflect_z(fz.pos);
        let flicker_phase = sanitize_finite(fz.flicker_phase) + safe_time * 7.5;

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
        let tongue_count: usize = if fz.is_small_fire { 3 } else { 5 };
        for i in 0..tongue_count {
            let fi = i as f32;
            let (ox, oz) = if i == 0 {
                (0.0, 0.0)
            } else {
                let ring_count = (tongue_count - 1) as f32;
                let ang = (fi - 1.0) * (TAU / ring_count) + sanitize_finite(fz.flicker_phase);
                let dist = radius * (0.36 + 0.22 * ((i % 2) as f32));
                (ang.cos() * dist, ang.sin() * dist)
            };
            let osc = 0.82 + 0.26 * (flicker_phase + fi * 1.45).sin();
            let base_h = if fz.is_small_fire { 0.48 } else { 0.78 };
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
        if !fz.is_small_fire {
            for k in 0..2 {
                let fk = k as f32;
                let rise = (safe_time * 0.55 + sanitize_finite(fz.flicker_phase) * 0.17 + fk * 0.5)
                    .fract();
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
    if gs.in_car.is_some() {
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

    batch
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

        {
            let gs = session.gameplay_tick_state_mut();
            gs.in_car = Some(ActorReferenceId::from_existing(1));
            gs.city_tick.headlights_override = Some(true);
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

        {
            let gs = session.gameplay_tick_state_mut();
            gs.city_tick.headlights_override = Some(true);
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
}
