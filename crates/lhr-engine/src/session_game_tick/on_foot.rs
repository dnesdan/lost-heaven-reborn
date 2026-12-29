//! On-foot water drowning (`MAT_WATER_DEATH` / detected water plane),
//! `Do_Jump` waist-high ledge vaulting, and surface-grip collision material lookup.
#![forbid(unsafe_code)]

use super::{
    flush_pc24, flush_vec3, raycast_static_fraction_in_collision, GameplaySessionState,
    MissionLoadSession, GROUND_RAY_SPAN_M, GROUND_RAY_UP_M,
};
use crate::car_actor_methods::{
    MAT_DIRTY_ALLEY, MAT_GRASS, MAT_GRAVEL, MAT_PAVING, MAT_SAND, MAT_SOIL, MAT_WATER_DEATH,
};
use crate::collision_query::{CollisionLineOutputs, CollisionLineRequest, CollisionTraversalState};
use crate::game_collision::{GameCollision, NoDynamicCollisionResolver, SessionLineHitTarget};
use crate::session_vehicle_audio_bridge::{
    SURFACE_GRIP_ASPHALT, SURFACE_GRIP_COBBLE, SURFACE_GRIP_DIRT, SURFACE_GRIP_WET_MULTIPLIER,
};
use lhr_assets::klz::PrimitiveKind;
use std::f32::consts::PI;

/// Submersion depth below `detected_water_plane_y` that drowns Tommy on foot (meters).
pub const WATER_DROWN_ON_FOOT_DEPTH_M: f32 = 1.15;
/// Submersion depth below `detected_water_plane_y` that stalls & drowns a driven vehicle (meters).
pub const WATER_DROWN_IN_CAR_DEPTH_M: f32 = 1.40;
/// Authentic Czech toast surfaced when drowning in Lost Heaven's river / harbor.
pub const DROWN_TOAST_CZ: &str = "Utopil ses v řece!";

/// Minimum waist-high ledge elevation above feet eligible for `Do_Jump` vaulting (meters).
pub const LEDGE_VAULT_MIN_HEIGHT_M: f32 = 0.40;
/// Maximum waist-high ledge elevation above feet eligible for `Do_Jump` vaulting (meters).
pub const LEDGE_VAULT_MAX_HEIGHT_M: f32 = 1.25;
/// Smooth `Do_Jump` vault arc duration in milliseconds.
pub const LEDGE_VAULT_DURATION_MS: u32 = 260;

/// Active smooth `Do_Jump` ledge vault arc interpolating Tommy from ground up
/// onto a waist-high obstacle (`0.40..=1.25 m`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LedgeVaultState {
    pub start_pos: [f32; 3],
    pub target_pos: [f32; 3],
    pub elapsed_ms: u32,
    pub duration_ms: u32,
}

impl LedgeVaultState {
    /// Construct a new smooth ledge vault arc from `start_pos` onto `target_pos`.
    pub fn new(start_pos: [f32; 3], target_pos: [f32; 3]) -> Self {
        Self {
            start_pos: flush_vec3(start_pos),
            target_pos: flush_vec3(target_pos),
            elapsed_ms: 0,
            duration_ms: LEDGE_VAULT_DURATION_MS,
        }
    }

    /// Advance the vault by `dt_ms` and return `(interpolated_pos, finished)`.
    pub fn step(&mut self, dt_ms: u32) -> ([f32; 3], bool) {
        self.elapsed_ms = self.elapsed_ms.saturating_add(dt_ms);
        let duration = self.duration_ms.max(1);
        let t = (self.elapsed_ms as f32 / duration as f32).clamp(0.0, 1.0);
        // Smooth ease-out horizontally and gentle arc rising +0.18 m over the lip.
        let horiz_t = 1.0 - (1.0 - t) * (1.0 - t);
        let vert_arc = (t * PI).sin() * 0.18;
        let x = flush_pc24(self.start_pos[0] + (self.target_pos[0] - self.start_pos[0]) * horiz_t);
        let y =
            flush_pc24(self.start_pos[1] + (self.target_pos[1] - self.start_pos[1]) * t + vert_arc);
        let z = flush_pc24(self.start_pos[2] + (self.target_pos[2] - self.start_pos[2]) * horiz_t);
        if self.elapsed_ms >= duration {
            (self.target_pos, true)
        } else {
            ([x, y, z], false)
        }
    }
}

/// Extract the KLZ collision material byte (`(properties >> 24) as u8`) for a
/// static level `test_line_v` hit target.
pub(super) fn static_hit_material(
    collision: &GameCollision,
    target: SessionLineHitTarget,
) -> Option<u8> {
    let level = collision.level()?;
    match target {
        SessionLineHitTarget::Static(prim) => {
            if prim.kind == PrimitiveKind::Triangle {
                level
                    .triangles
                    .get(prim.index)
                    .map(|tri| (tri.properties >> 24) as u8)
            } else {
                level.volume(prim).map(|vol| (vol.properties >> 24) as u8)
            }
        }
        SessionLineHitTarget::Dynamic(_) => None,
    }
}

/// Cast a downward ground ray at `pos` (`pos.y + 1.2` down `4.2 m`) returning
/// `(hit_y, optional_klz_material_id)`.
pub(super) fn query_ground_hit_y_and_material(
    collision: &GameCollision,
    pos: [f32; 3],
) -> Option<(f32, Option<u8>)> {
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
    let hit = collision
        .test_line_v(&request, &mut outputs, &mut traversal, &mut resolver)
        .ok()??;
    let hit_y = outputs
        .point
        .map(|p| p[1])
        .filter(|y| y.is_finite())
        .unwrap_or(origin[1] + delta[1] * hit.fraction);
    if !hit_y.is_finite() {
        return None;
    }
    let mat = static_hit_material(collision, hit.target);
    Some((flush_pc24(hit_y), mat))
}

/// Map a KLZ ground material ID and active `rain_intensity` (`0.0..=1.0`) to
/// a 6-DOF vehicle tire `surface_grip` multiplier.
pub(super) fn surface_grip_for_material(material: Option<u8>, rain_intensity: f32) -> f32 {
    let base = match material.map(i32::from) {
        Some(MAT_PAVING) => SURFACE_GRIP_COBBLE,
        Some(MAT_GRASS | MAT_SAND | MAT_SOIL | MAT_GRAVEL | MAT_DIRTY_ALLEY) => SURFACE_GRIP_DIRT,
        _ => SURFACE_GRIP_ASPHALT,
    };
    let rain = if rain_intensity.is_finite() {
        rain_intensity.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if rain > 0.1 {
        let wet_blend = ((rain - 0.1) / 0.5).clamp(0.0, 1.0);
        let wet_scale = 1.0 - (1.0 - SURFACE_GRIP_WET_MULTIPLIER) * wet_blend;
        base * wet_scale
    } else {
        base
    }
}

/// Check whether there is a dry static ceiling, tunnel vault, or road deck
/// strictly between `pos[1] + 0.5 m` and `ceiling_y` (rejecting `MAT_WATER_DEATH`).
fn has_dry_cover_between(collision: &GameCollision, pos: [f32; 3], ceiling_y: f32) -> bool {
    if collision.level().is_none() || !ceiling_y.is_finite() {
        return false;
    }
    let start_y = flush_pc24(pos[1] + 0.5);
    let span = flush_pc24(ceiling_y - start_y);
    if !span.is_finite() || span <= 0.05 {
        return false;
    }
    let request = CollisionLineRequest {
        origin: [flush_pc24(pos[0]), start_y, flush_pc24(pos[2])],
        delta: [0.0, span, 0.0],
        selector: -1,
        reject_mask: 0,
    };
    let mut outputs = CollisionLineOutputs::default();
    let mut traversal = CollisionTraversalState::default();
    let mut resolver = NoDynamicCollisionResolver;
    match collision.test_line_v(&request, &mut outputs, &mut traversal, &mut resolver) {
        Ok(Some(hit)) if hit.fraction.is_finite() && (0.0..=1.0).contains(&hit.fraction) => {
            static_hit_material(collision, hit.target).map(i32::from) != Some(MAT_WATER_DEATH)
        }
        _ => false,
    }
}

/// Check whether `pos` triggers authentic Mafia 1 drowning via either a
/// `MAT_WATER_DEATH` (`31`) collision surface beneath feet/wheels or submerging
/// below `detected_water_plane_y` (`-1.15 m` on foot, `-1.40 m` in a car).
///
/// `MAT_WATER_DEATH` (31) always drowns immediately. The global `detected_water_plane_y`
/// fallback is suppressed whenever `pos` is sheltered under a dry roof/tunnel
/// (`is_camera_under_roof`), stands on dry walkable ground (`hit_material != MAT_WATER_DEATH`
/// within `1.5 m` beneath feet), or has a dry static ceiling/road between `pos[1]` and `water_y`.
pub(super) fn check_water_drowning(
    collision: &GameCollision,
    pos: [f32; 3],
    detected_water_plane_y: Option<f32>,
    in_car: bool,
) -> bool {
    if !pos.iter().all(|v| v.is_finite()) {
        return false;
    }
    let ground_hit = query_ground_hit_y_and_material(collision, pos);
    if let Some((hit_y, Some(mat))) = ground_hit {
        if i32::from(mat) == MAT_WATER_DEATH && (pos[1] - hit_y).abs() <= 1.35 {
            return true;
        }
    }
    if let Some(water_y) = detected_water_plane_y.filter(|y| y.is_finite()) {
        let depth_threshold = if in_car {
            WATER_DROWN_IN_CAR_DEPTH_M
        } else {
            WATER_DROWN_ON_FOOT_DEPTH_M
        };
        if pos[1] < water_y - depth_threshold {
            // Never drown inside dry sub-water tunnels (e.g. Central Island Tunnel),
            // on dry walkable ground below water level, or beneath a dry road/ceiling.
            if crate::session_world_fx::is_camera_under_roof(collision, pos) {
                return false;
            }
            if let Some((hit_y, mat)) = ground_hit {
                let below_feet = pos[1] - hit_y;
                if (-0.5..=1.5).contains(&below_feet) && mat.map(i32::from) != Some(MAT_WATER_DEATH)
                {
                    return false;
                }
            }
            if has_dry_cover_between(collision, pos, water_y) {
                return false;
            }
            return true;
        }
    }
    false
}

/// Query top landing height at `(x, z)` from `start_y` downward by `span_m`
/// via `GameCollision::test_line_v`.
fn query_ledge_surface_y(
    collision: &GameCollision,
    x: f32,
    start_y: f32,
    z: f32,
    span_m: f32,
) -> Option<f32> {
    let origin = [flush_pc24(x), flush_pc24(start_y), flush_pc24(z)];
    let delta = [0.0, -span_m.abs(), 0.0];
    let request = CollisionLineRequest {
        origin,
        delta,
        selector: -1,
        reject_mask: 0,
    };
    let mut outputs = CollisionLineOutputs {
        point: Some([0.0; 3]),
        normal: Some([0.0; 3]),
    };
    let mut traversal = CollisionTraversalState::default();
    let mut resolver = NoDynamicCollisionResolver;
    let hit = collision
        .test_line_v(&request, &mut outputs, &mut traversal, &mut resolver)
        .ok()??;
    if !hit.fraction.is_finite() || !(0.0..1.0).contains(&hit.fraction) {
        return None;
    }
    // Reject steep near-vertical surfaces as a top landing pad.
    if let Some(n) = outputs.normal {
        if n[1].is_finite() && n[1].abs() < 0.65 {
            return None;
        }
    }
    let y = outputs
        .point
        .map(|p| p[1])
        .filter(|v| v.is_finite())
        .unwrap_or(origin[1] + delta[1] * hit.fraction);
    y.is_finite().then_some(flush_pc24(y))
}

/// Probe ahead of Tommy for a waist-high obstacle (`0.40..=1.25 m` above feet)
/// with an unobstructed top landing pad using `TestLineV`, returning the exact
/// world landing point `[x, top_y, z]` for a smooth `Do_Jump` ledge vault.
pub(super) fn detect_ledge_vault_target(
    collision: &GameCollision,
    cur_pos: [f32; 3],
    facing_yaw: f32,
) -> Option<[f32; 3]> {
    if collision.level().is_none()
        || !cur_pos.iter().all(|v| v.is_finite())
        || !facing_yaw.is_finite()
    {
        return None;
    }
    let (sin_y, cos_y) = facing_yaw.sin_cos();
    let waist_start = [
        flush_pc24(cur_pos[0]),
        flush_pc24(cur_pos[1] + 0.50),
        flush_pc24(cur_pos[2]),
    ];
    let probe_reach = 1.15_f32;
    let waist_end = [
        flush_pc24(cur_pos[0] + sin_y * probe_reach),
        waist_start[1],
        flush_pc24(cur_pos[2] + cos_y * probe_reach),
    ];

    // Require an actual waist-height static obstacle hit ahead so open stairs
    // or uphill slopes never falsely trigger a ledge vault.
    let frac = raycast_static_fraction_in_collision(collision, waist_start, waist_end, 0)?;
    let landing_dist = (frac * probe_reach + 0.55).clamp(0.65, 1.35);

    let land_x = flush_pc24(cur_pos[0] + sin_y * landing_dist);
    let land_z = flush_pc24(cur_pos[2] + cos_y * landing_dist);

    // Sample the obstacle's top surface from chest/head height downward.
    let top_y = query_ledge_surface_y(collision, land_x, cur_pos[1] + 1.65, land_z, 2.0)?;
    let height_delta = top_y - cur_pos[1];
    if !(LEDGE_VAULT_MIN_HEIGHT_M..=LEDGE_VAULT_MAX_HEIGHT_M).contains(&height_delta) {
        return None;
    }

    // Ensure the horizontal path above the obstacle lip is clear (rejects tall walls).
    let clear_from = [
        flush_pc24(cur_pos[0]),
        flush_pc24(top_y + 0.45),
        flush_pc24(cur_pos[2]),
    ];
    let clear_to = [land_x, flush_pc24(top_y + 0.45), land_z];
    if raycast_static_fraction_in_collision(collision, clear_from, clear_to, 0).is_some() {
        return None;
    }

    // Ensure standing headroom (+1.45 m) above the landing spot is unobstructed.
    let head_from = [land_x, flush_pc24(top_y + 0.15), land_z];
    let head_to = [land_x, flush_pc24(top_y + 1.60), land_z];
    if raycast_static_fraction_in_collision(collision, head_from, head_to, 0).is_some() {
        return None;
    }

    Some([land_x, top_y, land_z])
}

impl GameplaySessionState {
    /// Update the session's detected water plane elevation (from scene water geometry).
    pub fn set_detected_water_plane_y(&mut self, water_plane_y: Option<f32>) {
        self.detected_water_plane_y = water_plane_y.filter(|y| y.is_finite());
    }
}

impl MissionLoadSession {
    /// Trigger authentic Mafia 1 drowning: stalls any submerged vehicle, sets
    /// health to `0` / `game_over = true`, and posts `"Utopil ses v řece!"`.
    pub(super) fn trigger_water_drowning(&mut self, in_car: bool) {
        if self.gameplay_tick.combat.game_over {
            return;
        }
        if in_car {
            if let Some(car_actor) = self.gameplay_tick.in_car {
                self.stop_disabled_vehicle(car_actor);
            } else {
                Self::stop_disabled_controls(&mut self.gameplay_tick, &mut self.arena);
            }
            self.gameplay_tick.combat.car_health = 0.0;
        }
        let lethal = self.gameplay_tick.combat.player_health.max(100);
        let _ = self.damage_host_player(lethal);
        self.gameplay_tick.combat.player_health = 0;
        self.gameplay_tick.combat.game_over = true;
        self.gameplay_tick.combat.set_toast(DROWN_TOAST_CZ, 4000);
        self.gameplay_tick.ledge_vault = None;
        self.gameplay_tick.airborne = false;
        self.gameplay_tick.vertical_vel_mps = 0.0;
        self.gameplay_tick.player_death_anim_code =
            Some(crate::human_anim_blender::death_anim_id_for_hit(
                crate::combat_gameplay::HitZone::Body,
                self.gameplay_tick.crouching,
                true,
            ));
        if let Some(ind) = self.indicators.as_mut() {
            ind.player_set_lives(0);
        }
    }
}
