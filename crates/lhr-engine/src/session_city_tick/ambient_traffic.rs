//! Host controller for ordinary pooled cars. The session's road graph also
//! contains access roads for scripts and chases. Those owners keep their own
//! routing rules. Motion and clearance here use the city tick's f32 metres.
#![forbid(unsafe_code)]

use super::{
    compute_segment_pose, dist_sq_3d, dist_sq_xz, flush_pc24, move_toward, next_prng,
    next_prng_unit, query_ground_height_bounded, road_point_position, road_point_speed,
    sanitize_direction, ActiveTrafficCarState, GameCollision, RoadNetwork, GROUND_MAX_SNAP_DELTA_M,
    ROAD_INVALID_NODE, ROAD_LANES, ROAD_ZONE_BIT, TRAFFIC_ACCEL_MPS2, TRAFFIC_BRAKE_DECEL_MPS2,
    TRAFFIC_LANE_OFFSET_M, TRAFFIC_MAX_ACTIVE_CARS, TRAFFIC_MAX_SEG_TRANSITIONS,
    TRAFFIC_SPAWN_MIN_CAR_SPACING_M, TRAFFIC_SPAWN_MIN_PLAYER_DIST_M, TRAFFIC_YIELD_DIST_M,
};
use crate::mission_load_session::collision_response::{
    PLAYER_COLLISION_RADIUS_M, VEHICLE_DEFAULT_HALF_LENGTH_M, VEHICLE_DEFAULT_HALF_WIDTH_M,
};
use crate::road_network::{emit_chain, ROAD_SUBLANES};
use crate::sledovacka::{read_road_lane_spec, ROAD_LANE_TYPE_TRAFFIC};

/// Some host graphs describe only adjacency: both fields name the next
/// point and all sublanes are unset. A missing record on a classified
/// network must never open an extra road.
fn topology_only(net: &RoadNetwork) -> bool {
    net.nodes.iter().enumerate().all(|(index, node)| {
        (0..ROAD_LANES).all(|lane| {
            let first = node.lane_flag(lane);
            first == ROAD_INVALID_NODE
                || (first == node.lane_neighbor(lane)
                    && read_road_lane_spec(net, index as u16, lane)
                        .is_some_and(|spec| spec.lane_types == [u8::MAX; ROAD_SUBLANES]))
        })
    })
}

/// A direction belongs to the originating crossing, including every intermediate
/// point up to its terminal crossing. A link's two geometric endpoints alone
/// give neither the permitted direction nor the class of road.
///
/// See mafia-re 2a0d9f5 game/ai/road_web.cpp:581 (GAME 0x55bad0) and the
/// traffic admission check in game/vehicles/C_trf_c.cpp:4043 (GAME 0x4baec0).
/// We apply that type-2 requirement to both host spawning and host turns.
fn traffic_roads(net: &RoadNetwork, crossing: u16, mut visit: impl FnMut(&[u16])) {
    let Some(node) = net.nodes.get(usize::from(crossing)) else {
        return;
    };
    let mut path = Vec::new();
    for lane in 0..ROAD_LANES {
        let first = node.lane_flag(lane);
        let terminal = node.lane_neighbor(lane);
        if first == ROAD_INVALID_NODE || terminal == ROAD_INVALID_NODE || terminal == crossing {
            continue;
        }
        let Some(spec) = read_road_lane_spec(net, crossing, lane) else {
            continue;
        };
        let next_only =
            spec.lane_types == [u8::MAX; ROAD_SUBLANES] && first == terminal && topology_only(net);
        if !next_only && !spec.lane_types.contains(&ROAD_LANE_TYPE_TRAFFIC) {
            continue;
        }
        path.clear();
        if emit_chain(
            net,
            crossing,
            first,
            &mut path,
            ROAD_INVALID_NODE,
            ROAD_INVALID_NODE,
        )
        .is_err()
        {
            continue;
        }
        let Some(&end) = path.last() else { continue };
        if end & ROAD_ZONE_BIT != 0
            || end == crossing
            || (!next_only && end != terminal)
            || path
                .iter()
                .any(|&id| road_point_position(net, id).is_none())
            || path
                .windows(3)
                .any(|p| through_link(net, p[0], p[1]) != Some(p[2]))
        {
            continue;
        }
        visit(&path);
    }
}

fn through_link(net: &RoadNetwork, prev: u16, current: u16) -> Option<u16> {
    let (a, b) = net
        .links
        .get(usize::from(current & !ROAD_ZONE_BIT))?
        .endpoints();
    let next = if a == prev {
        b
    } else if b == prev {
        a
    } else {
        return None;
    };
    (next != prev && next != current && next != ROAD_INVALID_NODE).then_some(next)
}

fn next_point(net: &RoadNetwork, prev: u16, current: u16, rng: &mut u32) -> Option<u16> {
    if current & ROAD_ZONE_BIT != 0 {
        return through_link(net, prev, current);
    }

    let mut forward = Vec::new();
    let mut reverse = None;
    traffic_roads(net, current, |path| {
        let first = path[1];
        if first == prev {
            reverse = Some(first);
        } else if !forward.contains(&first) {
            forward.push(first);
        }
    });
    if forward.is_empty() {
        reverse
    } else {
        Some(forward[next_prng(rng) as usize % forward.len()])
    }
}

#[derive(Clone, Copy)]
pub(super) struct CandidateRoadSegment {
    pub(super) from_id: u16,
    pub(super) to_id: u16,
    pub(super) length: f32,
    anchor_dist_sq: f32,
}

pub(super) fn collect_candidate_road_segments(
    net: &RoadNetwork,
    anchor: [f32; 3],
) -> Vec<CandidateRoadSegment> {
    let mut segments = Vec::new();
    for crossing in 0..net.nodes.len().min(usize::from(ROAD_ZONE_BIT)) {
        traffic_roads(net, crossing as u16, |path| {
            for pair in path.windows(2) {
                let (from_id, to_id) = (pair[0], pair[1]);
                let Some(a) = road_point_position(net, from_id) else {
                    continue;
                };
                let Some(b) = road_point_position(net, to_id) else {
                    continue;
                };
                let d2 = dist_sq_3d(a, b);
                if d2.is_finite() && d2 > 0.25 {
                    let mid = std::array::from_fn(|i| (a[i] + b[i]) * 0.5);
                    segments.push(CandidateRoadSegment {
                        from_id,
                        to_id,
                        length: d2.sqrt(),
                        anchor_dist_sq: dist_sq_xz(mid, anchor),
                    });
                }
            }
        });
    }
    segments.sort_by(|a, b| {
        a.anchor_dist_sq
            .total_cmp(&b.anchor_dist_sq)
            .then_with(|| a.from_id.cmp(&b.from_id))
            .then_with(|| a.to_id.cmp(&b.to_id))
    });
    segments
}

pub(super) struct ChosenTrafficSpawn {
    pub(super) candidate_index: usize,
    pub(super) seg: CandidateRoadSegment,
    pub(super) seg_progress: f32,
    pub(super) pos: [f32; 3],
    pub(super) dir: [f32; 3],
}

pub(super) fn select_traffic_spawn_candidate(
    net: &RoadNetwork,
    collision: &GameCollision,
    candidates: &[CandidateRoadSegment],
    start_cursor: usize,
    player_pos: Option<[f32; 3]>,
    existing_active: &[ActiveTrafficCarState],
    staged: &[ActiveTrafficCarState],
    static_obstacles: &[Obstacle],
    prng_state: &mut u32,
) -> Option<ChosenTrafficSpawn> {
    let min_player_d2 = TRAFFIC_SPAWN_MIN_PLAYER_DIST_M * TRAFFIC_SPAWN_MIN_PLAYER_DIST_M;
    let min_car_d2 = TRAFFIC_SPAWN_MIN_CAR_SPACING_M * TRAFFIC_SPAWN_MIN_CAR_SPACING_M;
    let fraction = next_prng_unit(prng_state);
    let mut fallback = None;
    for step in 0..candidates.len() {
        let idx = (start_cursor + step) % candidates.len();
        let seg = candidates[idx];
        let a = road_point_position(net, seg.from_id)?;
        let b = road_point_position(net, seg.to_id)?;
        let occupied = existing_active.iter().chain(staged);
        let used = occupied
            .clone()
            .any(|other| other.from_id == seg.from_id && other.to_id == seg.to_id);
        if used && fallback.is_some() {
            continue;
        }
        // A long road can take multiple cars. Try other positions on it
        // before leaving the pool entry inactive, never waive clearance.
        let slots = ((seg.length / TRAFFIC_SPAWN_MIN_CAR_SPACING_M) as usize)
            .clamp(1, TRAFFIC_MAX_ACTIVE_CARS);
        let first = (fraction * slots as f32) as usize;
        for n in 0..slots {
            let slot = (first + n) % slots;
            let seg_progress = (slot as f32 + 0.5) * (seg.length / slots as f32);
            let (mut pos, dir) =
                compute_segment_pose(a, b, seg_progress, seg.length, TRAFFIC_LANE_OFFSET_M);
            if player_pos.is_some_and(|pp| dist_sq_xz(pos, pp) < min_player_d2)
                || occupied
                    .clone()
                    .any(|other| dist_sq_xz(pos, other.pos) < min_car_d2)
            {
                continue;
            }
            pos[1] = query_ground_height_bounded(collision, pos, GROUND_MAX_SNAP_DELTA_M);
            if static_obstacles.iter().any(|other| {
                (pos[1] - other.pos[1]).abs() <= HEIGHT_TOLERANCE_M
                    && dist_sq_xz(pos, other.pos) < min_car_d2
            }) {
                continue;
            }
            let chosen = ChosenTrafficSpawn {
                candidate_index: idx,
                seg,
                seg_progress,
                pos,
                dir,
            };
            if !used {
                return Some(chosen);
            }
            fallback = Some(chosen);
            break;
        }
    }
    fallback
}

const STOP_MARGIN_M: f32 = 0.10;
const PEDESTRIAN_MARGIN_M: f32 = 3.0 - VEHICLE_DEFAULT_HALF_LENGTH_M - PLAYER_COLLISION_RADIUS_M;
const HEIGHT_TOLERANCE_M: f32 = 2.5;
// Extended forward lookahead (2x yield distance = 16 m center-to-center) so cruising
// traffic begins smooth progressive braking early instead of slamming brakes late.
const TRAFFIC_LOOKAHEAD_DIST_M: f32 = TRAFFIC_YIELD_DIST_M * 2.0;
// Smooth progressive sedan deceleration (m/s^2); emergency braking still scales up to
// `TRAFFIC_BRAKE_DECEL_MPS2` when clearance is critically tight.
const TRAFFIC_COMFORT_BRAKE_MPS2: f32 = 6.5;
// Measure from the front bumper so even an oblique exit has room to clear.
const STOP_LINE_M: f32 = TRAFFIC_YIELD_DIST_M + VEHICLE_DEFAULT_HALF_LENGTH_M;

/// Host right of way. Let one approach clear the crossing before the others
/// reach its centre. Otherwise perpendicular drivers can block every exit.
/// Short intermediate road points must not hide an upcoming crossing.
#[derive(Clone, Copy)]
struct Approach {
    crossing: u16,
    remaining: f32,
    pool_index: usize,
}

impl Approach {
    fn upcoming(net: &RoadNetwork, car: &ActiveTrafficCarState) -> Option<Self> {
        let (mut prev, mut id) = (car.from_id, car.to_id);
        let mut remaining = car.seg_length - car.seg_progress;
        for _ in 0..TRAFFIC_MAX_SEG_TRANSITIONS {
            if remaining > TRAFFIC_YIELD_DIST_M + STOP_LINE_M {
                break;
            }
            if id & ROAD_ZONE_BIT == 0 {
                return Some(Self {
                    crossing: id,
                    remaining,
                    pool_index: car.pool_index,
                });
            }
            let next = through_link(net, prev, id)?;
            remaining += dist_sq_3d(
                road_point_position(net, id)?,
                road_point_position(net, next)?,
            )
            .sqrt();
            prev = id;
            id = next;
        }
        None
    }

    fn yields_to(self, other: Self) -> bool {
        self.crossing == other.crossing
            && (other.remaining, other.pool_index) < (self.remaining, self.pool_index)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Obstacle {
    pos: [f32; 3],
    car_dir: Option<[f32; 3]>,
    approach: Option<Approach>,
}

impl Obstacle {
    pub(super) fn traffic(car: &ActiveTrafficCarState, net: Option<&RoadNetwork>) -> Self {
        Self {
            pos: car.pos,
            car_dir: Some(car.dir),
            approach: net.and_then(|net| Approach::upcoming(net, car)),
        }
    }

    /// Player motion has already run. Reserve a car footprint when seated
    /// and keep the smaller stopping distance for a pedestrian.
    pub(super) fn player(pos: [f32; 3], car_dir: Option<[f32; 3]>) -> Self {
        Self {
            pos,
            car_dir,
            approach: None,
        }
    }

    /// Static vehicle obstacle (police roadblock cruiser or parked commandeered car).
    pub(super) fn static_car(pos: [f32; 3], dir: [f32; 3]) -> Self {
        Self {
            pos,
            car_dir: Some(dir),
            approach: None,
        }
    }

    pub(super) fn commit(&mut self, car: &ActiveTrafficCarState) {
        // All drivers make the same right-of-way decision for this tick.
        self.pos = car.pos;
        self.car_dir = Some(car.dir);
    }

    /// Distance we can move forward before contact, holding this obstacle
    /// still for our step. Negative means the bodies already overlap.
    fn clearance(self, pos: [f32; 3], dir: [f32; 3]) -> Option<f32> {
        let dx = self.pos[0] - pos[0];
        let dz = self.pos[2] - pos[2];
        if (self.pos[1] - pos[1]).abs() > HEIGHT_TOLERANCE_M
            || dx * dx + dz * dz > TRAFFIC_LOOKAHEAD_DIST_M * TRAFFIC_LOOKAHEAD_DIST_M
        {
            return None;
        }
        let ahead = dx * dir[0] + dz * dir[2];
        let lateral = (dx * dir[2] - dz * dir[0]).abs();
        let Some(other) = self.car_dir else {
            let contact = VEHICLE_DEFAULT_HALF_LENGTH_M + PLAYER_COLLISION_RADIUS_M;
            return (lateral < VEHICLE_DEFAULT_HALF_WIDTH_M + PLAYER_COLLISION_RADIUS_M
                && ahead > -contact)
                .then_some(ahead - contact);
        };
        let other = sanitize_direction([other[0], 0.0, other[2]]);
        let cos = dir[0] * other[0] + dir[2] * other[2];
        let sin = dir[0] * other[2] - dir[2] * other[0];
        let length = VEHICLE_DEFAULT_HALF_LENGTH_M * (1.0 + cos.abs())
            + VEHICLE_DEFAULT_HALF_WIDTH_M * sin.abs();
        let width = VEHICLE_DEFAULT_HALF_WIDTH_M * (1.0 + cos.abs())
            + VEHICLE_DEFAULT_HALF_LENGTH_M * sin.abs();
        if lateral >= width || ahead <= -length {
            return None;
        }

        // Intersect contact intervals on both vehicles' axes. Using only
        // ours can trap the lead car against a follower on a bend.
        let mut enter = ahead - length;
        let mut leave = ahead + length;
        for (sep, rate, extent) in [
            (dx * other[0] + dz * other[2], cos, length),
            (dx * other[2] - dz * other[0], sin, width),
        ] {
            if rate.abs() < 1e-6 {
                if sep.abs() >= extent {
                    return None;
                }
                continue;
            }
            let projected = sep * rate.signum();
            enter = enter.max((projected - extent) / rate.abs());
            leave = leave.min((projected + extent) / rate.abs());
        }
        (leave > 0.0 && enter < leave).then_some(enter)
    }
}

/// Host driver patience applies only to actual queues, never explicit braking orders.
fn waiting_for_lane(
    car: &ActiveTrafficCarState,
    gap: f32,
    braking: bool,
    dt_ms: u32,
    waits: &mut Vec<super::TrafficYieldPatienceState>,
) -> bool {
    use super::{
        TrafficYieldPatienceState, TRAFFIC_HORN_INTERVAL_MS, TRAFFIC_HORN_PATIENCE_MS,
        TRAFFIC_HORN_PULSE_MS, TRAFFIC_RESUME_REACTION_MS,
    };
    let prior = waits
        .iter()
        .position(|e| e.frame == car.frame)
        .map(|i| waits.swap_remove(i));
    if braking || car.speed_mps >= 0.35 {
        return false;
    }
    if gap < 0.15 {
        let mut wait = prior.unwrap_or(TrafficYieldPatienceState {
            frame: car.frame,
            blocked_ms: 0,
            horn_active: false,
            horn_honk_count: 0,
            resume_delay_ms: 0,
        });
        wait.resume_delay_ms = 0;
        wait.blocked_ms = wait.blocked_ms.saturating_add(dt_ms);
        let active = wait
            .blocked_ms
            .checked_sub(TRAFFIC_HORN_PATIENCE_MS)
            .is_some_and(|elapsed| elapsed % TRAFFIC_HORN_INTERVAL_MS < TRAFFIC_HORN_PULSE_MS);
        if active && !wait.horn_active {
            wait.horn_honk_count = wait.horn_honk_count.saturating_add(1);
        }
        wait.horn_active = active;
        waits.push(wait);
    } else if let Some(mut wait) = prior {
        if wait.blocked_ms >= 300 {
            wait.blocked_ms = 0;
            wait.horn_active = false;
            wait.horn_honk_count = 0;
            wait.resume_delay_ms = TRAFFIC_RESUME_REACTION_MS;
        }
        if wait.resume_delay_ms > 0 {
            wait.resume_delay_ms = wait.resume_delay_ms.saturating_sub(dt_ms);
            if wait.resume_delay_ms > 0 {
                waits.push(wait);
            }
            return true;
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
pub(super) fn drive(
    car: &mut ActiveTrafficCarState,
    net: &RoadNetwork,
    collision: &GameCollision,
    occupied: &[Obstacle],
    index: usize,
    player: Option<Obstacle>,
    braking: bool,
    dt_sec: f32,
    rng: &mut u32,
    dt_ms: u32,
    waits: &mut Vec<super::TrafficYieldPatienceState>,
) -> f32 {
    let forward = sanitize_direction([car.dir[0], 0.0, car.dir[2]]);
    let mut desired = if braking { 0.0 } else { car.target_speed_mps };
    let mut travel_cap = f32::INFINITY;

    let obstacles = occupied[..index]
        .iter()
        .chain(&occupied[index + 1..])
        .copied()
        .chain(player);
    for obstacle in obstacles.clone() {
        if let (Some(mine), Some(other)) = (occupied[index].approach, obstacle.approach) {
            if mine.yields_to(other) {
                let gap = (mine.remaining - STOP_LINE_M).max(0.0);
                travel_cap = travel_cap.min(gap);
                let safe = (2.0 * TRAFFIC_COMFORT_BRAKE_MPS2 * gap)
                    .sqrt()
                    .min(gap * 2.0);
                desired = desired.min(safe);
            }
        }
        if let Some(distance) = obstacle.clearance(car.pos, forward) {
            let margin = if obstacle.car_dir.is_some() {
                STOP_MARGIN_M
            } else {
                PEDESTRIAN_MARGIN_M
            };
            let gap = (distance - margin).max(0.0);
            travel_cap = travel_cap.min(gap);
            let safe = (2.0 * TRAFFIC_COMFORT_BRAKE_MPS2 * gap)
                .sqrt()
                .min(gap * 2.5);
            desired = desired.min(safe);
        }
    }
    if waiting_for_lane(car, travel_cap, braking, dt_ms, waits) {
        desired = 0.0;
    }
    let rate = if desired < car.speed_mps {
        if !braking && travel_cap.is_finite() {
            let urgency = 1.0 - (travel_cap / TRAFFIC_YIELD_DIST_M).clamp(0.0, 1.0);
            let required = if travel_cap > 0.05 {
                (car.speed_mps * car.speed_mps) / (2.0 * travel_cap)
            } else {
                TRAFFIC_BRAKE_DECEL_MPS2
            };
            let progressive = TRAFFIC_COMFORT_BRAKE_MPS2
                + (TRAFFIC_BRAKE_DECEL_MPS2 - TRAFFIC_COMFORT_BRAKE_MPS2) * urgency * urgency;
            progressive
                .max(required)
                .clamp(TRAFFIC_COMFORT_BRAKE_MPS2, TRAFFIC_BRAKE_DECEL_MPS2)
        } else {
            TRAFFIC_BRAKE_DECEL_MPS2
        }
    } else {
        TRAFFIC_ACCEL_MPS2
    };
    let speed = flush_pc24(move_toward(car.speed_mps, desired, rate * dt_sec));
    let step = (speed * dt_sec).min(travel_cap);
    car.speed_mps = 0.0;
    if step <= 0.0 {
        return 0.0;
    }

    // Keep progress local until the new footprint is clear. A turn changes
    // the direction of the lane offset as well as that of the vehicle.
    let (mut from, mut to) = (car.from_id, car.to_id);
    let (mut progress, mut length) = (car.seg_progress, car.seg_length);
    let mut target = car.target_speed_mps;
    let mut remaining = step;
    for _ in 0..TRAFFIC_MAX_SEG_TRANSITIONS {
        let travel = remaining.min((length - progress).max(0.0));
        progress += travel;
        remaining -= travel;
        if remaining <= 0.0 {
            break;
        }
        let Some(next) = next_point(net, from, to, rng) else {
            break;
        };
        let (Some(a), Some(b)) = (road_point_position(net, to), road_point_position(net, next))
        else {
            break;
        };
        let distance = dist_sq_3d(a, b).sqrt();
        if !distance.is_finite() || distance <= 1e-3 {
            break;
        }
        from = to;
        to = next;
        length = distance;
        progress = 0.0;
        target = road_point_speed(net, to, rng);
    }
    let (Some(a), Some(b)) = (road_point_position(net, from), road_point_position(net, to)) else {
        return 0.0;
    };
    let (mut pos, dir) = compute_segment_pose(a, b, progress, length, car.lane_offset_m);
    // At a bend the offset lane endpoints need not meet. Spend the same
    // movement budget closing that gap and only credit the distance reached
    // along the new road. A U-turn otherwise jumps across both lanes.
    let distance = dist_sq_xz(pos, car.pos).sqrt();
    let budget = step - remaining;
    if distance > budget + 1e-3 {
        for i in [0, 2] {
            pos[i] = car.pos[i] + (pos[i] - car.pos[i]) * (budget / distance);
        }
        let dx = b[0] - a[0];
        let dz = b[2] - a[2];
        let planar = dx * dx + dz * dz;
        if planar > 1e-6 {
            let at = ((pos[0] - a[0]) * dx + (pos[2] - a[2]) * dz) / planar;
            progress = progress.min(length * at.max(0.0));
            pos[1] = a[1] + (b[1] - a[1]) * (progress / length);
        }
    }
    pos[1] = query_ground_height_bounded(collision, pos, GROUND_MAX_SNAP_DELTA_M);
    let heading = sanitize_direction([dir[0], 0.0, dir[2]]);
    for other in obstacles {
        if other.clearance(pos, heading).is_some_and(|gap| gap < 0.0) {
            return 0.0;
        }
    }
    car.from_id = from;
    car.to_id = to;
    car.seg_progress = progress;
    car.seg_length = length;
    car.pos = pos;
    car.dir = dir;
    car.target_speed_mps = target;
    if step < travel_cap && remaining <= 0.0 {
        car.speed_mps = speed;
    }
    budget
}
