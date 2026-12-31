//! Host controller for active police patrols. The car remains in city traffic
//! and on its current road segment. Combat owns each dismounted officer.
//!
//! The action, chase and siren lifetimes follow the boundaries in
//! mafia-re 2a0d9f5 game/ai/jp_ai_prislusnici.cpp:1132-1201,36-49.
//! The road search, driving and dismount tuning are host gameplay choices.
//! Distances and velocities use finite f32 metres and seconds in the session
//! precision scope. Route refresh deadlines use integer simulation time.
#![forbid(unsafe_code)]

use super::*;
use crate::combat_gameplay::HostileCombatant;
use crate::game_collision::GameCollision;
use crate::mission_load_session::city_tick::{
    compute_segment_pose, query_ground_height_bounded, road_next_neighbors, road_point_position,
    ActiveTrafficCarState,
};
use crate::mission_load_session::collision_response::VehicleCollisionResolution;
use crate::police_pursuit::{
    PolicePursuitEvent, PolicePursuitInput, PolicePursuitState, PoliceTier, POLICE_HOSTILE_ID_BASE,
};
use crate::road_network::{RoadNetwork, ROAD_INVALID_NODE, ROAD_ZONE_BIT};
use glam::Vec3;
use lhr_decomp_parity::game_actors_misc::{
    angle_to_2 as sled_angle_to_2, RoadCrossing as SledRoadCrossing, RoadNode as SledRoadNode,
    SledActorSnapshot, SledCarNode, SledCarState, SledDriver, SledElement, SledWorld, Sledovacka,
    Vec2 as SledVec2, Vec3 as SledVec3, ACTOR_PLAYER as SLED_ACTOR_PLAYER,
    ACTSTATE_ACTIVE as SLED_ACTSTATE_ACTIVE, DRIVER_MODE_CHASE, NEARNODE_NONE, SLEDF_ROBERTEK,
    SLEDF_STRAIGHT, SLED_STATUS_RUNNING, VOLE_TARGET,
};
use lhr_decomp_parity::traffic_ped_ops::{
    CarState as ParityCarState, ModelFrame as ParityModelFrame, PedestrianWorld,
    PoliceTakeoverRequest, TrafficCar as ParityTrafficCar,
    TrafficCarElement as ParityTrafficCarElement, TrafficCarWorld, TrafficElement,
    TrafficGenerator, Vec3 as PedVec3, WebNode as PedWebNode, WebPath as PedWebPath,
    WorldActor as ParityWorldActor, ACTOR_PLAYER as PED_ACTOR_PLAYER,
    ACTOR_TRAFFIC_CAR as PED_ACTOR_TRAFFIC_CAR, ANIM_USKOK_BACK_RIGHT, ANIM_USKOK_RIGHT_FRONT,
    WEBF_PEDESTRIAN as PED_WEBF_PEDESTRIAN,
};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap};

#[path = "pursuit/forced_arrest.rs"]
mod forced_arrest;

const MAX_PATROLS: usize = 2;
const FIRST_PATROL_OFFICER: u32 = POLICE_HOSTILE_ID_BASE + 2;
const END_PATROL_OFFICERS: u32 = FIRST_PATROL_OFFICER + MAX_PATROLS as u32 * 2;
const MAX_DISPATCH_DISTANCE: f32 = 200.0;
const MAX_FOOT_APPROACH: f32 = 44.0;
const OFFICER_HEALTH: i32 = 85;
const STOPPED_MPS: f32 = 0.45;
/// Cooldown between full `WebPath` A* repath queries for a single dismounted patrol officer.
const PATROL_REPATH_COOLDOWN_MS: u32 = 750;
/// Maximum full `WebPath` A* searches executed across all patrol officers in a single tick.
const MAX_PATROL_WEB_SEARCHES_PER_TICK: usize = 2;
/// Minimum horizontal goal drift (meters) that triggers a repath once cooldown expires.
const PATROL_REPATH_GOAL_DRIFT_M: f32 = 2.0;

/// An explicit officer order can still use the host surrender meter when
/// the scene has disabled automatic policing. It must not enable new crimes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PoliceResponse {
    Disabled,
    OfficerOnly,
    Automatic,
}

impl PoliceResponse {
    pub(super) fn tick(
        self,
        police: &mut PolicePursuitState,
        mut input: PolicePursuitInput,
        patrol_distance_m: Option<f32>,
    ) -> PolicePursuitEvent {
        match self {
            Self::Disabled => return PolicePursuitEvent::default(),
            Self::OfficerOnly => {
                input.fired_weapon = false;
                input.explosion_near = false;
                input.rammed_police = false;
                input.killed_officer = false;
            }
            Self::Automatic => {}
        }
        police.tick_with_patrol_distance(input, patrol_distance_m)
    }
}

fn is_roadblock_officer(id: u32) -> bool {
    (POLICE_HOSTILE_ID_BASE..FIRST_PATROL_OFFICER).contains(&id)
}

pub(super) fn is_patrol_officer(id: u32) -> bool {
    (FIRST_PATROL_OFFICER..END_PATROL_OFFICERS).contains(&id)
}

pub(super) fn is_police_officer(id: u32) -> bool {
    is_roadblock_officer(id) || is_patrol_officer(id)
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    Vec3::from_array(a).distance(Vec3::from_array(b))
}

/// Selects the next forward finite waypoint along `waypoints` beyond `0.65 m`
/// from `officer_pos`, returning `(waypoint, is_last)` without backtracking to
/// already-passed corner nodes.
#[allow(dead_code)]
fn select_next_patrol_waypoint(
    officer_pos: [f32; 3],
    waypoints: &[[f32; 3]],
) -> Option<([f32; 3], bool)> {
    let last_idx = waypoints.len().checked_sub(1)?;
    let (nearest_idx, nearest_wp) = waypoints
        .iter()
        .enumerate()
        .filter(|(_, wp)| wp.iter().all(|v| v.is_finite()))
        .min_by(|(_, a), (_, b)| {
            let da = (a[0] - officer_pos[0]).hypot(a[2] - officer_pos[2]);
            let db = (b[0] - officer_pos[0]).hypot(b[2] - officer_pos[2]);
            da.total_cmp(&db)
        })?;
    let mut start_idx = nearest_idx;
    if let Some(next_wp) = waypoints
        .get(nearest_idx + 1)
        .filter(|wp| wp.iter().all(|v| v.is_finite()))
    {
        let seg_x = next_wp[0] - nearest_wp[0];
        let seg_z = next_wp[2] - nearest_wp[2];
        let off_x = officer_pos[0] - nearest_wp[0];
        let off_z = officer_pos[2] - nearest_wp[2];
        if off_x * seg_x + off_z * seg_z > 0.0 {
            start_idx = nearest_idx + 1;
        }
    }
    for (idx, &wp) in waypoints.iter().enumerate().skip(start_idx) {
        if !wp.iter().all(|v| v.is_finite()) {
            continue;
        }
        let horiz = (wp[0] - officer_pos[0]).hypot(wp[2] - officer_pos[2]);
        if horiz.is_finite() && horiz > 0.65 {
            return Some((wp, idx == last_idx));
        }
    }
    None
}

/// A missing police model must not produce an invisible arrest or attack.
pub(super) fn officer_present(
    arena: &ModelArena,
    visuals: &[HostileVisualBinding],
    id: u32,
) -> bool {
    officer_frame(arena, visuals, id).is_some()
}

fn officer_frame(
    arena: &ModelArena,
    visuals: &[HostileVisualBinding],
    id: u32,
) -> Option<FrameKey> {
    visuals
        .iter()
        .find(|binding| {
            binding.hostile_id == id
                && !binding.defeated
                && arena.graph.frame_is_on(binding.frame).unwrap_or(false)
        })
        .map(|binding| binding.frame)
}

pub(super) fn visible(collision: &GameCollision, mut from: [f32; 3], mut to: [f32; 3]) -> bool {
    from[1] += 1.35;
    to[1] += 1.35;
    raycast_static_fraction_in_collision(
        collision,
        from,
        to,
        crate::collision_queries::COLF2_SEE_THROUGH,
    )
    .is_none_or(|f| f >= 0.99)
}

/// Traffic renames every root to "traffic_element". Check the live pool
/// and car model before considering a named, non-pooled scene cruiser.
fn police_model(name: &[u8]) -> bool {
    let name = trim_nul_bytes(name);
    let name = name
        .rsplit(|c| matches!(c, b'/' | b'\\'))
        .next()
        .unwrap_or_default();
    let stem = name.split(|&c| c == b'.').next().unwrap_or_default();
    let base = stem
        .split(|c| c.is_ascii_digit() || *c == b'_')
        .next()
        .unwrap_or_default();
    [b"POLI".as_slice(), b"POLCAD", b"POLIMFOR", b"POLIMTUD"]
        .iter()
        .any(|model| base.eq_ignore_ascii_case(model))
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct RoadGoal {
    from: u16,
    to: u16,
    length: f32,
    along: f32,
    pos: Vec3,
    direction: Vec3,
}

impl RoadGoal {
    /// A long street may have no intermediate nodes. Project onto its actual
    /// centreline so a cruiser can reverse or pull over midway down the block.
    fn projections(net: &RoadNetwork, target: Vec3) -> impl Iterator<Item = Self> + '_ {
        let crossings = (0..net.nodes.len().min(ROAD_ZONE_BIT as usize)).map(|i| i as u16);
        let links =
            (0..net.links.len().min(ROAD_ZONE_BIT as usize - 1)).map(|i| ROAD_ZONE_BIT | i as u16);
        crossings.chain(links).flat_map(move |from| {
            let origin = road_point_position(net, from).map(Vec3::from_array);
            road_next_neighbors(net, from, ROAD_INVALID_NODE)
                .into_iter()
                .filter_map(move |to| {
                    let origin = origin?;
                    let end = Vec3::from_array(road_point_position(net, to)?);
                    let delta = end - origin;
                    let length = delta.length();
                    if !length.is_finite() || delta.x.hypot(delta.z) < 0.05 {
                        return None;
                    }
                    let direction = delta / length;
                    let along = (target - origin).dot(direction).clamp(0.0, length);
                    let pos = origin + direction * along;
                    pos.is_finite().then_some(Self {
                        from,
                        to,
                        length,
                        along,
                        pos,
                        direction,
                    })
                })
        })
    }

    fn progress_on(&self, from: u16, to: u16) -> Option<f32> {
        if (from, to) == (self.from, self.to) {
            Some(self.along)
        } else if (from, to) == (self.to, self.from) {
            Some(self.length - self.along)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct RoadStep {
    next: u16,
    metres: f32,
}

/// One shortest-path tree back to the moving target, shared by all patrols.
/// Follow adjacent road points (including intermediate links) at every turn.
/// The two ends of the target segment have different costs to the pull-over point.
#[derive(Clone, Debug, PartialEq)]
struct Route {
    target: Vec3,
    refresh_at_ms: u64,
    goal: RoadGoal,
    steps: HashMap<u16, RoadStep>,
}

impl Route {
    fn plan(net: &RoadNetwork, target: Vec3, now_ms: u64) -> Option<Self> {
        // Walk the reversed adjacency when searching from the destination.
        // Incomplete or asymmetric lane tables must never create a new turn.
        let mut incoming = HashMap::<u16, Vec<(u16, f32)>>::new();
        let goal = RoadGoal::projections(net, target)
            .inspect(|edge| {
                incoming
                    .entry(edge.to)
                    .or_default()
                    .push((edge.from, edge.length));
            })
            .min_by(|a, b| {
                a.pos
                    .distance_squared(target)
                    .total_cmp(&b.pos.distance_squared(target))
            })?;
        let mut steps = HashMap::new();
        // Non-negative, finite f32 distances have the same order as their
        // unsigned bits. Node ID breaks exact ties deterministically.
        let mut queue = BinaryHeap::new();
        for (start, next, metres) in [
            (goal.from, goal.to, goal.along),
            (goal.to, goal.from, goal.length - goal.along),
        ] {
            if metres > 0.0
                && !incoming
                    .get(&next)
                    .is_some_and(|edges| edges.iter().any(|e| e.0 == start))
            {
                continue;
            }
            steps.insert(start, RoadStep { next, metres });
            queue.push(Reverse((metres.to_bits(), start)));
        }
        while let Some(Reverse((bits, current))) = queue.pop() {
            let cost = f32::from_bits(bits);
            if cost > steps[&current].metres {
                continue;
            }
            for &(neighbor, len) in incoming.get(&current).into_iter().flatten() {
                let metres = cost + len;
                if !metres.is_finite()
                    || steps
                        .get(&neighbor)
                        .is_some_and(|step| step.metres <= metres)
                {
                    continue;
                }
                steps.insert(
                    neighbor,
                    RoadStep {
                        next: current,
                        metres,
                    },
                );
                queue.push(Reverse((metres.to_bits(), neighbor)));
            }
        }
        Some(Self {
            target,
            refresh_at_ms: now_ms.saturating_add(250),
            goal,
            steps,
        })
    }

    /// Signed route distance. Negative means the short way is back along
    /// this same segment, not a jump to another road near the player.
    fn remaining(&self, net: &RoadNetwork, car: &ActiveTrafficCarState) -> Option<f32> {
        let can_reverse =
            || road_next_neighbors(net, car.to_id, ROAD_INVALID_NODE).contains(&car.from_id);
        if let Some(along) = self.goal.progress_on(car.from_id, car.to_id) {
            if along >= car.seg_progress || can_reverse() {
                return Some(along - car.seg_progress);
            }
        }
        let forward = self
            .steps
            .get(&car.to_id)
            .map(|s| car.seg_length - car.seg_progress + s.metres);
        if let Some(step) = self.steps.get(&car.from_id) {
            let reverse = car.seg_progress + step.metres;
            if forward.is_none_or(|d| reverse < d) && can_reverse() {
                return Some(-reverse);
            }
        }
        forward
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct PlayerMotion {
    pos: [f32; 3],
    velocity: Vec3,
    driving: bool,
}

impl PlayerMotion {
    fn target(self) -> Vec3 {
        Vec3::from_array(self.pos) + self.velocity.clamp_length_max(32.0) * 0.65
    }

    fn fleeing(self) -> bool {
        self.driving
            && self.velocity.length() * 3.6 >= crate::police_pursuit::STOP_SPEED_THRESHOLD_KMH
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Occupant {
    Absent,
    Seated(i32),
    OnFoot,
    Defeated,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct HiddenSeat {
    frame: FrameReferenceId,
    was_on: bool,
}

impl HiddenSeat {
    fn hide(arena: &mut ModelArena, key: FrameKey) -> Option<Self> {
        let was_on = arena.graph.frame_is_on(key).ok()?;
        arena.set_frame_on(key, 0).ok()?;
        Some(Self {
            frame: arena.lookup_reference(key),
            was_on,
        })
    }

    fn restore(self, arena: &mut ModelArena) {
        let key = FrameKey(self.frame.identity());
        if arena.lookup_reference(key) == self.frame && arena.frame(key).is_ok() {
            let _ = arena.set_frame_on(key, u32::from(self.was_on));
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Patrol {
    frame: FrameReferenceId,
    actor: Option<ActorReferenceId>,
    pool_index: usize,
    lane: f32,
    arrived: bool,
    crew: [Occupant; 2],
    hidden_seats: [Option<HiddenSeat>; 2],
}

impl Patrol {
    fn matches(&self, car: &ActiveTrafficCarState) -> bool {
        self.frame.identity() == car.frame.0
            && self.actor == car.car_actor
            && self.pool_index == car.pool_index
    }

    fn has_driver(&self) -> bool {
        matches!(self.crew[0], Occupant::Seated(_)) && !self.crew.contains(&Occupant::OnFoot)
    }

    fn restore_seat(&mut self, arena: &mut ModelArena, seat: usize) {
        if let Some(hidden) = self.hidden_seats[seat].take() {
            hidden.restore(arena);
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct PatrolOfficerPathCache {
    cached_waypoints: Vec<[f32; 3]>,
    cached_waypoint_idx: usize,
    cached_goal: [f32; 3],
    repath_cooldown_ms: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct PursuerTrafficEval {
    pub(super) last_pursuer_horn: bool,
    pub(super) last_sled_brake: bool,
    pub(super) last_ram_reported: bool,
    #[cfg(test)]
    pub(super) last_takeover_count: usize,
    #[cfg(test)]
    pub(super) last_ped_dodges: usize,
    #[cfg(test)]
    pub(super) last_traffic_yields: usize,
    #[cfg(test)]
    pub(super) last_approach_angle_rad: f32,
}

struct PatrolOfficerStep<'a> {
    officer: HostileCombatant,
    player: PlayerMotion,
    side: Vec3,
    door: Option<[f32; 3]>,
    dt_ms: u32,
    officer_paths: &'a mut BTreeMap<u32, PatrolOfficerPathCache>,
    web_searches_this_tick: &'a mut usize,
}

struct PursuitSledWorld<'a> {
    cars: BTreeMap<u32, SledCarState>,
    actors: BTreeMap<u32, SledActorSnapshot>,
    traffic_positions: Vec<SledVec3>,
    collision: &'a GameCollision,
    roads: &'a RoadNetwork,
    prng: u32,
}

impl SledWorld for PursuitSledWorld<'_> {
    fn car_mut(&mut self, car_id: u32) -> Option<&mut SledCarState> {
        self.cars.get_mut(&car_id)
    }

    fn car(&self, car_id: u32) -> Option<&SledCarState> {
        self.cars.get(&car_id)
    }

    fn actor(&self, actor_id: u32) -> Option<SledActorSnapshot> {
        self.actors.get(&actor_id).copied()
    }

    fn get_near_node(&self, pos: SledVec3) -> u16 {
        if !pos.is_finite() || self.roads.links.is_empty() {
            return NEARNODE_NONE;
        }
        let max_links = self
            .roads
            .links
            .len()
            .min((ROAD_ZONE_BIT as usize).saturating_sub(1));
        let mut best_idx = NEARNODE_NONE;
        let mut best_sq = f32::INFINITY;
        for idx in 0..max_links {
            if let Some(p) = road_point_position(self.roads, ROAD_ZONE_BIT | idx as u16) {
                let dx = p[0] - pos.x;
                let dy = p[1] - pos.y;
                let dz = p[2] - pos.z;
                let sq = dx * dx + dy * dy + dz * dz;
                if sq.is_finite() && sq < best_sq {
                    best_sq = sq;
                    best_idx = idx as u16;
                }
            }
        }
        best_idx
    }

    fn find_road_path(&self, _from: u16, _to: u16) -> Option<Vec<u16>> {
        None
    }

    fn road_node(&self, index: usize) -> Option<SledRoadNode> {
        if index >= self.roads.links.len() || index >= ROAD_ZONE_BIT as usize {
            return None;
        }
        let p = road_point_position(self.roads, ROAD_ZONE_BIT | index as u16)?;
        Some(SledRoadNode {
            pos: SledVec3::new(p[0], p[1], p[2]),
            conns: [NEARNODE_NONE, NEARNODE_NONE],
        })
    }

    fn road_crossing(&self, index: usize) -> Option<SledRoadCrossing> {
        if index >= self.roads.nodes.len() || index >= ROAD_ZONE_BIT as usize {
            return None;
        }
        let p = road_point_position(self.roads, index as u16)?;
        Some(SledRoadCrossing {
            pos: SledVec3::new(p[0], p[1], p[2]),
        })
    }

    fn prepare_and_recompile_path(&mut self, _driver: &mut SledDriver) -> bool {
        true
    }

    fn test_line_static(&self, from: SledVec3, dir: SledVec3) -> bool {
        if !from.is_finite() || !dir.is_finite() {
            return false;
        }
        raycast_static_fraction_in_collision(
            self.collision,
            [from.x, from.y + 0.8, from.z],
            [from.x + dir.x, from.y + 0.8 + dir.y, from.z + dir.z],
            crate::collision_queries::COLF2_SEE_THROUGH,
        )
        .is_some_and(|f| f < 0.99)
    }

    fn test_line_chase(&self, from: SledVec3, dir: SledVec3) -> Option<SledVec3> {
        if !from.is_finite() || !dir.is_finite() {
            return None;
        }
        let frac = raycast_static_fraction_in_collision(
            self.collision,
            [from.x, from.y + 0.8, from.z],
            [from.x + dir.x, from.y + 0.8 + dir.y, from.z + dir.z],
            crate::collision_queries::COLF2_SEE_THROUGH,
        )?;
        if frac < 0.99 {
            Some(SledVec3::new(
                from.x + dir.x * frac,
                from.y + dir.y * frac,
                from.z + dir.z * frac,
            ))
        } else {
            None
        }
    }

    fn traffic_car_positions(&self) -> Vec<SledVec3> {
        self.traffic_positions.clone()
    }

    fn next_rand(&mut self) -> u32 {
        self.prng = self
            .prng
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        (self.prng >> 16) & 0x7fff
    }
}

/// Evaluates VC6 `C_traffic_car::CoDelasTyCuraku` (`0xb9460`) for a live police
/// cruiser collision contact.
fn evaluate_police_car_ram_parity(
    car_id: u32,
    frame_id: u32,
    pos: [f32; 3],
    dir: [f32; 3],
    speed_loss_mps: f32,
    attacker_id: u32,
) -> bool {
    let mut world = TrafficCarWorld::new();
    let mut car_state = ParityCarState::new(car_id, frame_id, "poli");
    car_state.pos = PedVec3::new(
        finite_or_zero(pos[0]),
        finite_or_zero(pos[1]),
        finite_or_zero(pos[2]),
    );
    car_state.dir = PedVec3::new(
        finite_or_zero(dir[0]),
        finite_or_zero(dir[1]),
        finite_or_zero(dir[2]),
    );
    car_state.police_car = true;
    world.cars.push(car_state);
    world
        .frames
        .push(ParityModelFrame::new(frame_id, "traffic_element", "poli00.i3d"));

    let mut elem = ParityTrafficCarElement::new(car_id, car_id, frame_id);
    elem.active = true;
    elem.police = true;
    let mut traffic_car = ParityTrafficCar::new();
    traffic_car.add_slot(elem);
    traffic_car.co_delas_ty_curaku(
        car_id,
        attacker_id,
        finite_or_zero(speed_loss_mps),
        &mut world,
    ) && !world.police_reports.is_empty()
}

/// Evaluates VC6 `C_traffic_element::ObejdiTuPicovinu` (`0x51400`) to produce a
/// lateral detour waypoint when a dismounted patrol officer lacks a `WebPath` route.
fn compute_officer_detour_waypoint(
    officer_pos: [f32; 3],
    goal_pos: [f32; 3],
    collision: &GameCollision,
) -> Option<[f32; 3]> {
    if !officer_pos.iter().all(|v| v.is_finite()) || !goal_pos.iter().all(|v| v.is_finite()) {
        return None;
    }
    let mut world = PedestrianWorld::new();
    world.ground_y = Some(query_ground_height_bounded(collision, officer_pos, 2.5));
    world.web_path = PedWebPath {
        nodes: vec![
            PedWebNode {
                pos: PedVec3::new(officer_pos[0], officer_pos[1], officer_pos[2]),
                flags: PED_WEBF_PEDESTRIAN,
                width_cm: 120,
                conns: Vec::new(),
            },
            PedWebNode {
                pos: PedVec3::new(goal_pos[0], goal_pos[1], goal_pos[2]),
                flags: PED_WEBF_PEDESTRIAN,
                width_cm: 120,
                conns: Vec::new(),
            },
        ],
    };
    let mut gen = TrafficGenerator::new();
    let mut elem = TrafficElement::new();
    elem.active = true;
    elem.prev_node = 0;
    elem.node = 1;
    elem.pos = PedVec3::new(officer_pos[0], officer_pos[1], officer_pos[2]);
    elem.target = PedVec3::new(goal_pos[0], goal_pos[1], goal_pos[2]);
    if elem.obejdi_tu_picovinu(Some(PED_ACTOR_PLAYER), &mut gen, &mut world)
        && elem.target.is_finite()
    {
        Some([elem.target.x, officer_pos[1], elem.target.z])
    } else {
        None
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct PolicePatrols {
    cars: [Option<Patrol>; MAX_PATROLS],
    /// Losing a cruiser leaves its dismounted officers under combat control.
    /// Keep their models hidden until the whole response is released.
    retired_seats: Vec<HiddenSeat>,
    route: Option<Route>,
    player: PlayerMotion,
    /// Per-officer cached `WebPath` waypoints & repath cooldowns (keyed by hostile ID).
    officer_paths: BTreeMap<u32, PatrolOfficerPathCache>,
    /// VC6 `lhr_decomp_parity` police action, fight manager, police logs & chase director.
    pub(super) parity: police_pursuit_tick::PoliceParityDirector,
    /// VC6 `traffic_ped_ops::TrafficCar` registry tracking active claimed police patrol slots.
    parity_traffic_car: ParityTrafficCar,
    /// VC6 `game_actors_misc::Sledovacka` tracker for live pursuer-vs-traffic driving evaluation.
    pursuer_sled: Sledovacka,
    /// Latest live pursuer/traffic interaction & avoidance state.
    pub(super) traffic_eval: PursuerTrafficEval,
    /// Diagnostic count of full `WebPath` A* searches executed for patrol officers.
    #[cfg(test)]
    patrol_web_searches_total: usize,
}

impl GameplaySessionState {
    pub(crate) fn police_roadblock_frames(&self) -> impl Iterator<Item = FrameKey> + '_ {
        self.police_roadblock_models.iter().map(|m| m.root())
    }

    /// Read directly from the live traffic owner, including a stopped unit
    /// while its crew is on foot.
    pub fn police_pursuers(&self) -> impl Iterator<Item = &ActiveTrafficCarState> {
        self.city_tick.traffic_cars.iter().filter(|car| {
            self.police_patrols
                .cars
                .iter()
                .flatten()
                .any(|patrol| patrol.matches(car))
                && !self.vehicle_disabled(car.frame)
                && !(self.in_car.is_some() && self.in_car == car.car_actor)
        })
    }

    pub fn police_officer_count(&self) -> usize {
        self.hostile_ai
            .shooters()
            .iter()
            .filter(|s| is_police_officer(s.id) && s.health > 0)
            .count()
    }

    pub fn patrol_officer_count(&self) -> usize {
        self.hostile_ai
            .shooters()
            .iter()
            .filter(|s| is_patrol_officer(s.id) && s.health > 0)
            .count()
    }

    /// World sirens require a live response (or player-toggled cruiser siren via `KeyK`),
    /// even if a save restored a wanted tier before any cars or roadblocks have been acquired.
    pub fn police_siren_active(&self) -> bool {
        if self.player_police_siren_active && self.in_car.is_some() && !self.combat.game_over {
            return true;
        }
        self.police.siren_active()
            && !self.combat.game_over
            && (self
                .police_pursuers()
                .any(|car| distance(car.pos, self.police_patrols.player.pos) < 110.0)
                || (self
                    .police_roadblock_frames()
                    .any(|frame| !self.vehicle_disabled(frame))
                    && self
                        .police_roadblock_pos
                        .is_some_and(|p| distance(p, self.police_patrols.player.pos) < 110.0)))
    }
}

impl MissionLoadSession {
    /// Prefer a clear stretch of road ahead, using the road heading rather
    /// than the player's facing when they are standing off the street.
    pub(super) fn roadblock_pose(&self, player: [f32; 3]) -> Option<([f32; 3], f32)> {
        let yaw = wrap_angle(finite_or_zero(self.gameplay_tick.player_yaw));
        let forward = Vec3::from_array(direction_from_yaw(yaw));
        let origin = Vec3::from_array(player);
        let probe = origin + forward * 55.0;
        let Some(net) = self.roads.network() else {
            return Some((probe.to_array(), yaw));
        };
        let mut best = f32::INFINITY;
        let mut pose = None;
        for road in RoadGoal::projections(net, probe) {
            // A long block can cross the entire search area without a node
            // in range. Sample along the same edge if its closest point is
            // too near the player or occupied by live traffic.
            for offset in [0.0, -10.0, 10.0, -25.0, 25.0, -45.0, 45.0] {
                let along = (road.along + offset).clamp(0.0, road.length);
                let point = road.pos + road.direction * (along - road.along);
                let delta = point - origin;
                let score = point.distance_squared(probe);
                if score >= best
                    || delta.dot(forward) <= 0.0
                    || !(45.0..=80.0).contains(&delta.x.hypot(delta.z))
                    || self
                        .gameplay_tick
                        .city_tick
                        .traffic_cars
                        .iter()
                        .any(|c| point.distance_squared(Vec3::from_array(c.pos)) < 7.0 * 7.0)
                {
                    continue;
                }
                let dir = if road.direction.dot(forward) < 0.0 {
                    -road.direction
                } else {
                    road.direction
                };
                best = score;
                pose = Some((point.to_array(), yaw_from_direction(dir.to_array())));
            }
        }
        pose
    }

    fn allows_police_response(&self) -> bool {
        let gt = &self.gameplay_tick;
        gt.race_grid.is_none()
            && !gt.championship.active
            && !gt.autodrom_race.active
            && !gt.campaign_chapter.active
            && !gt.campaign_chapter.extreme.active
            && !gt.active_mission_name.eq_ignore_ascii_case("EXTREME")
            && !gt
                .active_mission_name
                .eq_ignore_ascii_case("mise06-autodrom")
            && (!self.freeride_selection_adopted || self.freeride.police_density > 0.0)
    }

    /// C_shvestky::Tick skips crime evaluation when inactive (mafia-re
    /// 2a0d9f5 game/ai/C_shvestky.cpp:225-228). Freeride uses its selected
    /// density. An Open-only controller need not have selected a chapter.
    pub(in crate::mission_load_session) fn police_enabled(&self) -> bool {
        if self.gameplay_tick.mission_scripts.m62.m7_police_stopped {
            return false;
        }
        if !self.allows_police_response() {
            return false;
        }
        if self.freeride_selection_adopted || self.police_init.active() {
            return true;
        }
        let name = &self.gameplay_tick.active_mission_name;
        if !name.is_empty() {
            return !crate::campaign_missions::script_owns_chapter(name);
        }
        let scripted = self.game_initialized
            || self.player_select().is_some()
            || self
                .loader
                .as_ref()
                .is_some_and(|loader| !loader.content.programs().is_empty());
        !scripted
            || !self
                .open_mission_name()
                .and_then(|name| std::str::from_utf8(name).ok())
                .is_some_and(crate::campaign_missions::script_owns_chapter)
    }

    pub(super) fn prepare_police_response(&mut self, rammed: bool) -> PoliceResponse {
        // The officer action retires on game over. Its completed arrest
        // must still block CHANGE_MISSION until the game is retried.
        if self.gameplay_tick.combat.game_over && self.gameplay_tick.police.is_busted() {
            return PoliceResponse::Disabled;
        }
        if self.police_enabled() {
            if rammed && !self.gameplay_tick.combat.game_over {
                if let Some(action) = &mut self.ai_manager.police.patrol_action {
                    action.retain_independent_pursuit();
                }
                let speed_loss = finite_or_zero(
                    self.gameplay_tick.prev_car_speed_mps.abs()
                        - self.gameplay_tick.car_speed_mps.abs(),
                )
                .max(4.0);
                let rammed_car_id = self
                    .gameplay_tick
                    .police_pursuers()
                    .next()
                    .and_then(|c| c.car_actor)
                    .map(|a| a.identity());
                self.record_police_ram_parity(speed_loss, rammed_car_id);
                self.gameplay_tick
                    .police_patrols
                    .traffic_eval
                    .last_ram_reported = true;
            }
            return PoliceResponse::Automatic;
        }
        if self.allows_police_response()
            && self.gameplay_tick.police.tier() == PoliceTier::Arrest
            && self.has_ordered_arrest()
        {
            if self.has_police_response() {
                self.release_police_roadblocks();
            }
            return PoliceResponse::OfficerOnly;
        }
        self.disable_police_response();
        PoliceResponse::Disabled
    }

    pub(super) fn disable_police_response(&mut self) {
        if self.has_police_response() {
            self.release_police_roadblocks();
        }
        self.gameplay_tick.police_patrols.parity = Default::default();
        self.gameplay_tick.police_patrols.traffic_eval = PursuerTrafficEval::default();
        self.gameplay_tick.police.reset();
        self.gameplay_tick.police_alert = PoliceAlertKind::None;
        self.gameplay_tick.police_progress = 0.0;
    }

    fn has_police_response(&self) -> bool {
        let gt = &self.gameplay_tick;
        self.ai_manager.police.patrol_action.is_some()
            || gt.police_patrols.cars.iter().any(Option::is_some)
            || !gt.police_patrols.retired_seats.is_empty()
            || gt.police_patrols.route.is_some()
            || gt.police_patrols.player != PlayerMotion::default()
            || !gt.police_patrols.officer_paths.is_empty()
            || gt.police_roadblock_pos.is_some()
            || !gt.police_roadblock_models.is_empty()
            || gt
                .hostile_ai
                .shooters()
                .iter()
                .any(|s| is_police_officer(s.id))
            || gt
                .hostile_visuals
                .iter()
                .any(|b| is_police_officer(b.hostile_id))
    }

    pub(super) fn restore_police_officer_allowed(&self, id: u32) -> bool {
        if !is_police_officer(id) {
            return true;
        }
        match self.gameplay_tick.police.tier() {
            PoliceTier::Shootout => true,
            PoliceTier::Arrest => is_patrol_officer(id),
            _ => false,
        }
    }

    fn eligible_police_car(&self, car: &ActiveTrafficCarState) -> bool {
        let gt = &self.gameplay_tick;
        if gt.vehicle_disabled(car.frame)
            || (gt.in_car.is_some() && gt.in_car == car.car_actor)
            || !car.pos.iter().all(|v| v.is_finite())
            || self.arena.frame(car.frame).is_err()
            || gt
                .city_tick
                .commandeered_traffic_cars
                .iter()
                .any(|&(idx, _, frame)| idx == car.pool_index || frame == car.frame)
        {
            return false;
        }
        let pool = self
            .traffic_car_statics
            .v_elems_external
            .get(car.pool_index);
        if let Some(elem) = pool {
            if elem.frame != Some(car.frame)
                || elem.car != car.car_actor
                || elem.taken_over
                || elem.driver_out
                || elem.swapped
                || !elem.active
                || self.traffic_car_statics.scipni_vcil
                || !self.arena.graph.frame_is_on(car.frame).unwrap_or(false)
            {
                return false;
            }
        }
        self.is_police_car_model(car.frame, car.car_actor, pool)
    }

    fn is_police_car_model(
        &self,
        frame: FrameKey,
        actor: Option<ActorReferenceId>,
        pool: Option<&crate::traffic_car_actor::TrafficCarElement>,
    ) -> bool {
        if let Some(actor) = actor {
            if self.resolve_live_actor_frame(actor) != Some(frame) {
                return false;
            }
            if self
                .loader
                .as_ref()
                .and_then(|loader| loader.content.actors.world.car(actor).ok())
                .and_then(|car| car.model_name())
                .is_some_and(police_model)
            {
                return true;
            }
        }
        if pool.is_some_and(|e| e.police) {
            return true;
        }
        self.arena
            .model_file_name_or_empty(ModelKey(frame))
            .is_ok_and(police_model)
            || (pool.is_none() && police_model(actor_frame_name(&self.arena, frame)))
    }

    /// City activation owns the pool order and the actual road placement.
    /// Reserve its last free slot only if the active cars lack a patrol.
    pub(in crate::mission_load_session) fn patrol_pool_reservation(
        &self,
        city: &CityTickState,
    ) -> Option<usize> {
        let gt = &self.gameplay_tick;
        if !self.police_enabled()
            || city
                .traffic_cars
                .iter()
                .any(|car| self.eligible_police_car(car))
        {
            return None;
        }
        self.traffic_car_statics
            .v_elems_external
            .iter()
            .enumerate()
            .find_map(|(index, elem)| {
                let frame = elem.frame?;
                (!elem.taken_over
                    && !elem.driver_out
                    && !elem.swapped
                    && (gt.in_car.is_none() || gt.in_car != elem.car)
                    && !gt.vehicle_disabled(frame)
                    && self.arena.frame(frame).is_ok()
                    && !city.traffic_cars.iter().any(|car| car.pool_index == index)
                    && !city
                        .commandeered_traffic_cars
                        .iter()
                        .any(|&(i, _, f)| i == index || f == frame)
                    && self.is_police_car_model(frame, elem.car, Some(elem)))
                .then_some(index)
            })
    }

    pub(in crate::mission_load_session) fn nearest_police_officer(
        &mut self,
        player: [f32; 3],
    ) -> Option<f32> {
        let ordered = self.nearest_ordered_officer(player, false);
        self.gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .filter(|s| is_police_officer(s.id) && s.health > 0)
            .filter(|s| {
                (s.pos[1] - player[1]).abs() <= 2.5
                    && officer_present(&self.arena, &self.gameplay_tick.hostile_visuals, s.id)
                    && visible(&self.collision, s.pos, player)
            })
            .map(|s| distance(s.pos, player))
            .chain(ordered)
            .filter(|d| d.is_finite())
            .reduce(f32::min)
    }

    fn occupied_patrol(&self, car: &ActiveTrafficCarState) -> bool {
        self.eligible_police_car(car)
            && self.arena.graph.frame_is_on(car.frame).unwrap_or(false)
            && self
                .gameplay_tick
                .police_patrols
                .cars
                .iter()
                .flatten()
                .any(|patrol| {
                    patrol.matches(car)
                        && patrol.frame == self.arena.lookup_reference(car.frame)
                        && patrol.has_driver()
                })
    }

    /// Returns `true` when the player's currently driven `car_actor` is a Lost Heaven
    /// police cruiser (`POLI*`, `POLCAD*`, `POLIMFOR*`, `POLIMTUD*`, or traffic `police` flag).
    pub(in crate::mission_load_session) fn is_driven_car_police(
        &self,
        car_actor: ActorReferenceId,
    ) -> bool {
        let Some(frame) = self.resolve_live_actor_frame(car_actor) else {
            return false;
        };
        let pool = self
            .traffic_car_statics
            .v_elems_external
            .iter()
            .find(|e| e.car == Some(car_actor) || e.frame == Some(frame));
        self.is_police_car_model(frame, Some(car_actor), pool)
    }

    /// Horizontal distance (meters) from `player` to the nearest active police cruiser
    /// or deployed roadblock cruiser (including ambient patrols and parked scene cruisers
    /// prior to pursuit, excluding the player's own driven vehicle).
    pub(in crate::mission_load_session) fn nearest_ambient_police_cruiser(
        &self,
        player: [f32; 3],
    ) -> Option<f32> {
        let driven_frame = self
            .gameplay_tick
            .in_car
            .and_then(|actor| self.resolve_live_actor_frame(actor));
        let traffic_cruisers = self
            .gameplay_tick
            .city_tick
            .traffic_cars
            .iter()
            .filter(|car| Some(car.frame) != driven_frame && self.eligible_police_car(car))
            .map(|car| distance(car.pos, player));
        let roadblocks = self
            .gameplay_tick
            .police_roadblock_frames()
            .filter(|&frame| {
                Some(frame) != driven_frame && !self.gameplay_tick.vehicle_disabled(frame)
            })
            .filter_map(|frame| self.frame_world_or_local_pos(frame))
            .map(|pos| distance(pos, player));
        let scene_cruisers = self
            .live_vehicle_frames()
            .into_iter()
            .filter(|&frame| {
                Some(frame) != driven_frame
                    && !self.gameplay_tick.vehicle_disabled(frame)
                    && self.is_police_car_model(frame, None, None)
            })
            .filter_map(|frame| self.frame_world_or_local_pos(frame))
            .map(|pos| distance(pos, player));
        traffic_cruisers
            .chain(roadblocks)
            .chain(scene_cruisers)
            .filter(|d| d.is_finite())
            .reduce(f32::min)
    }

    pub(in crate::mission_load_session) fn nearest_patrol_car(
        &mut self,
        player: [f32; 3],
    ) -> Option<f32> {
        if !self.gameplay_tick.police.siren_active() {
            return None;
        }
        let ordered = self.nearest_ordered_officer(player, true);
        self.gameplay_tick
            .police_pursuers()
            .filter(|car| self.occupied_patrol(car))
            .map(|car| distance(car.pos, player))
            .chain(ordered)
            .filter(|d| d.is_finite())
            .reduce(f32::min)
    }

    pub(super) fn rammed_police(&self, collision: Option<VehicleCollisionResolution>) -> bool {
        let Some(hit) = collision.and_then(|c| c.vehicle_contact) else {
            return false;
        };
        let gt = &self.gameplay_tick;
        if hit.speed_loss_mps <= 3.5
            || gt.vehicle_disabled(hit.frame)
            || !self.arena.graph.frame_is_on(hit.frame).unwrap_or(false)
        {
            return false;
        }
        let attacker_id = self
            .game_inline
            .get_player()
            .map_or(1, |actor| actor.identity());
        if gt.police_roadblock_frames().any(|frame| frame == hit.frame) {
            return evaluate_police_car_ram_parity(
                hit.frame.0.saturating_add(1),
                hit.frame.0,
                hit.point,
                [0.0, 0.0, 1.0],
                hit.speed_loss_mps,
                attacker_id,
            );
        }
        if let Some(car) = gt
            .city_tick
            .traffic_cars
            .iter()
            .find(|car| car.frame == hit.frame && self.eligible_police_car(car))
        {
            let car_id = car
                .car_actor
                .map_or(car.frame.0.saturating_add(1), |a| a.identity());
            return evaluate_police_car_ram_parity(
                car_id,
                car.frame.0,
                car.pos,
                car.dir,
                hit.speed_loss_mps,
                attacker_id,
            );
        }
        false
    }

    /// Traffic crew meshes belong to the pool. Once its car is taken, keep
    /// both seats empty even when ending the response or restoring a save.
    /// The city owner restores their original visibility at session teardown.
    pub(super) fn hide_taken_traffic_seats(&mut self) {
        let ejected_drivers = &self.gameplay_tick.carjacked_drivers;
        let city = &mut self.gameplay_tick.city_tick;
        for &(index, actor, frame) in &city.commandeered_traffic_cars {
            let Some(elem) = self.traffic_car_statics.v_elems_external.get(index) else {
                continue;
            };
            if elem.frame != Some(frame) || elem.car != Some(actor) {
                continue;
            }
            for key in [elem.driver_model, elem.passenger_model]
                .into_iter()
                .flatten()
            {
                if ejected_drivers.iter().any(|d| d.frame == key) {
                    continue;
                }
                if self.arena.graph.frame_is_on(key).unwrap_or(false) {
                    city_tick::save_frame_state_once(&self.arena, &mut city.saved_frames, key);
                    let _ = self.arena.set_frame_on(key, 0);
                }
            }
        }
    }

    /// A save can restore officers on foot and the disabled pool cars, but
    /// contains no reusable patrol claims. Never put a second crew inside
    /// those wrecks. Leave ordinary running traffic under the city owner.
    pub(super) fn hide_restored_patrol_seats(&mut self) {
        self.hide_taken_traffic_seats();
        if self.gameplay_tick.patrol_officer_count() == 0 {
            return;
        }
        for elem in &self.traffic_car_statics.v_elems_external {
            let Some(frame) = elem.frame else { continue };
            if !self.gameplay_tick.vehicle_disabled(frame)
                || !self.is_police_car_model(frame, elem.car, Some(elem))
            {
                continue;
            }
            for key in [elem.driver_model, elem.passenger_model]
                .into_iter()
                .flatten()
            {
                if let Some(seat) = HiddenSeat::hide(&mut self.arena, key) {
                    self.gameplay_tick.police_patrols.retired_seats.push(seat);
                }
            }
        }
    }

    pub(super) fn release_patrol_cars(&mut self) {
        self.ai_manager.police.patrol_action = None;
        let mut response = std::mem::take(&mut self.gameplay_tick.police_patrols);
        let mut tc_world = TrafficCarWorld::new();
        for idx in 0..response.parity_traffic_car.elems.len() {
            if let Some(ref elem) = response.parity_traffic_car.elems[idx] {
                if elem.active {
                    let cid = elem.car_id;
                    let fid = elem.frame_id.unwrap_or(cid);
                    tc_world.cars.push(ParityCarState::new(cid, fid, "poli"));
                    tc_world
                        .frames
                        .push(ParityModelFrame::new(fid, "traffic_element", "poli00.i3d"));
                }
            }
            let _ = response
                .parity_traffic_car
                .deactivate_elem(idx, false, &mut tc_world);
        }
        for elem in response.parity_traffic_car.elems.iter_mut().flatten() {
            elem.destroy();
        }
        for mut patrol in response.cars.into_iter().flatten() {
            patrol.restore_seat(&mut self.arena, 0);
            patrol.restore_seat(&mut self.arena, 1);
            // Give control back on the actual current edge, with the same
            // pool identity. The ambient driver's cruising speed is untouched.
            if let Some(car) = self
                .gameplay_tick
                .city_tick
                .traffic_cars
                .iter_mut()
                .find(|c| patrol.matches(c) && self.arena.lookup_reference(c.frame) == patrol.frame)
            {
                car.lane_offset_m = patrol.lane;
            }
        }
        // A pool element can have been claimed more than once. Restore
        // the oldest owner last, including seats that began switched off.
        for seat in response.retired_seats.into_iter().rev() {
            seat.restore(&mut self.arena);
        }
        self.hide_taken_traffic_seats();
    }

    pub(super) fn update_police_response(&mut self, pos: [f32; 3], dt_ms: u32) {
        self.hide_taken_traffic_seats();
        if !self.gameplay_tick.police.siren_active()
            || self.gameplay_tick.combat.game_over
            || !self.police_enabled()
        {
            // M45 owns evasion. Release the corresponding case once so a
            // persistent offense cannot dispatch a fresh patrol on escape.
            if self.gameplay_tick.police.tier() == PoliceTier::Clear {
                if let Some(action) = self
                    .ai_manager
                    .police
                    .patrol_action
                    .as_ref()
                    .filter(|action| action.manager_requested())
                {
                    self.police_init.release_script_arrest(action.suspect, true);
                }
            }
            if self.has_police_response() {
                self.release_police_roadblocks();
            }
            return;
        }

        let mut response = std::mem::take(&mut self.gameplay_tick.police_patrols);
        let gt = &self.gameplay_tick;
        let driving = gt.in_car.is_some();
        let velocity = if driving {
            Vec3::from_array(direction_from_yaw(gt.player_yaw)) * finite_or_zero(gt.car_speed_mps)
        } else if !response.player.driving && dt_ms > 0 {
            let delta = Vec3::from_array(pos) - Vec3::from_array(response.player.pos);
            let velocity = Vec3::new(delta.x, 0.0, delta.z) * (1_000.0 / dt_ms as f32);
            if velocity.length_squared() <= 6.0 * 6.0 {
                velocity
            } else {
                Vec3::ZERO
            }
        } else {
            Vec3::ZERO
        };
        response.player = PlayerMotion {
            pos,
            velocity,
            driving,
        };

        // Preserve claims across traffic vector reordering. Scripted chase
        // cars have their own actors and never claim an ambient pool index.
        let mut candidates: Vec<_> = gt
            .city_tick
            .traffic_cars
            .iter()
            .filter(|car| self.eligible_police_car(car))
            .collect();
        let target = response.player.target();
        let network = self.roads.network();
        if candidates.is_empty() {
            response.route = None;
        } else if response.route.as_ref().is_none_or(|r| {
            r.target.distance_squared(target) > 16.0
                || (gt.elapsed_ms >= r.refresh_at_ms && r.target.distance_squared(target) > 0.25)
        }) {
            response.route = network.and_then(|net| Route::plan(net, target, gt.elapsed_ms));
        }
        let route = response.route.as_ref().zip(network);
        let route_length = |car: &ActiveTrafficCarState| {
            route
                .and_then(|(route, net)| route.remaining(net, car))
                .map_or(f32::INFINITY, f32::abs)
        };
        candidates.retain(|car| {
            route_length(car).is_finite()
                || (distance(car.pos, pos) <= 9.0 && car.speed_mps.abs() <= STOPPED_MPS)
                || response
                    .cars
                    .iter()
                    .flatten()
                    .any(|p| p.matches(car) && !p.has_driver())
        });
        candidates.sort_by(|a, b| route_length(a).total_cmp(&route_length(b)));
        for unit in &mut response.cars {
            if unit.as_ref().is_some_and(|p| {
                !candidates
                    .iter()
                    .any(|c| p.matches(c) && self.arena.lookup_reference(c.frame) == p.frame)
            }) {
                if let Some(old) = unit.take() {
                    response
                        .retired_seats
                        .extend(old.hidden_seats.into_iter().flatten());
                }
            }
        }
        let limit = if gt.police.tier() == PoliceTier::Shootout {
            MAX_PATROLS
        } else {
            1
        };

        // Live VC6 `C_traffic_car::HulaaaaaMuf` (`0xb8940`) takeover evaluation
        // across eligible police traffic cruisers.
        let suspect_id = self
            .game_inline
            .get_player()
            .map_or(1, |actor| actor.identity());
        let mut tc_world = TrafficCarWorld::new();
        tc_world.actors.push(ParityWorldActor::new(
            suspect_id,
            PED_ACTOR_PLAYER,
            PedVec3::new(
                finite_or_zero(pos[0]),
                finite_or_zero(pos[1]),
                finite_or_zero(pos[2]),
            ),
            PedVec3::UNIT_Z,
        ));
        let mut parity_traffic_car = ParityTrafficCar::new();
        let mut elem_to_pool: Vec<(u32, usize)> = Vec::new();
        for car in &candidates {
            let cid = car
                .car_actor
                .map_or(car.frame.0.saturating_add(1), |a| a.identity());
            let fid = car.frame.0;
            let mut cs = ParityCarState::new(cid, fid, "poli");
            cs.pos = PedVec3::new(car.pos[0], car.pos[1], car.pos[2]);
            cs.dir = PedVec3::new(car.dir[0], car.dir[1], car.dir[2]);
            cs.speed = finite_or_zero(car.speed_mps).abs();
            cs.police_car = true;
            tc_world.cars.push(cs);
            let mut mf = ParityModelFrame::new(fid, "traffic_element", "poli00.i3d");
            mf.pos = PedVec3::new(car.pos[0], car.pos[1], car.pos[2]);
            mf.dir = PedVec3::new(car.dir[0], car.dir[1], car.dir[2]);
            mf.on = true;
            tc_world.frames.push(mf);
            let mut elem = ParityTrafficCarElement::new(cid, cid, fid);
            elem.active = true;
            elem.police = true;
            parity_traffic_car.add_slot(elem);
            elem_to_pool.push((cid, car.pool_index));
        }
        let mut taken_over_cars = Vec::new();
        parity_traffic_car.hulaaaaa_muf(
            PoliceTakeoverRequest {
                target_actor_id: Some(suspect_id),
                max_cars: limit as i32,
                in_front: false,
                filter_car_id: None,
                range_sq: MAX_DISPATCH_DISTANCE * MAX_DISPATCH_DISTANCE,
            },
            &mut taken_over_cars,
            &mut tc_world,
        );
        let taken_over_pools: Vec<usize> = parity_traffic_car
            .elems
            .iter()
            .flatten()
            .filter(|e| e.taken_over)
            .filter_map(|e| {
                elem_to_pool
                    .iter()
                    .find(|&&(cid, _)| cid == e.car_id)
                    .map(|&(_, pool_idx)| pool_idx)
            })
            .collect();
        response.parity_traffic_car = parity_traffic_car;
        #[cfg(test)]
        {
            response.traffic_eval.last_takeover_count = taken_over_cars.len();
        }
        if !taken_over_pools.is_empty() {
            candidates.sort_by(|a, b| {
                let a_pri = !taken_over_pools.contains(&a.pool_index);
                let b_pri = !taken_over_pools.contains(&b.pool_index);
                a_pri
                    .cmp(&b_pri)
                    .then_with(|| route_length(a).total_cmp(&route_length(b)))
            });
        }
        let _ = (taken_over_cars.len(), response.traffic_eval.last_ram_reported);

        for car in candidates {
            if distance(car.pos, pos) > MAX_DISPATCH_DISTANCE
                || response.cars.iter().flatten().any(|p| p.matches(car))
            {
                continue;
            }
            // A restored or dismounted officer whose car was lost remains
            // on foot. Do not assign their identity to a replacement crew.
            let Some((_, unit)) =
                response.cars[..limit]
                    .iter_mut()
                    .enumerate()
                    .find(|(slot, unit)| {
                        let first = FIRST_PATROL_OFFICER + (*slot * 2) as u32;
                        unit.is_none()
                            && !gt
                                .hostile_ai
                                .shooters()
                                .iter()
                                .any(|s| (first..first + 2).contains(&s.id) && s.health > 0)
                    })
            else {
                break;
            };
            let passenger = self
                .traffic_car_statics
                .v_elems_external
                .get(car.pool_index)
                .and_then(|e| e.passenger_model)
                .is_some();
            *unit = Some(Patrol {
                frame: self.arena.lookup_reference(car.frame),
                actor: car.car_actor,
                pool_index: car.pool_index,
                lane: car.lane_offset_m,
                arrived: false,
                crew: [
                    Occupant::Seated(OFFICER_HEALTH),
                    if passenger {
                        Occupant::Seated(OFFICER_HEALTH)
                    } else {
                        Occupant::Absent
                    },
                ],
                hidden_seats: [None; 2],
            });
        }

        self.update_patrol_crews(&mut response, dt_ms);
        self.evaluate_pursuer_pedestrian_avoidance(&mut response, dt_ms);
        self.gameplay_tick.police_patrols = response;
        self.sync_police_parity_tick(pos, dt_ms);
        self.observe_script_patrol(pos);
    }

    /// Evaluates VC6 `C_car::ChcesMeSejmout` and `C_traffic_element::{Tick, SetPanic}`
    /// for active city pedestrians near moving police pursuit cruisers.
    fn evaluate_pursuer_pedestrian_avoidance(
        &mut self,
        response: &mut PolicePatrols,
        dt_ms: u32,
    ) {
        if self.gameplay_tick.city_tick.pedestrians.is_empty() {
            return;
        }
        let active_cruisers: Vec<(u32, [f32; 3], [f32; 3], f32)> = self
            .gameplay_tick
            .city_tick
            .traffic_cars
            .iter()
            .filter(|car| {
                response.cars.iter().flatten().any(|p| p.matches(car))
                    && car.speed_mps.is_finite()
                    && car.speed_mps.abs() > 0.5
                    && car.pos.iter().all(|v| v.is_finite())
            })
            .map(|car| {
                let cid = car
                    .car_actor
                    .map_or(car.frame.0.saturating_add(1), |a| a.identity());
                (cid, car.pos, car.dir, car.speed_mps.abs())
            })
            .collect();
        if active_cruisers.is_empty() {
            return;
        }

        let mut panic_origins: Vec<[f32; 3]> = Vec::new();
        let mut dodge_count = 0usize;
        let horn_active = response.traffic_eval.last_pursuer_horn;

        for (cid, cpos, cdir, cspeed) in active_cruisers {
            let mut cruiser_state = ParityCarState::new(cid, cid, "poli");
            cruiser_state.pos = PedVec3::new(cpos[0], cpos[1], cpos[2]);
            cruiser_state.dir = PedVec3::new(cdir[0], cdir[1], cdir[2]);
            cruiser_state.speed = cspeed;
            cruiser_state.velocity = cruiser_state.dir * cspeed;
            cruiser_state.police_car = true;
            cruiser_state.chces_me_sejmout_radius_sq = 12.0 * 12.0;

            let nearby_peds: Vec<(u32, [f32; 3], f32)> = self
                .gameplay_tick
                .city_tick
                .pedestrians
                .iter()
                .filter(|ped| !ped.defeated && ped.pos.iter().all(|v| v.is_finite()))
                .filter(|ped| distance(ped.pos, cpos) <= 14.0)
                .map(|ped| (ped.frame.0, ped.pos, ped.yaw))
                .collect();
            if nearby_peds.is_empty() {
                continue;
            }

            for (ped_fid, ppos, pyaw) in nearby_peds {
                let ped_vec = PedVec3::new(ppos[0], ppos[1], ppos[2]);
                let in_danger = cruiser_state.chces_me_sejmout(ped_vec, 1.0);
                if !in_danger && !horn_active {
                    continue;
                }
                let mut ped_world = PedestrianWorld::new();
                ped_world.ground_y = Some(ppos[1]);
                ped_world.render_number = 1;
                let mut pf = ParityModelFrame::new(ped_fid, "ped", "ped.i3d");
                pf.pos = ped_vec;
                pf.on = true;
                pf.render_number = 1;
                ped_world.add_frame(pf);

                let mut car_actor = ParityWorldActor::new(
                    cid,
                    PED_ACTOR_TRAFFIC_CAR,
                    cruiser_state.pos,
                    cruiser_state.dir,
                );
                car_actor.velocity = cruiser_state.velocity;
                car_actor.speed = cspeed;
                car_actor.chces_me_sejmout_hit = in_danger;
                ped_world.actors.push(car_actor);

                let mut gen = TrafficGenerator::new();
                gen.t_horn = if horn_active { 500 } else { 0 };
                let mut elem = TrafficElement::new();
                elem.active = true;
                elem.frame_id = Some(ped_fid);
                elem.pos = ped_vec;
                let (sy, cy) = wrap_angle(finite_or_zero(pyaw)).sin_cos();
                elem.dir = PedVec3::new(sy, 0.0, cy);
                elem.target = ped_vec + elem.dir * 5.0;
                elem.machine_idx = gen.add_element(0);
                elem.tick(dt_ms.max(16), 0, &mut gen, &mut ped_world);

                let jumped_aside =
                    (ANIM_USKOK_RIGHT_FRONT..=ANIM_USKOK_BACK_RIGHT + 1).contains(&elem.anim_next);
                if jumped_aside || in_danger {
                    elem.set_panic(cruiser_state.pos, &mut ped_world);
                    if elem.fleeing || jumped_aside {
                        dodge_count += 1;
                        if !panic_origins.contains(&cpos) {
                            panic_origins.push(cpos);
                        }
                    }
                }
            }
        }

        for origin in panic_origins {
            self.gameplay_tick
                .city_tick
                .trigger_pedestrian_panic(origin, 14.0);
        }
        #[cfg(test)]
        {
            response.traffic_eval.last_ped_dodges = dodge_count;
        }
        let _ = dodge_count;
    }

    fn move_patrol_officer(
        &mut self,
        officer: HostileCombatant,
        player: PlayerMotion,
        side: Vec3,
        door: Option<[f32; 3]>,
        dt_ms: u32,
    ) {
        let (goal, hold) = if let Some(door) = door {
            (Vec3::from_array(door), 0.25)
        } else {
            let hold = if self.gameplay_tick.police.tier() == PoliceTier::Shootout {
                9.0
            } else if player.driving {
                2.4
            } else {
                1.35
            };
            (Vec3::from_array(player.pos) + side * 0.95, hold)
        };
        let delta = goal - Vec3::from_array(officer.pos);
        let delta = Vec3::new(delta.x, 0.0, delta.z);
        let step = (delta.length() - hold).clamp(0.0, 4.1 * dt_ms as f32 * 0.001);
        if step > 0.0 {
            let desired = Vec3::from_array(officer.pos) + delta.normalize_or_zero() * step;
            let moved = self.resolve_session_npc_move(officer.pos, desired.to_array());
            self.gameplay_tick
                .hostile_ai
                .update_shooter_pos_only(officer.id, moved.pos);
        }
    }

    /// Moves a dismounted patrol officer along `WebPath` `waypoints` around corners
    /// when straight-line movement toward the goal is obstructed, falling back
    /// cleanly to [`Self::move_patrol_officer`] when unobstructed or when no
    /// waypoints are available. Returns `true` when waypoint steering was used.
    #[allow(dead_code)]
    pub(crate) fn move_patrol_officer_along_waypoints(
        &mut self,
        officer: HostileCombatant,
        player_pos: [f32; 3],
        player_driving: bool,
        side: [f32; 3],
        door: Option<[f32; 3]>,
        waypoints: &[[f32; 3]],
        dt_ms: u32,
    ) -> bool {
        if !officer.pos.iter().all(|v| v.is_finite())
            || !player_pos.iter().all(|v| v.is_finite())
            || !side.iter().all(|v| v.is_finite())
        {
            return false;
        }
        let player = PlayerMotion {
            pos: player_pos,
            velocity: Vec3::ZERO,
            driving: player_driving,
        };
        let side_vec = Vec3::from_array(side);
        let (goal, hold) = if let Some(door) = door {
            (Vec3::from_array(door), 0.25)
        } else {
            let hold = if self.gameplay_tick.police.tier() == PoliceTier::Shootout {
                9.0
            } else if player.driving {
                2.4
            } else {
                1.35
            };
            (Vec3::from_array(player.pos) + side_vec * 0.95, hold)
        };
        let goal_arr = goal.to_array();
        let goal_delta = Vec3::new(goal.x - officer.pos[0], 0.0, goal.z - officer.pos[2]);
        if goal_delta.length() <= hold {
            return false;
        }
        let waist_clear = raycast_static_fraction_in_collision(
            &self.collision,
            [officer.pos[0], officer.pos[1] + 0.55, officer.pos[2]],
            [goal_arr[0], goal_arr[1] + 0.55, goal_arr[2]],
            0,
        )
        .is_none_or(|f| f >= 0.99);
        let straight_clear = visible(&self.collision, officer.pos, goal_arr) && waist_clear;
        if straight_clear || waypoints.is_empty() {
            self.move_patrol_officer(officer, player, side_vec, door, dt_ms);
            return false;
        }
        let Some((next_wp, is_last)) = select_next_patrol_waypoint(officer.pos, waypoints) else {
            self.move_patrol_officer(officer, player, side_vec, door, dt_ms);
            return false;
        };
        let wp_delta = Vec3::new(
            next_wp[0] - officer.pos[0],
            0.0,
            next_wp[2] - officer.pos[2],
        );
        let wp_dist = wp_delta.length();
        let wp_hold = if is_last { hold } else { 0.0 };
        let step = (wp_dist - wp_hold).clamp(0.0, 4.1 * dt_ms as f32 * 0.001);
        if step > 0.0 {
            let desired = Vec3::from_array(officer.pos) + wp_delta.normalize_or_zero() * step;
            let moved = self.resolve_session_npc_move(officer.pos, desired.to_array());
            self.gameplay_tick
                .hostile_ai
                .update_shooter_pos_only(officer.id, moved.pos);
        }
        true
    }

    /// Executes AT MOST ONE movement step for a dismounted patrol officer this tick.
    ///
    /// Uses direct movement when straight-line LOS and waist raycasts are clear,
    /// and otherwise steers along per-officer cached `WebPath` waypoints refreshed
    /// behind a [`PATROL_REPATH_COOLDOWN_MS`] cooldown and capped at
    /// [`MAX_PATROL_WEB_SEARCHES_PER_TICK`] full A* searches per tick.
    fn step_patrol_officer_once(&mut self, step_ctx: PatrolOfficerStep<'_>) {
        let PatrolOfficerStep {
            officer,
            player,
            side,
            door,
            dt_ms,
            officer_paths,
            web_searches_this_tick,
        } = step_ctx;
        let (goal, hold) = if let Some(door) = door {
            (Vec3::from_array(door), 0.25)
        } else {
            let hold = if self.gameplay_tick.police.tier() == PoliceTier::Shootout {
                9.0
            } else if player.driving {
                2.4
            } else {
                1.35
            };
            (Vec3::from_array(player.pos) + side * 0.95, hold)
        };
        let goal_arr = goal.to_array();
        if !officer.pos.iter().all(|v| v.is_finite())
            || !goal_arr.iter().all(|v| v.is_finite())
            || !side.to_array().iter().all(|v| v.is_finite())
        {
            return;
        }
        let goal_delta = Vec3::new(goal.x - officer.pos[0], 0.0, goal.z - officer.pos[2]);
        if goal_delta.length() <= hold {
            if let Some(cache) = officer_paths.get_mut(&officer.id) {
                cache.cached_waypoints.clear();
                cache.cached_waypoint_idx = 0;
            }
            return;
        }

        let has_web = self.gameplay_tick.native_ai.nav_cache.has_web_path();
        let straight_clear = if !has_web {
            true
        } else {
            let waist_clear = raycast_static_fraction_in_collision(
                &self.collision,
                [officer.pos[0], officer.pos[1] + 0.55, officer.pos[2]],
                [goal_arr[0], goal_arr[1] + 0.55, goal_arr[2]],
                0,
            )
            .is_none_or(|f| f >= 0.99);
            visible(&self.collision, officer.pos, goal_arr) && waist_clear
        };
        if straight_clear {
            if let Some(cache) = officer_paths.get_mut(&officer.id) {
                cache.cached_waypoints.clear();
                cache.cached_waypoint_idx = 0;
            }
            self.move_patrol_officer(officer, player, side, door, dt_ms);
            return;
        }

        let cache = officer_paths.entry(officer.id).or_default();
        while let Some(&wp) = cache.cached_waypoints.get(cache.cached_waypoint_idx) {
            if !wp.iter().all(|v| v.is_finite()) {
                cache.cached_waypoint_idx += 1;
                continue;
            }
            let horiz = (wp[0] - officer.pos[0]).hypot(wp[2] - officer.pos[2]);
            if !horiz.is_finite() || horiz <= 0.65 {
                cache.cached_waypoint_idx += 1;
            } else {
                break;
            }
        }

        let cache_exhausted = cache.cached_waypoint_idx >= cache.cached_waypoints.len();
        let goal_drifted = !cache.cached_waypoints.is_empty()
            && (cache.cached_goal[0] - goal_arr[0]).hypot(cache.cached_goal[2] - goal_arr[2])
                >= PATROL_REPATH_GOAL_DRIFT_M;
        if (cache_exhausted || goal_drifted)
            && cache.repath_cooldown_ms == 0
            && *web_searches_this_tick < MAX_PATROL_WEB_SEARCHES_PER_TICK
        {
            *web_searches_this_tick += 1;
            cache.repath_cooldown_ms = PATROL_REPATH_COOLDOWN_MS;
            cache.cached_goal = goal_arr;
            let now_ms = self.gameplay_tick.elapsed_ms as u32;
            let tick_counter = self.gameplay_tick.native_ai.tick_counter;
            let world = native_ai::SessionWayfindWorld::new(&self.collision, now_ms, tick_counter);
            if let Some(waypoints) = self
                .gameplay_tick
                .native_ai
                .nav_cache
                .query_shortest_waypoints(officer.pos, goal_arr, &world)
            {
                cache.cached_waypoints = waypoints;
                cache.cached_waypoint_idx = 0;
                while let Some(&wp) = cache.cached_waypoints.get(cache.cached_waypoint_idx) {
                    if !wp.iter().all(|v| v.is_finite()) {
                        cache.cached_waypoint_idx += 1;
                        continue;
                    }
                    let horiz = (wp[0] - officer.pos[0]).hypot(wp[2] - officer.pos[2]);
                    if !horiz.is_finite() || horiz <= 0.65 {
                        cache.cached_waypoint_idx += 1;
                    } else {
                        break;
                    }
                }
            }
        }

        if let Some(&next_wp) = cache.cached_waypoints.get(cache.cached_waypoint_idx) {
            let is_last = cache.cached_waypoint_idx + 1 >= cache.cached_waypoints.len();
            let wp_delta = Vec3::new(
                next_wp[0] - officer.pos[0],
                0.0,
                next_wp[2] - officer.pos[2],
            );
            let wp_dist = wp_delta.length();
            let wp_hold = if is_last { hold } else { 0.0 };
            let step = (wp_dist - wp_hold).clamp(0.0, 4.1 * dt_ms as f32 * 0.001);
            if step > 0.0 {
                let desired = Vec3::from_array(officer.pos) + wp_delta.normalize_or_zero() * step;
                let moved = self.resolve_session_npc_move(officer.pos, desired.to_array());
                self.gameplay_tick
                    .hostile_ai
                    .update_shooter_pos_only(officer.id, moved.pos);
            }
        } else if let Some(detour_wp) =
            compute_officer_detour_waypoint(officer.pos, goal_arr, &self.collision)
        {
            let wp_delta = Vec3::new(
                detour_wp[0] - officer.pos[0],
                0.0,
                detour_wp[2] - officer.pos[2],
            );
            let step = wp_delta.length().clamp(0.0, 4.1 * dt_ms as f32 * 0.001);
            if step > 0.0 {
                let desired = Vec3::from_array(officer.pos) + wp_delta.normalize_or_zero() * step;
                let moved = self.resolve_session_npc_move(officer.pos, desired.to_array());
                self.gameplay_tick
                    .hostile_ai
                    .update_shooter_pos_only(officer.id, moved.pos);
            }
        } else {
            self.move_patrol_officer(officer, player, side, door, dt_ms);
        }
    }

    fn update_patrol_crews(&mut self, response: &mut PolicePatrols, dt_ms: u32) {
        let player = response.player;
        for cache in response.officer_paths.values_mut() {
            cache.repath_cooldown_ms = cache.repath_cooldown_ms.saturating_sub(dt_ms);
        }
        {
            let shooters = self.gameplay_tick.hostile_ai.shooters();
            response
                .officer_paths
                .retain(|&id, _| shooters.iter().any(|s| s.id == id && s.health > 0));
        }
        let mut web_searches_this_tick = 0usize;

        for (slot, unit) in response.cars.iter_mut().enumerate() {
            let Some(patrol) = unit else {
                // A save carries combatants but no reusable car handles.
                for seat in 0..2 {
                    let id = FIRST_PATROL_OFFICER + (slot * 2 + seat) as u32;
                    if let Some(officer) = self
                        .gameplay_tick
                        .hostile_ai
                        .shooters()
                        .iter()
                        .find(|s| s.id == id && s.health > 0)
                        .copied()
                    {
                        let side = if seat == 0 { Vec3::NEG_X } else { Vec3::X };
                        self.step_patrol_officer_once(PatrolOfficerStep {
                            officer,
                            player,
                            side,
                            door: None,
                            dt_ms,
                            officer_paths: &mut response.officer_paths,
                            web_searches_this_tick: &mut web_searches_this_tick,
                        });
                    }
                }
                continue;
            };
            let Some(car) = self
                .gameplay_tick
                .city_tick
                .traffic_cars
                .iter()
                .find(|car| patrol.matches(car))
            else {
                continue;
            };
            let pos = Vec3::from_array(car.pos);
            let dir = Vec3::from_array(car.dir);
            let right = Vec3::new(dir.z, 0.0, -dir.x).normalize_or_zero();
            let gap = distance(car.pos, player.pos);
            let deploy = !player.fleeing()
                && car.speed_mps.abs() <= STOPPED_MPS
                && (gap <= 9.0 || (patrol.arrived && gap <= MAX_FOOT_APPROACH))
                && (car.pos[1] - player.pos[1]).abs() <= 3.0;
            let return_to_car = player.fleeing() || gap > MAX_FOOT_APPROACH + 8.0;
            let seats = self
                .traffic_car_statics
                .v_elems_external
                .get(patrol.pool_index)
                .map_or([None; 2], |e| [e.driver_model, e.passenger_model]);
            for (seat, seated_model) in seats.into_iter().enumerate() {
                if patrol.crew[seat] != Occupant::OnFoot
                    && !(deploy && matches!(patrol.crew[seat], Occupant::Seated(_)))
                {
                    continue;
                }
                let id = FIRST_PATROL_OFFICER + (slot * 2 + seat) as u32;
                let side = if seat == 0 { -1.0 } else { 1.0 };
                let mut door = (pos + right * (1.45 * side)).to_array();
                if deploy || return_to_car {
                    door[1] = self.query_ground_height(door);
                }
                let officer = self
                    .gameplay_tick
                    .hostile_ai
                    .shooters()
                    .iter()
                    .find(|s| s.id == id && s.health > 0)
                    .copied();
                if let Some(officer) = officer {
                    // Never overwrite the combat owner's health.
                    patrol.crew[seat] = Occupant::OnFoot;
                    if return_to_car && distance(door, officer.pos) < 0.65 {
                        patrol.crew[seat] = Occupant::Seated(officer.health);
                        patrol.restore_seat(&mut self.arena, seat);
                        response.officer_paths.remove(&id);
                        self.release_police_officers(|who| who == id);
                        continue;
                    }
                    let goal = if return_to_car { Some(door) } else { None };
                    self.step_patrol_officer_once(PatrolOfficerStep {
                        officer,
                        player,
                        side: right * side,
                        door: goal,
                        dt_ms,
                        officer_paths: &mut response.officer_paths,
                        web_searches_this_tick: &mut web_searches_this_tick,
                    });
                } else if patrol.crew[seat] == Occupant::OnFoot {
                    patrol.crew[seat] = Occupant::Defeated;
                } else if let Occupant::Seated(health) = patrol.crew[seat] {
                    if deploy
                        && self
                            .gameplay_tick
                            .hostile_ai
                            .register_shooter(HostileCombatant::new(id, door, health))
                    {
                        patrol.crew[seat] = Occupant::OnFoot;
                    }
                }

                if patrol.crew[seat] == Occupant::OnFoot && patrol.hidden_seats[seat].is_none() {
                    patrol.hidden_seats[seat] =
                        seated_model.and_then(|key| HiddenSeat::hide(&mut self.arena, key));
                }
            }
        }
        #[cfg(test)]
        {
            response.patrol_web_searches_total += web_searches_this_tick;
        }
    }

    /// The caller performs the normal traffic transform, actor and wheel
    /// update exactly once. No vehicle changes ownership or gets repositioned
    /// at dispatch. A disconnected route leaves the city driver in control.
    pub(in crate::mission_load_session) fn drive_patrol_car(
        &mut self,
        car: &mut ActiveTrafficCarState,
        index: usize,
        others: &[([f32; 3], [f32; 3])],
        braking: bool,
        dt: f32,
    ) -> Option<f32> {
        let gt = &mut self.gameplay_tick;
        let response = &mut gt.police_patrols;
        let patrol = response
            .cars
            .iter_mut()
            .flatten()
            .find(|p| p.matches(car) && p.frame == self.arena.lookup_reference(car.frame))?;
        if !patrol.has_driver() {
            car.speed_mps = 0.0;
            return Some(0.0);
        }
        let net = self.roads.network()?;
        let route = response.route.as_ref()?;
        let target = response.player;
        let remaining = route.remaining(net, car)?;
        if !remaining.is_finite() || car.seg_length <= 0.05 {
            return None;
        }
        let speed = finite_or_zero(car.speed_mps).max(0.0);
        let player_gap = distance(car.pos, target.pos);
        let stand_off = if target.driving { 5.2 } else { 4.0 };
        let pull_over = !target.fleeing() && player_gap <= stand_off + 0.2;
        let reverse = remaining < -0.5 && !pull_over;
        if reverse && !braking && speed <= STOPPED_MPS {
            std::mem::swap(&mut car.from_id, &mut car.to_id);
            car.seg_progress = car.seg_length - car.seg_progress;
            // Keep the current world position when changing heading, then
            // merge into the other lane as the car starts moving again.
            car.lane_offset_m = -car.lane_offset_m;
        }

        let start = road_point_position(net, car.from_id)?;
        let end = road_point_position(net, car.to_id)?;
        let (_, along) = compute_segment_pose(start, end, 0.0, car.seg_length, 0.0);
        let yaw = yaw_from_direction(car.dir);
        let turn = wrap_angle(yaw_from_direction(along) - yaw);
        let steering = yaw + turn.clamp(-2.8 * dt, 2.8 * dt);
        let mut travel_cap = if reverse {
            -remaining
        } else {
            remaining.max(0.0)
        };
        let stopping = braking || pull_over || (reverse && speed > STOPPED_MPS) || turn.abs() > 1.1;
        let mut cruise = if stopping {
            0.0
        } else {
            25.0_f32.min(13.0 + target.velocity.length())
        };
        let fwd = Vec3::new(along[0], 0.0, along[2]).normalize_or_zero();
        let right = Vec3::new(fwd.z, 0.0, -fwd.x);
        let origin = Vec3::from_array(car.pos);
        let to_player = Vec3::from_array(target.pos) - origin;
        let ahead = to_player.dot(fwd);
        if to_player.y.abs() < 2.5 && ahead >= 0.0 && to_player.dot(right).abs() < 2.4 {
            let lead = target.velocity.dot(fwd).max(0.0);
            let gap = (ahead - stand_off).max(0.0);
            cruise = cruise.min(lead + gap * 1.1);
            travel_cap = travel_cap.min(gap + lead * dt);
        }

        // Match a slower vehicle's spacing and evaluate VC6 `AngleTo2` +
        // `C_car::ChcesMeSejmout` swept front danger zone against live traffic.
        let car_id = car
            .car_actor
            .map_or(car.frame.0.saturating_add(1), |a| a.identity());
        let mut cruiser_parity = ParityCarState::new(car_id, car.frame.0, "poli");
        cruiser_parity.pos = PedVec3::new(car.pos[0], car.pos[1], car.pos[2]);
        cruiser_parity.dir = PedVec3::new(along[0], 0.0, along[2]);
        cruiser_parity.speed = speed.max(1.0);
        cruiser_parity.police_car = true;
        cruiser_parity.chces_me_sejmout_radius_sq = 12.0 * 12.0;

        let mut traffic_yields = 0usize;
        let mut last_approach_angle = 0.0_f32;
        let mut other_positions: Vec<SledVec3> = Vec::with_capacity(others.len());
        for (i, (pos, other_dir)) in others.iter().enumerate() {
            if index == i {
                continue;
            }
            if pos.iter().all(|v| v.is_finite()) {
                other_positions.push(SledVec3::new(pos[0], pos[1], pos[2]));
            }
            let delta = Vec3::from_array(*pos) - origin;
            let ahead = delta.dot(fwd);
            let approach_angle = sled_angle_to_2(
                SledVec2::new(along[0], along[2]),
                SledVec2::new(finite_or_zero(other_dir[0]), finite_or_zero(other_dir[2])),
            );
            let in_swept_zone =
                cruiser_parity.chces_me_sejmout(PedVec3::new(pos[0], pos[1], pos[2]), 1.0);
            let same_lane_blocking =
                delta.y.abs() < 2.5 && ahead > 0.25 && delta.dot(right).abs() < 2.05;
            let oncoming_hazard = in_swept_zone
                && delta.y.abs() < 2.5
                && approach_angle.abs() > 2.35
                && ahead > 0.25
                && ahead < 9.0
                && delta.dot(right).abs() < 2.35;
            if same_lane_blocking || oncoming_hazard {
                let gap = (ahead - 4.4).max(0.0);
                travel_cap = travel_cap.min(gap);
                cruise = cruise.min(gap * 1.9);
                traffic_yields += 1;
                last_approach_angle = approach_angle;
            }
        }

        // Live VC6 `C_sledovacka::Tick` evaluation for pursuer-vs-traffic horn,
        // proximity braking, and chase timer synchronization.
        let pursuer_sled = &mut response.pursuer_sled;
        let traffic_eval = &mut response.traffic_eval;
        let parity = &mut response.parity;
        if !pursuer_sled.elements.iter().any(|e| e.car_id == car_id) {
            pursuer_sled.elements.push(SledElement {
                car_id,
                driver: SledDriver {
                    car_id,
                    path: vec![
                        SledCarNode {
                            pos0: SledVec3::new(car.pos[0], car.pos[1], car.pos[2]),
                            ..SledCarNode::default()
                        },
                        SledCarNode {
                            pos0: SledVec3::new(target.pos[0], target.pos[1], target.pos[2]),
                            ..SledCarNode::default()
                        },
                    ],
                    next_node: 1,
                    power_factor: 1.0,
                    end_speed: 1000.0,
                    mode: DRIVER_MODE_CHASE,
                    ..SledDriver::default()
                },
                chased: Some(1),
                target: Some(1),
                target_pos: SledVec3::new(target.pos[0], target.pos[1], target.pos[2]),
                flags: SLEDF_STRAIGHT | SLEDF_ROBERTEK,
                status: SLED_STATUS_RUNNING,
                vole_mode: VOLE_TARGET,
                timer: 0,
                timer2: 0,
                blocking_car: None,
                limit: 30_000.0,
                limit2: 100_000.0,
                horn_time: 0,
            });
        }
        let mut sled_cars = BTreeMap::new();
        let c_vec = SledVec3::new(car.pos[0], car.pos[1], car.pos[2]);
        let c_dir = SledVec3::new(along[0], 0.0, along[2]);
        sled_cars.insert(
            car_id,
            SledCarState {
                id: car_id,
                act_state: SLED_ACTSTATE_ACTIVE,
                pos: c_vec,
                world_pos: c_vec,
                velocity: c_dir.scale(speed),
                model_dir: c_dir,
                ai_pos_front: c_vec + c_dir.scale(2.0),
                ai_pos_rear: c_vec - c_dir.scale(2.0),
                speed,
                siren: false,
                ..SledCarState::default()
            },
        );
        let mut sled_actors = BTreeMap::new();
        let t_vec = SledVec3::new(target.pos[0], target.pos[1], target.pos[2]);
        sled_actors.insert(
            1,
            SledActorSnapshot {
                id: 1,
                actor_type: SLED_ACTOR_PLAYER,
                pos: t_vec,
                world_pos: t_vec,
                car_id: None,
            },
        );
        let mut sled_world = PursuitSledWorld {
            cars: sled_cars,
            actors: sled_actors,
            traffic_positions: other_positions,
            collision: &self.collision,
            roads: net,
            prng: parity.prng_state.max(1),
        };
        let dt_ms_u32 = (finite_or_zero(dt).max(0.0) * 1000.0).round() as u32;
        pursuer_sled.tick(&mut sled_world, dt_ms_u32.max(1));
        parity.prng_state = sled_world.prng;
        if let Some(sc) = sled_world.cars.get(&car_id) {
            traffic_eval.last_pursuer_horn = sc.horn;
            traffic_eval.last_sled_brake = sc.brake >= 0.99;
        }
        let vole = pursuer_sled.get_vole_mode(car_id);
        if vole != 0 {
            parity.last_vole_mode = vole;
        }
        parity.last_devaaateee_timer = pursuer_sled.devaaateee_zas_nezna_cas(car_id);
        #[cfg(test)]
        {
            traffic_eval.last_traffic_yields = traffic_yields;
            traffic_eval.last_approach_angle_rad = last_approach_angle;
        }
        let _ = (traffic_yields, last_approach_angle);
        if traffic_eval.last_sled_brake && player_gap <= stand_off + 0.2 && !target.fleeing() {
            cruise = cruise.min(STOPPED_MPS);
        }
        // On a one-way street the pull-over point may be reachable only
        // from our current end. No successor exists beyond the goal.
        let next = route.steps.get(&car.to_id).map_or(car.from_id, |s| s.next);
        let next_pos = road_point_position(net, next)?;
        let next_length = distance(end, next_pos);
        let (_, next_dir) = compute_segment_pose(end, next_pos, 0.0, next_length, 0.0);
        let alignment = along[0] * next_dir[0] + along[2] * next_dir[2];
        let corner = alignment < 0.96 && route.goal.progress_on(car.from_id, car.to_id).is_none();
        if corner {
            let corner_speed = 4.0 + 5.0 * alignment.max(0.0);
            let approach = (car.seg_length - car.seg_progress - 6.0).max(0.0);
            cruise = cruise.min((corner_speed * corner_speed + 20.0 * approach).sqrt());
        }
        let available = (travel_cap - 0.05).max(0.0);
        cruise = cruise.min((2.0 * 10.0 * available).sqrt());
        car.speed_mps = (speed + (cruise - speed).clamp(-14.0 * dt, 6.0 * dt)).max(0.0);
        patrol.arrived = pull_over || remaining.abs() < 0.6 || (available < 0.1 && !reverse);
        if braking && car.speed_mps == 0.0 {
            // Lane merging and heading changes also move a stopped cruiser.
            return Some(0.0);
        }
        let step = (car.speed_mps * dt)
            .min(travel_cap)
            .min((car.seg_length - car.seg_progress).max(0.0));
        car.dir = sanitize_direction([steering.sin(), along[1], steering.cos()]);
        car.seg_progress += step;
        let left = car.seg_length - car.seg_progress;
        let lane = if corner {
            patrol.lane * (left / 6.0).clamp(0.0, 1.0)
        } else {
            patrol.lane
        };
        car.lane_offset_m += (lane - car.lane_offset_m).clamp(-3.2 * dt, 3.2 * dt);
        let (mut pos, _) = compute_segment_pose(
            start,
            end,
            car.seg_progress,
            car.seg_length,
            car.lane_offset_m,
        );
        pos[1] = query_ground_height_bounded(&self.collision, pos, 2.5);
        car.pos = pos;

        if left <= 0.001
            && (!corner || car.lane_offset_m.abs() < 0.01)
            && !reverse
            && remaining > step + 0.001
            && next_length > 0.05
        {
            car.from_id = car.to_id;
            car.to_id = next;
            car.seg_progress = 0.0;
            car.seg_length = next_length;
        }
        Some(step)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{
        four_ds_with_material, mesh_frame_bytes, open_gameplay_test_session, spawn_dummy_actor,
        TestFixture,
    };
    use super::*;
    use crate::mission_load_session::MissionOwnedCounts;
    use crate::road_network::{
        encode_road_network, RoadLink, RoadNode, ROAD_LANE_FLAG_OFFSET, ROAD_LINK_ENDPOINT_OFFSET,
        ROAD_LINK_SIZE, ROAD_NODE_SIZE,
    };
    use crate::session_world_fx::{
        build_session_dynamic_lights, build_session_world_fx, GameplayTickSummary,
    };
    use crate::traffic_car_actor::{driver::AiDriver, TrafficCarElement};
    use lhr_render::WorldFxKind;

    mod force_arrest_tests {
        include!("pursuit/force_arrest_tests.rs");
    }

    fn point(bytes: &mut [u8], x: f32, z: f32) {
        for (out, v) in bytes.as_chunks_mut::<4>().0.iter_mut().zip([x, 0.0, z]) {
            out.copy_from_slice(&v.to_le_bytes());
        }
    }

    fn crossing(x: f32, z: f32, edges: &[u16]) -> RoadNode {
        let mut node = RoadNode {
            bytes: [0xff; ROAD_NODE_SIZE],
        };
        point(&mut node.bytes, x, z);
        for (lane, &edge) in edges.iter().enumerate() {
            let at = ROAD_LANE_FLAG_OFFSET + lane * 2;
            node.bytes[at..at + 2].copy_from_slice(&edge.to_le_bytes());
            node.set_lane_terminal(lane, edge);
        }
        node
    }

    fn link(x: f32, z: f32, endpoints: [u16; 2]) -> RoadLink {
        let mut link = RoadLink {
            bytes: [0xff; ROAD_LINK_SIZE],
        };
        point(&mut link.bytes, x, z);
        for (out, endpoint) in link.bytes[ROAD_LINK_ENDPOINT_OFFSET..]
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(endpoints)
        {
            out.copy_from_slice(&endpoint.to_le_bytes());
        }
        link
    }

    fn streets() -> RoadNetwork {
        // South and east branches have intermediate points. The north
        // branch continues straight, with a disconnected side street at x=60.
        RoadNetwork {
            nodes: vec![
                crossing(0.0, -60.0, &[ROAD_ZONE_BIT]),
                crossing(0.0, 0.0, &[ROAD_ZONE_BIT, ROAD_ZONE_BIT | 1, 3]),
                crossing(120.0, 0.0, &[ROAD_ZONE_BIT | 1]),
                crossing(0.0, 100.0, &[1]),
                crossing(60.0, 30.0, &[5]),
                crossing(60.0, 90.0, &[4]),
            ],
            links: vec![link(0.0, -20.0, [0, 1]), link(20.0, 0.0, [1, 2])],
        }
    }

    fn car_state(net: &RoadNetwork, from: u16, to: u16, progress: f32) -> ActiveTrafficCarState {
        let a = road_point_position(net, from).unwrap();
        let b = road_point_position(net, to).unwrap();
        let length = distance(a, b);
        let (pos, dir) = compute_segment_pose(a, b, progress, length, 1.75);
        ActiveTrafficCarState {
            frame: FrameKey(0),
            pool_index: 0,
            car_actor: None,
            from_id: from,
            to_id: to,
            pos,
            dir,
            seg_progress: progress,
            seg_length: length,
            speed_mps: 0.0,
            target_speed_mps: 9.0,
            lane_offset_m: 1.75,
            wheel_spin_rad: 0.0,
            wheel_frames: Vec::new(),
        }
    }

    #[test]
    fn pursuit_projects_between_crossings_and_follows_only_connected_roads() {
        let mut net = streets();
        let target = Vec3::new(47.0, 0.0, 8.0);
        let route = Route::plan(&net, target, 10).unwrap();
        assert_eq!(route.goal.pos, Vec3::new(47.0, 0.0, 0.0));
        assert_eq!(route.steps[&0].next, ROAD_ZONE_BIT);
        assert_eq!(route.steps[&ROAD_ZONE_BIT].next, 1);
        assert_eq!(route.steps[&1].next, ROAD_ZONE_BIT | 1);
        assert!(!route.steps.contains_key(&4));
        assert_eq!(
            route.remaining(&net, &car_state(&net, 0, ROAD_ZONE_BIT, 31.0)),
            Some(76.0)
        );
        assert_eq!(
            route.remaining(&net, &car_state(&net, ROAD_ZONE_BIT | 1, 2, 55.0)),
            Some(-28.0)
        );
        assert!(route.remaining(&net, &car_state(&net, 4, 5, 0.0)).is_none());
        let north = Route::plan(&net, Vec3::new(2.0, 0.0, 38.0), 261).unwrap();
        assert_eq!(north.steps[&1].next, 3);
        assert_eq!(north.refresh_at_ms, 511);

        // A lane points north from 1 to 3, with no return path.
        net.nodes[3] = crossing(0.0, 100.0, &[99]);
        let one_way = Route::plan(&net, target, 0).unwrap();
        assert!(!one_way.steps.contains_key(&3));
        assert!(one_way
            .remaining(&net, &car_state(&net, 1, 3, 10.0))
            .is_none());
        assert!(Route::plan(&net, Vec3::NAN, 0).is_none());
        assert!(Route::plan(&RoadNetwork::default(), target, 0).is_none());
    }

    #[test]
    fn pursuit_identifies_police_car_models_without_civilian_substrings() {
        for name in [
            b"POLI".as_slice(),
            b"Models\\polcad00.4ds",
            b"polimfor10.i3d",
            b"polimtud\0",
            b"poli_cruiser01",
        ] {
            assert!(police_model(name));
        }
        for name in [
            b"POLICEMAN01.4ds".as_slice(),
            b"trf_car_driver1",
            b"taxi_police",
            b"traffic_element",
            b"napoli00.4ds",
        ] {
            assert!(!police_model(name));
        }
    }

    fn fixture(tag: &str) -> TestFixture {
        let fixture = TestFixture::new(tag);
        fixture.write("missions/mise01/road.bin", &encode_road_network(&streets()));
        let part = |name: &[u8], pos| {
            mesh_frame_bytes(
                0,
                pos,
                name,
                &[[-0.2, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.2, 0.0]],
                &[[0, 1, 2]],
                None,
            )
        };
        let officer = four_ds_with_material(&[part(b"base", [0.0; 3])]);
        fixture.write("Models/Policeman01.4ds", &officer);
        fixture.write(
            "Models/poli00.4ds",
            &four_ds_with_material(&[
                part(b"body", [0.0; 3]),
                part(b"BUMPER", [0.0, 0.3, 1.8]),
                part(b"WINDOW_F", [0.0, 1.1, 0.7]),
                part(b"WHL0", [-0.8, 0.35, 1.2]),
                part(b"LIGHTLI09", [-0.54, 1.19, 0.63]),
                part(b"LIGHTLI10", [0.53, 1.19, 0.63]),
            ]),
        );
        fixture
    }

    fn pooled_car(
        session: &mut MissionLoadSession,
        scene: SceneKey,
        car: ActiveTrafficCarState,
        police: bool,
    ) -> FrameKey {
        let sector = session.arena.scene_primary_sector(scene).unwrap().frame();
        let actor = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(4);
        let frame = session.arena.create_dummy_frame().unwrap();
        session
            .arena
            .set_frame_name(frame, Some(b"traffic_element"))
            .unwrap();
        session.arena.link_frame(frame, Some(sector), 0).unwrap();
        session.arena.set_frame_position(frame, car.pos).unwrap();
        session
            .arena
            .set_frame_direction(frame, car.dir, 0.0)
            .unwrap();
        session.arena.set_frame_on(frame, 1).unwrap();
        session.arena.update_frame(frame).unwrap();
        let base = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .base_state_mut_for_test(actor);
        base.frame = Some(session.arena.lookup_reference(frame));
        base.set_own_frame(true);
        base.set_pos(car.pos);
        base.set_dir(car.dir);
        add_to_pool(session, actor, frame, car, police)
    }

    fn add_to_pool(
        session: &mut MissionLoadSession,
        actor: ActorReferenceId,
        frame: FrameKey,
        mut car: ActiveTrafficCarState,
        police: bool,
    ) -> FrameKey {
        let mut driver = AiDriver::new();
        driver.set_car(Some(actor), [1.8, 1.5, 4.2], [0.0; 3]);
        let mut seat = || {
            let model = session.arena.create_model().unwrap();
            session
                .arena
                .link_frame(model.root(), Some(frame), 0)
                .unwrap();
            session.arena.set_frame_on(model.root(), 1).unwrap();
            model.root()
        };
        let pool = &mut session.traffic_car_statics.v_elems_external;
        car.pool_index = pool.len();
        pool.push(TrafficCarElement {
            active: true,
            frame: Some(frame),
            car: Some(actor),
            driver: Some(driver),
            driver_model: police.then(&mut seat),
            passenger_model: police.then(&mut seat),
            police,
            ..TrafficCarElement::default()
        });
        car.frame = frame;
        car.car_actor = Some(actor);
        session.gameplay_tick.city_tick.traffic_cars.push(car);
        frame
    }

    fn close(mut session: MissionLoadSession) {
        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn city_reserves_only_the_last_slot_for_a_late_eligible_patrol() {
        for (tag, density, early, last) in [
            ("late-patrol", 1.0, false, 33),
            ("no-patrol", 0.0, false, 31),
            ("early-patrol", 1.0, true, 31),
        ] {
            let f = fixture(tag);
            let (mut s, scene, _) = open_gameplay_test_session(&f);
            let net = streets();
            s.freeride_selection_adopted = true;
            s.freeride.police_density = density;
            s.traffic_car_statics.dame_slofika_vcil = false;
            s.traffic_car_statics.scipni_vcil = false;
            for i in 0..34 {
                let police = i >= 32 || (early && i == 2);
                let frame = pooled_car(&mut s, scene, car_state(&net, 1, 3, 6.0), police);
                s.arena.set_frame_on(frame, 0).unwrap();
                let elem = &mut s.traffic_car_statics.v_elems_external[i];
                elem.active = false;
                elem.driver_out = i == 32;
            }
            s.gameplay_tick.city_tick.traffic_cars.clear();
            let mut city = CityTickState::default();
            city_tick::tick_city_actors(&mut s, &mut city, 16).unwrap();
            let indices: Vec<_> = city.traffic_cars.iter().map(|car| car.pool_index).collect();
            assert_eq!(indices, (0..31).chain([last]).collect::<Vec<_>>(), "{tag}");
            for car in &city.traffic_cars {
                assert_eq!(
                    s.traffic_car_statics.v_elems_external[car.pool_index].frame,
                    Some(car.frame)
                );
            }
            assert!(s.patrol_pool_reservation(&city).is_none());
            s.gameplay_tick.city_tick = city;
            close(s);
        }
    }

    #[test]
    fn hitting_a_wreck_does_not_damage_or_report_a_nearer_cruiser() {
        use crate::combat_gameplay::{VehicleCondition, VEHICLE_ESCAPE_MS};
        use crate::grenade_explosions::ExplosionEvent;

        let f = fixture("wreck-next-to-patrol");
        let (mut s, scene, _) = open_gameplay_test_session(&f);
        let net = streets();
        let car = car_state(&net, 1, 3, 5.0);
        let pos = car.pos;
        let wreck = pooled_car(&mut s, scene, car, false);
        let mut blast = vec![ExplosionEvent {
            pos,
            radius: 2.0,
            power: 100.0,
            is_fire: false,
        }];
        let away = [0.0, 0.0, -30.0];
        s.tick_vehicle_damage(16, away, &mut blast).unwrap();
        s.tick_vehicle_damage(VEHICLE_ESCAPE_MS, away, &mut Vec::new())
            .unwrap();
        assert_eq!(
            s.gameplay_tick.vehicle_condition(wreck),
            VehicleCondition::Wreck
        );

        // The officer's car is nearer to the impact point than the wreck's
        // centre, but there is a 10 cm gap between the two adjacent lanes.
        let mut adjacent = car_state(&net, 1, 3, 2.9);
        adjacent.pos[0] += 1.8;
        let other_pos = adjacent.pos;
        let patrol = pooled_car(&mut s, scene, adjacent, true);
        let start = [pos[0], pos[1], 0.0];
        let (actor, own) = spawn_dummy_actor(&mut s, scene, 4, start, [0.0, 0.0, 1.0]);
        let hit =
            s.resolve_session_vehicle_move(start, [pos[0], pos[1], 1.2], 0.0, 10.0, actor, own);
        let contact = hit.vehicle_contact.unwrap();
        assert_eq!(contact.frame, wreck);
        assert!(distance(contact.point, other_pos) < distance(contact.point, pos));
        assert!(!s.rammed_police(Some(hit)));
        s.damage_vehicle_at_impact(contact, 10.0).unwrap();
        assert_eq!(s.gameplay_tick.vehicle_health(patrol), 100.0);
        assert_eq!(
            s.gameplay_tick.vehicle_condition(wreck),
            VehicleCondition::Wreck
        );
        close(s);
    }

    #[test]
    fn roadblock_models_block_on_contact_burn_and_release_with_their_parts() {
        use crate::combat_gameplay::{VehicleCondition, VEHICLE_ESCAPE_MS};
        use crate::grenade_explosions::ExplosionEvent;

        let f = fixture("solid-roadblock");
        let (mut s, scene, _) = open_gameplay_test_session(&f);
        let sector = s.arena.scene_primary_sector(scene).unwrap().frame();
        let (actor, own) = spawn_dummy_actor(&mut s, scene, 4, [0.0; 3], [0.0, 0.0, 1.0]);
        let player = [0.0, 0.0, 8.0];
        s.gameplay_tick
            .police
            .restore_from_save(PoliceTier::Shootout.as_u8(), 1.0);
        s.spawn_police_roadblock(Some(sector), player);
        let center = s.gameplay_tick.police_roadblock_pos().unwrap();
        let frames: Vec<_> = s.gameplay_tick.police_roadblock_frames().collect();
        assert_eq!(frames.len(), 2);
        let cars = s.live_vehicle_frames();
        assert!(frames.iter().all(|key| cars.contains(key)));
        s.gameplay_tick.car_speed_mps = 14.0;
        let drive = |session: &mut MissionLoadSession, x, from, to| {
            session.resolve_session_vehicle_move(
                [x, 0.0, center[2] + from],
                [x, 0.0, center[2] + to],
                0.0,
                14.0,
                actor,
                own,
            )
        };
        // In the old six-metre radius, but clear of both rotated hulls.
        let clear = drive(&mut s, center[0] + 5.9, -1.0, 0.0);
        assert!(!clear.hit_traffic && !s.rammed_police(Some(clear)));
        assert!(!s.rammed_police(None));
        for &frame in &frames {
            let pos = s.arena.frame_world_position(frame).unwrap();
            let hit = drive(&mut s, pos[0], -4.5, -2.5);
            assert_eq!(hit.vehicle_contact.unwrap().frame, frame);
            assert!(hit.adjusted_speed_mps < 3.5 && hit.pos[2] < center[2] - 2.5);
            assert!(s.rammed_police(Some(hit)));
        }
        let root = frames[0];
        let [x, y, z] = s.arena.frame_world_position(root).unwrap();
        let start = [x, y + 0.1, z - 5.0];
        let end = [x, y + 0.1, z + 5.0];
        let shot = s.first_shot_obstruction(&cars, start, end).unwrap();
        assert_eq!(shot.vehicle.map(|hit| hit.root()), Some(root));
        assert_eq!(s.gameplay_tick.vehicle_health(root), 100.0);
        s.damage_vehicle_on_shot(shot.vehicle.unwrap(), start, shot.point, 12.0)
            .unwrap();
        assert_eq!(s.gameplay_tick.vehicle_health(root), 88.0);
        let mut events = vec![ExplosionEvent {
            pos: [x, y, z],
            radius: 2.0,
            power: 100.0,
            is_fire: false,
        }];
        s.tick_vehicle_damage(16, player, &mut events).unwrap();
        assert_eq!(
            s.gameplay_tick.vehicle_condition(root),
            VehicleCondition::Burning {
                remaining_ms: VEHICLE_ESCAPE_MS
            }
        );
        assert_eq!(s.gameplay_tick.vehicle_health(frames[1]), 100.0);
        events.clear();
        s.tick_vehicle_damage(VEHICLE_ESCAPE_MS, player, &mut events)
            .unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(
            s.gameplay_tick.vehicle_condition(root),
            VehicleCondition::Wreck
        );
        assert!(s.gameplay_tick.detached_vehicle_part_count() > 0);
        assert!(s.gameplay_tick.punctured_wheels_for_car(root)[0]);
        assert!(!s.gameplay_tick.shattered_glass_frames.is_empty());
        let wreck = drive(&mut s, x, -4.5, -2.5);
        assert_eq!(wreck.vehicle_contact.unwrap().frame, root);
        assert!(!s.rammed_police(Some(wreck)));
        assert_eq!(
            s.first_shot_obstruction(&cars, start, end)
                .unwrap()
                .vehicle
                .map(|hit| hit.root()),
            Some(root)
        );
        s.release_police_roadblocks();
        assert!(frames.iter().all(|&key| s.arena.frame(key).is_err()));
        assert!(!drive(&mut s, x, -4.5, -2.5).hit_traffic);
        assert!(s.first_shot_obstruction(&cars, start, end).is_none());
        assert_eq!(s.gameplay_tick.detached_vehicle_part_count(), 0);
        assert!(s.gameplay_tick.shattered_glass_frames.is_empty());
        assert!(!s
            .gameplay_tick
            .punctured_wheels_by_car
            .contains_key(&root.0));
        assert_eq!(
            s.gameplay_tick.vehicle_condition(root),
            VehicleCondition::Running
        );
        close(s);
    }

    #[test]
    fn pursuit_turns_at_crossing_dismounts_and_restores_without_duplicate_crew() {
        let f = fixture("pursuit-crossing");
        let (mut s, scene, _) = open_gameplay_test_session(&f);
        let player_pos = [47.0, 0.0, 8.0];
        let (player, _) = spawn_dummy_actor(&mut s, scene, 2, player_pos, [0.0, 0.0, 1.0]);
        s.game_inline.set_player(Some(player));
        s.tick_gameplay(16, &GameplayInputState::default()).unwrap();
        let net = streets();
        let police = car_state(&net, 0, ROAD_ZONE_BIT, 29.0);
        let mut previous = police.pos;
        let frame = pooled_car(&mut s, scene, police, true);
        let civilian = car_state(&net, 4, 5, 5.0);
        let civilian_origin = civilian.pos;
        let civilian_frame = pooled_car(&mut s, scene, civilian, false);
        let elem = &s.traffic_car_statics.v_elems_external[0];
        let seats = [elem.driver_model.unwrap(), elem.passenger_model.unwrap()];
        let actor = elem.car.unwrap();
        s.gameplay_tick
            .police
            .restore_from_save(PoliceTier::Arrest.as_u8(), 1.0);
        let mut traversed = Vec::new();
        for _ in 0..350 {
            s.tick_gameplay(50, &GameplayInputState::default()).unwrap();
            let gt = &s.gameplay_tick;
            let unit = gt.police_pursuers().next().expect("reachable cruiser");
            assert_eq!(unit.frame, frame);
            assert!(
                distance(unit.pos, previous) < 1.0,
                "car jumped from {previous:?} to {:?}",
                unit.pos
            );
            previous = unit.pos;
            if traversed.last() != Some(&unit.to_id) {
                traversed.push(unit.to_id);
            }
            assert!(gt.police_siren_active() && gt.audio_bridge.siren_active());
            assert_eq!(s.arena.frame_local_position(frame).unwrap(), unit.pos);
            assert_eq!(
                s.loader
                    .as_ref()
                    .unwrap()
                    .content
                    .actors
                    .world
                    .state(actor)
                    .unwrap()
                    .pos(),
                unit.pos
            );
            assert_eq!(
                s.traffic_car_statics.v_elems_external[0]
                    .driver
                    .as_ref()
                    .unwrap()
                    .prev_pos,
                unit.pos
            );
            if gt.patrol_officer_count() > 0 {
                assert_eq!(unit.speed_mps, 0.0);
                assert!(distance(unit.pos, player_pos) < 11.0);
                break;
            }
        }
        assert_eq!(traversed, [ROAD_ZONE_BIT, 1, ROAD_ZONE_BIT | 1, 2]);
        assert_eq!(s.gameplay_tick.patrol_officer_count(), 2);
        assert!(seats
            .iter()
            .all(|&seat| !s.arena.graph.frame_is_on(seat).unwrap()));
        assert_eq!(s.gameplay_tick.hostile_visuals.len(), 2);
        let civilian = s
            .gameplay_tick
            .city_tick
            .traffic_cars
            .iter()
            .find(|c| c.frame == civilian_frame)
            .unwrap();
        assert!((civilian.pos[0] - civilian_origin[0]).abs() <= 3.51);
        assert!(civilian.pos[2] >= 30.0 && civilian.pos[2] <= 90.0);
        let start = s.gameplay_tick.hostile_ai.shooters()[0];
        assert!(s
            .gameplay_tick
            .hostile_ai
            .update_shooter_pos(start.id, start.pos, 37));
        for _ in 0..25 {
            s.tick_gameplay(50, &GameplayInputState::default()).unwrap();
        }
        let officer = s
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .find(|p| p.id == start.id)
            .unwrap();
        assert!(distance(officer.pos, player_pos) < distance(start.pos, player_pos));
        assert_eq!(officer.health, 37);
        assert_eq!(officer.shots_fired, 0);
        assert_eq!(s.gameplay_tick.combat.player_health, 100);

        let snapshot = s.capture_binary_save_snapshot("freeride", &[]);
        s.apply_binary_save_snapshot(&snapshot).unwrap();
        assert_eq!(s.gameplay_tick.police_pursuers().count(), 0);
        assert_eq!(s.gameplay_tick.patrol_officer_count(), 2);
        assert!(!s.gameplay_tick.police_siren_active());
        assert!(seats
            .iter()
            .all(|&seat| s.arena.graph.frame_is_on(seat).unwrap()));
        s.tick_gameplay(16, &GameplayInputState::default()).unwrap();
        assert_eq!(s.gameplay_tick.patrol_officer_count(), 2);
        assert!(s
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .any(|o| o.id == start.id && o.health == 37));
        s.freeride_selection_adopted = true;
        s.freeride.police_density = 0.0;
        s.apply_binary_save_snapshot(&snapshot).unwrap();
        s.tick_gameplay(16, &GameplayInputState::default()).unwrap();
        assert_eq!(s.gameplay_tick.police.tier(), PoliceTier::Clear);
        assert_eq!(s.gameplay_tick.police_officer_count(), 0);
        assert!(s.gameplay_tick.hostile_visuals.is_empty());
        assert!(!s.gameplay_tick.audio_bridge.siren_active());
        close(s);
    }

    #[test]
    fn pursuit_reroutes_and_reboards_without_reviving_a_defeated_officer() {
        let f = fixture("pursuit-reboard");
        let (mut s, scene, _) = open_gameplay_test_session(&f);
        let net = streets();
        let car = car_state(&net, 1, 3, 5.0);
        let frame = pooled_car(&mut s, scene, car, true);
        let elem = &s.traffic_car_statics.v_elems_external[0];
        let seats = [elem.driver_model.unwrap(), elem.passenger_model.unwrap()];
        let (player_car, _) = spawn_dummy_actor(&mut s, scene, 4, [0.0, 0.0, 8.0], [0.0, 0.0, 1.0]);
        let gt = &mut s.gameplay_tick;
        gt.police.restore_from_save(PoliceTier::Arrest.as_u8(), 1.0);
        s.update_police_response([0.0, 0.0, 8.0], 16);
        assert_eq!(s.gameplay_tick.patrol_officer_count(), 2);
        let first = s.gameplay_tick.hostile_ai.shooters()[0];
        s.gameplay_tick
            .hostile_ai
            .update_shooter_pos(first.id, first.pos, 42);
        s.gameplay_tick.hostile_ai.remove_shooter(first.id + 1);
        s.gameplay_tick.in_car = Some(player_car);
        s.gameplay_tick.car_speed_mps = 12.0;
        s.gameplay_tick.player_yaw = 0.0;
        s.update_police_response([0.0, 0.0, 20.0], 16);
        assert_eq!(s.gameplay_tick.patrol_officer_count(), 0);
        let patrols = &s.gameplay_tick.police_patrols;
        assert_eq!(
            patrols.cars[0].as_ref().unwrap().crew,
            [Occupant::Seated(42), Occupant::Defeated]
        );
        assert!(s.arena.graph.frame_is_on(seats[0]).unwrap());
        assert!(!s.arena.graph.frame_is_on(seats[1]).unwrap());
        let target = patrols.route.as_ref().unwrap().goal.pos;
        assert!((target.z - 27.8).abs() < 0.01);
        s.gameplay_tick.car_speed_mps = 0.0;
        s.update_police_response([0.0, 0.0, 9.0], 16);
        assert_eq!(s.gameplay_tick.patrol_officer_count(), 1);
        assert_eq!(s.gameplay_tick.hostile_ai.shooters()[0].health, 42);
        s.gameplay_tick.in_car = None;
        let hit = s.resolve_session_vehicle_move(
            [1.75, 0.0, 0.0],
            [1.75, 0.0, 1.2],
            0.0,
            10.0,
            player_car,
            s.resolve_live_actor_frame(player_car).unwrap(),
        );
        let contact = hit.vehicle_contact.unwrap();
        assert_eq!(contact.frame, frame);
        assert!(s.rammed_police(Some(hit)));
        for _ in 0..5 {
            s.damage_vehicle_at_impact(contact, 10.0).unwrap();
        }
        s.tick_vehicle_damage(16, [0.0, 0.0, 9.0], &mut Vec::new())
            .unwrap();
        assert!(s.gameplay_tick.vehicle_disabled(frame));
        s.update_police_response([0.0, 0.0, 9.0], 16);
        assert_eq!(s.gameplay_tick.police_pursuers().count(), 0);
        assert_eq!(s.gameplay_tick.patrol_officer_count(), 1);
        assert!(!s.gameplay_tick.police_siren_active());
        assert!(seats
            .iter()
            .all(|&seat| !s.arena.graph.frame_is_on(seat).unwrap()));
        s.update_police_response([0.0, 0.0, 60.0], 16);
        assert_eq!(s.gameplay_tick.hostile_ai.shooters()[0].health, 42);
        assert!(seats
            .iter()
            .all(|&seat| !s.arena.graph.frame_is_on(seat).unwrap()));
        s.disable_police_response();
        assert_eq!(s.gameplay_tick.patrol_officer_count(), 0);
        assert!(seats
            .iter()
            .all(|&seat| s.arena.graph.frame_is_on(seat).unwrap()));
        close(s);
    }

    #[test]
    fn passenger_cannot_drive_from_the_right_seat_after_losing_the_driver() {
        let f = fixture("pursuit-no-driver");
        let (mut s, scene, _) = open_gameplay_test_session(&f);
        let net = streets();
        pooled_car(&mut s, scene, car_state(&net, 1, 3, 5.0), true);
        let (player_car, _) = spawn_dummy_actor(&mut s, scene, 4, [0.0, 0.0, 8.0], [0.0, 0.0, 1.0]);
        s.gameplay_tick
            .police
            .restore_from_save(PoliceTier::Arrest.as_u8(), 1.0);
        s.update_police_response([0.0, 0.0, 8.0], 16);
        assert_eq!(s.gameplay_tick.patrol_officer_count(), 2);
        s.gameplay_tick
            .hostile_ai
            .remove_shooter(FIRST_PATROL_OFFICER);
        s.gameplay_tick.in_car = Some(player_car);
        s.gameplay_tick.car_speed_mps = 12.0;
        s.update_police_response([0.0, 0.0, 20.0], 16);
        let patrol = s.gameplay_tick.police_patrols.cars[0].as_ref().unwrap();
        assert!(matches!(
            patrol.crew,
            [Occupant::Defeated, Occupant::Seated(_)]
        ));
        let mut car = s.gameplay_tick.city_tick.traffic_cars[0].clone();
        car.speed_mps = 2.0;
        assert_eq!(s.drive_patrol_car(&mut car, 0, &[], false, 0.05), Some(0.0));
        assert_eq!(car.speed_mps, 0.0);
        close(s);
    }

    #[test]
    fn taking_a_running_patrol_keeps_both_seats_clear_after_loading_and_standing_down() {
        let f = fixture("pursuit-taken");
        let (mut s, scene, _) = open_gameplay_test_session(&f);
        let (player, player_frame) =
            spawn_dummy_actor(&mut s, scene, 2, [0.0, 0.0, 8.0], [0.0, 0.0, 1.0]);
        s.game_inline.set_player(Some(player));
        s.tick_gameplay(16, &GameplayInputState::default()).unwrap();
        let net = streets();
        let car = car_state(&net, 1, 3, 5.0);
        // A saved traffic slot needs an actual model identity in addition to
        // the pool's generic frame name. A dummy must never be accepted here.
        let (actor, frame, _) = super::super::tests::spawn_model_actor(
            &mut s,
            scene,
            4,
            "Models/poli00.4ds",
            car.pos,
            car.dir,
        );
        s.arena
            .set_frame_name(frame, Some(b"traffic_element"))
            .unwrap();
        add_to_pool(&mut s, actor, frame, car, true);
        let elem = &s.traffic_car_statics.v_elems_external[0];
        let seats = [elem.driver_model.unwrap(), elem.passenger_model.unwrap()];
        s.gameplay_tick
            .police
            .restore_from_save(PoliceTier::Arrest.as_u8(), 1.0);
        s.update_police_response([0.0, 0.0, 8.0], 16);
        assert_eq!(s.gameplay_tick.patrol_officer_count(), 2);
        s.board_car_immediately(actor, frame, Some(player), player_frame)
            .unwrap();
        s.update_police_response([0.0, 0.0, 8.0], 16);
        let save = s.capture_binary_save_snapshot("freeride", &[]);
        assert!(save
            .extensions
            .vehicles
            .iter()
            .any(|v| v.tracked && !v.model_name.is_empty()));
        for _ in 0..2 {
            s.apply_binary_save_snapshot(&save).unwrap();
            assert_eq!(s.gameplay_tick.in_car, Some(actor));
            assert!(!s.gameplay_tick.vehicle_disabled(frame));
            assert_eq!(s.gameplay_tick.patrol_officer_count(), 2);
            assert!(seats
                .iter()
                .all(|&seat| !s.arena.graph.frame_is_on(seat).unwrap()));
            s.disable_police_response();
            assert_eq!(s.gameplay_tick.patrol_officer_count(), 0);
            assert!(seats
                .iter()
                .all(|&seat| !s.arena.graph.frame_is_on(seat).unwrap()));
        }
        s.release_gameplay_tick_host().unwrap();
        assert!(seats
            .iter()
            .all(|&seat| s.arena.graph.frame_is_on(seat).unwrap()));
        // The scene owns this fixture's car, unlike a pool-created model.
        // Retire only the two seat models allocated by add_to_pool.
        s.traffic_car_statics.v_elems_external.clear();
        for seat in seats {
            s.arena.link_frame(seat, None, 0).unwrap();
            s.arena.release(seat).unwrap();
        }
        let result = s.discard_terminal();
        assert_eq!(result, Ok(()), "{:?}", s.discard_failure());
        assert_eq!(s.owned_counts().unwrap(), MissionOwnedCounts::default());
    }

    #[test]
    fn restored_disabled_patrol_has_no_second_crew_and_releases_original_visibility() {
        use super::super::tests::spawn_model_actor;
        use crate::grenade_explosions::ExplosionEvent;

        let f = fixture("restored-patrol-seats");
        let (mut s, scene, _) = open_gameplay_test_session(&f);
        let dir = [0.0, 0.0, 1.0];
        let (player, _) = spawn_dummy_actor(&mut s, scene, 2, [0.0; 3], dir);
        s.game_inline.set_player(Some(player));
        let pos = [0.0, 0.0, 12.0];
        let (actor, frame, _) = spawn_model_actor(&mut s, scene, 4, "Models/poli00.4ds", pos, dir);
        let seats = [1, 0].map(|on| {
            let seat = s.arena.create_model().unwrap().root();
            s.arena.link_frame(seat, Some(frame), 0).unwrap();
            s.arena.set_frame_on(seat, on).unwrap();
            seat
        });
        s.traffic_car_statics
            .v_elems_external
            .push(TrafficCarElement {
                frame: Some(frame),
                car: Some(actor),
                driver_model: Some(seats[0]),
                passenger_model: Some(seats[1]),
                police: true,
                ..Default::default()
            });
        s.tick_vehicle_damage(
            16,
            [0.0; 3],
            &mut vec![ExplosionEvent {
                pos,
                radius: 2.0,
                power: 100.0,
                is_fire: false,
            }],
        )
        .unwrap();
        s.gameplay_tick
            .police
            .restore_from_save(PoliceTier::Arrest.as_u8(), 1.0);
        s.gameplay_tick
            .hostile_ai
            .register_shooter(HostileCombatant::new(
                FIRST_PATROL_OFFICER,
                [1.0, 0.0, 8.0],
                42,
            ));
        let save = s.capture_binary_save_snapshot("freeride", &[]);
        for _ in 0..2 {
            s.apply_binary_save_snapshot(&save).unwrap();
            assert!(s.gameplay_tick.vehicle_disabled(frame));
            assert_eq!(s.gameplay_tick.patrol_officer_count(), 1);
            assert!(seats
                .iter()
                .all(|&seat| !s.arena.graph.frame_is_on(seat).unwrap()));
        }
        s.disable_police_response();
        assert!(s.arena.graph.frame_is_on(seats[0]).unwrap());
        assert!(!s.arena.graph.frame_is_on(seats[1]).unwrap());
        s.traffic_car_statics.v_elems_external.clear();
        for seat in seats {
            s.arena.link_frame(seat, None, 0).unwrap();
            s.arena.release(seat).unwrap();
        }
        close(s);
    }

    #[test]
    fn pursuit_beacons_follow_live_car_frames_and_cleanup_keeps_non_police() {
        let f = fixture("pursuit-beacons");
        let (mut s, scene, _) = open_gameplay_test_session(&f);
        let primary = s.arena.scene_primary_sector(scene).unwrap().frame();
        let car = car_state(&streets(), 1, 3, 5.0);
        let frame = pooled_car(&mut s, scene, car, true);
        let player = [0.0, 0.0, 8.0];
        s.gameplay_tick
            .police
            .restore_from_save(PoliceTier::Arrest.as_u8(), 1.0);
        s.game_inline.set_night_mission(false);
        s.update_police_response(player, 16);
        let summary = GameplayTickSummary {
            camera_pos: [0.0, 2.0, 2.0],
            player_pos: player,
            camera_target: player,
            ..Default::default()
        };
        let lights = build_session_dynamic_lights(&s, &summary, 0.0);
        assert_eq!(lights.len(), 1);
        assert_eq!(lights[0].position[2], -5.0);
        let fx = build_session_world_fx(&s, &summary, 0.0);
        assert_eq!(
            fx.quads
                .iter()
                .filter(|q| q.kind == WorldFxKind::Glow)
                .count(),
            2
        );
        s.gameplay_tick.elapsed_ms += 200;
        let next = build_session_dynamic_lights(&s, &summary, 0.0);
        assert_ne!(next[0].color, lights[0].color);
        assert_ne!(next[0].position, lights[0].position);
        s.gameplay_tick
            .police
            .restore_from_save(PoliceTier::Shootout.as_u8(), 1.0);
        // A save can retain a wounded officer before the 3D block is rebuilt.
        let wounded = HostileCombatant::new(POLICE_HOSTILE_ID_BASE, [2.0, 0.0, 50.0], 38);
        s.gameplay_tick.hostile_ai.register_shooter(wounded);
        s.spawn_police_roadblock(Some(primary), player);
        assert!(s.gameplay_tick.hostile_ai.shooters().contains(&wounded));
        assert_eq!(s.gameplay_tick.police_roadblock_frames().count(), 2);
        assert_eq!(
            s.gameplay_tick.police_roadblock_pos(),
            Some([0.0, 0.0, 63.0])
        );
        assert_eq!(s.gameplay_tick.patrol_officer_count(), 2);
        assert_eq!(s.gameplay_tick.police_officer_count(), 4);
        let lights = build_session_dynamic_lights(&s, &summary, 0.0);
        assert_eq!(lights.len(), 3);
        assert!(lights[1..]
            .iter()
            .all(|l| (l.position[1] - 1.27).abs() < 0.01));
        s.gameplay_tick
            .hostile_ai
            .register_shooter(HostileCombatant::new(77, [25.0, 0.0, 0.0], 91));
        s.disable_police_response();
        s.disable_police_response();
        assert_eq!(s.gameplay_tick.hostile_ai.shooters().len(), 1);
        assert_eq!(s.gameplay_tick.hostile_ai.shooters()[0].id, 77);
        assert!(s.arena.frame(frame).is_ok());
        assert!(build_session_dynamic_lights(&s, &summary, 0.0).is_empty());
        assert!(!build_session_world_fx(&s, &summary, 0.0)
            .quads
            .iter()
            .any(|q| q.kind == WorldFxKind::Glow));
        close(s);
    }

    #[test]
    fn pursuit_rejects_player_car_and_missing_roadblock_models() {
        let f = TestFixture::new("pursuit-no-model");
        let (mut s, scene, _) = open_gameplay_test_session(&f);
        let primary = s.arena.scene_primary_sector(scene).unwrap().frame();
        let car = car_state(&streets(), 1, 3, 5.0);
        let frame = pooled_car(&mut s, scene, car, true);
        let actor = s.gameplay_tick.city_tick.traffic_cars[0].car_actor.unwrap();
        s.gameplay_tick
            .police
            .restore_from_save(PoliceTier::Shootout.as_u8(), 1.0);
        s.gameplay_tick.in_car = Some(actor);
        s.update_police_response([0.0, 0.0, 5.0], 16);
        assert_eq!(s.gameplay_tick.police_pursuers().count(), 0);
        s.gameplay_tick.in_car = None;
        s.gameplay_tick
            .city_tick
            .commandeered_traffic_cars
            .push((0, actor, frame));
        s.spawn_police_roadblock(Some(primary), [0.0; 3]);
        s.update_police_response([0.0, 0.0, 5.0], 16);
        assert!(s.gameplay_tick.police_roadblock_pos().is_none());
        assert!(!s.gameplay_tick.police.roadblock_active());
        assert_eq!(s.gameplay_tick.police_officer_count(), 0);
        assert!(!s.gameplay_tick.police_siren_active());
        s.gameplay_tick.city_tick.commandeered_traffic_cars.clear();
        close(s);
    }

    #[test]
    fn patrol_officer_waypoint_selection_and_unobstructed_fallback() {
        let wps = [[0.0, 0.0, 0.0], [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]];
        assert_eq!(
            select_next_patrol_waypoint([0.1, 0.0, 0.1], &wps),
            Some(([0.0, 0.0, 6.0], false))
        );
        assert_eq!(
            select_next_patrol_waypoint([0.0, 0.0, 2.5], &wps),
            Some(([0.0, 0.0, 6.0], false))
        );
        assert_eq!(
            select_next_patrol_waypoint([0.0, 0.0, 5.8], &wps),
            Some(([10.0, 0.0, 6.0], true))
        );
        assert_eq!(select_next_patrol_waypoint([10.0, 0.0, 6.0], &wps), None);
        assert_eq!(select_next_patrol_waypoint([0.0, 0.0, 0.0], &[]), None);

        let f = TestFixture::new("pursuit-waypoints-fallback");
        let (mut s, _, _) = open_gameplay_test_session(&f);
        let officer = HostileCombatant::new(FIRST_PATROL_OFFICER, [0.0, 0.0, 0.0], OFFICER_HEALTH);
        s.gameplay_tick.hostile_ai.register_shooter(officer);
        // Without a loaded collision level, straight line is clear -> falls back to direct step.
        let used_wps = s.move_patrol_officer_along_waypoints(
            officer,
            [10.0, 0.0, 0.0],
            false,
            [0.0, 0.0, 0.0],
            None,
            &wps,
            200,
        );
        assert!(!used_wps);
        let moved = s.gameplay_tick.hostile_ai.shooters()[0];
        assert!(moved.pos[0] > 0.5);
        close(s);
    }

    fn build_wall_and_floor_klz() -> GameCollision {
        use crate::game_collision::{
            CollisionLevelScene, LoadCollisionOutcome, LodVertexBuffer, KLZ_LEVEL_VERTICES,
            KLZ_MAGIC,
        };
        use lhr_assets::klz::PrimitiveKind;
        use std::convert::Infallible;

        struct KlzScene {
            bytes: Vec<u8>,
        }
        impl CollisionLevelScene for KlzScene {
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

        let quad = |p0: [f32; 3], p1: [f32; 3], p2: [f32; 3], p3: [f32; 3], normal: [f32; 3]| {
            [([p0, p1, p2], normal), ([p0, p2, p3], normal)]
        };
        let mut tris: Vec<([[f32; 3]; 3], [f32; 3])> = Vec::new();
        // Flat floor covering [-20..20] in X/Z at y = 0.
        tris.extend(quad(
            [-20.0, 0.0, -20.0],
            [-20.0, 0.0, 20.0],
            [20.0, 0.0, 20.0],
            [20.0, 0.0, -20.0],
            [0.0, 1.0, 0.0],
        ));
        // Double-sided vertical blocking wall at x = 5.0, z in [-4..4], y in [0..3].
        tris.extend(quad(
            [5.0, 0.0, -4.0],
            [5.0, 3.0, -4.0],
            [5.0, 3.0, 4.0],
            [5.0, 0.0, 4.0],
            [-1.0, 0.0, 0.0],
        ));
        tris.extend(quad(
            [5.0, 0.0, 4.0],
            [5.0, 3.0, 4.0],
            [5.0, 3.0, -4.0],
            [5.0, 0.0, -4.0],
            [1.0, 0.0, 0.0],
        ));
        for (verts, _) in &mut tris {
            verts.sort_by(|a, b| a[0].total_cmp(&b[0]));
        }
        tris.sort_by(|a, b| a.0[0][0].total_cmp(&b.0[0][0]));

        let push_u32 = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&v.to_le_bytes());
        let push_f32 = |out: &mut Vec<u8>, v: f32| out.extend_from_slice(&v.to_le_bytes());

        let face_count = tris.len() as u32;
        let vertex_count = face_count * 3;
        let mut data = Vec::new();
        push_f32(&mut data, -50.0);
        push_f32(&mut data, -50.0);
        push_f32(&mut data, 50.0);
        push_f32(&mut data, 50.0);
        push_f32(&mut data, 100.0);
        push_f32(&mut data, 100.0);
        push_u32(&mut data, 1);
        push_u32(&mut data, 1);
        push_f32(&mut data, 100.0);
        for _ in 0..3 {
            push_u32(&mut data, 0);
        }
        push_u32(&mut data, face_count);
        for _ in 0..11 {
            push_u32(&mut data, 0);
        }
        push_u32(&mut data, vertex_count);
        push_u32(&mut data, 0);
        data.resize(data.len() + 20, 0);

        for (idx, (verts, normal)) in tris.iter().enumerate() {
            let v_base = (idx * 3) as u32;
            let stored_n = [-normal[0], -normal[1], -normal[2]];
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
        push_u32(&mut data, 0);
        push_u32(&mut data, face_count);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_f32(&mut data, 20.0);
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
        let mut scene = KlzScene { bytes: file };
        assert_eq!(
            collision.load_collision("patrol_wall.klz", false, &mut scene),
            Ok(LoadCollisionOutcome::Installed)
        );
        collision
    }

    #[test]
    fn dismounted_patrol_officer_moves_once_per_tick_and_reuses_cached_waypoints() {
        use crate::ai_sensors_wayfind::{
            CheckSegClusters, Vec3 as WayVec3, WebNode, WebPath, WEBF_PEDESTRIAN,
        };

        let f = TestFixture::new("pursuit-cached-waypoints");
        let (mut s, _, _) = open_gameplay_test_session(&f);
        s.collision = build_wall_and_floor_klz();
        let player_pos = [10.0, 0.0, 0.0];
        assert!(
            !visible(&s.collision, [0.0, 0.0, 0.0], player_pos),
            "wall at x=5 must obstruct direct LOS between officer and player"
        );

        let make_node = |x: f32, z: f32, id: u16| WebNode {
            pos: WayVec3::new(x, 0.0, z),
            flags: WEBF_PEDESTRIAN,
            id,
            width: 80,
            packed_desc: 0,
            conns: Vec::new(),
        };
        let mut web = WebPath::new();
        web.add_node(make_node(0.0, 0.0, 0));
        web.add_node(make_node(0.0, 6.0, 1));
        web.add_node(make_node(10.0, 6.0, 2));
        web.add_node(make_node(10.0, 0.0, 3));
        web.connect_both(0, 1, WEBF_PEDESTRIAN);
        web.connect_both(1, 2, WEBF_PEDESTRIAN);
        web.connect_both(2, 3, WEBF_PEDESTRIAN);
        s.gameplay_tick.native_ai.nav_cache =
            native_ai::SessionAiNavCache::from_parts(Some(web), CheckSegClusters::default());
        s.gameplay_tick
            .police
            .restore_from_save(PoliceTier::Arrest.as_u8(), 1.0);

        let start_pos = [0.0, 0.0, 0.0];
        s.gameplay_tick
            .hostile_ai
            .register_shooter(HostileCombatant::new(
                FIRST_PATROL_OFFICER,
                start_pos,
                OFFICER_HEALTH,
            ));

        // 1. Verify native AI movement exclusion keeps patrol officer stationary
        //    so `step_hostiles_native_ai` + `update_police_response` never double-move.
        {
            let mut world = native_ai::SessionWayfindWorld::new(&s.collision, 100, 1);
            let mut events = Vec::new();
            let native_input = native_ai::NativeAiTickInput {
                dt_ms: 100,
                now_ms: 100,
                player_pos,
                ..Default::default()
            };
            let gt = &mut s.gameplay_tick;
            assert!(gt.native_ai.step_hostiles_native_ai_with_move_gate(
                &native_input,
                &mut gt.hostile_ai,
                &mut events,
                &mut world,
                |_| false,
                |id| !is_patrol_officer(id),
                |_| false,
                |_, desired| desired,
            ));
        }
        assert_eq!(
            s.gameplay_tick.hostile_ai.shooters()[0].pos,
            start_pos,
            "native AI must not move police-managed dismounted patrol officers"
        );

        // 2. Across 4 consecutive 100 ms ticks, the obstructed officer moves AT MOST
        //    ONCE per tick (`<= 4.1 * 0.1 = 0.41 m/tick`), routes around the wall (+Z),
        //    and reuses its cached waypoints with only 1 total WebPath A* search.
        let mut prev_pos = start_pos;
        let max_single_step = 4.1 * 0.1 + 1e-3;
        for _ in 0..4 {
            s.gameplay_tick.elapsed_ms += 100;
            s.update_police_response(player_pos, 100);
            let cur_pos = s.gameplay_tick.hostile_ai.shooters()[0].pos;
            let step_dist = distance(prev_pos, cur_pos);
            assert!(
                step_dist > 0.25 && step_dist <= max_single_step,
                "dismounted patrol officer must move exactly once per tick (step={step_dist})"
            );
            assert!(
                cur_pos[2] > prev_pos[2] + 0.25,
                "obstructed officer should advance along cached corner waypoints (+Z): {prev_pos:?} -> {cur_pos:?}"
            );
            assert_eq!(
                s.gameplay_tick.police_patrols.patrol_web_searches_total, 1,
                "cached waypoints must be reused without redundant full A* searches during cooldown"
            );
            prev_pos = cur_pos;
        }

        // 3. Per-tick budget caps full WebPath searches across 4 obstructed officers at 2/tick.
        for offset in 1..4u32 {
            s.gameplay_tick
                .hostile_ai
                .register_shooter(HostileCombatant::new(
                    FIRST_PATROL_OFFICER + offset,
                    [0.0, 0.0, offset as f32 * 0.2],
                    OFFICER_HEALTH,
                ));
        }
        s.gameplay_tick.police_patrols.officer_paths.clear();
        s.gameplay_tick.police_patrols.patrol_web_searches_total = 0;
        s.gameplay_tick.elapsed_ms += 100;
        s.update_police_response(player_pos, 100);
        assert_eq!(
            s.gameplay_tick.police_patrols.patrol_web_searches_total,
            MAX_PATROL_WEB_SEARCHES_PER_TICK,
            "patrol WebPath searches must be capped per tick"
        );

        // 4. Police pursuit reset clears cached patrol waypoints cleanly.
        s.disable_police_response();
        assert!(s.gameplay_tick.police_patrols.officer_paths.is_empty());
        assert_eq!(s.gameplay_tick.police_patrols.patrol_web_searches_total, 0);
        close(s);
    }

    #[test]
    fn pursuit_live_wires_traffic_car_takeover_pedestrian_avoidance_and_sledovacka() {
        let f = fixture("pursuit-traffic-parity-bridge");
        let (mut s, scene, _) = open_gameplay_test_session(&f);
        let net = streets();
        let (player, _) = spawn_dummy_actor(&mut s, scene, 2, [0.0, 0.0, 40.0], [0.0, 0.0, 1.0]);
        s.game_inline.set_player(Some(player));

        let mut police_car = car_state(&net, 1, 3, 10.0);
        police_car.speed_mps = 8.0;
        let _police_frame = pooled_car(&mut s, scene, police_car, true);

        // Place a live ambient pedestrian directly ahead of the moving police cruiser.
        let (ped_gen, ped_frame) =
            spawn_dummy_actor(&mut s, scene, 27, [1.75, 0.0, 16.0], [0.0, 0.0, -1.0]);
        s.gameplay_tick
            .city_tick
            .pedestrians
            .push(city_tick::ActivePedestrianState {
                generator: ped_gen,
                element_index: 0,
                frame: ped_frame,
                origin: [1.75, 0.0, 16.0],
                waypoints: vec![[1.75, 0.0, 16.0], [1.75, 0.0, 22.0]],
                waypoint_idx: 0,
                pos: [1.75, 0.0, 16.0],
                yaw: std::f32::consts::PI,
                speed_mps: 1.4,
                is_walking_anim: true,
                defeated: false,
                hit_anim_ms: 0,
            });

        s.gameplay_tick
            .police
            .restore_from_save(PoliceTier::Arrest.as_u8(), 1.0);
        s.update_police_response([0.0, 0.0, 40.0], 50);

        // 1. `TrafficCar::hulaaaaa_muf` claimed the eligible cruiser and
        //    `TrafficElement::tick` + `CarState::chces_me_sejmout` triggered pedestrian dodge/panic.
        assert_eq!(
            s.gameplay_tick
                .police_patrols
                .traffic_eval
                .last_takeover_count,
            1
        );
        assert!(
            s.gameplay_tick.police_patrols.traffic_eval.last_ped_dodges >= 1,
            "pedestrian in front of moving pursuit cruiser must dodge via TrafficElement"
        );
        assert!(
            !s.gameplay_tick.city_tick.pedestrian_panics.is_empty(),
            "dodging pedestrian must enter live city panic state"
        );

        // 2. `drive_patrol_car` evaluates `game_actors_misc::angle_to_2`,
        //    `CarState::chces_me_sejmout`, and `Sledovacka::tick` against oncoming traffic.
        let mut car = s.gameplay_tick.city_tick.traffic_cars[0].clone();
        let oncoming = [
            (car.pos, car.dir),
            ([car.pos[0], car.pos[1], car.pos[2] + 6.0], [0.0, 0.0, -1.0]),
        ];
        let step = s.drive_patrol_car(&mut car, 0, &oncoming, false, 0.05);
        assert!(step.is_some());
        assert!(
            s.gameplay_tick.police_patrols.traffic_eval.last_traffic_yields >= 1,
            "pursuer must yield to blocking/oncoming traffic car"
        );
        assert!(
            s.gameplay_tick
                .police_patrols
                .traffic_eval
                .last_approach_angle_rad
                .abs()
                > 2.0,
            "AngleTo2 must measure opposing heading for oncoming car"
        );
        assert_eq!(
            s.gameplay_tick.police_patrols.parity.last_vole_mode,
            VOLE_TARGET
        );

        // 3. `TrafficElement::obejdi_tu_picovinu` computes a finite lateral detour waypoint.
        let detour = compute_officer_detour_waypoint([0.0, 0.0, 0.0], [0.0, 0.0, 8.0], &s.collision)
            .expect("lateral detour waypoint");
        assert!(detour.iter().all(|v| v.is_finite()));
        assert!(detour[0].abs() > 0.5);

        // 4. Clean teardown releases parity traffic cars & sled state with zero leaks.
        s.disable_police_response();
        assert!(s.gameplay_tick.police_patrols.pursuer_sled.elements.is_empty());
        close(s);
    }
}
