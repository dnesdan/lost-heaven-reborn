//! Horizontal wall, high-curb, step-height, and traffic-car collision & sliding
//! response for player on-foot locomotion and driven vehicles over
//! [`MissionLoadSession`].
//!
//! Queries static level geometry through [`GameCollision::test_line_v`]
//! (`selector = -1`, [`NoDynamicCollisionResolver`]) with strictly PC24-clean,
//! finite normal-or-zero inputs and outputs:
//! - On-foot ([`resolve_on_foot_move`]): multi-height (`+0.55 m`, `+1.25 m`)
//!   center + shoulder/whisker swept rays, steep-wall (`|normal.y| < 0.65`)
//!   tangent projection and slide re-verification, and a vertical step-height
//!   guard ([`MAX_FOOT_STEP_HEIGHT_M`] = `0.55 m`).
//! - Vehicle ([`resolve_vehicle_move`]): multi-height (`+0.45 m`, `+0.95 m`)
//!   bumper & side-corner sweeps against static level geometry, high-curb
//!   rejection & sidewalk sliding ([`MAX_VEHICLE_CURB_STEP_M`] = `0.28 m`),
//!   2D SAT OBB separation against active [`ActiveTrafficCarState`] traffic
//!   cars (skipping the player's own vehicle), and tangential velocity
//!   projection with angle-proportional damping and head-on stop/rebound.
#![forbid(unsafe_code)]

use lhr_assets::klz::{PrimitiveId, PrimitiveKind};

use super::city_tick::ActiveTrafficCarState;
use super::MissionLoadSession;
use crate::collision_query::{CollisionLineOutputs, CollisionLineRequest, CollisionTraversalState};
use crate::frame_transform::FrameKey;
use crate::game_collision::{GameCollision, NoDynamicCollisionResolver, SessionLineHitTarget};
use crate::script_scheduler::ActorReferenceId;

#[path = "session_collision_response/on_foot.rs"]
mod on_foot;

/// Default player horizontal collision radius in meters.
pub const PLAYER_COLLISION_RADIUS_M: f32 = 0.42;
/// Maximum upward step Tommy may climb in a single horizontal move (meters).
pub const MAX_FOOT_STEP_HEIGHT_M: f32 = 0.55;
/// Surface normals with `|normal.y| < WALL_NORMAL_MAX_ABS_Y` are treated as steep walls.
pub const WALL_NORMAL_MAX_ABS_Y: f32 = 0.65;

/// Default 1930s sedan half-width (`1.70 m` total width) in meters.
pub const VEHICLE_DEFAULT_HALF_WIDTH_M: f32 = 0.85;
/// Default 1930s sedan half-length (`4.10 m` total length) in meters.
pub const VEHICLE_DEFAULT_HALF_LENGTH_M: f32 = 2.05;
/// Maximum upward curb/ground step a driven vehicle may climb (meters).
pub const MAX_VEHICLE_CURB_STEP_M: f32 = 0.28;
/// Host collision sampling in metres. A 16 ms tick up to 46 m/s fits in
/// one step. Longer ticks follow the road grade without raising the curb
/// limit or turning a discontinuity into a traversable slope.
const VEHICLE_SUBSTEP_M: f32 = 0.75;
const MAX_VEHICLE_SUBSTEPS: usize = 8;

/// Knee and torso horizontal sweep heights above foot `y` (meters).
const FOOT_RAY_HEIGHTS_M: [f32; 2] = [0.55, 1.25];
/// Small wall separation skin margin for on-foot sliding (meters).
const FOOT_SKIN_WIDTH_M: f32 = 0.02;

/// Bumper and door horizontal sweep heights above vehicle ground `y` (meters).
const VEHICLE_RAY_HEIGHTS_M: [f32; 2] = [0.45, 0.95];
/// Small wall & traffic separation margin for vehicles (meters).
const VEHICLE_SKIN_WIDTH_M: f32 = 0.04;
/// Default traffic-car half-width & half-length used for 2D OBB separation.
const TRAFFIC_CAR_HALF_WIDTH_M: f32 = 0.85;
const TRAFFIC_CAR_HALF_LENGTH_M: f32 = 2.05;
/// Vertical separation above which traffic cars (e.g. overpass/underpass) do not collide.
const TRAFFIC_VERTICAL_TOLERANCE_M: f32 = 2.5;
/// Impact closing speed (`m/s`, ~65 km/h) corresponding to `impact_intensity == 1.0`.
const IMPACT_MAX_SPEED_MPS: f32 = 18.0;
/// Head-on threshold above which a vehicle stops cleanly (or rebounds at high speed).
const VEHICLE_HEAD_ON_STOP_THRESHOLD: f32 = 0.88;
/// Speed (`m/s`) above which a head-on vehicle crash adds a small damped bumper rebound.
const VEHICLE_REBOUND_THRESHOLD_MPS: f32 = 10.0;
/// Maximum bumper rebound speed (`m/s`).
const VEHICLE_MAX_REBOUND_MPS: f32 = 2.0;
/// Maximum closing speed (`m/s`) used in rigid-body impulse calculations to guard against overflow.
const MAX_IMPACT_CLOSING_SPEED_MPS: f32 = 60.0;
/// Smooth upper bound on single-impact rotational yaw spin delta (`rad/s`).
const MAX_IMPACT_YAW_DELTA_RPS: f32 = 7.5;
/// Coulomb sliding friction coefficient for fender-on-fender vehicle side-swipes.
const IMPACT_TANGENTIAL_FRICTION_MU: f32 = 0.18;
/// Maximum clamped lever-arm radius (`m`) for the driven mover chassis.
const MAX_MOVER_LEVER_ARM_M: f32 = 4.5;
/// Maximum clamped lever-arm radius (`m`) for dynamic obstacles (including long trams).
const MAX_OTHER_LEVER_ARM_M: f32 = 32.0;

/// Vertical ground-ray envelope matching `session_game_tick` (`pos.y + 1.2` down `4.2 m`).
const GROUND_RAY_UP_M: f32 = 1.2;
const GROUND_RAY_SPAN_M: f32 = 4.2;

/// PC24 normal-or-zero bounds well within `collision_query`'s `2^40` domain.
const PC24_MIN_NORMAL: f32 = 1e-12;
const PC24_MAX_MAGNITUDE: f32 = 1.0e10;

/// Resolved on-foot target position and contact flags returned by [`resolve_on_foot_move`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OnFootCollisionResolution {
    pub pos: [f32; 3],
    pub hit_wall: bool,
    pub hit_step: bool,
    pub wall_normal: Option<[f32; 3]>,
}

/// Resolved vehicle pose, damped/projected longitudinal speed, and collision telemetry
/// returned by [`resolve_vehicle_move`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VehicleCollisionResolution {
    pub pos: [f32; 3],
    pub adjusted_speed_mps: f32,
    pub hit_wall: bool,
    pub hit_curb: bool,
    pub hit_traffic: bool,
    /// Vehicle with the highest normal approach speed, independently
    /// of the strongest wall/curb impact reported for the player's chassis.
    pub vehicle_contact: Option<VehicleContact>,
    /// Normal of that same pair, even when a wall produced a louder impact.
    pub vehicle_normal_xz: Option<[f32; 2]>,
    /// Relative inward speed of this pair only, excluding rubbing and walls.
    pub vehicle_closing_mps: f32,
    /// Lateral speed removed by an actual side impact, independent of braking.
    pub lateral_loss_mps: f32,
    /// Relative approach to a tram or raised bridge. The chassis damage
    /// stage combines this with the speed drop from the same impact.
    pub obstacle_closing_mps: f32,
    pub impact_intensity: f32,
    /// Outward horizontal contact normal in world XZ pointing away from the
    /// struck obstacle toward the player vehicle (inward crush direction).
    pub impact_normal_xz: Option<[f32; 2]>,
    /// Approximate 3D world-space contact point on the obstacle/hull (if any).
    pub impact_point: Option<[f32; 3]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VehicleContact {
    pub frame: FrameKey,
    pub point: [f32; 3],
    pub speed_loss_mps: f32,
}

/// Dynamic 3D oriented bounding box collider representing live `C_railway` trams,
/// raised `C_bridge` leaves/barriers, and dynamic vehicles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DynamicObstacleObb {
    pub center: [f32; 3],
    pub half_extents: [f32; 3],
    pub yaw: f32,
    pub vel_xz: [f32; 2],
    pub mass_kg: f32,
    pub movable: bool,
    pub id: u32,
}

/// Mass-weighted linear velocity and off-center yaw spin impulses returned by
/// [`compute_vehicle_impact_impulse`] and [`resolve_vehicle_against_dynamic_obstacles`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VehicleImpactImpulse {
    pub mover_vel_delta_xz: [f32; 2],
    pub mover_yaw_delta: f32,
    pub other_vel_delta_xz: [f32; 2],
    pub other_yaw_delta: f32,
    pub closing_speed_mps: f32,
    pub obstacle_id: u32,
}

#[derive(Clone, Copy, Debug)]
struct StaticRayHit {
    point: [f32; 3],
    normal: [f32; 3],
    fraction: f32,
}

#[derive(Clone, Copy, Debug)]
struct WallSweepHit {
    safe_dist: f32,
    normal_3d: [f32; 3],
    normal_xz: [f32; 2],
    hit_point: [f32; 3],
}

#[derive(Clone, Copy, Debug)]
struct TrafficSeparation {
    push_xz: [f32; 2],
    closing_speed_mps: f32,
    contact: VehicleContact,
    contact_normal: [f32; 2],
    contact_closing: f32,
    longitudinal_loss: f32,
    impact_normal_xz: [f32; 2],
    impact_point_xz: [f32; 2],
}

// ============================================================================
// PC24-safe math helpers
// ============================================================================

fn flush_pc24(value: f32) -> f32 {
    if !value.is_finite() || value.abs() < PC24_MIN_NORMAL {
        0.0
    } else {
        value.clamp(-PC24_MAX_MAGNITUDE, PC24_MAX_MAGNITUDE)
    }
}

fn flush_vec3(v: [f32; 3]) -> [f32; 3] {
    [flush_pc24(v[0]), flush_pc24(v[1]), flush_pc24(v[2])]
}

fn dot2(a: [f32; 2], b: [f32; 2]) -> f32 {
    flush_pc24(a[0] * b[0] + a[1] * b[1])
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    flush_pc24(a[0] * b[0] + a[1] * b[1] + a[2] * b[2])
}

fn normalize2(v: [f32; 2]) -> Option<[f32; 2]> {
    let x = flush_pc24(v[0]);
    let z = flush_pc24(v[1]);
    let len_sq = x * x + z * z;
    if !len_sq.is_finite() || len_sq < 1e-10 {
        return None;
    }
    let inv = 1.0 / len_sq.sqrt();
    Some([flush_pc24(x * inv), flush_pc24(z * inv)])
}

fn normalize3(v: [f32; 3]) -> Option<[f32; 3]> {
    let x = flush_pc24(v[0]);
    let y = flush_pc24(v[1]);
    let z = flush_pc24(v[2]);
    let len_sq = x * x + y * y + z * z;
    if !len_sq.is_finite() || len_sq < 1e-10 {
        return None;
    }
    let inv = 1.0 / len_sq.sqrt();
    Some([
        flush_pc24(x * inv),
        flush_pc24(y * inv),
        flush_pc24(z * inv),
    ])
}

fn forward_and_right_from_yaw(yaw_rad: f32) -> ([f32; 2], [f32; 2]) {
    let yaw = if yaw_rad.is_finite() { yaw_rad } else { 0.0 };
    let (s, c) = yaw.sin_cos();
    let fwd = normalize2([s, c]).unwrap_or([0.0, 1.0]);
    // Mafia LH convention: `fwd = [sin(yaw), cos(yaw)]`, `right = [cos(yaw), -sin(yaw)]`.
    let right = [fwd[1], flush_pc24(-fwd[0])];
    (fwd, right)
}

// ============================================================================
// Static level raycasts & ground sampling over `GameCollision::test_line_v`
// ============================================================================

fn raycast_static_hit(
    collision: &GameCollision,
    origin: [f32; 3],
    delta: [f32; 3],
) -> Option<StaticRayHit> {
    raycast_static_filtered(collision, origin, delta, 0)
}

fn raycast_static_filtered(
    collision: &GameCollision,
    origin: [f32; 3],
    delta: [f32; 3],
    reject_mask: u32,
) -> Option<StaticRayHit> {
    collision.level()?;
    let origin = flush_vec3(origin);
    let delta = flush_vec3(delta);
    let len_sq = delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2];
    if !len_sq.is_finite() || len_sq < 1e-10 {
        return None;
    }

    let request = CollisionLineRequest {
        origin,
        delta,
        selector: -1,
        reject_mask,
    };
    let mut outputs = CollisionLineOutputs {
        point: Some([0.0; 3]),
        normal: Some([0.0; 3]),
    };
    let mut traversal = CollisionTraversalState::default();
    let mut resolver = NoDynamicCollisionResolver;

    let hit = match collision.test_line_v(&request, &mut outputs, &mut traversal, &mut resolver) {
        Ok(Some(hit)) => hit,
        _ => return None,
    };
    if !hit.fraction.is_finite() || hit.fraction < 0.0 || hit.fraction >= 1.0 {
        return None;
    }

    let point = outputs
        .point
        .and_then(|pt| {
            if pt[0].is_finite() && pt[1].is_finite() && pt[2].is_finite() {
                Some(flush_vec3(pt))
            } else {
                None
            }
        })
        .unwrap_or_else(|| {
            flush_vec3([
                origin[0] + delta[0] * hit.fraction,
                origin[1] + delta[1] * hit.fraction,
                origin[2] + delta[2] * hit.fraction,
            ])
        });

    let mut normal = outputs
        .normal
        .and_then(normalize3)
        .or_else(|| triangle_plane_outward_normal(collision, hit.target))
        .or_else(|| normalize3([-delta[0], -delta[1], -delta[2]]))
        .unwrap_or([0.0, 1.0, 0.0]);

    // Ensure the outward surface normal opposes the incoming ray direction.
    if dot3(delta, normal) > 1e-5 {
        normal = [
            flush_pc24(-normal[0]),
            flush_pc24(-normal[1]),
            flush_pc24(-normal[2]),
        ];
    }

    Some(StaticRayHit {
        point,
        normal,
        fraction: flush_pc24(hit.fraction),
    })
}

fn triangle_plane_outward_normal(
    collision: &GameCollision,
    target: SessionLineHitTarget,
) -> Option<[f32; 3]> {
    let index = match target {
        SessionLineHitTarget::Static(PrimitiveId {
            kind: PrimitiveKind::Triangle,
            index,
        }) => index,
        _ => return None,
    };
    let level = collision.level()?;
    let plane = level.triangle_plane(index)?;
    // Stored KLZ triangle planes point inward; outward normal is `-plane[0..3]`.
    normalize3([-plane[0], -plane[1], -plane[2]])
}

fn query_ground_height_opt(collision: &GameCollision, x: f32, ref_y: f32, z: f32) -> Option<f32> {
    let origin = [
        flush_pc24(x),
        flush_pc24(ref_y + GROUND_RAY_UP_M),
        flush_pc24(z),
    ];
    let delta = [0.0, -GROUND_RAY_SPAN_M, 0.0];
    let hit = raycast_static_hit(collision, origin, delta)?;
    if hit.point[1].is_finite() {
        Some(flush_pc24(hit.point[1]))
    } else {
        None
    }
}

fn is_steep_wall(normal: [f32; 3]) -> bool {
    normal[1].abs() < WALL_NORMAL_MAX_ABS_Y
}

fn project_onto_wall_tangent(disp_xz: [f32; 2], wall_normal_xz: [f32; 2]) -> [f32; 2] {
    let into_wall = dot2(disp_xz, wall_normal_xz);
    if into_wall < 0.0 {
        [
            flush_pc24(disp_xz[0] - wall_normal_xz[0] * into_wall),
            flush_pc24(disp_xz[1] - wall_normal_xz[1] * into_wall),
        ]
    } else {
        [flush_pc24(disp_xz[0]), flush_pc24(disp_xz[1])]
    }
}

// ============================================================================
// On-foot horizontal wall collision, sliding & step-height guard
// ============================================================================

fn consider_circle_wall_hit(
    best: &mut Option<WallSweepHit>,
    start_xz: [f32; 2],
    move_dir: [f32; 2],
    disp_len: f32,
    radius_with_skin: f32,
    hit: StaticRayHit,
) {
    if !is_steep_wall(hit.normal) {
        return;
    }
    let Some(normal_xz) = normalize2([hit.normal[0], hit.normal[2]]) else {
        return;
    };
    let approach_rate = -dot2(move_dir, normal_xz);
    if approach_rate <= 1e-4 {
        return;
    }
    let to_start = [start_xz[0] - hit.point[0], start_xz[1] - hit.point[2]];
    let signed_dist = dot2(to_start, normal_xz);
    let safe_dist = ((signed_dist - radius_with_skin) / approach_rate).clamp(0.0, disp_len);
    if safe_dist < disp_len - 1e-4 {
        let replace = match best {
            Some(prev) => safe_dist < prev.safe_dist,
            None => true,
        };
        if replace {
            *best = Some(WallSweepHit {
                safe_dist: flush_pc24(safe_dist),
                normal_3d: hit.normal,
                normal_xz,
                hit_point: hit.point,
            });
        }
    }
}

fn sweep_on_foot_segment(
    collision: &GameCollision,
    start: [f32; 3],
    disp_xz: [f32; 2],
    radius_m: f32,
    reject_mask: u32,
) -> Option<WallSweepHit> {
    let cast = |origin, delta| raycast_static_filtered(collision, origin, delta, reject_mask);
    let disp_len = (disp_xz[0] * disp_xz[0] + disp_xz[1] * disp_xz[1]).sqrt();
    if !disp_len.is_finite() || disp_len < 1e-5 {
        return None;
    }
    let move_dir = [disp_xz[0] / disp_len, disp_xz[1] / disp_len];
    let right = [move_dir[1], -move_dir[0]];
    let start_xz = [start[0], start[2]];
    let radius_with_skin = radius_m + FOOT_SKIN_WIDTH_M;
    let shoulder = radius_m * 0.72;
    let forward_cap = (radius_m * radius_m - shoulder * shoulder).max(0.0).sqrt();
    let center_ray_len = disp_len + radius_with_skin;
    let shoulder_ray_len = disp_len + forward_cap + FOOT_SKIN_WIDTH_M;

    let mut best: Option<WallSweepHit> = None;

    for &height in &FOOT_RAY_HEIGHTS_M {
        let ray_y = flush_pc24(start[1] + height);

        // 1. Center forward sweep.
        if let Some(hit) = cast(
            [start[0], ray_y, start[2]],
            [
                move_dir[0] * center_ray_len,
                0.0,
                move_dir[1] * center_ray_len,
            ],
        ) {
            consider_circle_wall_hit(
                &mut best,
                start_xz,
                move_dir,
                disp_len,
                radius_with_skin,
                hit,
            );
        }

        // 2. Left & right shoulder lateral probe + parallel forward sweep + angled whisker.
        for &side in &[-1.0_f32, 1.0_f32] {
            let lat_dx = right[0] * (side * radius_with_skin);
            let lat_dz = right[1] * (side * radius_with_skin);
            let lateral_hit = cast([start[0], ray_y, start[2]], [lat_dx, 0.0, lat_dz]);
            let shoulder_blocked = if let Some(hit) = lateral_hit {
                consider_circle_wall_hit(
                    &mut best,
                    start_xz,
                    move_dir,
                    disp_len,
                    radius_with_skin,
                    hit,
                );
                hit.fraction * radius_with_skin < shoulder
            } else {
                false
            };

            if !shoulder_blocked {
                let sh_x = start[0] + right[0] * (side * shoulder);
                let sh_z = start[2] + right[1] * (side * shoulder);
                if let Some(hit) = cast(
                    [sh_x, ray_y, sh_z],
                    [
                        move_dir[0] * shoulder_ray_len,
                        0.0,
                        move_dir[1] * shoulder_ray_len,
                    ],
                ) {
                    consider_circle_wall_hit(
                        &mut best,
                        start_xz,
                        move_dir,
                        disp_len,
                        radius_with_skin,
                        hit,
                    );
                }
            }

            // Angled whisker from center toward target + lateral shoulder so
            // single-sided walls at glancing angles are always struck from outside.
            let whisk_dx =
                disp_xz[0] + move_dir[0] * radius_with_skin + right[0] * (side * radius_with_skin);
            let whisk_dz =
                disp_xz[1] + move_dir[1] * radius_with_skin + right[1] * (side * radius_with_skin);
            if let Some(hit) = cast([start[0], ray_y, start[2]], [whisk_dx, 0.0, whisk_dz]) {
                consider_circle_wall_hit(
                    &mut best,
                    start_xz,
                    move_dir,
                    disp_len,
                    radius_with_skin,
                    hit,
                );
            }
        }
    }

    best
}

fn accept_foot_ground(collision: &GameCollision, x: f32, base_y: f32, z: f32) -> Result<f32, ()> {
    match query_ground_height_opt(collision, x, base_y, z) {
        Some(ground_y) => {
            if ground_y - base_y > MAX_FOOT_STEP_HEIGHT_M {
                Err(())
            } else {
                Ok(ground_y)
            }
        }
        None => Ok(base_y),
    }
}

/// Resolve an on-foot horizontal movement step from `cur_pos` toward `desired_pos`
/// with collision radius `radius_m` (typically [`PLAYER_COLLISION_RADIUS_M`] = `0.42 m`).
///
/// Casts knee (`+0.55 m`) and torso (`+1.25 m`) center, shoulder, and whisker
/// sweeps against static level geometry, slides cleanly along steep walls
/// (`|normal.y| < 0.65`) with re-verification so Tommy never clips into
/// buildings or corners, and rejects vertical step jumps exceeding
/// [`MAX_FOOT_STEP_HEIGHT_M`] (`0.55 m`).
pub fn resolve_on_foot_move(
    collision: &GameCollision,
    cur_pos: [f32; 3],
    desired_pos: [f32; 3],
    radius_m: f32,
) -> OnFootCollisionResolution {
    resolve_human_move(collision, cur_pos, desired_pos, radius_m, true)
}

pub(super) fn resolve_human_move(
    collision: &GameCollision,
    cur_pos: [f32; 3],
    desired_pos: [f32; 3],
    radius_m: f32,
    is_player: bool,
) -> OnFootCollisionResolution {
    // mafia-re 2a0d9f5 game/actors/C_human.cpp:5324-5328. Apply the
    // horizontal movement filter to every probe, including the slide.
    // The host sweeps still have their own geometry and ground sampling.
    let reject_mask = crate::human_move_coll::test_move_coll_flags2(is_player);
    let cur = flush_vec3(cur_pos);
    let desired = flush_vec3(desired_pos);
    let radius = if radius_m.is_finite() && radius_m >= 0.05 {
        radius_m.min(2.0)
    } else {
        PLAYER_COLLISION_RADIUS_M
    };

    let disp_xz = [
        flush_pc24(desired[0] - cur[0]),
        flush_pc24(desired[2] - cur[2]),
    ];
    let disp_len = (disp_xz[0] * disp_xz[0] + disp_xz[1] * disp_xz[1]).sqrt();

    if !disp_len.is_finite() || disp_len < 1e-5 {
        let grounded_y = match accept_foot_ground(collision, cur[0], cur[1], cur[2]) {
            Ok(y) => y,
            Err(()) => cur[1],
        };
        return OnFootCollisionResolution {
            pos: [cur[0], flush_pc24(grounded_y), cur[2]],
            hit_wall: false,
            hit_step: false,
            wall_normal: None,
        };
    }

    let move_dir = [disp_xz[0] / disp_len, disp_xz[1] / disp_len];
    let mut hit_wall = false;
    let mut wall_normal = None;

    let (contact_xz, cand_xz) =
        if let Some(hit) = sweep_on_foot_segment(collision, cur, disp_xz, radius, reject_mask) {
            hit_wall = true;
            wall_normal = Some(hit.normal_3d);

            let contact = [
                flush_pc24(cur[0] + move_dir[0] * hit.safe_dist),
                flush_pc24(cur[2] + move_dir[1] * hit.safe_dist),
            ];
            let rem = [
                flush_pc24(desired[0] - contact[0]),
                flush_pc24(desired[2] - contact[1]),
            ];
            let slide = project_onto_wall_tangent(rem, hit.normal_xz);
            let slide_len = (slide[0] * slide[0] + slide[1] * slide[1]).sqrt();

            if slide_len > 1e-4 {
                let contact_pos = [contact[0], cur[1], contact[1]];
                let final_xz = if let Some(slide_hit) =
                    sweep_on_foot_segment(collision, contact_pos, slide, radius, reject_mask)
                {
                    let slide_dir = [slide[0] / slide_len, slide[1] / slide_len];
                    [
                        flush_pc24(contact[0] + slide_dir[0] * slide_hit.safe_dist),
                        flush_pc24(contact[1] + slide_dir[1] * slide_hit.safe_dist),
                    ]
                } else {
                    [
                        flush_pc24(contact[0] + slide[0]),
                        flush_pc24(contact[1] + slide[1]),
                    ]
                };
                (contact, final_xz)
            } else {
                (contact, contact)
            }
        } else {
            ([cur[0], cur[2]], [desired[0], desired[2]])
        };

    // Enforce the on-foot vertical step-height guard (`<= MAX_FOOT_STEP_HEIGHT_M`).
    if let Ok(ground_y) = accept_foot_ground(collision, cand_xz[0], cur[1], cand_xz[1]) {
        return OnFootCollisionResolution {
            pos: flush_vec3([cand_xz[0], ground_y, cand_xz[1]]),
            hit_wall,
            hit_step: false,
            wall_normal,
        };
    }

    // If a slid destination hit an impassable ledge, try keeping the pre-slide contact point.
    if (contact_xz[0] - cand_xz[0]).abs() > 1e-4 || (contact_xz[1] - cand_xz[1]).abs() > 1e-4 {
        if let Ok(ground_y) = accept_foot_ground(collision, contact_xz[0], cur[1], contact_xz[1]) {
            return OnFootCollisionResolution {
                pos: flush_vec3([contact_xz[0], ground_y, contact_xz[1]]),
                hit_wall,
                hit_step: true,
                wall_normal,
            };
        }
    }

    let stay_y = match accept_foot_ground(collision, cur[0], cur[1], cur[2]) {
        Ok(y) => y,
        Err(()) => cur[1],
    };
    OnFootCollisionResolution {
        pos: flush_vec3([cur[0], stay_y, cur[2]]),
        hit_wall,
        hit_step: true,
        wall_normal,
    }
}

// ============================================================================
// Vehicle horizontal wall, high-curb & traffic-car collision response
// ============================================================================

fn obb_support_radius_xz(
    normal_xz: [f32; 2],
    fwd: [f32; 2],
    right: [f32; 2],
    half_length: f32,
    half_width: f32,
) -> f32 {
    dot2(normal_xz, fwd).abs() * half_length + dot2(normal_xz, right).abs() * half_width
}

#[allow(clippy::too_many_arguments)]
fn consider_vehicle_wall_hit(
    best: &mut Option<WallSweepHit>,
    start_xz: [f32; 2],
    move_dir: [f32; 2],
    disp_len: f32,
    fwd: [f32; 2],
    right: [f32; 2],
    half_length: f32,
    half_width: f32,
    hit: StaticRayHit,
) {
    if !is_steep_wall(hit.normal) {
        return;
    }
    let Some(normal_xz) = normalize2([hit.normal[0], hit.normal[2]]) else {
        return;
    };
    let approach_rate = -dot2(move_dir, normal_xz);
    if approach_rate <= 1e-4 {
        return;
    }
    let support = obb_support_radius_xz(normal_xz, fwd, right, half_length, half_width)
        + VEHICLE_SKIN_WIDTH_M;
    let to_start = [start_xz[0] - hit.point[0], start_xz[1] - hit.point[2]];
    let signed_dist = dot2(to_start, normal_xz);
    let safe_dist = ((signed_dist - support) / approach_rate).clamp(0.0, disp_len);
    if safe_dist < disp_len - 1e-4 {
        let replace = match best {
            Some(prev) => safe_dist < prev.safe_dist,
            None => true,
        };
        if replace {
            *best = Some(WallSweepHit {
                safe_dist: flush_pc24(safe_dist),
                normal_3d: hit.normal,
                normal_xz,
                hit_point: hit.point,
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn sweep_vehicle_static_walls(
    collision: &GameCollision,
    start: [f32; 3],
    disp_xz: [f32; 2],
    fwd: [f32; 2],
    right: [f32; 2],
    half_width: f32,
    half_length: f32,
) -> Option<WallSweepHit> {
    let disp_len = (disp_xz[0] * disp_xz[0] + disp_xz[1] * disp_xz[1]).sqrt();
    if !disp_len.is_finite() || disp_len < 1e-5 {
        return None;
    }
    let move_dir = [disp_xz[0] / disp_len, disp_xz[1] / disp_len];
    let start_xz = [start[0], start[2]];
    let travel_sign = if dot2(move_dir, fwd) < 0.0 { -1.0 } else { 1.0 };
    let reach_l = half_length + VEHICLE_SKIN_WIDTH_M;
    let reach_w = half_width + VEHICLE_SKIN_WIDTH_M;
    let forward_ray_len = disp_len + reach_l;
    let bumper_lat = half_width * 0.78;

    let mut best: Option<WallSweepHit> = None;

    for &height in &VEHICLE_RAY_HEIGHTS_M {
        let ray_y = flush_pc24(start[1] + height);

        // 1. Center spine sweep along displacement direction.
        if let Some(hit) = raycast_static_hit(
            collision,
            [start[0], ray_y, start[2]],
            [
                move_dir[0] * forward_ray_len,
                0.0,
                move_dir[1] * forward_ray_len,
            ],
        ) {
            consider_vehicle_wall_hit(
                &mut best,
                start_xz,
                move_dir,
                disp_len,
                fwd,
                right,
                half_length,
                half_width,
                hit,
            );
        }

        for &side in &[-1.0_f32, 1.0_f32] {
            // 2. Leading-corner diagonal sweep from center (always outside walls).
            let corner_dx =
                disp_xz[0] + fwd[0] * (travel_sign * reach_l) + right[0] * (side * reach_w);
            let corner_dz =
                disp_xz[1] + fwd[1] * (travel_sign * reach_l) + right[1] * (side * reach_w);
            if let Some(hit) = raycast_static_hit(
                collision,
                [start[0], ray_y, start[2]],
                [corner_dx, 0.0, corner_dz],
            ) {
                consider_vehicle_wall_hit(
                    &mut best,
                    start_xz,
                    move_dir,
                    disp_len,
                    fwd,
                    right,
                    half_length,
                    half_width,
                    hit,
                );
            }

            // 3. Mid-door lateral sweep from center toward target door edge.
            let door_dx = disp_xz[0] + right[0] * (side * reach_w);
            let door_dz = disp_xz[1] + right[1] * (side * reach_w);
            if let Some(hit) = raycast_static_hit(
                collision,
                [start[0], ray_y, start[2]],
                [door_dx, 0.0, door_dz],
            ) {
                consider_vehicle_wall_hit(
                    &mut best,
                    start_xz,
                    move_dir,
                    disp_len,
                    fwd,
                    right,
                    half_length,
                    half_width,
                    hit,
                );
            }

            // 4. Lateral clear check + bumper corner parallel forward sweep.
            let lat_dx = right[0] * (side * reach_w);
            let lat_dz = right[1] * (side * reach_w);
            let lateral_hit = raycast_static_hit(
                collision,
                [start[0], ray_y, start[2]],
                [lat_dx, 0.0, lat_dz],
            );
            let side_blocked = if let Some(hit) = lateral_hit {
                consider_vehicle_wall_hit(
                    &mut best,
                    start_xz,
                    move_dir,
                    disp_len,
                    fwd,
                    right,
                    half_length,
                    half_width,
                    hit,
                );
                hit.fraction * reach_w < bumper_lat
            } else {
                false
            };

            if !side_blocked {
                let bx = start[0] + right[0] * (side * bumper_lat);
                let bz = start[2] + right[1] * (side * bumper_lat);
                if let Some(hit) = raycast_static_hit(
                    collision,
                    [bx, ray_y, bz],
                    [
                        move_dir[0] * forward_ray_len,
                        0.0,
                        move_dir[1] * forward_ray_len,
                    ],
                ) {
                    consider_vehicle_wall_hit(
                        &mut best,
                        start_xz,
                        move_dir,
                        disp_len,
                        fwd,
                        right,
                        half_length,
                        half_width,
                        hit,
                    );
                }
            }
        }
    }

    best
}

fn ground_is_high_curb(collision: &GameCollision, x: f32, base_y: f32, z: f32) -> (bool, f32) {
    match query_ground_height_opt(collision, x, base_y, z) {
        Some(ground_y) => (ground_y - base_y > MAX_VEHICLE_CURB_STEP_M, ground_y),
        None => (false, base_y),
    }
}

/// Estimate the outward horizontal curb normal (pointing back from the raised
/// sidewalk toward the lower road) by sampling an 8-direction ring around the
/// curb crossing point.
fn estimate_curb_normal_xz(
    collision: &GameCollision,
    probe_xz: [f32; 2],
    base_y: f32,
    fallback_neg_dir: [f32; 2],
) -> [f32; 2] {
    const RING_RADIUS_M: f32 = 0.35;
    const DIAG: f32 = std::f32::consts::FRAC_1_SQRT_2;
    const OFFSETS: [[f32; 2]; 8] = [
        [1.0, 0.0],
        [-1.0, 0.0],
        [0.0, 1.0],
        [0.0, -1.0],
        [DIAG, DIAG],
        [DIAG, -DIAG],
        [-DIAG, DIAG],
        [-DIAG, -DIAG],
    ];

    let mut sum_x = 0.0_f32;
    let mut sum_z = 0.0_f32;
    for dir in OFFSETS {
        let sx = probe_xz[0] + dir[0] * RING_RADIUS_M;
        let sz = probe_xz[1] + dir[1] * RING_RADIUS_M;
        let (is_high, _) = ground_is_high_curb(collision, sx, base_y, sz);
        let weight = if is_high { -1.0 } else { 1.0 };
        sum_x += dir[0] * weight;
        sum_z += dir[1] * weight;
    }

    normalize2([sum_x, sum_z]).unwrap_or(fallback_neg_dir)
}

#[allow(clippy::too_many_arguments)]
fn resolve_vehicle_curb(
    collision: &GameCollision,
    cur: [f32; 3],
    cand_xz: [f32; 2],
    fwd: [f32; 2],
    right: [f32; 2],
    half_width: f32,
    half_length: f32,
) -> Option<([f32; 3], [f32; 2])> {
    let (is_curb, _) = ground_is_high_curb(collision, cand_xz[0], cur[1], cand_xz[1]);
    if !is_curb {
        return None;
    }

    // Binary-search along `cur -> cand` to find the furthest safe road point.
    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    let mut safe_y = cur[1];
    for _ in 0..5 {
        let mid = (lo + hi) * 0.5;
        let mx = cur[0] + (cand_xz[0] - cur[0]) * mid;
        let mz = cur[2] + (cand_xz[1] - cur[2]) * mid;
        let (mid_curb, mid_y) = ground_is_high_curb(collision, mx, cur[1], mz);
        if mid_curb {
            hi = mid;
        } else {
            lo = mid;
            safe_y = mid_y;
        }
    }

    let contact_xz = [
        flush_pc24(cur[0] + (cand_xz[0] - cur[0]) * lo),
        flush_pc24(cur[2] + (cand_xz[1] - cur[2]) * lo),
    ];
    let probe_t = (lo + 0.1).min(1.0);
    let probe_xz = [
        cur[0] + (cand_xz[0] - cur[0]) * probe_t,
        cur[2] + (cand_xz[1] - cur[2]) * probe_t,
    ];
    let fallback_normal =
        normalize2([cur[0] - cand_xz[0], cur[2] - cand_xz[1]]).unwrap_or([-fwd[0], -fwd[1]]);
    let curb_normal = estimate_curb_normal_xz(collision, probe_xz, cur[1], fallback_normal);

    // Project remaining displacement onto the curb tangent so cars slide along sidewalks.
    let rem = [
        flush_pc24(cand_xz[0] - contact_xz[0]),
        flush_pc24(cand_xz[1] - contact_xz[1]),
    ];
    let slide = project_onto_wall_tangent(rem, curb_normal);
    let slide_len = (slide[0] * slide[0] + slide[1] * slide[1]).sqrt();

    if slide_len > 1e-4 {
        let contact_pos = [contact_xz[0], safe_y, contact_xz[1]];
        let slid_xz = if let Some(wall_hit) = sweep_vehicle_static_walls(
            collision,
            contact_pos,
            slide,
            fwd,
            right,
            half_width,
            half_length,
        ) {
            let slide_dir = [slide[0] / slide_len, slide[1] / slide_len];
            [
                flush_pc24(contact_xz[0] + slide_dir[0] * wall_hit.safe_dist),
                flush_pc24(contact_xz[1] + slide_dir[1] * wall_hit.safe_dist),
            ]
        } else {
            [
                flush_pc24(contact_xz[0] + slide[0]),
                flush_pc24(contact_xz[1] + slide[1]),
            ]
        };

        let (slid_is_curb, slid_y) = ground_is_high_curb(collision, slid_xz[0], cur[1], slid_xz[1]);
        if !slid_is_curb {
            return Some((flush_vec3([slid_xz[0], slid_y, slid_xz[1]]), curb_normal));
        }
    }

    Some((
        flush_vec3([contact_xz[0], safe_y, contact_xz[1]]),
        curb_normal,
    ))
}

#[allow(clippy::too_many_arguments)]
fn test_obb_overlap_2d(
    center_a: [f32; 2],
    u_a: [f32; 2],
    v_a: [f32; 2],
    half_l_a: f32,
    half_w_a: f32,
    center_b: [f32; 2],
    u_b: [f32; 2],
    v_b: [f32; 2],
    half_l_b: f32,
    half_w_b: f32,
    fallback_sep_dir: [f32; 2],
) -> Option<([f32; 2], f32)> {
    let d = [center_a[0] - center_b[0], center_a[1] - center_b[1]];
    let r_a = (half_l_a * half_l_a + half_w_a * half_w_a).sqrt();
    let r_b = (half_l_b * half_l_b + half_w_b * half_w_b).sqrt();
    let max_r = r_a + r_b + 0.05;
    if d[0] * d[0] + d[1] * d[1] >= max_r * max_r {
        return None;
    }

    let axes = [u_a, v_a, u_b, v_b];
    let mut min_overlap = f32::INFINITY;
    let mut best_axis = fallback_sep_dir;

    for axis in axes {
        let proj_d = dot2(d, axis);
        let ext_a = dot2(u_a, axis).abs() * half_l_a + dot2(v_a, axis).abs() * half_w_a;
        let ext_b = dot2(u_b, axis).abs() * half_l_b + dot2(v_b, axis).abs() * half_w_b;
        let overlap = (ext_a + ext_b) - proj_d.abs();
        if overlap <= 0.0 {
            return None;
        }
        if overlap < min_overlap {
            min_overlap = overlap;
            if proj_d.abs() < 1e-6 {
                best_axis = if dot2(axis, fallback_sep_dir) >= 0.0 {
                    axis
                } else {
                    [flush_pc24(-axis[0]), flush_pc24(-axis[1])]
                };
            } else if proj_d > 0.0 {
                best_axis = axis;
            } else {
                best_axis = [flush_pc24(-axis[0]), flush_pc24(-axis[1])];
            }
        }
    }

    Some((best_axis, flush_pc24(min_overlap)))
}

/// Live OBB inputs shared by traffic, racers and stationary obstacles.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MovingCar {
    pub frame: FrameKey,
    pub car_actor: Option<ActorReferenceId>,
    pub pos: [f32; 3],
    pub dir: [f32; 3],
    pub speed_mps: f32,
}

impl From<&ActiveTrafficCarState> for MovingCar {
    fn from(car: &ActiveTrafficCarState) -> Self {
        Self {
            frame: car.frame,
            car_actor: car.car_actor,
            pos: car.pos,
            dir: car.dir,
            speed_mps: car.speed_mps,
        }
    }
}

/// Drivers following a path can only slow along that path. The freely
/// steered chassis can exchange an impulse in any direction and must also
/// stay outside the other hulls contacted in the same sweep.
pub(super) enum ContactSweep {
    Path,
    Free(Vec<ContactPlane>),
}

pub(super) struct ContactPlane {
    frame: Option<FrameKey>,
    normal: [f32; 2],
    speed: f32,
}

impl ContactSweep {
    fn prefers(&self, loss: f32, closing: f32, prior: f32, prior_closing: f32) -> bool {
        match self {
            Self::Path => (loss, closing) > (prior, prior_closing),
            Self::Free(_) => (closing, loss) > (prior_closing, prior),
        }
    }

    fn static_plane(&mut self, normal: [f32; 2]) {
        if let Self::Free(planes) = self {
            planes.push(ContactPlane {
                frame: None,
                normal,
                speed: 0.,
            });
        }
    }

    /// The loudest impact can be another vehicle. Keep wall and curb
    /// response tied to the actual static surface throughout the sweep.
    pub(super) fn static_impact(&self, velocity: [f32; 2]) -> Option<([f32; 2], f32)> {
        let Self::Free(planes) = self else {
            return None;
        };
        planes
            .iter()
            .filter(|plane| plane.frame.is_none())
            .map(|plane| (plane.normal, (-dot2(velocity, plane.normal)).max(0.)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
    }

    pub(super) fn update_lane(&mut self, car: &ActiveTrafficCarState) {
        let Self::Free(planes) = self else { return };
        let axis = normalize2([car.dir[0], car.dir[2]]).unwrap_or([0., 1.]);
        for plane in planes.iter_mut().filter(|p| p.frame == Some(car.frame)) {
            plane.speed = car.speed_mps * dot2(axis, plane.normal);
        }
    }

    /// Keep a single restitution/damage owner. Other contacts only remove
    /// residual inward motion. Revisit oblique planes after each projection.
    pub(super) fn separate(&self, yaw: f32, speed: &mut f32, slip: &mut f32) {
        let Self::Free(planes) = self else { return };
        let (forward, right) = forward_and_right_from_yaw(yaw);
        for _ in 0..4 {
            let mut corrected = false;
            for plane in planes {
                let nf = dot2(plane.normal, forward);
                let nr = dot2(plane.normal, right);
                let closing = plane.speed - *speed * nf - *slip * nr;
                if closing > 1e-5 {
                    *speed = (*speed + closing * nf).clamp(-60., 90.);
                    *slip = (*slip + closing * nr).clamp(-35., 35.);
                    corrected = true;
                }
            }
            if !corrected {
                break;
            }
        }
    }
}

/// Path-following racers keep their wheels on the circuit. They use the
/// same hulls, identity exclusions and relative impulse as a free driver,
/// but shorten their move along the path instead of applying a world push.
pub(super) fn racing_car_contact(mover: MovingCar, cars: &[MovingCar]) -> Option<VehicleContact> {
    let fwd = normalize2([mover.dir[0], mover.dir[2]])?;
    resolve_traffic_car_collisions(
        mover.pos,
        fwd,
        [fwd[1], -fwd[0]],
        mover.speed_mps,
        0.0,
        VEHICLE_DEFAULT_HALF_WIDTH_M,
        VEHICLE_DEFAULT_HALF_LENGTH_M,
        cars.iter().copied(),
        mover.car_actor,
        Some(mover.frame),
        &mut ContactSweep::Path,
    )
    .map(|hit| hit.contact)
}

#[allow(clippy::too_many_arguments)]
fn resolve_traffic_car_collisions(
    cand_pos: [f32; 3],
    fwd: [f32; 2],
    right: [f32; 2],
    speed_mps: f32,
    lateral_mps: f32,
    half_width: f32,
    half_length: f32,
    traffic_cars: impl Iterator<Item = MovingCar>,
    player_car_actor: Option<ActorReferenceId>,
    player_car_frame: Option<FrameKey>,
    sweep: &mut ContactSweep,
) -> Option<TrafficSeparation> {
    let travel_dir = if speed_mps < 0.0 {
        [flush_pc24(-fwd[0]), flush_pc24(-fwd[1])]
    } else {
        fwd
    };
    let fallback_sep = [flush_pc24(-travel_dir[0]), flush_pc24(-travel_dir[1])];
    let player_vel = [
        flush_pc24(fwd[0] * speed_mps + right[0] * lateral_mps),
        flush_pc24(fwd[1] * speed_mps + right[1] * lateral_mps),
    ];

    let mut pos_xz = [cand_pos[0], cand_pos[2]];
    let mut contact: Option<VehicleContact> = None;
    let mut contact_normal = fallback_sep;
    let mut contact_closing = 0.0;
    let mut longitudinal_loss = 0.0_f32;
    let mut max_closing = 0.0_f32;
    let mut best_normal_xz = fallback_sep;
    let mut best_point_xz = pos_xz;

    for traffic in traffic_cars {
        if let Some(pframe) = player_car_frame {
            if traffic.frame == pframe {
                continue;
            }
        }
        if let Some(pactor) = player_car_actor {
            if traffic.car_actor == Some(pactor) {
                continue;
            }
        }
        if !traffic.pos[0].is_finite() || !traffic.pos[1].is_finite() || !traffic.pos[2].is_finite()
        {
            continue;
        }
        if (traffic.pos[1] - cand_pos[1]).abs() > TRAFFIC_VERTICAL_TOLERANCE_M {
            continue;
        }

        let u_b = normalize2([traffic.dir[0], traffic.dir[2]]).unwrap_or([0.0, 1.0]);
        let v_b = [u_b[1], flush_pc24(-u_b[0])];
        let center_b = [flush_pc24(traffic.pos[0]), flush_pc24(traffic.pos[2])];

        if let Some((sep_normal, overlap)) = test_obb_overlap_2d(
            pos_xz,
            fwd,
            right,
            half_length,
            half_width,
            center_b,
            u_b,
            v_b,
            TRAFFIC_CAR_HALF_LENGTH_M,
            TRAFFIC_CAR_HALF_WIDTH_M,
            fallback_sep,
        ) {
            let push = overlap + VEHICLE_SKIN_WIDTH_M;
            pos_xz[0] = flush_pc24(pos_xz[0] + sep_normal[0] * push);
            pos_xz[1] = flush_pc24(pos_xz[1] + sep_normal[1] * push);

            let t_speed = if traffic.speed_mps.is_finite() {
                traffic.speed_mps
            } else {
                0.0
            };
            let traffic_vel = [flush_pc24(u_b[0] * t_speed), flush_pc24(u_b[1] * t_speed)];
            let rel_vel = [
                flush_pc24(player_vel[0] - traffic_vel[0]),
                flush_pc24(player_vel[1] - traffic_vel[1]),
            ];
            let head_on = (-dot2(travel_dir, sep_normal)).clamp(0.0, 1.0);
            let normal_closing = (-dot2(rel_vel, sep_normal)).max(0.0);
            // A car ahead is moving too. Remove only the component that
            // closes the gap. A shared cruising speed must not be treated
            // as an impact with a stationary wall, even in a tight bend.
            let loss = (normal_closing * head_on).min(speed_mps.abs());
            // Tangential rubbing can produce sparks without braking the car.
            let rubbing = (rel_vel[0].abs() + rel_vel[1].abs()) * 0.1 * (1.0 - head_on);
            let closing = normal_closing.max(rubbing);
            let support = obb_support_radius_xz(sep_normal, fwd, right, half_length, half_width);
            let point = flush_vec3([
                pos_xz[0] - sep_normal[0] * support,
                cand_pos[1] + 0.60,
                pos_xz[1] - sep_normal[1] * support,
            ]);
            // A glancing scrape may supply the loudest effect, but cannot
            // transfer another car's impulse to the wrong frame.
            longitudinal_loss = longitudinal_loss.max(loss);
            if let ContactSweep::Free(planes) = sweep {
                planes.push(ContactPlane {
                    frame: Some(traffic.frame),
                    normal: sep_normal,
                    speed: dot2(traffic_vel, sep_normal),
                });
            }
            if contact.is_none_or(|hit| {
                sweep.prefers(loss, normal_closing, hit.speed_loss_mps, contact_closing)
            }) {
                contact_normal = sep_normal;
                contact_closing = normal_closing;
                contact = Some(VehicleContact {
                    frame: traffic.frame,
                    point,
                    speed_loss_mps: flush_pc24(loss),
                });
            }
            if closing >= max_closing {
                max_closing = closing;
                best_normal_xz = sep_normal;
                best_point_xz = [point[0], point[2]];
            }
        }
    }

    Some(TrafficSeparation {
        push_xz: [
            flush_pc24(pos_xz[0] - cand_pos[0]),
            flush_pc24(pos_xz[1] - cand_pos[2]),
        ],
        closing_speed_mps: flush_pc24(max_closing),
        contact: contact?,
        contact_normal,
        contact_closing,
        longitudinal_loss,
        impact_normal_xz: best_normal_xz,
        impact_point_xz: best_point_xz,
    })
}

fn adjust_vehicle_speed(speed_mps: f32, head_on: f32) -> f32 {
    let speed = flush_pc24(speed_mps);
    let abs_speed = speed.abs();
    if abs_speed < 1e-4 {
        return 0.0;
    }
    let h = head_on.clamp(0.0, 1.0);
    if h >= VEHICLE_HEAD_ON_STOP_THRESHOLD {
        // Head-on impact: stop cleanly at city speeds, add a small damped bumper
        // rebound on high-speed crashes.
        if abs_speed > VEHICLE_REBOUND_THRESHOLD_MPS {
            let rebound =
                ((abs_speed - VEHICLE_REBOUND_THRESHOLD_MPS) * 0.15).min(VEHICLE_MAX_REBOUND_MPS);
            return flush_pc24(-speed.signum() * rebound);
        }
        return 0.0;
    }
    // Glancing wall/curb/traffic scrape: project speed onto tangent with mild
    // angle-proportional scrape friction.
    let tangential = (1.0 - h * h).max(0.0).sqrt();
    let friction = 1.0 - 0.25 * h;
    flush_pc24(speed * tangential * friction)
}

/// Resolve a driven vehicle's horizontal step from `cur_pos` toward `desired_pos`
/// against static level walls, high sidewalks/curbs (`> 0.28 m`), and active
/// city traffic cars.
///
/// - Casts bumper (`+0.45 m`) and door (`+0.95 m`) multi-ray sweeps against
///   static level geometry (`GameCollision::test_line_v`), sliding cleanly
///   along glancing walls.
/// - Rejects ground step jumps exceeding [`MAX_VEHICLE_CURB_STEP_M`] (`0.28 m`),
///   projecting residual motion along the sidewalk curb tangent while allowing
///   gentle road slopes (`<= 0.28 m`).
/// - Separates horizontally via 2D OBB SAT against active `traffic_cars`
///   (skipping `player_car_actor` / `player_car_frame`).
/// - Projects longitudinal speed onto the glancing tangent with angle-proportional
///   damping, clean head-on stops/rebounds, and normalized `impact_intensity`
///   in `[0.0, 1.0]`.
#[allow(clippy::too_many_arguments)]
pub fn resolve_vehicle_move(
    collision: &GameCollision,
    cur_pos: [f32; 3],
    desired_pos: [f32; 3],
    yaw_rad: f32,
    speed_mps: f32,
    half_width_m: f32,
    half_length_m: f32,
    traffic_cars: &[ActiveTrafficCarState],
    player_car_actor: Option<ActorReferenceId>,
    player_car_frame: Option<FrameKey>,
) -> VehicleCollisionResolution {
    resolve_vehicle_move_against(
        collision,
        cur_pos,
        desired_pos,
        yaw_rad,
        speed_mps,
        0.0,
        half_width_m,
        half_length_m,
        traffic_cars.iter().map(MovingCar::from),
        player_car_actor,
        player_car_frame,
        &mut ContactSweep::Free(Vec::new()),
    )
}

#[allow(clippy::too_many_arguments)]
fn resolve_vehicle_move_against(
    collision: &GameCollision,
    cur_pos: [f32; 3],
    desired_pos: [f32; 3],
    yaw_rad: f32,
    speed_mps: f32,
    lateral_mps: f32,
    half_width_m: f32,
    half_length_m: f32,
    traffic_cars: impl Iterator<Item = MovingCar> + Clone,
    player_car_actor: Option<ActorReferenceId>,
    player_car_frame: Option<FrameKey>,
    sweep: &mut ContactSweep,
) -> VehicleCollisionResolution {
    let cur = flush_vec3(cur_pos);
    let desired = flush_vec3(desired_pos);
    let speed = flush_pc24(speed_mps);
    let dx = desired[0] - cur[0];
    let dz = desired[2] - cur[2];
    let steps = (((dx * dx + dz * dz).sqrt() / VEHICLE_SUBSTEP_M).ceil() as usize)
        .clamp(1, MAX_VEHICLE_SUBSTEPS);
    let mut result = VehicleCollisionResolution {
        pos: cur,
        adjusted_speed_mps: speed,
        ..Default::default()
    };
    for i in 1..=steps {
        // Use the original endpoint on an unobstructed path. After a
        // glancing hit keep only the remaining per-step displacement.
        let next = if result.hit_wall || result.hit_curb || result.hit_traffic {
            [
                result.pos[0] + dx / steps as f32,
                result.pos[1],
                result.pos[2] + dz / steps as f32,
            ]
        } else if i == steps {
            desired
        } else {
            let t = i as f32 / steps as f32;
            [cur[0] + dx * t, result.pos[1], cur[2] + dz * t]
        };
        let step = resolve_vehicle_substep(
            collision,
            result.pos,
            flush_vec3(next),
            yaw_rad,
            speed,
            lateral_mps,
            half_width_m,
            half_length_m,
            traffic_cars.clone(),
            player_car_actor,
            player_car_frame,
            sweep,
        );
        if steps == 1 {
            return step;
        }
        result.pos = step.pos;
        if !step.hit_wall && !step.hit_curb && !step.hit_traffic {
            continue;
        }
        result.hit_wall |= step.hit_wall;
        result.hit_curb |= step.hit_curb;
        result.hit_traffic |= step.hit_traffic;
        if let Some(contact) = step.vehicle_contact {
            if result.vehicle_contact.is_none_or(|prior| {
                sweep.prefers(
                    contact.speed_loss_mps,
                    step.vehicle_closing_mps,
                    prior.speed_loss_mps,
                    result.vehicle_closing_mps,
                )
            }) {
                result.vehicle_contact = Some(contact);
                result.vehicle_normal_xz = step.vehicle_normal_xz;
                result.vehicle_closing_mps = step.vehicle_closing_mps;
            }
        }
        if step.impact_intensity >= result.impact_intensity {
            result.impact_intensity = step.impact_intensity;
            result.impact_normal_xz = step.impact_normal_xz;
            result.impact_point = step.impact_point;
        }
        // The substeps sample one movement. Do not multiply damping each
        // time the same wall is sampled, or advance through a stopped car.
        if step.adjusted_speed_mps * speed.signum() <= result.adjusted_speed_mps.abs() {
            result.adjusted_speed_mps = step.adjusted_speed_mps;
        }
        // A purely lateral separation leaves the rest of the forward
        // motion available. A closing bumper contact blocks that path.
        if (step.hit_traffic && step.adjusted_speed_mps.abs() < speed.abs())
            || step.adjusted_speed_mps * speed <= 0.0
        {
            break;
        }
    }
    result
}

#[allow(clippy::too_many_arguments)]
fn resolve_vehicle_substep(
    collision: &GameCollision,
    cur: [f32; 3],
    desired: [f32; 3],
    yaw_rad: f32,
    speed: f32,
    lateral_mps: f32,
    half_width_m: f32,
    half_length_m: f32,
    traffic_cars: impl Iterator<Item = MovingCar> + Clone,
    player_car_actor: Option<ActorReferenceId>,
    player_car_frame: Option<FrameKey>,
    sweep: &mut ContactSweep,
) -> VehicleCollisionResolution {
    let half_w = if half_width_m.is_finite() && half_width_m >= 0.2 {
        half_width_m.min(4.0)
    } else {
        VEHICLE_DEFAULT_HALF_WIDTH_M
    };
    let half_l = if half_length_m.is_finite() && half_length_m >= 0.4 {
        half_length_m.min(8.0)
    } else {
        VEHICLE_DEFAULT_HALF_LENGTH_M
    };

    let (fwd, right) = forward_and_right_from_yaw(yaw_rad);
    let travel_dir = if speed < 0.0 {
        [flush_pc24(-fwd[0]), flush_pc24(-fwd[1])]
    } else {
        fwd
    };

    let disp_xz = [
        flush_pc24(desired[0] - cur[0]),
        flush_pc24(desired[2] - cur[2]),
    ];
    let disp_len = (disp_xz[0] * disp_xz[0] + disp_xz[1] * disp_xz[1]).sqrt();

    let mut hit_wall = false;
    let mut hit_curb = false;
    let mut vehicle_contact = None;
    let mut max_head_on = 0.0_f32;
    let mut vehicle_normal_xz = None;
    let mut vehicle_closing_mps = 0.;
    let mut traffic_speed_loss = 0.0_f32;
    let velocity = [
        fwd[0] * speed + right[0] * lateral_mps,
        fwd[1] * speed + right[1] * lateral_mps,
    ];
    let mut max_closing_speed = 0.0_f32;
    let mut best_impact_normal_xz: Option<[f32; 2]> = None;
    let mut best_impact_point: Option<[f32; 3]> = None;

    // 1. Static level wall sweep + tangent slide & re-verification.
    let mut cand_xz = [desired[0], desired[2]];
    if disp_len >= 1e-5 {
        let move_dir = [disp_xz[0] / disp_len, disp_xz[1] / disp_len];
        if let Some(wall_hit) =
            sweep_vehicle_static_walls(collision, cur, disp_xz, fwd, right, half_w, half_l)
        {
            hit_wall = true;
            sweep.static_plane(wall_hit.normal_xz);
            let wall_head_on = (-dot2(travel_dir, wall_hit.normal_xz)).clamp(0.0, 1.0);
            if wall_head_on > max_head_on {
                max_head_on = wall_head_on;
            }
            let wall_closing = (-dot2(velocity, wall_hit.normal_xz)).max(speed.abs() * 0.15);
            if best_impact_normal_xz.is_none() || wall_closing >= max_closing_speed {
                max_closing_speed = wall_closing;
                best_impact_normal_xz = Some(wall_hit.normal_xz);
                best_impact_point = Some(wall_hit.hit_point);
            }

            let contact = [
                flush_pc24(cur[0] + move_dir[0] * wall_hit.safe_dist),
                flush_pc24(cur[2] + move_dir[1] * wall_hit.safe_dist),
            ];
            let rem = [
                flush_pc24(desired[0] - contact[0]),
                flush_pc24(desired[2] - contact[1]),
            ];
            let slide = project_onto_wall_tangent(rem, wall_hit.normal_xz);
            let slide_len = (slide[0] * slide[0] + slide[1] * slide[1]).sqrt();
            if slide_len > 1e-4 {
                let contact_pos = [contact[0], cur[1], contact[1]];
                cand_xz = if let Some(second_hit) = sweep_vehicle_static_walls(
                    collision,
                    contact_pos,
                    slide,
                    fwd,
                    right,
                    half_w,
                    half_l,
                ) {
                    sweep.static_plane(second_hit.normal_xz);
                    let slide_dir = [slide[0] / slide_len, slide[1] / slide_len];
                    let second_head_on = (-dot2(travel_dir, second_hit.normal_xz)).clamp(0.0, 1.0);
                    if second_head_on > max_head_on {
                        max_head_on = second_head_on;
                    }
                    let slide_velocity = project_onto_wall_tangent(velocity, wall_hit.normal_xz);
                    let second_closing = (-dot2(slide_velocity, second_hit.normal_xz)).max(0.0);
                    if second_closing >= max_closing_speed {
                        max_closing_speed = second_closing;
                        best_impact_normal_xz = Some(second_hit.normal_xz);
                        best_impact_point = Some(second_hit.hit_point);
                    }
                    [
                        flush_pc24(contact[0] + slide_dir[0] * second_hit.safe_dist),
                        flush_pc24(contact[1] + slide_dir[1] * second_hit.safe_dist),
                    ]
                } else {
                    [
                        flush_pc24(contact[0] + slide[0]),
                        flush_pc24(contact[1] + slide[1]),
                    ]
                };
            } else {
                cand_xz = contact;
            }
        }
    }

    // 2. High-curb check (`> MAX_VEHICLE_CURB_STEP_M`) with sidewalk tangent sliding.
    let mut cand_pos = if let Some((curb_pos, curb_normal)) =
        resolve_vehicle_curb(collision, cur, cand_xz, fwd, right, half_w, half_l)
    {
        hit_curb = true;
        sweep.static_plane(curb_normal);
        let curb_head_on = (-dot2(travel_dir, curb_normal)).clamp(0.0, 1.0);
        if curb_head_on > max_head_on {
            max_head_on = curb_head_on;
        }
        let curb_closing = speed.abs() * curb_head_on.max(0.15);
        if best_impact_normal_xz.is_none() || curb_closing >= max_closing_speed {
            max_closing_speed = curb_closing;
            best_impact_normal_xz = Some(curb_normal);
            let support = obb_support_radius_xz(curb_normal, fwd, right, half_l, half_w);
            best_impact_point = Some(flush_vec3([
                curb_pos[0] - curb_normal[0] * support,
                cur[1] + 0.25,
                curb_pos[2] - curb_normal[1] * support,
            ]));
        }
        curb_pos
    } else {
        let ground_y =
            query_ground_height_opt(collision, cand_xz[0], cur[1], cand_xz[1]).unwrap_or(cur[1]);
        flush_vec3([cand_xz[0], ground_y, cand_xz[1]])
    };

    // 3. Horizontal 2D OBB separation against active city traffic cars.
    // For unusually long single-frame steps, test midpoint first to prevent tunneling.
    let step_dx = cand_pos[0] - cur[0];
    let step_dz = cand_pos[2] - cur[2];
    let mut pushed_xz = [cand_pos[0], cand_pos[2]];
    if step_dx * step_dx + step_dz * step_dz > half_l * half_l {
        let mid_pos = flush_vec3([
            cur[0] + step_dx * 0.5,
            (cur[1] + cand_pos[1]) * 0.5,
            cur[2] + step_dz * 0.5,
        ]);
        if let Some(mid_sep) = resolve_traffic_car_collisions(
            mid_pos,
            fwd,
            right,
            speed,
            lateral_mps,
            half_w,
            half_l,
            traffic_cars.clone(),
            player_car_actor,
            player_car_frame,
            sweep,
        ) {
            vehicle_contact = Some(mid_sep.contact);
            vehicle_normal_xz = Some(mid_sep.contact_normal);
            vehicle_closing_mps = mid_sep.contact_closing;
            traffic_speed_loss = mid_sep.longitudinal_loss;
            pushed_xz = [
                flush_pc24(mid_pos[0] + mid_sep.push_xz[0]),
                flush_pc24(mid_pos[2] + mid_sep.push_xz[1]),
            ];
            cand_pos[0] = pushed_xz[0];
            cand_pos[2] = pushed_xz[1];
            if best_impact_normal_xz.is_none() || mid_sep.closing_speed_mps >= max_closing_speed {
                max_closing_speed = mid_sep.closing_speed_mps;
                best_impact_normal_xz = Some(mid_sep.impact_normal_xz);
                best_impact_point = Some(flush_vec3([
                    mid_sep.impact_point_xz[0],
                    cand_pos[1] + 0.60,
                    mid_sep.impact_point_xz[1],
                ]));
            }
        }
    }

    if let Some(sep) = resolve_traffic_car_collisions(
        cand_pos,
        fwd,
        right,
        speed,
        lateral_mps,
        half_w,
        half_l,
        traffic_cars,
        player_car_actor,
        player_car_frame,
        sweep,
    ) {
        traffic_speed_loss = traffic_speed_loss.max(sep.longitudinal_loss);
        if vehicle_contact.is_none_or(|hit| {
            sweep.prefers(
                sep.contact.speed_loss_mps,
                sep.contact_closing,
                hit.speed_loss_mps,
                vehicle_closing_mps,
            )
        }) {
            vehicle_contact = Some(sep.contact);
            vehicle_normal_xz = Some(sep.contact_normal);
            vehicle_closing_mps = sep.contact_closing;
        }
        pushed_xz = [
            flush_pc24(cand_pos[0] + sep.push_xz[0]),
            flush_pc24(cand_pos[2] + sep.push_xz[1]),
        ];
        if best_impact_normal_xz.is_none() || sep.closing_speed_mps >= max_closing_speed {
            max_closing_speed = sep.closing_speed_mps;
            best_impact_normal_xz = Some(sep.impact_normal_xz);
            best_impact_point = Some(flush_vec3([
                sep.impact_point_xz[0],
                cand_pos[1] + 0.60,
                sep.impact_point_xz[1],
            ]));
        }
    }

    let hit_traffic = vehicle_contact.is_some();
    if hit_traffic {
        // Re-verify that traffic separation (from midpoint or endpoint) never
        // shoves the player car through a static wall or clips into a high curb.
        let push_disp = [
            flush_pc24(pushed_xz[0] - cur[0]),
            flush_pc24(pushed_xz[1] - cur[2]),
        ];
        let push_len = (push_disp[0] * push_disp[0] + push_disp[1] * push_disp[1]).sqrt();
        let final_xz = if push_len >= 1e-5 {
            if let Some(wall_hit) =
                sweep_vehicle_static_walls(collision, cur, push_disp, fwd, right, half_w, half_l)
            {
                hit_wall = true;
                sweep.static_plane(wall_hit.normal_xz);
                let dir = [push_disp[0] / push_len, push_disp[1] / push_len];
                [
                    flush_pc24(cur[0] + dir[0] * wall_hit.safe_dist),
                    flush_pc24(cur[2] + dir[1] * wall_hit.safe_dist),
                ]
            } else {
                pushed_xz
            }
        } else {
            pushed_xz
        };
        if let Some((curb_pos, curb_normal)) =
            resolve_vehicle_curb(collision, cur, final_xz, fwd, right, half_w, half_l)
        {
            hit_curb = true;
            sweep.static_plane(curb_normal);
            let (still_curb, _) = ground_is_high_curb(collision, curb_pos[0], cur[1], curb_pos[2]);
            cand_pos = if still_curb { cur } else { curb_pos };
        } else {
            let ground_y = query_ground_height_opt(collision, final_xz[0], cur[1], final_xz[1])
                .unwrap_or(cur[1]);
            cand_pos = flush_vec3([final_xz[0], ground_y, final_xz[1]]);
        }
    }

    let any_hit = hit_wall || hit_curb || hit_traffic;
    let static_speed = if hit_wall || hit_curb {
        adjust_vehicle_speed(speed, max_head_on)
    } else {
        speed
    };
    let adjusted_speed_mps = if static_speed.signum() == speed.signum() {
        let available = (speed.abs() - traffic_speed_loss).max(0.0);
        flush_pc24(speed.signum() * static_speed.abs().min(available))
    } else {
        // Preserve the rebound already produced by a static wall.
        static_speed
    };
    let impact_intensity = if any_hit {
        flush_pc24((max_closing_speed / IMPACT_MAX_SPEED_MPS).clamp(0.0, 1.0))
    } else {
        0.0
    };

    VehicleCollisionResolution {
        pos: flush_vec3(cand_pos),
        adjusted_speed_mps,
        hit_wall,
        hit_curb,
        hit_traffic,
        vehicle_contact,
        vehicle_normal_xz,
        vehicle_closing_mps,
        lateral_loss_mps: 0.0,
        obstacle_closing_mps: 0.0,
        impact_intensity,
        impact_normal_xz: best_impact_normal_xz,
        impact_point: best_impact_point,
    }
}

// ============================================================================
// Dynamic tram/bridge OBB collision & mass-weighted PIT/T-bone impact impulse
// ============================================================================

/// Mafia LH 2D yaw torque cross product (`r × f` around `+Y` clockwise-right yaw):
/// positive pushes `+Z` front toward `+X` right (`+yaw`).
fn cross_yaw_2d(r: [f32; 2], f: [f32; 2]) -> f32 {
    flush_pc24(r[1] * f[0] - r[0] * f[1])
}

fn clamp_lever_arm_2d(r: [f32; 2], max_len: f32) -> [f32; 2] {
    let rx = flush_pc24(r[0]);
    let rz = flush_pc24(r[1]);
    let len_sq = rx * rx + rz * rz;
    if !len_sq.is_finite() || len_sq <= max_len * max_len {
        return [rx, rz];
    }
    let scale = max_len / len_sq.sqrt();
    [flush_pc24(rx * scale), flush_pc24(rz * scale)]
}

/// Compute mass-weighted rigid-body linear momentum conservation and off-center
/// yaw spin impulse (enabling PIT maneuvers, T-bone spins, physical side-swipes,
/// and immovable heavy tram/drawbridge collisions) for a horizontal 2D vehicle impact.
#[allow(clippy::too_many_arguments)]
pub fn compute_vehicle_impact_impulse(
    mover_pos: [f32; 2],
    mover_vel: [f32; 2],
    mover_mass_kg: f32,
    other: &DynamicObstacleObb,
    other_vel: [f32; 2],
    contact_point: [f32; 2],
    normal: [f32; 2],
) -> VehicleImpactImpulse {
    solve_impact(
        mover_pos,
        mover_vel,
        mover_mass_kg,
        other,
        other_vel,
        contact_point,
        normal,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
fn solve_impact(
    mover_pos: [f32; 2],
    mover_vel: [f32; 2],
    mover_mass_kg: f32,
    other: &DynamicObstacleObb,
    other_vel: [f32; 2],
    contact_point: [f32; 2],
    normal: [f32; 2],
    lane: Option<[f32; 2]>,
) -> VehicleImpactImpulse {
    let m_pos = [flush_pc24(mover_pos[0]), flush_pc24(mover_pos[1])];
    let m_vel = [flush_pc24(mover_vel[0]), flush_pc24(mover_vel[1])];
    let o_pos = [flush_pc24(other.center[0]), flush_pc24(other.center[2])];
    let o_vel = [flush_pc24(other_vel[0]), flush_pc24(other_vel[1])];
    let contact = [flush_pc24(contact_point[0]), flush_pc24(contact_point[1])];

    let Some(mut n) = normalize2(normal) else {
        return VehicleImpactImpulse {
            obstacle_id: other.id,
            ..Default::default()
        };
    };
    // Orient separation normal from `other` outward toward `mover` so both normal
    // conventions produce consistent approach detection and impulse signs.
    let center_delta = [
        flush_pc24(m_pos[0] - o_pos[0]),
        flush_pc24(m_pos[1] - o_pos[1]),
    ];
    if dot2(center_delta, n) < -1e-4 {
        n = [flush_pc24(-n[0]), flush_pc24(-n[1])];
    }

    let rel_vel = [
        flush_pc24(m_vel[0] - o_vel[0]),
        flush_pc24(m_vel[1] - o_vel[1]),
    ];
    let raw_closing = (-dot2(rel_vel, n)).max(0.0);
    if !raw_closing.is_finite() || raw_closing <= 1e-5 {
        return VehicleImpactImpulse {
            obstacle_id: other.id,
            ..Default::default()
        };
    }
    let closing_speed = raw_closing.min(MAX_IMPACT_CLOSING_SPEED_MPS);

    let m1 = if mover_mass_kg.is_finite() && mover_mass_kg > 0.0 {
        mover_mass_kg.clamp(150.0, 200_000.0)
    } else {
        1200.0
    };
    let inv_m1 = 1.0 / m1;
    // Standard sedan 2D yaw moment of inertia: I = m * (w^2 + l^2) / 12 = m * (hw^2 + hl^2) / 3.
    let i1 = m1
        * (VEHICLE_DEFAULT_HALF_WIDTH_M * VEHICLE_DEFAULT_HALF_WIDTH_M
            + VEHICLE_DEFAULT_HALF_LENGTH_M * VEHICLE_DEFAULT_HALF_LENGTH_M)
        / 3.0;
    let inv_i1 = 1.0 / i1.max(1.0);

    let ohx = if other.half_extents[0].is_finite() && other.half_extents[0] > 0.1 {
        other.half_extents[0].clamp(0.2, 12.0)
    } else {
        VEHICLE_DEFAULT_HALF_WIDTH_M
    };
    let ohz = if other.half_extents[2].is_finite() && other.half_extents[2] > 0.1 {
        other.half_extents[2].clamp(0.3, 25.0)
    } else {
        VEHICLE_DEFAULT_HALF_LENGTH_M
    };
    let max_r2 = (ohx.hypot(ohz) + 1.0).min(MAX_OTHER_LEVER_ARM_M);

    let (inv_m2, inv_i2, restitution) =
        if other.movable && other.mass_kg.is_finite() && other.mass_kg > 0.0 {
            let m2 = other.mass_kg.clamp(150.0, 200_000.0);
            let i2 = m2 * (ohx * ohx + ohz * ohz) / 3.0;
            (1.0 / m2, 1.0 / i2.max(1.0), 0.22_f32)
        } else {
            // Immovable heavy tram / raised drawbridge leaf / solid barrier.
            (0.0, 0.0, 0.15_f32)
        };

    let r1 = clamp_lever_arm_2d(
        [contact[0] - m_pos[0], contact[1] - m_pos[1]],
        MAX_MOVER_LEVER_ARM_M,
    );
    let r2 = clamp_lever_arm_2d([contact[0] - o_pos[0], contact[1] - o_pos[1]], max_r2);
    let r1_cross_n = cross_yaw_2d(r1, n);
    let r2_cross_n = cross_yaw_2d(r2, n);

    if let Some(axis) = lane {
        // The lane owner can only move forward and cannot rotate. Solve for
        // separation at the centers (the host advances them before turning),
        // then let the contact lever arm spin the free chassis.
        let tangent = [-n[1], n[0]];
        let along_n = dot2(axis, n);
        let along_t = dot2(axis, tangent);
        let speed = dot2(axis, o_vel).max(0.);
        let separation = (1. + restitution) * closing_speed;
        let normal_impulse = |jt: f32| {
            let jn = (separation - jt * along_t * along_n * inv_m2)
                / (inv_m1 + inv_m2 * along_n * along_n);
            let dv = -(jn * along_n + jt * along_t) * inv_m2;
            if dv < -speed {
                // A head-on hit can stop the lane car, but cannot reverse it.
                ((separation - speed * along_n) / inv_m1, -speed)
            } else {
                (jn, dv)
            }
        };
        let (jn, dv) = normal_impulse(0.);
        let slip = dot2(rel_vel, tangent) - dv * along_t;
        let limit = IMPACT_TANGENTIAL_FRICTION_MU * jn;
        let jt = (-slip / (inv_m1 + inv_m2 * along_t * along_t)).clamp(-limit, limit);
        // Friction can also change the lane car's normal component.
        let (jn, dv) = normal_impulse(jt);
        let impulse = [jn * n[0] + jt * tangent[0], jn * n[1] + jt * tangent[1]];
        return VehicleImpactImpulse {
            mover_vel_delta_xz: impulse.map(|v| flush_pc24(v * inv_m1)),
            mover_yaw_delta: flush_pc24(
                (cross_yaw_2d(r1, impulse) * inv_i1)
                    .clamp(-MAX_IMPACT_YAW_DELTA_RPS, MAX_IMPACT_YAW_DELTA_RPS),
            ),
            other_vel_delta_xz: axis.map(|v| flush_pc24(v * dv)),
            other_yaw_delta: 0.,
            closing_speed_mps: closing_speed,
            obstacle_id: other.id,
        };
    }

    let denom_n =
        inv_m1 + inv_m2 + (r1_cross_n * r1_cross_n) * inv_i1 + (r2_cross_n * r2_cross_n) * inv_i2;
    let j_n = (1.0 + restitution) * closing_speed / denom_n.max(1e-8);
    let mut j_vec = [j_n * n[0], j_n * n[1]];
    let mut tau1 = r1_cross_n * j_n;
    let mut tau2 = -r2_cross_n * j_n;

    // Coulomb sliding friction impulse along contact tangent during glancing side-swipes
    // (preserves exact linear momentum conservation `m1 * dv1 + m2 * dv2 == 0`).
    let tangent = [flush_pc24(-n[1]), flush_pc24(n[0])];
    let rel_t =
        dot2(rel_vel, tangent).clamp(-MAX_IMPACT_CLOSING_SPEED_MPS, MAX_IMPACT_CLOSING_SPEED_MPS);
    if rel_t.abs() > 1e-4 {
        let r1_cross_t = cross_yaw_2d(r1, tangent);
        let r2_cross_t = cross_yaw_2d(r2, tangent);
        let denom_t = inv_m1
            + inv_m2
            + (r1_cross_t * r1_cross_t) * inv_i1
            + (r2_cross_t * r2_cross_t) * inv_i2;
        let max_jt = IMPACT_TANGENTIAL_FRICTION_MU * j_n;
        let j_t = (-rel_t / denom_t.max(1e-8)).clamp(-max_jt, max_jt);
        j_vec[0] += j_t * tangent[0];
        j_vec[1] += j_t * tangent[1];
        tau1 += r1_cross_t * j_t;
        tau2 -= r2_cross_t * j_t;
    }

    let mover_yaw_delta =
        (tau1 * inv_i1).clamp(-MAX_IMPACT_YAW_DELTA_RPS, MAX_IMPACT_YAW_DELTA_RPS);
    let other_yaw_delta =
        (tau2 * inv_i2).clamp(-MAX_IMPACT_YAW_DELTA_RPS, MAX_IMPACT_YAW_DELTA_RPS);

    VehicleImpactImpulse {
        mover_vel_delta_xz: [flush_pc24(j_vec[0] * inv_m1), flush_pc24(j_vec[1] * inv_m1)],
        mover_yaw_delta: flush_pc24(mover_yaw_delta),
        other_vel_delta_xz: [
            flush_pc24(-j_vec[0] * inv_m2),
            flush_pc24(-j_vec[1] * inv_m2),
        ],
        other_yaw_delta: flush_pc24(other_yaw_delta),
        closing_speed_mps: flush_pc24(closing_speed),
        obstacle_id: other.id,
    }
}

#[allow(clippy::too_many_arguments)]
fn estimate_obb_contact_point_2d(
    center_a: [f32; 2],
    u_a: [f32; 2],
    v_a: [f32; 2],
    half_l_a: f32,
    half_w_a: f32,
    center_b: [f32; 2],
    u_b: [f32; 2],
    v_b: [f32; 2],
    half_l_b: f32,
    half_w_b: f32,
    sep_normal: [f32; 2],
) -> [f32; 2] {
    // Find mover corners furthest along `-sep_normal` (deepest into `other`),
    // clamp them into `other`'s OBB footprint, and average ties so centered hits
    // stay symmetric while off-center PIT/T-bone hits preserve exact lever arms.
    let corners_a = [
        [
            center_a[0] + u_a[0] * half_l_a + v_a[0] * half_w_a,
            center_a[1] + u_a[1] * half_l_a + v_a[1] * half_w_a,
        ],
        [
            center_a[0] + u_a[0] * half_l_a - v_a[0] * half_w_a,
            center_a[1] + u_a[1] * half_l_a - v_a[1] * half_w_a,
        ],
        [
            center_a[0] - u_a[0] * half_l_a + v_a[0] * half_w_a,
            center_a[1] - u_a[1] * half_l_a + v_a[1] * half_w_a,
        ],
        [
            center_a[0] - u_a[0] * half_l_a - v_a[0] * half_w_a,
            center_a[1] - u_a[1] * half_l_a - v_a[1] * half_w_a,
        ],
    ];
    let mut best_depth = f32::NEG_INFINITY;
    let mut depths = [0.0_f32; 4];
    for (i, c) in corners_a.iter().enumerate() {
        let depth = -dot2([c[0] - center_b[0], c[1] - center_b[1]], sep_normal);
        depths[i] = depth;
        if depth > best_depth {
            best_depth = depth;
        }
    }

    let mut sum_x = 0.0_f32;
    let mut sum_z = 0.0_f32;
    let mut count = 0.0_f32;
    for (i, c) in corners_a.iter().enumerate() {
        if depths[i] >= best_depth - 0.15 {
            // Project corner into `other`'s local frame and clamp onto `other`'s OBB.
            let rel = [c[0] - center_b[0], c[1] - center_b[1]];
            let local_l = dot2(rel, u_b).clamp(-half_l_b, half_l_b);
            let local_w = dot2(rel, v_b).clamp(-half_w_b, half_w_b);
            let clamped = [
                center_b[0] + u_b[0] * local_l + v_b[0] * local_w,
                center_b[1] + u_b[1] * local_l + v_b[1] * local_w,
            ];
            sum_x += clamped[0];
            sum_z += clamped[1];
            count += 1.0;
        }
    }
    if count > 0.0 {
        [flush_pc24(sum_x / count), flush_pc24(sum_z / count)]
    } else {
        let support = obb_support_radius_xz(sep_normal, u_a, v_a, half_l_a, half_w_a);
        [
            flush_pc24(center_a[0] - sep_normal[0] * support),
            flush_pc24(center_a[1] - sep_normal[1] * support),
        ]
    }
}

/// Host response for an ordinary lane-following car. The road controller owns
/// its lateral position and heading, so only longitudinal momentum can transfer
/// to the lane. The free vehicle retains both velocity components and yaw.
pub(super) fn exchange_traffic_impulse(
    car: &mut ActiveTrafficCarState,
    pos: [f32; 3],
    yaw: f32,
    vel: [f32; 2],
    mass: f32,
    normal: [f32; 2],
) -> VehicleImpactImpulse {
    let (forward, right) = forward_and_right_from_yaw(yaw);
    let axis = normalize2([car.dir[0], car.dir[2]]).unwrap_or([0., 1.]);
    let center = [pos[0], pos[2]];
    let contact = estimate_obb_contact_point_2d(
        center,
        forward,
        right,
        VEHICLE_DEFAULT_HALF_LENGTH_M,
        VEHICLE_DEFAULT_HALF_WIDTH_M,
        [car.pos[0], car.pos[2]],
        axis,
        [axis[1], -axis[0]],
        TRAFFIC_CAR_HALF_LENGTH_M,
        TRAFFIC_CAR_HALF_WIDTH_M,
        normal,
    );
    let other = DynamicObstacleObb {
        center: car.pos,
        half_extents: [TRAFFIC_CAR_HALF_WIDTH_M, 0.9, TRAFFIC_CAR_HALF_LENGTH_M],
        yaw: axis[0].atan2(axis[1]),
        vel_xz: [axis[0] * car.speed_mps, axis[1] * car.speed_mps],
        mass_kg: 1200.,
        movable: true,
        id: car.frame.0,
    };
    let impulse = solve_impact(
        center,
        vel,
        mass,
        &other,
        other.vel_xz,
        contact,
        normal,
        Some(axis),
    );
    car.speed_mps = flush_pc24((car.speed_mps + dot2(axis, impulse.other_vel_delta_xz)).max(0.0));
    impulse
}

/// Resolve a driven vehicle's proposed move against dynamic 3D OBB obstacles
/// (`C_railway` trams, raised `C_bridge` leaves/barriers, and dynamic vehicles),
/// returning the separated world position and strongest mass-weighted impact
/// impulse (if any obstacle was struck).
pub fn resolve_vehicle_against_dynamic_obstacles(
    current_pos: [f32; 3],
    proposed_pos: [f32; 3],
    yaw: f32,
    half_extents: [f32; 3],
    speed_mps: f32,
    mass_kg: f32,
    obstacles: &[DynamicObstacleObb],
) -> ([f32; 3], Option<VehicleImpactImpulse>) {
    let (forward, _) = forward_and_right_from_yaw(yaw);
    let (pos, hit) = resolve_dynamic_motion(
        current_pos,
        proposed_pos,
        yaw,
        half_extents,
        [forward[0] * speed_mps, forward[1] * speed_mps],
        mass_kg,
        obstacles,
    );
    (pos, hit.map(|contact| contact.impulse))
}

#[derive(Clone, Copy)]
pub(super) struct DynamicContact {
    pub(super) impulse: VehicleImpactImpulse,
    normal: [f32; 2],
    point: [f32; 3],
}

impl DynamicContact {
    pub(super) fn record(self, coll: &mut VehicleCollisionResolution) {
        coll.obstacle_closing_mps = self.impulse.closing_speed_mps;
        let intensity = (coll.obstacle_closing_mps / IMPACT_MAX_SPEED_MPS).clamp(0., 1.);
        if intensity > coll.impact_intensity {
            coll.impact_intensity = intensity;
            coll.impact_normal_xz = Some(self.normal);
            coll.impact_point = Some(self.point);
        }
    }
}

/// Live driving supplies velocity independently of positional corrections.
pub(super) fn resolve_dynamic_motion(
    current_pos: [f32; 3],
    proposed_pos: [f32; 3],
    yaw: f32,
    half_extents: [f32; 3],
    mover_vel: [f32; 2],
    mass_kg: f32,
    obstacles: &[DynamicObstacleObb],
) -> ([f32; 3], Option<DynamicContact>) {
    let cur = flush_vec3(current_pos);
    let prop = flush_vec3(proposed_pos);
    if obstacles.is_empty() {
        return (prop, None);
    }

    let half_w = if half_extents[0].is_finite() && half_extents[0] >= 0.2 {
        half_extents[0].min(6.0)
    } else {
        VEHICLE_DEFAULT_HALF_WIDTH_M
    };
    let half_h = if half_extents[1].is_finite() && half_extents[1] >= 0.2 {
        half_extents[1].min(6.0)
    } else {
        0.9
    };
    let half_l = if half_extents[2].is_finite() && half_extents[2] >= 0.4 {
        half_extents[2].min(12.0)
    } else {
        VEHICLE_DEFAULT_HALF_LENGTH_M
    };

    let (fwd, right) = forward_and_right_from_yaw(yaw);
    let travel_dir = normalize2(mover_vel).unwrap_or(fwd);
    let fallback_sep = [-travel_dir[0], -travel_dir[1]];
    let dx = prop[0] - cur[0];
    let dy = prop[1] - cur[1];
    let dz = prop[2] - cur[2];
    let horiz_dist = (dx * dx + dz * dz).sqrt();
    let steps = ((horiz_dist / VEHICLE_SUBSTEP_M).ceil() as usize).clamp(1, MAX_VEHICLE_SUBSTEPS);

    let mut resolved = cur;
    let mut best_contact: Option<DynamicContact> = None;

    for s in 1..=steps {
        let t = s as f32 / steps as f32;
        let mut cand = flush_vec3([cur[0] + dx * t, cur[1] + dy * t, cur[2] + dz * t]);
        let mut hit_any_this_step = false;

        for obs in obstacles {
            if !obs.center[0].is_finite()
                || !obs.center[1].is_finite()
                || !obs.center[2].is_finite()
            {
                continue;
            }
            let obs_w = if obs.half_extents[0].is_finite() && obs.half_extents[0] >= 0.1 {
                obs.half_extents[0].min(20.0)
            } else {
                VEHICLE_DEFAULT_HALF_WIDTH_M
            };
            let obs_h = if obs.half_extents[1].is_finite() && obs.half_extents[1] >= 0.1 {
                obs.half_extents[1].min(20.0)
            } else {
                1.0
            };
            let obs_l = if obs.half_extents[2].is_finite() && obs.half_extents[2] >= 0.1 {
                obs.half_extents[2].min(30.0)
            } else {
                VEHICLE_DEFAULT_HALF_LENGTH_M
            };

            // Vertical separation guard (e.g. overpass/underpass clearance).
            if (cand[1] - obs.center[1]).abs() >= (half_h + obs_h) {
                continue;
            }

            let (obs_fwd, obs_right) = forward_and_right_from_yaw(obs.yaw);
            let obs_xz = [flush_pc24(obs.center[0]), flush_pc24(obs.center[2])];
            let cand_xz = [cand[0], cand[2]];

            if let Some((sep_normal, overlap)) = test_obb_overlap_2d(
                cand_xz,
                fwd,
                right,
                half_l,
                half_w,
                obs_xz,
                obs_fwd,
                obs_right,
                obs_l,
                obs_w,
                fallback_sep,
            ) {
                hit_any_this_step = true;
                let contact_point = estimate_obb_contact_point_2d(
                    cand_xz, fwd, right, half_l, half_w, obs_xz, obs_fwd, obs_right, obs_l, obs_w,
                    sep_normal,
                );
                let push = overlap + VEHICLE_SKIN_WIDTH_M;
                cand[0] = flush_pc24(cand[0] + sep_normal[0] * push);
                cand[2] = flush_pc24(cand[2] + sep_normal[1] * push);

                let obs_vel = [flush_pc24(obs.vel_xz[0]), flush_pc24(obs.vel_xz[1])];
                let imp = compute_vehicle_impact_impulse(
                    cand_xz,
                    mover_vel,
                    mass_kg,
                    obs,
                    obs_vel,
                    contact_point,
                    sep_normal,
                );
                if best_contact
                    .is_none_or(|prev| imp.closing_speed_mps > prev.impulse.closing_speed_mps)
                {
                    best_contact = Some(DynamicContact {
                        impulse: imp,
                        normal: sep_normal,
                        point: flush_vec3([contact_point[0], cand[1] + 0.60, contact_point[1]]),
                    });
                }
            }
        }

        resolved = cand;
        if hit_any_this_step {
            break;
        }
    }

    (flush_vec3(resolved), best_contact)
}

// ============================================================================
// `MissionLoadSession` convenience wrappers
// ============================================================================

impl MissionLoadSession {
    /// Resolve Tommy's on-foot horizontal movement against this session's
    /// static [`GameCollision`] level.
    pub(crate) fn resolve_session_on_foot_move(
        &self,
        cur_pos: [f32; 3],
        desired_pos: [f32; 3],
    ) -> OnFootCollisionResolution {
        resolve_on_foot_move(
            &self.collision,
            cur_pos,
            desired_pos,
            PLAYER_COLLISION_RADIUS_M,
        )
    }

    pub(crate) fn resolve_session_npc_move(
        &self,
        cur_pos: [f32; 3],
        desired_pos: [f32; 3],
    ) -> OnFootCollisionResolution {
        resolve_human_move(
            &self.collision,
            cur_pos,
            desired_pos,
            PLAYER_COLLISION_RADIUS_M,
            false,
        )
    }

    /// Resolve a driver against the other live vehicles and static level.
    pub(crate) fn resolve_session_vehicle_move(
        &mut self,
        cur_pos: [f32; 3],
        desired_pos: [f32; 3],
        yaw_rad: f32,
        speed_mps: f32,
        car_actor: ActorReferenceId,
        car_frame: FrameKey,
    ) -> VehicleCollisionResolution {
        self.resolve_vehicle_sweep(
            cur_pos,
            desired_pos,
            yaw_rad,
            speed_mps,
            car_actor,
            car_frame,
            &mut ContactSweep::Path,
        )
    }

    pub(super) fn resolve_vehicle_sweep(
        &mut self,
        cur_pos: [f32; 3],
        desired_pos: [f32; 3],
        yaw_rad: f32,
        speed_mps: f32,
        car_actor: ActorReferenceId,
        car_frame: FrameKey,
        sweep: &mut ContactSweep,
    ) -> VehicleCollisionResolution {
        let controlled = self.controlled_collision_cars();
        // Dedicated cruisers have no traffic actor. Read the actual world
        // transform of each model, even after it has become a wreck.
        let roadblocks: Vec<_> = self
            .gameplay_tick
            .police_roadblock_frames()
            .filter_map(|frame| {
                Some(MovingCar {
                    frame,
                    car_actor: None,
                    pos: self.arena.frame_world_position(frame).ok()?,
                    dir: self.arena.frame_world_direction(frame).ok()?,
                    speed_mps: 0.0,
                })
            })
            .collect();
        resolve_vehicle_move_against(
            &self.collision,
            cur_pos,
            desired_pos,
            yaw_rad,
            speed_mps,
            if self.gameplay_tick.in_car == Some(car_actor) && !self.player_is_passenger() {
                flush_pc24(self.gameplay_tick.vehicle_drive.lateral_slip_mps)
            } else {
                0.0
            },
            VEHICLE_DEFAULT_HALF_WIDTH_M,
            VEHICLE_DEFAULT_HALF_LENGTH_M,
            self.gameplay_tick
                .city_tick
                .traffic_cars
                .iter()
                .map(MovingCar::from)
                .chain(self.gameplay_tick.race_opponents())
                .chain(self.parked_collision_cars())
                .chain(roadblocks.iter().copied())
                .filter(|car| {
                    !controlled
                        .iter()
                        .any(|live| live.frame == car.frame || live.car_actor == car.car_actor)
                })
                .chain(controlled.iter().copied())
                .filter(|car| {
                    self.arena.frame(car.frame).is_ok()
                        && self.arena.graph.frame_is_on(car.frame).unwrap_or(false)
                }),
            Some(car_actor),
            Some(car_frame),
            sweep,
        )
    }
}

#[cfg(test)]
pub(crate) use tests::ceiling_at;
#[cfg(test)]
pub(super) use tests::{filtered_wall, high_ledge, low_wall, quarter_grade, wall_at_five};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_collision::{
        CollisionLevelScene, LoadCollisionOutcome, LodVertexBuffer, KLZ_LEVEL_VERTICES, KLZ_MAGIC,
    };
    use std::convert::Infallible;
    use std::f32::consts::FRAC_PI_4;

    struct StaticSourceScene {
        bytes: Vec<u8>,
    }

    impl CollisionLevelScene for StaticSourceScene {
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

    #[derive(Clone, Copy)]
    struct TestTri {
        verts: [[f32; 3]; 3],
        outward_normal: [f32; 3],
    }

    fn push_u32(out: &mut Vec<u8>, v: u32) {
        out.extend_from_slice(&v.to_le_bytes());
    }

    fn push_f32(out: &mut Vec<u8>, v: f32) {
        out.extend_from_slice(&v.to_le_bytes());
    }

    fn make_quad_tris(
        p0: [f32; 3],
        p1: [f32; 3],
        p2: [f32; 3],
        p3: [f32; 3],
        outward_normal: [f32; 3],
    ) -> [TestTri; 2] {
        let n = normalize3(outward_normal).expect("non-zero test normal");
        [
            TestTri {
                verts: [p0, p1, p2],
                outward_normal: n,
            },
            TestTri {
                verts: [p0, p2, p3],
                outward_normal: n,
            },
        ]
    }

    /// Build a coherent 1x1-cell (`[-50, 50] x [-50, 50]`) static KLZ collision
    /// world from arbitrary triangles (automatically sorting each triangle's
    /// vertices and cell references in ascending-X order for `LineInTreeLevel`).
    fn build_test_collision(raw_tris: &[TestTri]) -> GameCollision {
        build_flagged_collision(raw_tris, 0)
    }

    fn build_flagged_collision(raw_tris: &[TestTri], properties: u32) -> GameCollision {
        let mut tris: Vec<TestTri> = raw_tris
            .iter()
            .map(|t| {
                let mut v = t.verts;
                v.sort_by(|a, b| a[0].total_cmp(&b[0]));
                TestTri {
                    verts: v,
                    outward_normal: t.outward_normal,
                }
            })
            .collect();
        tris.sort_by(|a, b| a.verts[0][0].total_cmp(&b.verts[0][0]));

        let face_count = tris.len() as u32;
        let vertex_count = face_count * 3;
        let mut data = Vec::new();

        // tCollisionLevel header (0x68 bytes)
        push_f32(&mut data, -50.0); // min_x
        push_f32(&mut data, -50.0); // min_z
        push_f32(&mut data, 50.0); // max_x
        push_f32(&mut data, 50.0); // max_z
        push_f32(&mut data, 100.0); // cell_size_x
        push_f32(&mut data, 100.0); // cell_size_z
        push_u32(&mut data, 1); // width
        push_u32(&mut data, 1); // height
        push_f32(&mut data, 100.0); // dyn_cell_size
        push_u32(&mut data, 0); // +0x24
        push_u32(&mut data, 0); // +0x28
        push_u32(&mut data, 0); // +0x2c
        push_u32(&mut data, face_count); // +0x30 face_count
        push_u32(&mut data, 0); // +0x34
        push_u32(&mut data, 0); // +0x38 xtobb_count
        push_u32(&mut data, 0); // +0x3c
        push_u32(&mut data, 0); // +0x40 aabb_count
        push_u32(&mut data, 0); // +0x44
        push_u32(&mut data, 0); // +0x48 sphere_count
        push_u32(&mut data, 0); // +0x4c
        push_u32(&mut data, 0); // +0x50 obb_count
        push_u32(&mut data, 0); // +0x54
        push_u32(&mut data, 0); // +0x58 cylinder_count
        push_u32(&mut data, 0); // +0x5c
        push_u32(&mut data, vertex_count); // +0x60 vertex_count
        push_u32(&mut data, 0); // +0x64
        assert_eq!(data.len(), 0x68);

        // Padding arrays: 4*(width+1) + 4*(height+2) = 20 bytes
        data.resize(data.len() + 20, 0);

        // Faces (32 bytes each)
        for (idx, tri) in tris.iter().enumerate() {
            let v_base = (idx * 3) as u32;
            let stored_n = [
                -tri.outward_normal[0],
                -tri.outward_normal[1],
                -tri.outward_normal[2],
            ];
            let p0 = tri.verts[0];
            let d = -(stored_n[0] * p0[0] + stored_n[1] * p0[1] + stored_n[2] * p0[2]);
            push_u32(&mut data, properties);
            push_u32(&mut data, (u32::from(KLZ_LEVEL_VERTICES) << 16) | v_base);
            push_u32(&mut data, v_base + 1);
            push_u32(&mut data, v_base + 2);
            push_f32(&mut data, stored_n[0]);
            push_f32(&mut data, stored_n[1]);
            push_f32(&mut data, stored_n[2]);
            push_f32(&mut data, d);
        }

        // Level vertices (12 bytes each)
        for tri in &tris {
            for v in tri.verts {
                push_f32(&mut data, v[0]);
                push_f32(&mut data, v[1]);
                push_f32(&mut data, v[2]);
            }
        }

        // 4-byte sentinel before cells
        push_u32(&mut data, 0);

        // Cell 0 header (16 bytes): count, reserved[2], max_y
        push_u32(&mut data, face_count);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_f32(&mut data, 20.0);

        // Cell 0 triangle references in ascending-X order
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
        push_u32(&mut file, 0x18); // data_offset
        push_u32(&mut file, 0); // link_count
        push_u32(&mut file, 0);
        push_u32(&mut file, 0);
        file.extend_from_slice(&data);

        let mut collision = GameCollision::default();
        let mut scene = StaticSourceScene { bytes: file };
        assert_eq!(
            collision.load_collision("test.klz", false, &mut scene),
            Ok(LoadCollisionOutcome::Installed)
        );
        collision
    }

    fn flat_ground_tris(y: f32) -> [TestTri; 2] {
        make_quad_tris(
            [-40.0, y, -40.0],
            [-40.0, y, 40.0],
            [40.0, y, 40.0],
            [40.0, y, -40.0],
            [0.0, 1.0, 0.0],
        )
    }

    fn dummy_traffic_car(
        frame_id: u32,
        actor_id: Option<u32>,
        pos: [f32; 3],
        dir: [f32; 3],
        speed_mps: f32,
    ) -> ActiveTrafficCarState {
        ActiveTrafficCarState {
            pool_index: 0,
            frame: FrameKey(frame_id),
            car_actor: actor_id.map(ActorReferenceId::from_existing),
            from_id: 0,
            to_id: 1,
            seg_progress: 0.0,
            seg_length: 20.0,
            pos,
            dir,
            speed_mps,
            target_speed_mps: speed_mps,
            lane_offset_m: 1.75,
            wheel_spin_rad: 0.0,
            wheel_frames: Vec::new(),
        }
    }

    #[test]
    fn unobstructed_on_foot_and_vehicle_move_reaches_target_cleanly() {
        let collision = build_test_collision(&flat_ground_tris(0.0));

        let foot = resolve_on_foot_move(
            &collision,
            [0.0, 0.0, 0.0],
            [1.5, 0.0, 2.5],
            PLAYER_COLLISION_RADIUS_M,
        );
        assert!(!foot.hit_wall);
        assert!(!foot.hit_step);
        assert!(foot.wall_normal.is_none());
        assert!((foot.pos[0] - 1.5).abs() < 1e-4);
        assert!(foot.pos[1].abs() < 1e-4);
        assert!((foot.pos[2] - 2.5).abs() < 1e-4);

        let car = resolve_vehicle_move(
            &collision,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 3.0],
            0.0,
            12.0,
            VEHICLE_DEFAULT_HALF_WIDTH_M,
            VEHICLE_DEFAULT_HALF_LENGTH_M,
            &[],
            None,
            None,
        );
        assert!(!car.hit_wall);
        assert!(!car.hit_curb);
        assert!(!car.hit_traffic);
        assert_eq!(car.impact_intensity, 0.0);
        assert!((car.adjusted_speed_mps - 12.0).abs() < 1e-4);
        assert!((car.pos[2] - 3.0).abs() < 1e-4);
    }

    pub(crate) fn ceiling_at(y: f32) -> GameCollision {
        build_test_collision(&make_quad_tris(
            [-10.0, y, -10.0],
            [10.0, y, -10.0],
            [10.0, y, 10.0],
            [-10.0, y, 10.0],
            [0.0, -1.0, 0.0],
        ))
    }

    pub(in crate::mission_load_session) fn filtered_wall(properties: u32) -> GameCollision {
        build_flagged_collision(&wall_triangles(), properties)
    }

    fn wall_triangles() -> [TestTri; 2] {
        make_quad_tris(
            [-10.0, 0.0, 5.0],
            [-10.0, 4.0, 5.0],
            [10.0, 4.0, 5.0],
            [10.0, 0.0, 5.0],
            [0.0, 0.0, -1.0],
        )
    }

    pub(in crate::mission_load_session) fn low_wall(z: f32, top: f32) -> GameCollision {
        build_test_collision(&make_quad_tris(
            [-1.0, 0.0, z],
            [-1.0, top, z],
            [1.0, top, z],
            [1.0, 0.0, z],
            [0.0, 0.0, -1.0],
        ))
    }

    pub(in crate::mission_load_session) fn wall_at_five() -> GameCollision {
        let mut tris = Vec::new();
        tris.extend_from_slice(&flat_ground_tris(0.0));
        tris.extend_from_slice(&wall_triangles());
        build_test_collision(&tris)
    }

    pub(in crate::mission_load_session) fn high_ledge() -> GameCollision {
        let mut tris = flat_ground_tris(0.0).to_vec();
        tris.extend(make_quad_tris(
            [-8., 0.85, 1.5],
            [-8., 0.85, 12.],
            [8., 0.85, 12.],
            [8., 0.85, 1.5],
            [0., 1., 0.],
        ));
        build_test_collision(&tris)
    }

    #[test]
    fn horizontal_sweeps_distinguish_player_npc_and_vehicle_geometry() {
        use crate::collision_queries::{COLF2_PLAYER_ONLY, COLF2_VEHICLE_ONLY};
        let from = [0.0, 0.0, 2.0];
        let to = [0.0, 0.0, 6.0];
        for (flags, player_wall, npc_wall) in [
            (0, true, true),
            (COLF2_PLAYER_ONLY, true, false),
            (COLF2_VEHICLE_ONLY, false, false),
        ] {
            let level = filtered_wall(flags);
            for (is_player, blocked) in [(true, player_wall), (false, npc_wall)] {
                let result =
                    resolve_human_move(&level, from, to, PLAYER_COLLISION_RADIUS_M, is_player);
                assert_eq!(result.hit_wall, blocked, "{flags:x}, {is_player}");
                assert_eq!(result.pos == to, !blocked);
            }
        }
    }

    #[test]
    fn head_on_wall_stops_vehicle_before_clipping() {
        let collision = wall_at_five();
        let res = resolve_vehicle_move(
            &collision,
            [0.0, 0.0, 2.0],
            [0.0, 0.0, 6.0],
            0.0,
            9.0,
            VEHICLE_DEFAULT_HALF_WIDTH_M,
            VEHICLE_DEFAULT_HALF_LENGTH_M,
            &[],
            None,
            None,
        );
        assert!(res.hit_wall);
        assert!(!res.hit_curb);
        assert!(!res.hit_traffic);
        // Front bumper (center.z + 2.05) must remain strictly in front of z = 5.0.
        assert!(
            res.pos[2] + VEHICLE_DEFAULT_HALF_LENGTH_M <= 5.0,
            "car clipped through wall: pos={:?}",
            res.pos
        );
        assert_eq!(res.adjusted_speed_mps, 0.0);
        assert!(res.impact_intensity > 0.3 && res.impact_intensity <= 1.0);
    }

    #[test]
    fn glancing_45_degree_wall_slides_vehicle_and_preserves_tangential_travel() {
        let mut tris = Vec::new();
        tris.extend_from_slice(&flat_ground_tris(0.0));
        // 45-degree diagonal wall along `x + z = 6.0`, outward normal (-1/sqrt2, 0, -1/sqrt2).
        tris.extend_from_slice(&make_quad_tris(
            [-4.0, 0.0, 10.0],
            [-4.0, 4.0, 10.0],
            [10.0, 4.0, -4.0],
            [10.0, 0.0, -4.0],
            [-1.0, 0.0, -1.0],
        ));
        let collision = build_test_collision(&tris);

        // Drive along +Z from (0, 0, 1) toward (0, 0, 6) at 10 m/s (45 deg incidence).
        let res = resolve_vehicle_move(
            &collision,
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 6.0],
            0.0,
            10.0,
            VEHICLE_DEFAULT_HALF_WIDTH_M,
            VEHICLE_DEFAULT_HALF_LENGTH_M,
            &[],
            None,
            None,
        );
        assert!(res.hit_wall);
        // Sliding along wall `x + z = 6.0` must push car tangentially into -X and +Z.
        assert!(
            res.pos[0] < -0.5,
            "expected tangential slide in -X, got pos={:?}",
            res.pos
        );
        assert!(
            res.pos[2] > 3.0,
            "expected forward tangential progress in +Z, got pos={:?}",
            res.pos
        );
        // Front-right corner (pos.x + 0.85, pos.z + 2.05) must stay on valid side `x + z <= 6.0`.
        let front_right_sum = (res.pos[0] + VEHICLE_DEFAULT_HALF_WIDTH_M)
            + (res.pos[2] + VEHICLE_DEFAULT_HALF_LENGTH_M);
        assert!(
            front_right_sum <= 6.0 + 1e-3,
            "car corner penetrated 45 deg wall: x+z={front_right_sum}, pos={:?}",
            res.pos
        );
        // Tangential momentum preserved (strictly > 4 m/s, strictly < original 10 m/s).
        assert!(
            res.adjusted_speed_mps > 4.0 && res.adjusted_speed_mps < 9.0,
            "unexpected glancing speed: {}",
            res.adjusted_speed_mps
        );
    }

    #[test]
    fn high_curb_rejected_while_gentle_road_slope_allowed() {
        // Scene A: Road at y = 0.0 for x < 2.0, high Downtown sidewalk at y = 0.40 for x >= 2.0.
        let mut curb_tris = Vec::new();
        curb_tris.extend_from_slice(&make_quad_tris(
            [-20.0, 0.0, -20.0],
            [-20.0, 0.0, 20.0],
            [2.0, 0.0, 20.0],
            [2.0, 0.0, -20.0],
            [0.0, 1.0, 0.0],
        ));
        curb_tris.extend_from_slice(&make_quad_tris(
            [2.0, 0.40, -20.0],
            [2.0, 0.40, 20.0],
            [20.0, 0.40, 20.0],
            [20.0, 0.40, -20.0],
            [0.0, 1.0, 0.0],
        ));
        let curb_collision = build_test_collision(&curb_tris);

        // Drive diagonally toward the high sidewalk (+X, +Z).
        let curb_res = resolve_vehicle_move(
            &curb_collision,
            [1.0, 0.0, 0.0],
            [3.0, 0.0, 2.0],
            FRAC_PI_4,
            10.0,
            VEHICLE_DEFAULT_HALF_WIDTH_M,
            VEHICLE_DEFAULT_HALF_LENGTH_M,
            &[],
            None,
            None,
        );
        assert!(curb_res.hit_curb, "expected high curb rejection");
        assert!(
            curb_res.pos[0] <= 2.01,
            "car climbed onto high sidewalk: pos={:?}",
            curb_res.pos
        );
        assert!(
            curb_res.pos[1] <= MAX_VEHICLE_CURB_STEP_M,
            "car y jumped over curb: pos={:?}",
            curb_res.pos
        );
        assert!(
            curb_res.pos[2] > 0.5,
            "expected vehicle to slide along sidewalk in +Z: pos={:?}",
            curb_res.pos
        );

        // Scene B: Gentle road ramp rising 0.20 m over 2.0 m (<= 0.28 m step).
        let slope_tris = make_quad_tris(
            [-10.0, 0.0, 0.0],
            [-10.0, 0.20, 2.0],
            [10.0, 0.20, 2.0],
            [10.0, 0.0, 0.0],
            [0.0, 2.0, -0.20],
        );
        let slope_collision = build_test_collision(&slope_tris);
        let slope_res = resolve_vehicle_move(
            &slope_collision,
            [0.0, 0.0, 0.2],
            [0.0, 0.0, 1.8],
            0.0,
            10.0,
            VEHICLE_DEFAULT_HALF_WIDTH_M,
            VEHICLE_DEFAULT_HALF_LENGTH_M,
            &[],
            None,
            None,
        );
        assert!(!slope_res.hit_curb, "gentle slope should not trigger curb");
        assert!(!slope_res.hit_wall, "gentle slope should not trigger wall");
        assert!((slope_res.pos[2] - 1.8).abs() < 1e-3);
        assert!(
            (slope_res.pos[1] - 0.18).abs() < 0.02,
            "expected car to climb gentle slope smoothly: pos={:?}",
            slope_res.pos
        );
        assert!((slope_res.adjusted_speed_mps - 10.0).abs() < 1e-4);
    }

    pub(in crate::mission_load_session) fn quarter_grade() -> GameCollision {
        build_test_collision(&make_quad_tris(
            [-8.0, -0.5, -2.0],
            [-8.0, 3.0, 12.0],
            [8.0, 3.0, 12.0],
            [8.0, -0.5, -2.0],
            [0.0, 1.0, -0.25],
        ))
    }

    #[test]
    fn fast_steps_follow_a_continuous_grade_but_stop_on_a_sharp_rise() {
        let grade = quarter_grade();
        let drive = |collision: &GameCollision, speed: f32, dt: f32| {
            resolve_vehicle_move(
                collision,
                [0.0; 3],
                [0.0, 0.0, speed * dt],
                0.0,
                speed,
                VEHICLE_DEFAULT_HALF_WIDTH_M,
                VEHICLE_DEFAULT_HALF_LENGTH_M,
                &[],
                None,
                None,
            )
        };
        for speed in [37.0, 40.0, 41.0] {
            for dt in [0.016, 0.040, 0.083] {
                let result = drive(&grade, speed, dt);
                assert!(!result.hit_wall && !result.hit_curb, "{result:?}");
                assert_eq!(result.adjusted_speed_mps, speed);
                assert_eq!(result.impact_intensity, 0.0);
                assert_eq!(result.pos[2], speed * dt);
                assert!((result.pos[1] - speed * dt * 0.25).abs() < 1e-4);
            }
        }

        // A step only 30 cm high must still stop the car, even when the
        // far end of this tick would be back down at the original height.
        let mut ledge = flat_ground_tris(0.0).to_vec();
        ledge.extend(make_quad_tris(
            [-5.0, 0.30, 0.8],
            [-5.0, 0.30, 2.0],
            [5.0, 0.30, 2.0],
            [5.0, 0.30, 0.8],
            [0.0, 1.0, 0.0],
        ));
        let result = drive(&build_test_collision(&ledge), 40.0, 0.083);
        assert!(result.hit_curb && result.pos[2] <= 0.81, "{result:?}");
        assert!(result.adjusted_speed_mps <= 0.0);
        assert!(result.vehicle_contact.is_none());
    }

    #[test]
    fn rival_contact_keeps_the_struck_frame_and_its_relative_speed() {
        let collision = build_test_collision(&flat_ground_tris(0.0));
        let rival = MovingCar {
            frame: FrameKey(91),
            car_actor: Some(ActorReferenceId::from_existing(31)),
            pos: [0.0, 0.0, 5.0],
            dir: [0.0, 0.0, 1.0],
            speed_mps: 27.0,
        };
        let adjacent = MovingCar {
            frame: FrameKey(92),
            car_actor: None,
            pos: [1.8, 0.0, 2.9],
            speed_mps: 0.0,
            ..rival
        };
        for cars in [[rival, adjacent], [adjacent, rival]] {
            let result = resolve_vehicle_move_against(
                &collision,
                [0.0; 3],
                [0.0, 0.0, 2.8],
                0.0,
                35.0,
                0.0,
                VEHICLE_DEFAULT_HALF_WIDTH_M,
                VEHICLE_DEFAULT_HALF_LENGTH_M,
                cars.into_iter(),
                None,
                None,
                &mut ContactSweep::Free(Vec::new()),
            );
            let hit = result.vehicle_contact.unwrap();
            assert_eq!(hit.frame, rival.frame);
            assert_eq!(hit.speed_loss_mps, 8.0);
            assert_eq!(result.adjusted_speed_mps, 27.0);
            assert_eq!(result.impact_point, Some(hit.point));
            assert!(result.pos[2] < 0.91);
        }
    }

    #[test]
    fn path_drivers_keep_bumper_damage_when_a_faster_car_hits_the_side() {
        let mover = MovingCar {
            frame: FrameKey(1),
            car_actor: None,
            pos: [0.; 3],
            dir: [0., 0., 1.],
            speed_mps: 10.,
        };
        let front = MovingCar {
            frame: FrameKey(2),
            pos: [0., 0., 4.05],
            speed_mps: 5.,
            ..mover
        };
        let side = MovingCar {
            frame: FrameKey(3),
            pos: [2.85, 0., 0.],
            dir: [-1., 0., 0.],
            speed_mps: 12.,
            ..mover
        };
        for cars in [[front, side], [side, front]] {
            let hit = racing_car_contact(mover, &cars).unwrap();
            assert_eq!(hit.frame, front.frame);
            assert_eq!(hit.speed_loss_mps, 5.);
            let scripted = resolve_vehicle_move_against(
                &GameCollision::default(),
                [0., 0., -0.1],
                [0.; 3],
                0.,
                10.,
                0.,
                VEHICLE_DEFAULT_HALF_WIDTH_M,
                VEHICLE_DEFAULT_HALF_LENGTH_M,
                cars.into_iter(),
                None,
                None,
                &mut ContactSweep::Path,
            );
            assert_eq!(scripted.vehicle_contact.unwrap().frame, front.frame);
            assert_eq!(scripted.adjusted_speed_mps, 5.);
        }
    }

    #[test]
    fn side_impact_keeps_its_owner_while_a_slow_bumper_contact_limits_forward_motion() {
        let front = MovingCar {
            frame: FrameKey(1),
            car_actor: None,
            pos: [0., 0., 4.2],
            dir: [0., 0., 1.],
            speed_mps: 3.9,
        };
        let side = MovingCar {
            frame: FrameKey(2),
            pos: [1.9, 0., 0.],
            speed_mps: 0.,
            ..front
        };
        for cars in [[front, side], [side, front]] {
            let hit = resolve_vehicle_move_against(
                &GameCollision::default(),
                [0.; 3],
                [0.264, 0., 0.132],
                0.,
                4.,
                8.,
                VEHICLE_DEFAULT_HALF_WIDTH_M,
                VEHICLE_DEFAULT_HALF_LENGTH_M,
                cars.into_iter(),
                None,
                None,
                &mut ContactSweep::Free(Vec::new()),
            );
            assert_eq!(hit.vehicle_contact.unwrap().frame, side.frame);
            assert_eq!(hit.vehicle_closing_mps, 8.);
            assert!((hit.adjusted_speed_mps - 3.9).abs() < 1e-4);
        }
    }

    #[test]
    fn traffic_car_bumper_collision_separates_and_skips_player_own_car() {
        let collision = build_test_collision(&flat_ground_tris(0.0));
        let player_actor = ActorReferenceId::from_existing(77);
        let player_frame = FrameKey(770);

        let own_car = dummy_traffic_car(770, Some(77), [0.0, 0.0, 0.5], [0.0, 0.0, 1.0], 10.0);
        let other_car = dummy_traffic_car(880, Some(88), [0.0, 0.0, 4.0], [0.0, 0.0, 1.0], 0.0);

        // Player's own car alone must be skipped cleanly.
        let self_only = resolve_vehicle_move(
            &collision,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.8],
            0.0,
            10.0,
            VEHICLE_DEFAULT_HALF_WIDTH_M,
            VEHICLE_DEFAULT_HALF_LENGTH_M,
            std::slice::from_ref(&own_car),
            Some(player_actor),
            Some(player_frame),
        );
        assert!(!self_only.hit_traffic);
        assert!(self_only.vehicle_contact.is_none());
        assert!((self_only.pos[2] - 0.8).abs() < 1e-4);

        // Rear-ending `other_car` at z = 4.0 must push player back outside combined length 4.10 m.
        let hit = resolve_vehicle_move(
            &collision,
            [0.0, 0.0, -0.5],
            [0.0, 0.0, 0.6],
            0.0,
            10.0,
            VEHICLE_DEFAULT_HALF_WIDTH_M,
            VEHICLE_DEFAULT_HALF_LENGTH_M,
            &[own_car, other_car],
            Some(player_actor),
            Some(player_frame),
        );
        assert!(hit.hit_traffic);
        assert_eq!(hit.vehicle_contact.unwrap().frame, FrameKey(880));
        assert!(
            4.0 - hit.pos[2] >= VEHICLE_DEFAULT_HALF_LENGTH_M + TRAFFIC_CAR_HALF_LENGTH_M,
            "vehicles still overlapping after separation: pos={:?}",
            hit.pos
        );
        assert!(
            hit.impact_intensity > 0.4 && hit.impact_intensity <= 1.0,
            "expected strong impact intensity, got {}",
            hit.impact_intensity
        );
        assert_eq!(hit.adjusted_speed_mps, 0.0);
    }

    #[test]
    fn bumper_contact_only_removes_the_closing_speed() {
        let collision = build_test_collision(&flat_ground_tris(0.0));
        for (speed, expected) in [(31., 31.), (36., 31.), (29., 29.), (-9., 0.)] {
            let other = dummy_traffic_car(12, None, [0., 0., 4.], [0., 0., 1.], speed);
            let hit = resolve_vehicle_move(
                &collision,
                [0., 0., -0.5],
                [0., 0., 0.6],
                0.,
                31.,
                VEHICLE_DEFAULT_HALF_WIDTH_M,
                VEHICLE_DEFAULT_HALF_LENGTH_M,
                &[other],
                None,
                None,
            );
            assert!(hit.hit_traffic);
            assert!((hit.adjusted_speed_mps - expected).abs() < 1e-4);
            if speed >= 31. {
                assert_eq!(hit.impact_intensity, 0.);
            }
        }
    }

    #[test]
    fn on_foot_wall_slide_and_step_height_guard() {
        // Part 1: 45-degree building wall along `x + z = 3.0`.
        let mut wall_tris = Vec::new();
        wall_tris.extend_from_slice(&flat_ground_tris(0.0));
        wall_tris.extend_from_slice(&make_quad_tris(
            [-5.0, 0.0, 8.0],
            [-5.0, 3.0, 8.0],
            [8.0, 3.0, -5.0],
            [8.0, 0.0, -5.0],
            [-1.0, 0.0, -1.0],
        ));
        let wall_collision = build_test_collision(&wall_tris);

        let slide = resolve_on_foot_move(
            &wall_collision,
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 4.0],
            PLAYER_COLLISION_RADIUS_M,
        );
        assert!(slide.hit_wall);
        assert!(!slide.hit_step);
        assert!(slide.wall_normal.is_some());
        // Must slide along wall (-X, +Z) and keep perpendicular clearance >= radius.
        assert!(
            slide.pos[0] < -0.4,
            "expected -X wall slide: {:?}",
            slide.pos
        );
        assert!(
            slide.pos[2] > 2.0,
            "expected +Z wall slide: {:?}",
            slide.pos
        );
        let perp_dist = (3.0 - (slide.pos[0] + slide.pos[2])) * std::f32::consts::FRAC_1_SQRT_2;
        assert!(
            perp_dist >= PLAYER_COLLISION_RADIUS_M - 1e-3,
            "Tommy clipped into wall: perp_dist={perp_dist}, pos={:?}",
            slide.pos
        );

        // Part 2: Sheer ledge at z >= 1.5 with height +0.85 m (> MAX_FOOT_STEP_HEIGHT_M = 0.55 m).
        let mut ledge_tris = Vec::new();
        ledge_tris.extend_from_slice(&make_quad_tris(
            [-10.0, 0.0, -10.0],
            [-10.0, 0.0, 1.5],
            [10.0, 0.0, 1.5],
            [10.0, 0.0, -10.0],
            [0.0, 1.0, 0.0],
        ));
        ledge_tris.extend_from_slice(&make_quad_tris(
            [-10.0, 0.85, 1.5],
            [-10.0, 0.85, 10.0],
            [10.0, 0.85, 10.0],
            [10.0, 0.85, 1.5],
            [0.0, 1.0, 0.0],
        ));
        let ledge_collision = build_test_collision(&ledge_tris);

        let blocked = resolve_on_foot_move(
            &ledge_collision,
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 2.0],
            PLAYER_COLLISION_RADIUS_M,
        );
        assert!(blocked.hit_step, "sheer 0.85 m ledge must be rejected");
        assert!(
            blocked.pos[1] <= MAX_FOOT_STEP_HEIGHT_M,
            "Tommy teleported onto sheer ledge: {:?}",
            blocked.pos
        );
        assert!(
            blocked.pos[2] < 1.5,
            "Tommy stepped onto rejected ledge: {:?}",
            blocked.pos
        );

        // Part 3: Valid low step (+0.35 m <= MAX_FOOT_STEP_HEIGHT_M = 0.55 m) is climbed cleanly.
        let mut step_tris = Vec::new();
        step_tris.extend_from_slice(&make_quad_tris(
            [-10.0, 0.0, -10.0],
            [-10.0, 0.0, 1.5],
            [10.0, 0.0, 1.5],
            [10.0, 0.0, -10.0],
            [0.0, 1.0, 0.0],
        ));
        step_tris.extend_from_slice(&make_quad_tris(
            [-10.0, 0.35, 1.5],
            [-10.0, 0.35, 10.0],
            [10.0, 0.35, 10.0],
            [10.0, 0.35, 1.5],
            [0.0, 1.0, 0.0],
        ));
        let step_collision = build_test_collision(&step_tris);
        let climbed = resolve_on_foot_move(
            &step_collision,
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 2.0],
            PLAYER_COLLISION_RADIUS_M,
        );
        assert!(!climbed.hit_step, "0.35 m step should be climbable");
        assert!((climbed.pos[2] - 2.0).abs() < 1e-4);
        assert!((climbed.pos[1] - 0.35).abs() < 1e-3);
    }

    #[test]
    fn inside_corner_slide_reverification_prevents_clipping() {
        let mut tris = Vec::new();
        tris.extend_from_slice(&flat_ground_tris(0.0));
        // Wall 1 at z = 2.0 (normal -Z) and Wall 2 at x = 2.0 (normal -X).
        tris.extend_from_slice(&make_quad_tris(
            [-10.0, 0.0, 2.0],
            [-10.0, 3.0, 2.0],
            [10.0, 3.0, 2.0],
            [10.0, 0.0, 2.0],
            [0.0, 0.0, -1.0],
        ));
        tris.extend_from_slice(&make_quad_tris(
            [2.0, 0.0, -10.0],
            [2.0, 3.0, -10.0],
            [2.0, 3.0, 10.0],
            [2.0, 0.0, 10.0],
            [-1.0, 0.0, 0.0],
        ));
        let collision = build_test_collision(&tris);

        let foot = resolve_on_foot_move(
            &collision,
            [1.2, 0.0, 1.2],
            [3.0, 0.0, 3.0],
            PLAYER_COLLISION_RADIUS_M,
        );
        assert!(foot.hit_wall);
        assert!(
            foot.pos[0] <= 2.0 - PLAYER_COLLISION_RADIUS_M + 1e-3,
            "Tommy clipped through X corner wall: {:?}",
            foot.pos
        );
        assert!(
            foot.pos[2] <= 2.0 - PLAYER_COLLISION_RADIUS_M + 1e-3,
            "Tommy clipped through Z corner wall: {:?}",
            foot.pos
        );
    }

    #[test]
    fn vehicle_reverse_wall_high_speed_rebound_and_traffic_sideswipe() {
        let mut tris = Vec::new();
        tris.extend_from_slice(&flat_ground_tris(0.0));
        // Wall behind car at z = -1.0 facing +Z (normal [0, 0, 1]).
        tris.extend_from_slice(&make_quad_tris(
            [-10.0, 0.0, -1.0],
            [-10.0, 4.0, -1.0],
            [10.0, 4.0, -1.0],
            [10.0, 0.0, -1.0],
            [0.0, 0.0, 1.0],
        ));
        let collision = build_test_collision(&tris);

        // High-speed reverse crash (-18 m/s) rebounds gently forward and stays clear of z = -1.0.
        let rev = resolve_vehicle_move(
            &collision,
            [0.0, 0.0, 2.0],
            [0.0, 0.0, -2.0],
            0.0,
            -18.0,
            VEHICLE_DEFAULT_HALF_WIDTH_M,
            VEHICLE_DEFAULT_HALF_LENGTH_M,
            &[],
            None,
            None,
        );
        assert!(rev.hit_wall);
        assert!(
            rev.pos[2] - VEHICLE_DEFAULT_HALF_LENGTH_M >= -1.0 - 1e-3,
            "rear bumper clipped wall: {:?}",
            rev.pos
        );
        assert!(
            rev.adjusted_speed_mps > 0.0 && rev.adjusted_speed_mps <= VEHICLE_MAX_REBOUND_MPS,
            "expected gentle forward rebound after high-speed reverse crash, got {}",
            rev.adjusted_speed_mps
        );
        assert!((rev.impact_intensity - 1.0).abs() < 1e-4);

        // Adjacent lane pass (x = 2.2 m) and overpass traffic (y = 5.0 m) do not collide.
        let flat = build_test_collision(&flat_ground_tris(0.0));
        let adj_car = dummy_traffic_car(10, None, [2.2, 0.0, 1.0], [0.0, 0.0, 1.0], 8.0);
        let overpass_car = dummy_traffic_car(11, None, [0.0, 5.0, 1.0], [0.0, 0.0, 1.0], 8.0);
        let clear = resolve_vehicle_move(
            &flat,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            0.0,
            12.0,
            VEHICLE_DEFAULT_HALF_WIDTH_M,
            VEHICLE_DEFAULT_HALF_LENGTH_M,
            &[adj_car, overpass_car],
            None,
            None,
        );
        assert!(!clear.hit_traffic);
        assert!((clear.adjusted_speed_mps - 12.0).abs() < 1e-4);

        // Lateral sideswipe (x = 1.4 m) separates laterally while preserving forward speed.
        let side_car = dummy_traffic_car(12, None, [1.4, 0.0, 1.0], [0.0, 0.0, 1.0], 8.0);
        let scrape = resolve_vehicle_move(
            &flat,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            0.0,
            12.0,
            VEHICLE_DEFAULT_HALF_WIDTH_M,
            VEHICLE_DEFAULT_HALF_LENGTH_M,
            &[side_car],
            None,
            None,
        );
        assert!(scrape.hit_traffic);
        assert_eq!(scrape.vehicle_contact.unwrap().frame, FrameKey(12));
        assert!((scrape.pos[2] - 1.0).abs() < 1e-4);
        assert!(
            1.4 - scrape.pos[0] >= VEHICLE_DEFAULT_HALF_WIDTH_M + TRAFFIC_CAR_HALF_WIDTH_M,
            "expected lateral separation on sideswipe: {:?}",
            scrape.pos
        );
        assert!(
            scrape.adjusted_speed_mps > 10.0,
            "shallow sideswipe should keep forward momentum: {}",
            scrape.adjusted_speed_mps
        );
        assert!(scrape.impact_intensity > 0.0);
    }

    #[test]
    fn non_finite_inputs_stay_pc24_clean_and_finite() {
        let collision = GameCollision::default();
        let foot = resolve_on_foot_move(
            &collision,
            [f32::NAN, f32::INFINITY, 1e-30],
            [f32::NEG_INFINITY, 0.0, f32::NAN],
            f32::NAN,
        );
        assert!(foot.pos.iter().all(|c| c.is_finite()));

        let car = resolve_vehicle_move(
            &collision,
            [f32::NAN, 0.0, 1e-30],
            [0.0, f32::INFINITY, 1.0],
            f32::NAN,
            f32::INFINITY,
            f32::NAN,
            -1.0,
            &[],
            None,
            None,
        );
        assert!(car.pos.iter().all(|c| c.is_finite()));
        assert!(car.adjusted_speed_mps.is_finite());
        assert!(car.impact_intensity.is_finite());
    }

    #[test]
    fn dynamic_tram_and_raised_bridge_obb_block_driven_vehicle_solidly() {
        let sedan_half = [
            VEHICLE_DEFAULT_HALF_WIDTH_M,
            0.9,
            VEHICLE_DEFAULT_HALF_LENGTH_M,
        ];

        // Immovable heavy C_railway tram parked across the road at z = 6.0 (oriented along +X).
        let tram = DynamicObstacleObb {
            center: [0.0, 1.5, 6.0],
            half_extents: [1.35, 1.8, 5.2],
            yaw: std::f32::consts::FRAC_PI_2,
            vel_xz: [0.0, 0.0],
            mass_kg: 24_000.0,
            movable: false,
            id: 401,
        };
        // Raised drawbridge barrier far overhead at y = 8.0 should NOT block street-level car.
        let high_overpass = DynamicObstacleObb {
            center: [0.0, 8.0, 3.0],
            half_extents: [4.0, 1.0, 2.0],
            yaw: 0.0,
            vel_xz: [0.0, 0.0],
            mass_kg: 50_000.0,
            movable: false,
            id: 402,
        };

        let (resolved, impulse) = resolve_vehicle_against_dynamic_obstacles(
            [0.0, 0.9, 1.0],
            [0.0, 0.9, 6.0],
            0.0,
            sedan_half,
            14.0,
            1200.0,
            &[high_overpass, tram],
        );
        let imp = impulse.expect("expected solid tram collision");
        assert_eq!(imp.obstacle_id, 401);
        // Car front bumper (z + 2.05) must stay outside tram side (z = 6.0 - 1.35 = 4.65).
        assert!(
            resolved[2] + VEHICLE_DEFAULT_HALF_LENGTH_M <= 4.65 + 1e-3,
            "car penetrated immovable tram OBB: pos={resolved:?}"
        );
        assert!(
            imp.mover_vel_delta_xz[1] < -14.0,
            "immovable tram must stop/rebound mover strongly, got {:?}",
            imp.mover_vel_delta_xz
        );
        assert_eq!(
            imp.other_vel_delta_xz,
            [0.0, 0.0],
            "immovable tram must receive zero linear impulse"
        );
        assert_eq!(
            imp.other_yaw_delta, 0.0,
            "immovable tram must receive zero yaw impulse"
        );

        // Raised C_bridge drawbridge leaf/barrier at street level blocks crossing cleanly.
        let bridge_barrier = DynamicObstacleObb {
            center: [0.0, 1.2, 4.0],
            half_extents: [5.0, 1.4, 0.4],
            yaw: 0.0,
            vel_xz: [0.0, 0.0],
            mass_kg: 18_000.0,
            movable: false,
            id: 501,
        };
        let (bridge_pos, bridge_imp) = resolve_vehicle_against_dynamic_obstacles(
            [0.0, 0.9, 0.5],
            [0.0, 0.9, 5.0],
            0.0,
            sedan_half,
            10.0,
            1200.0,
            &[bridge_barrier],
        );
        assert_eq!(bridge_imp.unwrap().obstacle_id, 501);
        assert!(
            bridge_pos[2] + VEHICLE_DEFAULT_HALF_LENGTH_M <= 3.6 + 1e-3,
            "car passed through raised bridge barrier: pos={bridge_pos:?}"
        );
    }

    #[test]
    fn moving_tram_vel_xz_delivers_knockback_impulse_to_stationary_car() {
        let sedan_half = [
            VEHICLE_DEFAULT_HALF_WIDTH_M,
            0.9,
            VEHICLE_DEFAULT_HALF_LENGTH_M,
        ];
        // Heavy C_railway tram traveling -Z at 10 m/s strikes a stationary car parked at z = 0.
        let moving_tram = DynamicObstacleObb {
            center: [0.0, 1.5, 6.8],
            half_extents: [1.35, 1.8, 5.2],
            yaw: std::f32::consts::PI,
            vel_xz: [0.0, -10.0],
            mass_kg: 32_000.0,
            movable: false,
            id: 409,
        };
        let (resolved, impulse) = resolve_vehicle_against_dynamic_obstacles(
            [0.0, 0.9, 0.0],
            [0.0, 0.9, 0.0],
            0.0,
            sedan_half,
            0.0,
            1200.0,
            &[moving_tram],
        );
        let imp = impulse.expect("moving tram overlapping stationary car must emit impulse");
        assert_eq!(imp.obstacle_id, 409);
        assert!(
            (imp.closing_speed_mps - 10.0).abs() < 0.1,
            "expected ~10 m/s closing speed from moving tram vel_xz, got {}",
            imp.closing_speed_mps
        );
        assert!(
            imp.mover_vel_delta_xz[1] < -10.0,
            "moving tram traveling -Z must knock stationary car strongly toward -Z, got {:?}",
            imp.mover_vel_delta_xz
        );
        assert!(
            resolved[2] < 0.0,
            "stationary car must be separated toward -Z away from oncoming tram: {resolved:?}"
        );
    }

    #[test]
    fn pit_and_tbone_impacts_conserve_momentum_and_induce_off_center_yaw_spin() {
        let target_car = DynamicObstacleObb {
            center: [0.0, 0.9, 0.0],
            half_extents: [
                VEHICLE_DEFAULT_HALF_WIDTH_M,
                0.9,
                VEHICLE_DEFAULT_HALF_LENGTH_M,
            ],
            yaw: 0.0,
            vel_xz: [0.0, 0.0],
            mass_kg: 1500.0,
            movable: true,
            id: 77,
        };

        // 1. Rear-left PIT maneuver: mover hits target's rear-left quarter (`z = -1.6`) moving `+X`.
        let pit = compute_vehicle_impact_impulse(
            [-2.8, -1.6],
            [14.0, 0.0],
            1200.0,
            &target_car,
            [0.0, 0.0],
            [-0.85, -1.6],
            [-1.0, 0.0],
        );
        assert_eq!(pit.obstacle_id, 77);
        assert!((pit.closing_speed_mps - 14.0).abs() < 1e-3);
        // Verify exact linear momentum conservation: m1 * dv1 + m2 * dv2 == 0.
        let p_sum_x = 1200.0 * pit.mover_vel_delta_xz[0] + 1500.0 * pit.other_vel_delta_xz[0];
        let p_sum_z = 1200.0 * pit.mover_vel_delta_xz[1] + 1500.0 * pit.other_vel_delta_xz[1];
        assert!(
            p_sum_x.abs() < 1e-2 && p_sum_z.abs() < 1e-2,
            "linear momentum must be conserved: residual=({p_sum_x}, {p_sum_z})"
        );
        // Pushing the rear toward +X swings the nose toward -X (negative yaw spin).
        assert!(
            pit.other_yaw_delta < -1.5,
            "rear-left PIT hit must spin target nose left (-yaw), got {}",
            pit.other_yaw_delta
        );

        // 2. Front-left T-bone (`z = +1.6`) swings target nose right (+yaw).
        let front_tbone = compute_vehicle_impact_impulse(
            [-2.8, 1.6],
            [14.0, 0.0],
            1200.0,
            &target_car,
            [0.0, 0.0],
            [-0.85, 1.6],
            [-1.0, 0.0],
        );
        assert!(
            front_tbone.other_yaw_delta > 1.5,
            "front-left T-bone must spin target nose right (+yaw), got {}",
            front_tbone.other_yaw_delta
        );

        // 3. Centered broadside (`z = 0.0`) produces zero yaw spin on target.
        let centered = compute_vehicle_impact_impulse(
            [-2.8, 0.0],
            [14.0, 0.0],
            1200.0,
            &target_car,
            [0.0, 0.0],
            [-0.85, 0.0],
            [-1.0, 0.0],
        );
        assert!(centered.other_yaw_delta.abs() < 1e-4);

        // 4. End-to-end OBB resolution for an off-center PIT maneuver also produces yaw spin!
        let sedan_half = [
            VEHICLE_DEFAULT_HALF_WIDTH_M,
            0.9,
            VEHICLE_DEFAULT_HALF_LENGTH_M,
        ];
        let (sep_pos, resolved_pit) = resolve_vehicle_against_dynamic_obstacles(
            [-3.5, 0.9, -1.6],
            [-2.0, 0.9, -1.6],
            std::f32::consts::FRAC_PI_2,
            sedan_half,
            14.0,
            1200.0,
            &[target_car],
        );
        let rpit = resolved_pit.expect("expected PIT contact");
        assert!(
            sep_pos[0] + VEHICLE_DEFAULT_HALF_LENGTH_M <= -VEHICLE_DEFAULT_HALF_WIDTH_M + 1e-3,
            "mover should separate outside target side: {sep_pos:?}"
        );
        assert!(
            rpit.other_yaw_delta < -1.0,
            "resolved off-center PIT must induce target yaw spin, got {}",
            rpit.other_yaw_delta
        );
    }

    #[test]
    fn side_impacts_use_world_velocity_even_when_longitudinal_speed_is_zero() {
        let mut target = dummy_traffic_car(27, None, [2.0, 0.0, 0.0], [0., 0., 1.], 4.);
        for speed in [0., 3.] {
            target.speed_mps = 4.0;
            let obstacle = DynamicObstacleObb {
                center: target.pos,
                half_extents: [0.85, 0.9, 2.05],
                yaw: 0.,
                vel_xz: [0., 4.],
                mass_kg: 1200.,
                movable: true,
                id: 27,
            };
            let velocity = [8., speed];
            let (_, dynamic) = resolve_dynamic_motion(
                [0.; 3],
                [0.6, 0., 0.],
                0.,
                [0.85, 0.9, 2.05],
                velocity,
                1200.,
                &[obstacle],
            );
            let mut telemetry = VehicleCollisionResolution::default();
            dynamic.unwrap().record(&mut telemetry);
            assert_eq!(telemetry.obstacle_closing_mps, 8.);
            assert_eq!(telemetry.impact_normal_xz, Some([-1., 0.]));
            let point = telemetry.impact_point.unwrap();
            assert!(point[0] > 0.85 && point[2].abs() < 0.01);
            assert_eq!(telemetry.impact_intensity, 8. / IMPACT_MAX_SPEED_MPS);
            let hit = resolve_vehicle_move_against(
                &GameCollision::default(),
                [0.; 3],
                [0.6, 0., 0.],
                0.,
                speed,
                8.,
                0.85,
                2.05,
                std::iter::once(MovingCar::from(&target)),
                None,
                None,
                &mut ContactSweep::Free(Vec::new()),
            );
            assert!(hit.hit_traffic);
            assert!((hit.impact_intensity * IMPACT_MAX_SPEED_MPS - 8.).abs() < 1e-4);
            let before = target.speed_mps;
            let response = exchange_traffic_impulse(
                &mut target,
                hit.pos,
                0.,
                velocity,
                1200.,
                hit.vehicle_normal_xz.unwrap(),
            );
            assert_eq!(response.closing_speed_mps, 8.);
            let after = velocity[0] + response.mover_vel_delta_xz[0];
            assert!((after + 8. * 0.22).abs() < 1e-4);
            assert_eq!(response.other_vel_delta_xz[0], 0.);
            assert_eq!(response.other_yaw_delta, 0.);
            let next = resolve_vehicle_move_against(
                &GameCollision::default(),
                hit.pos,
                [hit.pos[0] + after * 0.033, 0., hit.pos[2]],
                0.,
                speed + response.mover_vel_delta_xz[1],
                after,
                0.85,
                2.05,
                std::iter::once(MovingCar::from(&target)),
                None,
                None,
                &mut ContactSweep::Free(Vec::new()),
            );
            assert!(!next.hit_traffic);
            assert!(target.speed_mps < before);
            assert!((target.speed_mps - before + response.mover_vel_delta_xz[1]).abs() < 1e-5);
        }
    }

    #[test]
    fn lane_contact_separates_even_when_a_head_on_impact_stops_the_target() {
        for dir in [[0., 0., -1.], [0.6, 0., -0.8]] {
            let mut car = dummy_traffic_car(27, None, [0., 0., 4.], dir, 1.);
            let hit = exchange_traffic_impulse(&mut car, [0.; 3], 0., [2., 14.], 1200., [0., -1.]);
            assert_eq!(car.speed_mps, 0.);
            assert!(14. + hit.mover_vel_delta_xz[1] < 0.);
        }
    }

    #[test]
    fn low_angle_glancing_wall_scrape_retains_speed_without_sticking_or_clipping() {
        let mut tris = Vec::new();
        tris.extend_from_slice(&flat_ground_tris(0.0));
        // Long straight building wall along `x = 2.0`, outward normal `[-1, 0, 0]`.
        tris.extend_from_slice(&make_quad_tris(
            [2.0, 0.0, -30.0],
            [2.0, 4.0, -30.0],
            [2.0, 4.0, 30.0],
            [2.0, 0.0, 30.0],
            [-1.0, 0.0, 0.0],
        ));
        let collision = build_test_collision(&tris);

        // Test both ultra-shallow (1 deg) and shallow (10 deg) glancing scrapes,
        // starting 15 cm clear of the wall so the car approaches, contacts, and glides.
        for angle_deg in [1.0_f32, 10.0_f32] {
            let yaw = angle_deg.to_radians();
            let (s, c) = yaw.sin_cos();
            let corner_extent =
                s.abs() * VEHICLE_DEFAULT_HALF_LENGTH_M + c.abs() * VEHICLE_DEFAULT_HALF_WIDTH_M;
            let speed = 16.0_f32;
            let mut pos = [2.0 - corner_extent - 0.15, 0.0, -5.0];
            let mut cur_speed = speed;
            let mut hit_count = 0usize;

            for _ in 0..20 {
                let dt = 0.05;
                let desired = [
                    pos[0] + s * cur_speed * dt,
                    pos[1],
                    pos[2] + c * cur_speed * dt,
                ];
                let res = resolve_vehicle_move(
                    &collision,
                    pos,
                    desired,
                    yaw,
                    cur_speed,
                    VEHICLE_DEFAULT_HALF_WIDTH_M,
                    VEHICLE_DEFAULT_HALF_LENGTH_M,
                    &[],
                    None,
                    None,
                );
                assert!(res.pos.iter().all(|v| v.is_finite()));
                assert!(res.adjusted_speed_mps.is_finite());
                assert!(res.impact_intensity.is_finite());
                // Leading right corner X must never penetrate past `x = 2.0`.
                let corner_x = res.pos[0]
                    + s.abs() * VEHICLE_DEFAULT_HALF_LENGTH_M
                    + c.abs() * VEHICLE_DEFAULT_HALF_WIDTH_M;
                assert!(
                    corner_x <= 2.0 + 1e-3,
                    "angle={angle_deg} deg clipped wall: corner_x={corner_x}, pos={:?}",
                    res.pos
                );
                if res.hit_wall {
                    hit_count += 1;
                    let n = res.impact_normal_xz.expect("wall scrape must emit normal");
                    let pt = res
                        .impact_point
                        .expect("wall scrape must emit contact point");
                    assert!(n.iter().all(|v| v.is_finite()));
                    assert!(pt.iter().all(|v| v.is_finite()));
                    assert!(n[0] < -0.95, "expected -X wall normal, got {n:?}");
                    assert!(
                        res.adjusted_speed_mps > cur_speed * 0.85,
                        "shallow {angle_deg} deg scrape should keep tangential speed: {} vs {}",
                        res.adjusted_speed_mps,
                        cur_speed
                    );
                }
                pos = res.pos;
                cur_speed = res.adjusted_speed_mps.max(12.0);
            }
            assert!(
                hit_count > 0,
                "angle={angle_deg} deg scrape must register wall contact"
            );
            assert!(
                pos[2] > 5.0,
                "angle={angle_deg} deg scrape must glide along wall without sticking: z={}",
                pos[2]
            );
        }
    }

    #[test]
    fn high_speed_head_on_wall_impact_produces_damped_rebound_and_telemetry() {
        let collision = wall_at_five();
        let run = || {
            resolve_vehicle_move(
                &collision,
                [0.0, 0.0, 1.0],
                [0.0, 0.0, 5.5],
                0.0,
                20.0,
                VEHICLE_DEFAULT_HALF_WIDTH_M,
                VEHICLE_DEFAULT_HALF_LENGTH_M,
                &[],
                None,
                None,
            )
        };
        let res = run();
        // Determinism check: identical call must yield bit-identical resolution.
        assert_eq!(res, run());

        assert!(res.hit_wall);
        assert!(res.pos.iter().all(|v| v.is_finite()));
        assert!(
            res.pos[2] + VEHICLE_DEFAULT_HALF_LENGTH_M <= 5.0 + 1e-3,
            "front bumper clipped through head-on wall: {:?}",
            res.pos
        );
        // Crisp damped bumper rebound (strictly negative, bounded by VEHICLE_MAX_REBOUND_MPS).
        assert!(
            res.adjusted_speed_mps < -0.5 && res.adjusted_speed_mps >= -VEHICLE_MAX_REBOUND_MPS,
            "expected damped head-on bumper rebound, got {}",
            res.adjusted_speed_mps
        );
        assert!(
            (res.impact_intensity - 1.0).abs() < 1e-4,
            "20 m/s head-on impact must saturate impact_intensity to 1.0, got {}",
            res.impact_intensity
        );
        let normal = res.impact_normal_xz.expect("head-on wall must emit normal");
        let point = res
            .impact_point
            .expect("head-on wall must emit impact_point");
        assert!(normal.iter().all(|v| v.is_finite()));
        assert!(point.iter().all(|v| v.is_finite()));
        assert!(normal[1] < -0.99, "expected -Z wall normal, got {normal:?}");
        assert!(
            (point[2] - 5.0).abs() < 1e-2,
            "impact_point should lie on z=5 wall, got {point:?}"
        );
    }

    #[test]
    fn off_center_sideswipe_and_extreme_inputs_produce_bounded_deterministic_yaw_spin() {
        let target = DynamicObstacleObb {
            center: [0.0, 0.9, 0.0],
            half_extents: [
                VEHICLE_DEFAULT_HALF_WIDTH_M,
                0.9,
                VEHICLE_DEFAULT_HALF_LENGTH_M,
            ],
            yaw: 0.0,
            vel_xz: [0.0, 6.0],
            mass_kg: 1350.0,
            movable: true,
            id: 99,
        };

        // Side-swipe overtaking target along +Z while cutting in laterally (+X):
        // compare small lever arm (z = -0.5) vs large lever arm (z = -1.6) and low vs high closing speed.
        let small_arm = compute_vehicle_impact_impulse(
            [-1.8, -0.5],
            [5.0, 15.0],
            1200.0,
            &target,
            [0.0, 6.0],
            [-0.85, -0.5],
            [-1.0, 0.0],
        );
        let large_arm = compute_vehicle_impact_impulse(
            [-1.8, -1.6],
            [5.0, 15.0],
            1200.0,
            &target,
            [0.0, 6.0],
            [-0.85, -1.6],
            [-1.0, 0.0],
        );
        let faster_close = compute_vehicle_impact_impulse(
            [-1.8, -1.6],
            [11.0, 15.0],
            1200.0,
            &target,
            [0.0, 6.0],
            [-0.85, -1.6],
            [-1.0, 0.0],
        );
        // Determinism check.
        assert_eq!(
            large_arm,
            compute_vehicle_impact_impulse(
                [-1.8, -1.6],
                [5.0, 15.0],
                1200.0,
                &target,
                [0.0, 6.0],
                [-0.85, -1.6],
                [-1.0, 0.0],
            )
        );
        // Larger lever arm and faster closing speed produce stronger yaw spin.
        assert!(
            large_arm.other_yaw_delta.abs() > small_arm.other_yaw_delta.abs() + 0.3,
            "larger lever arm must spin harder: large={}, small={}",
            large_arm.other_yaw_delta,
            small_arm.other_yaw_delta
        );
        assert!(
            faster_close.other_yaw_delta.abs() > large_arm.other_yaw_delta.abs() + 0.5,
            "higher closing speed must spin harder: fast={}, slow={}",
            faster_close.other_yaw_delta,
            large_arm.other_yaw_delta
        );
        // Tangential friction drags target slightly forward (+Z) and slows mover along Z,
        // while preserving exact 2D linear momentum conservation.
        assert!(large_arm.other_vel_delta_xz[1] > 0.05);
        assert!(large_arm.mover_vel_delta_xz[1] < -0.05);
        let px =
            1200.0 * large_arm.mover_vel_delta_xz[0] + 1350.0 * large_arm.other_vel_delta_xz[0];
        let pz =
            1200.0 * large_arm.mover_vel_delta_xz[1] + 1350.0 * large_arm.other_vel_delta_xz[1];
        assert!(
            px.abs() < 1e-2 && pz.abs() < 1e-2,
            "linear momentum must remain conserved with tangential friction: ({px}, {pz})"
        );

        // Extreme closing speed & far-out contact point remain smoothly bounded & finite.
        let extreme = compute_vehicle_impact_impulse(
            [-1.8, -1.6],
            [500.0, 200.0],
            1200.0,
            &target,
            [0.0, 0.0],
            [-500.0, -500.0],
            [-1.0, 0.0],
        );
        assert!(extreme.mover_yaw_delta.is_finite());
        assert!(extreme.other_yaw_delta.is_finite());
        assert!(extreme.mover_yaw_delta.abs() <= MAX_IMPACT_YAW_DELTA_RPS + 1e-4);
        assert!(extreme.other_yaw_delta.abs() <= MAX_IMPACT_YAW_DELTA_RPS + 1e-4);
        assert!(extreme.mover_vel_delta_xz.iter().all(|v| v.is_finite()));
        assert!(extreme.other_vel_delta_xz.iter().all(|v| v.is_finite()));

        // NaN / Inf inputs never propagate non-finite values.
        let nan_imp = compute_vehicle_impact_impulse(
            [f32::NAN, f32::INFINITY],
            [f32::NEG_INFINITY, f32::NAN],
            f32::NAN,
            &target,
            [f32::NAN, 0.0],
            [f32::INFINITY, f32::NAN],
            [f32::NAN, 1.0],
        );
        assert!(nan_imp.mover_vel_delta_xz.iter().all(|v| v.is_finite()));
        assert!(nan_imp.other_vel_delta_xz.iter().all(|v| v.is_finite()));
        assert!(nan_imp.mover_yaw_delta.is_finite());
        assert!(nan_imp.other_yaw_delta.is_finite());
        assert!(nan_imp.closing_speed_mps.is_finite());
    }
}
