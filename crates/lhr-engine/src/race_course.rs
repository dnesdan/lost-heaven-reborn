//! Circuit geometry shared by mission races, standalone races and the championship.
//!
//! The gate pairs and road edges come from the mission's navigation owner.
//! Distance-based opponent driving is a host controller, not an emulation of
//! the original driver's steering or timing tables.
#![forbid(unsafe_code)]

use crate::menu_stream_circuit::{
    Circuit, CircuitPathSide, Vec3 as WebPoint, WebConnection, WebNode, WebPath,
    CIRCUIT_PATH_A_NODE, CIRCUIT_PATH_B_NODE,
};
use crate::mission_components::WebPathView;
use glam::{Vec2, Vec3, Vec3Swizzles};

/// Admission limits for the host's numbered start frames and race clock.
/// The selected course and car must also exist in the installation.
pub(crate) const MAX_RIVALS: usize = 15;
const RIVAL_BRAKING_MPS2: f32 = 8.0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ScriptRaceSettings {
    pub laps: u32,
    pub opponents: u32,
    pub circuit: u32,
    pub car_id: u32,
}

impl ScriptRaceSettings {
    pub fn validate(self) -> Result<(), String> {
        use crate::car_database::{CAR_INDEX_MASK, CAR_LEVEL_MASK, CAR_VARIANT_SHIFT};
        if !(1..=99).contains(&self.laps)
            || !(1..=MAX_RIVALS as u32).contains(&self.opponents)
            || self.circuit as usize >= crate::racing_manager::MAX_CIRCUITS
            || self.car_id & CAR_INDEX_MASK == 0
            || self.car_id & CAR_LEVEL_MASK != 0
            || self.car_id >> CAR_VARIANT_SHIFT > 4
        {
            return Err(format!("invalid mission race settings {self:?}"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GridPose {
    pub pos: Vec3,
    pub dir: Vec3,
}

/// A live, independently driven car projected onto the route for passing.
/// Only the world-space hull test below can report a real impact.
#[derive(Clone, Copy)]
pub(crate) struct TrafficCar {
    meters: f32,
    lane: f32,
    speed: f32,
}

#[derive(Clone, Copy)]
struct Neighbor {
    gap: f32,
    lane: f32,
    speed: f32,
    ahead: bool,
    controlled: bool,
}

pub(crate) struct RaceTraffic<'a> {
    pub cars: &'a [TrafficCar],
    /// Return the lost longitudinal speed at the first occupied pose.
    pub contact: &'a mut dyn FnMut(usize, GridPose, f32) -> Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
struct Gate {
    a: Vec2,
    b: Vec2,
    ahead: Vec2,
    station: f32,
}

impl Gate {
    fn center(&self) -> Vec2 {
        (self.a + self.b) * 0.5
    }

    /// Intersect the actual swept movement with a finite gate. Approaches
    /// from the wrong side, and crossings beyond either post, do not count.
    fn crossed(&self, from: Vec2, to: Vec2, sign: f32) -> bool {
        let start = (from - self.a).dot(self.ahead) * sign;
        let end = (to - self.a).dot(self.ahead) * sign;
        if !(start < 0.0 && end >= 0.0) {
            return false;
        }
        let point = from.lerp(to, start / (start - end));
        let span = self.b - self.a;
        let along = (point - self.a).dot(span);
        (0.0..=span.length_squared()).contains(&along)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Sample {
    center: Vec3,
    station: f32,
    half_width: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RaceCourse {
    gates: Vec<Gate>,
    line: Vec<Sample>,
    length: f32,
    /// Remaining 3-2-1-GO start countdown timer in milliseconds (`0` = GO / immediate start).
    pub start_countdown_ms: u32,
}

impl RaceCourse {
    /// Borrow the loaded graph once during race setup. This conversion is
    /// confined to static circuit geometry, never used for mutable navigation.
    pub fn from_web(view: WebPathView<'_>) -> Result<Self, String> {
        let mut web = WebPath::new();
        let count = view.node_count() as usize;
        if count > usize::from(u16::MAX) + 1 {
            return Err("race path exceeds its 16-bit node space".into());
        }
        for index in 0..count {
            let node = view.node(index).ok_or("missing race node")?;
            let [x, y, z] = node.pos();
            if !Vec3::new(x, y, z).is_finite() {
                return Err(format!("non-finite race node {index}"));
            }
            let mut item = WebNode::new(node.id(), WebPoint::new(x, y, z), node.flags());
            for slot in 0..node.connection_count() {
                let edge = node
                    .connection(usize::from(slot))
                    .ok_or("missing race edge")?;
                if usize::from(edge.node_index) >= count {
                    return Err(format!("invalid link at race node {index}"));
                }
                item.conns.push(WebConnection {
                    node: edge.node_index,
                    flags: edge.flags(),
                    distance: edge.distance(),
                });
            }
            web.add_node(item);
        }
        Self::from_path(&web)
    }

    fn from_path(web: &WebPath) -> Result<Self, String> {
        // mafia-re 2a0d9f5 game/ui/racing.cpp:1758-1760. Reuse the ported
        // C_circuit operations. The two paths are denser than the timing gates.
        let mut circuit = Circuit::new("", "", &[], &[]);
        circuit.load_gates_from_scene(web);
        circuit.load_paths(CIRCUIT_PATH_A_NODE, web, CircuitPathSide::Left);
        circuit.load_paths(CIRCUIT_PATH_B_NODE, web, CircuitPathSide::Right);
        if circuit.left_path.len() < 3 || circuit.left_path.len() != circuit.right_path.len() {
            return Err("race requires two matching road boundaries".into());
        }
        if circuit.gates.len() < 3 {
            return Err("race has fewer than three timing gates".into());
        }
        let pos = |idx: usize| {
            let p = web.nodes[idx].pos;
            Vec3::new(p.x, p.y, p.z)
        };
        let mut line: Vec<Sample> = Vec::with_capacity(circuit.left_path.len());
        let mut length = 0.0;
        for (&left, &right) in circuit.left_path.iter().zip(&circuit.right_path) {
            let (a, b) = (pos(left), pos(right));
            let center = (a + b) * 0.5;
            let half_width = 0.5 * a.xz().distance(b.xz());
            if !center.is_finite() || !half_width.is_finite() || half_width < 0.5 {
                return Err("invalid race path cross-section".into());
            }
            if let Some(prev) = line.last() {
                let step = prev.center.distance(center);
                if step <= 0.001 {
                    return Err("duplicate race path sample".into());
                }
                length += step;
            }
            line.push(Sample {
                center,
                station: length,
                half_width,
            });
        }
        let close = line[line.len() - 1].center.distance(line[0].center);
        length += close;
        if !length.is_finite() || close < 0.001 {
            return Err("invalid race path closure".into());
        }

        let mut course = Self {
            gates: Vec::with_capacity(circuit.gates.len()),
            line,
            length,
            start_countdown_ms: 0,
        };
        for gate in &circuit.gates {
            let a = pos(gate.node_idx).xz();
            let b = pos(gate
                .side_node_idx
                .ok_or("race gate missing its opposite post")?)
            .xz();
            let next = &circuit.gates[gate.next.ok_or("unlinked race gate")?];
            let across = (b - a).try_normalize().ok_or("zero-width race gate")?;
            let mut ahead = across.perp();
            let center = (a + b) * 0.5;
            if ahead.dot(Vec2::new(next.pos.x, next.pos.z) - center) < 0.0 {
                ahead = -ahead;
            }
            let station = course.project(center);
            course.gates.push(Gate {
                a,
                b,
                ahead,
                station,
            });
        }
        Ok(course)
    }

    pub fn gate_count(&self) -> usize {
        self.gates.len()
    }

    pub fn length_m(&self) -> f32 {
        self.length
    }

    fn project(&self, point: Vec2) -> f32 {
        let mut best = f32::INFINITY;
        let mut station = 0.0;
        for (i, start) in self.line.iter().enumerate() {
            let end = self.line[(i + 1) % self.line.len()];
            let delta = end.center.xz() - start.center.xz();
            let t = ((point - start.center.xz()).dot(delta) / delta.length_squared().max(1e-6))
                .clamp(0.0, 1.0);
            let d2 = (start.center.xz() + t * delta).distance_squared(point);
            if d2 < best {
                best = d2;
                station = start.station + t * start.center.distance(end.center);
            }
        }
        station.rem_euclid(self.length)
    }

    fn sample(&self, station: f32) -> Sample {
        let s = station.rem_euclid(self.length);
        let i = self
            .line
            .partition_point(|p| p.station <= s)
            .saturating_sub(1);
        let a = self.line[i];
        let b = self.line[(i + 1) % self.line.len()];
        let distance = if i + 1 == self.line.len() {
            self.length
        } else {
            b.station
        } - a.station;
        let t = ((s - a.station) / distance).clamp(0.0, 1.0);
        Sample {
            center: a.center.lerp(b.center, t),
            station: s,
            half_width: a.half_width + (b.half_width - a.half_width) * t,
        }
    }

    fn signed_distance(&self, pos: Vec2) -> f32 {
        let from_start = self.project(pos) - self.gates[0].station;
        (from_start + self.length * 0.5).rem_euclid(self.length) - self.length * 0.5
    }

    pub fn traffic_car(&self, pos: Vec3, velocity: Vec3, sign: f32) -> Option<TrafficCar> {
        if !pos.is_finite() || !velocity.is_finite() {
            return None;
        }
        let meters = self.signed_distance(pos.xz()) * sign;
        let station = self.gates[0].station + sign * meters;
        let center = self.sample(station);
        let delta = pos - center.center;
        if delta.y.abs() > 2.5 || delta.xz().length() > center.half_width + 2.0 {
            return None;
        }
        let dir = self.pose(meters, 0.0, sign).dir;
        let right = Vec3::new(dir.z, 0.0, -dir.x).normalize_or_zero();
        Some(TrafficCar {
            meters,
            lane: delta.dot(right) / (center.half_width - 1.2).max(0.5),
            speed: velocity.dot(dir),
        })
    }

    pub fn pose(&self, meters: f32, lane: f32, sign: f32) -> GridPose {
        let station = self.gates[0].station + sign * meters;
        let sample = self.sample(station);
        let dir = (self.sample(station + 3.0 * sign).center
            - self.sample(station - 3.0 * sign).center)
            .normalize_or_zero();
        let right = Vec3::new(dir.z, 0.0, -dir.x).normalize_or_zero();
        let offset = lane.clamp(-1.0, 1.0) * (sample.half_width - 1.2).max(0.0);
        GridPose {
            pos: sample.center + offset * right,
            dir,
        }
    }

    /// A driver must slow down before the apex. The braking horizon and the
    /// corner speed use metres, seconds and an explicit lateral acceleration.
    fn target_speed(&self, meters: f32, sign: f32, pace: f32) -> f32 {
        let mut target = 38.0 * pace;
        for ahead in [0.0, 12.0, 24.0, 40.0, 60.0, 85.0, 115.0] {
            let s = self.gates[0].station + (meters + ahead) * sign;
            let a = self.sample(s - 10.0).center.xz();
            let b = self.sample(s).center.xz();
            let c = self.sample(s + 10.0).center.xz();
            let bend = ((b - a).normalize_or_zero() - (c - b).normalize_or_zero()).length();
            if bend > 0.01 {
                let apex_sq = 7.5 * pace * pace * 10.0 / bend;
                target = target.min((apex_sq + 2.0 * 6.5 * ahead).sqrt());
            }
        }
        target
    }
}

impl RaceCourse {
    pub fn route(&self) -> Vec<[f32; 2]> {
        self.line.iter().map(|p| p.center.xz().to_array()).collect()
    }

    /// Arm a 3-2-1-GO grid start countdown (e.g., `3000` ms = 3 seconds).
    #[allow(dead_code)]
    pub fn begin_start_countdown(&mut self, duration_ms: u32) {
        self.start_countdown_ms = duration_ms;
    }

    /// Advance the start countdown by `dt_ms` milliseconds and return the updated
    /// start-light phase (`3`, `2`, `1`, `0 = GO`).
    #[allow(dead_code)]
    pub fn tick_start_countdown(&mut self, dt_ms: u32) -> u8 {
        self.start_countdown_ms = self.start_countdown_ms.saturating_sub(dt_ms);
        self.start_light_phase()
    }

    /// Active Autodrom start gantry light phase (`3`, `2`, `1`, `0 = GO`).
    #[allow(dead_code)]
    pub fn start_light_phase(&self) -> u8 {
        Self::start_light_phase_for_ms(self.start_countdown_ms)
    }

    /// Map a remaining countdown duration in milliseconds to start-light phase
    /// (`3` for `> 2000 ms`, `2` for `1001..=2000 ms`, `1` for `1..=1000 ms`, `0 = GO`).
    #[allow(dead_code)]
    pub fn start_light_phase_for_ms(countdown_ms: u32) -> u8 {
        if countdown_ms == 0 {
            0
        } else {
            countdown_ms.div_ceil(1000).min(3) as u8
        }
    }

    /// Compute realistic front-wheel steering angle in radians (`+` right, `-` left)
    /// from the upcoming curve tangent along the circuit.
    #[allow(dead_code)]
    pub fn curve_steer_angle_rad(&self, meters: f32, sign: f32) -> f32 {
        if !meters.is_finite() || !sign.is_finite() || sign == 0.0 {
            return 0.0;
        }
        const LOOKAHEAD_M: f32 = 10.0;
        const WHEELBASE_M: f32 = 2.75;
        let d0 = self.pose(meters, 0.0, sign).dir.xz().normalize_or_zero();
        let d1 = self
            .pose(meters + LOOKAHEAD_M, 0.0, sign)
            .dir
            .xz()
            .normalize_or_zero();
        if d0.length_squared() < 1e-6 || d1.length_squared() < 1e-6 {
            return 0.0;
        }
        // Mafia LH right vector of horizontal forward `d0 = (dx, dz)` is `(dz, -dx)`.
        let right0 = Vec2::new(d0.y, -d0.x);
        let delta_heading = d1.dot(right0).atan2(d1.dot(d0));
        let curvature = delta_heading / LOOKAHEAD_M;
        (curvature * WHEELBASE_M * 1.4).atan().clamp(-0.52, 0.52)
    }
}

/// Per-rival steering, lateral ramming displacement, and spin-recovery state
/// used alongside [`Rival`] for visual front-wheel turn-in and player-vs-rival
/// bump/PIT physics on the Autodrom circuit.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RaceRival {
    /// Current front-wheel steering angle in radians (`+` right, `-` left).
    pub front_steer_rad: f32,
    /// Active lateral velocity perpendicular to the racing line (`m/s`).
    pub lateral_vel_mps: f32,
    /// Active lateral offset from the nominal racing line (`m`).
    pub lateral_offset_m: f32,
    /// Active chassis yaw spin offset (`rad`) induced by ramming/PIT impacts.
    pub spin_offset_rad: f32,
    /// Active yaw spin angular velocity (`rad/s`).
    pub spin_vel_rps: f32,
}

#[allow(dead_code)]
impl RaceRival {
    /// Apply a lateral shove (`m/s`) and yaw spin impulse (`rad/s`) from a car
    /// collision or PIT maneuver.
    pub fn apply_ram_impulse(&mut self, lateral_impulse: f32, spin_impulse: f32) {
        if lateral_impulse.is_finite() {
            self.lateral_vel_mps = (self.lateral_vel_mps + lateral_impulse).clamp(-18.0, 18.0);
        }
        if spin_impulse.is_finite() {
            let clamped = spin_impulse.clamp(-8.0, 8.0);
            self.spin_vel_rps = (self.spin_vel_rps + clamped).clamp(-8.0, 8.0);
            self.spin_offset_rad = (self.spin_offset_rad + clamped * 0.08)
                .clamp(-std::f32::consts::PI, std::f32::consts::PI);
        }
    }

    /// Update front-wheel steering from the upcoming curve tangent and smoothly
    /// damp ramming lateral displacement and yaw spin back onto the racing line.
    pub fn step_dynamics(&mut self, course: &RaceCourse, meters: f32, sign: f32, dt_s: f32) {
        let dt = if dt_s.is_finite() && dt_s > 0.0 {
            dt_s.min(0.1)
        } else {
            return;
        };

        // Target front steering follows upcoming track curvature plus counter-steer recovery.
        let curve_steer = course.curve_steer_angle_rad(meters, sign);
        let corrective =
            (-self.spin_offset_rad * 0.65 - self.lateral_offset_m * 0.12).clamp(-0.35, 0.35);
        let target_steer = (curve_steer + corrective).clamp(-0.56, 0.56);
        let max_steer_delta = 4.5 * dt;
        let diff = target_steer - self.front_steer_rad;
        if diff.abs() <= max_steer_delta {
            self.front_steer_rad = target_steer;
        } else {
            self.front_steer_rad += diff.signum() * max_steer_delta;
        }

        // Sub-step lateral and yaw spring-damper recovery back onto the racing line.
        let sub_steps = ((dt / 0.016).ceil() as u32).clamp(1, 8);
        let sub_dt = dt / sub_steps as f32;
        for _ in 0..sub_steps {
            let lat_acc = -10.0 * self.lateral_offset_m - 4.8 * self.lateral_vel_mps;
            self.lateral_vel_mps = (self.lateral_vel_mps + lat_acc * sub_dt).clamp(-18.0, 18.0);
            self.lateral_offset_m =
                (self.lateral_offset_m + self.lateral_vel_mps * sub_dt).clamp(-4.5, 4.5);

            let spin_acc = -14.0 * self.spin_offset_rad - 5.2 * self.spin_vel_rps;
            self.spin_vel_rps = (self.spin_vel_rps + spin_acc * sub_dt).clamp(-8.0, 8.0);
            self.spin_offset_rad = (self.spin_offset_rad + self.spin_vel_rps * sub_dt)
                .clamp(-std::f32::consts::PI, std::f32::consts::PI);
        }
        if self.lateral_offset_m.abs() < 1e-4 && self.lateral_vel_mps.abs() < 1e-3 {
            self.lateral_offset_m = 0.0;
            self.lateral_vel_mps = 0.0;
        }
        if self.spin_offset_rad.abs() < 1e-4 && self.spin_vel_rps.abs() < 1e-3 {
            self.spin_offset_rad = 0.0;
            self.spin_vel_rps = 0.0;
        }
    }

    /// Apply current lateral ramming displacement and yaw spin offset to a base
    /// track [`GridPose`] for 3D rendering.
    pub fn apply_to_pose(&self, base: GridPose, max_lateral_m: f32) -> GridPose {
        let limit = if max_lateral_m.is_finite() && max_lateral_m > 0.0 {
            max_lateral_m
        } else {
            3.5
        };
        let right = Vec3::new(base.dir.z, 0.0, -base.dir.x).normalize_or_zero();
        let pos = base.pos + right * self.lateral_offset_m.clamp(-limit, limit);
        let (sin_s, cos_s) = self.spin_offset_rad.sin_cos();
        // Mafia LH horizontal rotation by `+spin` turns `+Z` toward `+X`.
        let rot_dir = Vec3::new(
            base.dir.x * cos_s + base.dir.z * sin_s,
            base.dir.y,
            -base.dir.x * sin_s + base.dir.z * cos_s,
        )
        .normalize_or_zero();
        GridPose {
            pos,
            dir: if rot_dir.length_squared() > 1e-6 {
                rot_dir
            } else {
                base.dir
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Rival {
    pub meters: f32,
    pub speed: f32,
    pub lap_start_ms: u32,
    pub best_ms: Option<u32>,
    pub finish_ms: Option<u32>,
    /// Normalized lateral offset. The small legacy field interpolates from
    /// the original grid lane. Larger fields save their live passing lane.
    pub(crate) lane: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RaceRun {
    pub sign: f32,
    pub next: usize,
    pub passed: u32,
    pub laps_done: u32,
    pub elapsed_ms: u32,
    pub lap_ms: u32,
    pub best_ms: Option<u32>,
    pub rivals: Vec<Rival>,
    pub meters: f32,
    pub previous: Vec2,
    pub position: u32,
    pub started: bool,
}

impl RaceRun {
    /// Poses are in starting order. Keep the same order after removing the
    /// player's slot, including cars starting behind the player.
    pub fn new(course: &RaceCourse, grid: &[GridPose], player_slot: usize, reversed: bool) -> Self {
        let sign = if reversed { -1.0 } else { 1.0 };
        let previous = grid[player_slot].pos.xz();
        let meters = course.signed_distance(previous) * sign;
        let started = meters >= 0.0;
        let rivals = grid
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != player_slot)
            .map(|(_, start)| {
                let meters = course.signed_distance(start.pos.xz()) * sign;
                let station = course.gates[0].station + sign * meters;
                let center = course.sample(station);
                let dir = course.pose(meters, 0.0, sign).dir;
                let right = Vec3::new(dir.z, 0.0, -dir.x).normalize_or_zero();
                let start_lane =
                    (start.pos - center.center).dot(right) / (center.half_width - 1.2).max(0.5);
                Rival {
                    meters,
                    lane: start_lane.clamp(-1.0, 1.0),
                    ..Rival::default()
                }
            })
            .collect();
        Self {
            sign,
            previous,
            meters,
            started,
            rivals,
            next: if !started {
                0
            } else if reversed {
                course.gate_count() - 1
            } else {
                1
            },
            passed: 0,
            laps_done: 0,
            elapsed_ms: 0,
            lap_ms: 0,
            best_ms: None,
            position: player_slot as u32 + 1,
        }
    }

    pub fn target(&self, course: &RaceCourse) -> [f32; 2] {
        course.gates[self.next].center().to_array()
    }

    /// Keep adjacent drivers in separate lanes as the start rows merge.
    pub fn rival_pose(&self, course: &RaceCourse, i: usize) -> GridPose {
        let rival = &self.rivals[i];
        course.pose(rival.meters, self.rival_lane(i, rival.lane), self.sign)
    }

    /// Front-wheel steering angle in radians (`+` right, `-` left) for rival `i`
    /// derived from the upcoming curve tangent on `course`.
    #[allow(dead_code)]
    pub fn rival_front_steer(&self, course: &RaceCourse, i: usize) -> f32 {
        self.rivals
            .get(i)
            .map_or(0.0, |r| course.curve_steer_angle_rad(r.meters, self.sign))
    }

    fn rival_lane(&self, i: usize, lane: f32) -> f32 {
        if self.rivals.len() <= 3 {
            let merge = (self.elapsed_ms as f32 / 8000.0).clamp(0.0, 1.0);
            lane + ([-0.36, 0.36, 0.0][i] - lane) * merge
        } else {
            lane
        }
    }

    /// A car already processed this tick reserves its new position. Others
    /// still occupy their old positions. Use gaps across the lap boundary.
    fn negotiate_traffic(
        &self,
        course: &RaceCourse,
        index: usize,
        car: &mut Rival,
        dt: f32,
        traffic: &[TrafficCar],
    ) {
        // Distances follow the centre line. Reserve more than the 4.1 m
        // car footprint because the inside lane shortens in tight bends.
        const LENGTH: f32 = 6.5;
        const WIDTH: f32 = 2.2;
        let station = course.gates[0].station + self.sign * car.meters;
        let half_width = (course.sample(station).half_width - 1.2).max(0.0);
        let side = (1.8 / half_width.max(0.5)).clamp(0.28, 0.85);
        let large_field = self.rivals.len() > 3;
        let neighbor = |meters: f32, lane, speed, rival: Option<usize>| {
            let gap = (meters - car.meters).rem_euclid(course.length);
            // Resolve exact ties by stable slot order so a pair can separate.
            Neighbor {
                gap,
                lane,
                speed,
                ahead: gap > 0.0 || rival.is_some_and(|i| i < index),
                controlled: rival.is_none(),
            }
        };
        let neighbors = self
            .rivals
            .iter()
            .enumerate()
            .filter(|&(i, _)| large_field && i != index)
            .map(|(i, r)| neighbor(r.meters, r.lane, r.speed, Some(i)))
            .chain(
                traffic
                    .iter()
                    .map(|c| neighbor(c.meters, c.lane, c.speed, None)),
            );
        let lateral = |a: f32, b: f32| (a - b).abs() * half_width;
        let lane = self.rival_lane(index, car.lane);
        let mut target = side.copysign(lane);
        let leader = neighbors
            .clone()
            .filter(|other| {
                let lookahead = if other.controlled {
                    18.0 + (car.speed - other.speed).max(0.0)
                } else {
                    18.0
                };
                other.ahead
                    && other.gap < lookahead
                    && lateral(lane, other.lane) < WIDTH
                    && other.speed <= car.speed
            })
            .min_by(|a, b| a.gap.total_cmp(&b.gap));
        if let Some(leader) = leader {
            let clear = |passing: f32| {
                passing.abs() <= 1.0
                    && neighbors.clone().all(|other| {
                        other.gap.min(course.length - other.gap) > LENGTH * 1.5
                            || lateral(passing, other.lane) >= WIDTH
                    })
            };
            if leader.controlled {
                // There may be a stopped car between the preferred lanes.
                // Try the nearer open side first, then the opposite side.
                let room = ((WIDTH + 0.25) / half_width.max(0.5)).copysign(lane - leader.lane);
                for passing in [leader.lane + room, leader.lane - room] {
                    if clear(passing) {
                        target = passing;
                        break;
                    }
                }
            } else if clear(-side.copysign(leader.lane)) {
                let passing = -side.copysign(leader.lane);
                target = passing;
            }
        }
        // Change lanes at no more than 2.5 m/s. Do not cut across a car
        // running alongside or enter the space behind its rear bumper.
        let max_change = 2.5 * dt / half_width.max(0.5);
        let next = lane + (target - lane).clamp(-max_change, max_change);
        if large_field
            && neighbors.clone().all(|other| {
                let separation = lateral(next, other.lane);
                other.gap.min(course.length - other.gap) > LENGTH
                    || separation >= WIDTH
                    || separation >= lateral(lane, other.lane)
            })
        {
            car.lane = next;
        }
        let lane = self.rival_lane(index, car.lane);
        for other in neighbors {
            if !other.ahead || lateral(lane, other.lane) >= WIDTH {
                continue;
            }
            let available = (other.gap - LENGTH).max(0.0);
            if other.controlled {
                // Brake within the same limit as for a corner. An unexpected
                // obstruction inside stopping distance still causes a hit.
                let limit = other.speed.max(0.0) + (2.0 * RIVAL_BRAKING_MPS2 * available).sqrt();
                car.speed = car
                    .speed
                    .min(limit.max(self.rivals[index].speed - RIVAL_BRAKING_MPS2 * dt));
            } else {
                car.speed = car.speed.min(available / dt);
            }
        }
    }

    /// A finished car keeps its place even when another car passes it on
    /// the cool-down lap. Equal tick times break by stable competitor index.
    #[cfg(test)]
    pub fn running_order(&self, finished: bool) -> Vec<usize> {
        let mut order: Vec<_> = (0..=self.rivals.len()).collect();
        let score = |index: usize| {
            if index == 0 {
                (finished.then_some(self.elapsed_ms), self.meters)
            } else {
                let rival = self.rivals[index - 1];
                (rival.finish_ms, rival.meters)
            }
        };
        order.sort_unstable_by(|&a, &b| {
            let (ta, ma) = score(a);
            let (tb, mb) = score(b);
            match (ta, tb) {
                (Some(t), Some(u)) => t.cmp(&u),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => mb.total_cmp(&ma),
            }
            .then_with(|| a.cmp(&b))
        });
        order
    }

    #[cfg(test)]
    fn step(&mut self, course: &RaceCourse, dt_ms: u32, player: Vec2, laps: u32, paces: &[f32]) {
        self.step_with_traffic(
            course,
            dt_ms,
            player,
            laps,
            paces,
            RaceTraffic {
                cars: &[],
                contact: &mut |_, _, _| None,
            },
        );
    }

    pub fn step_with_traffic(
        &mut self,
        course: &RaceCourse,
        dt_ms: u32,
        player: Vec2,
        laps: u32,
        paces: &[f32],
        traffic: RaceTraffic<'_>,
    ) {
        if dt_ms == 0 || !player.is_finite() || self.laps_done >= laps {
            return;
        }
        // Hold the grid stationary while a 3-2-1 start countdown is active.
        if course.start_countdown_ms > 0 {
            for rival in &mut self.rivals {
                rival.speed = 0.0;
            }
            return;
        }
        self.elapsed_ms = self.elapsed_ms.saturating_add(dt_ms);
        self.lap_ms = self.lap_ms.saturating_add(dt_ms);
        let dt = dt_ms as f32 * 0.001;
        let finish = course.length * laps as f32;
        debug_assert_eq!(paces.len(), self.rivals.len());
        for (i, &pace) in paces.iter().enumerate() {
            let mut rival = self.rivals[i];
            if pace <= 0.0 || !pace.is_finite() {
                self.rivals[i].speed = 0.0;
                continue;
            }
            if rival.finish_ms.is_some() {
                // Clear the finish line without starting another timed lap.
                rival.speed += (12.0 - rival.speed).clamp(-3.0 * dt, 2.0 * dt);
            } else {
                let target = course.target_speed(rival.meters, self.sign, pace);
                rival.speed +=
                    (target - rival.speed).clamp(-RIVAL_BRAKING_MPS2 * dt, 3.8 * pace * dt);
            }
            if self.rivals.len() > 3 || !traffic.cars.is_empty() {
                self.negotiate_traffic(course, i, &mut rival, dt, traffic.cars);
            }
            let before = rival.meters;
            let advance = rival.speed * dt;
            // Check the path before crediting a lap, a finish or a position
            // other drivers can rely on. Keep the last clear pose on impact.
            if advance > 0.0 || rival.lane != self.rivals[i].lane {
                let steps = ((advance / 0.75).ceil() as usize).clamp(1, 8);
                let old_lane = self.rivals[i].lane;
                let change = rival.lane - old_lane;
                for step in 1..=steps {
                    let fraction = step as f32 / steps as f32;
                    let lane = old_lane + change * fraction;
                    let pose = course.pose(
                        before + advance * fraction,
                        self.rival_lane(i, lane),
                        self.sign,
                    );
                    if let Some(loss) = (traffic.contact)(i, pose, rival.speed) {
                        rival.speed = (rival.speed - loss).max(0.0);
                        rival.lane = old_lane + change * ((step - 1) as f32 / steps as f32);
                        break;
                    }
                    rival.meters = before + advance * fraction;
                }
            } else {
                rival.meters += advance;
            }
            if rival.finish_ms.is_some() {
                self.rivals[i] = rival;
                continue;
            }
            if (rival.meters / course.length).floor() > (before / course.length).floor() {
                if before >= 0.0 {
                    let lap = self.elapsed_ms.saturating_sub(rival.lap_start_ms);
                    rival.best_ms = Some(rival.best_ms.map_or(lap, |old| old.min(lap)));
                }
                rival.lap_start_ms = self.elapsed_ms;
            }
            if rival.meters >= finish {
                rival.finish_ms = Some(self.elapsed_ms);
            }
            self.rivals[i] = rival;
        }

        let gate = &course.gates[self.next];
        if gate.crossed(self.previous, player, self.sign) {
            self.passed = self.passed.saturating_add(1);
            if self.next == 0 {
                if self.started {
                    self.laps_done += 1;
                    self.best_ms =
                        Some(self.best_ms.map_or(self.lap_ms, |old| old.min(self.lap_ms)));
                }
                self.started = true;
                self.lap_ms = 0;
            }
            self.next = if self.sign > 0.0 {
                (self.next + 1) % course.gate_count()
            } else {
                (self.next + course.gate_count() - 1) % course.gate_count()
            };
        }
        self.previous = player;
        // Only the interval between consecutive accepted gates can contribute
        // to the rank. Cutting across the infield cannot skip a gate or lap.
        let previous_idx = if self.sign > 0.0 {
            (self.next + course.gate_count() - 1) % course.gate_count()
        } else {
            (self.next + 1) % course.gate_count()
        };
        let relative = |index: usize| {
            ((course.gates[index].station - course.gates[0].station) * self.sign)
                .rem_euclid(course.length)
        };
        let lo = if self.started {
            relative(previous_idx)
        } else {
            relative(previous_idx) - course.length
        };
        let hi = if self.next == 0 && self.started {
            course.length
        } else {
            relative(self.next)
        };
        let at = course.signed_distance(player) * self.sign;
        let near = at + ((0.5 * (lo + hi) - at) / course.length).round() * course.length;
        self.meters = if self.laps_done >= laps {
            finish
        } else {
            self.laps_done as f32 * course.length + near.clamp(lo.min(hi), hi.max(lo))
        };
        self.position = self.player_position(self.laps_done >= laps);
    }

    pub fn player_position(&self, finished: bool) -> u32 {
        // Player has competitor index zero, so a tie never counts as ahead.
        1 + self
            .rivals
            .iter()
            .filter(|r| match r.finish_ms {
                Some(time) => !finished || time < self.elapsed_ms,
                None => !finished && r.meters > self.meters,
            })
            .count() as u32
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn square() -> RaceCourse {
        let corners = [
            Vec3::ZERO,
            Vec3::X * 100.0,
            Vec3::new(100.0, 0.0, 100.0),
            Vec3::Z * 100.0,
        ];
        let line = corners
            .into_iter()
            .enumerate()
            .map(|(i, center)| Sample {
                center,
                station: i as f32 * 100.0,
                half_width: 8.0,
            })
            .collect();
        let gates = (0..4)
            .map(|i| {
                let center = (corners[i] + corners[(i + 1) % 4]).xz() * 0.5;
                let ahead = (corners[(i + 1) % 4] - corners[i]).xz().normalize();
                Gate {
                    a: center - ahead.perp() * 8.0,
                    b: center + ahead.perp() * 8.0,
                    ahead,
                    station: i as f32 * 100.0 + 50.0,
                }
            })
            .collect();
        RaceCourse {
            gates,
            line,
            length: 400.0,
            start_countdown_ms: 0,
        }
    }

    #[test]
    fn crossing_requires_direction_and_post_bounds() {
        let course = square();
        let gate = &course.gates[0];
        assert!(!gate.crossed(Vec2::new(49., 0.), Vec2::new(49.9, 0.), 1.));
        assert!(gate.crossed(Vec2::new(48., -2.), Vec2::new(51., 1.), 1.));
        assert!(!gate.crossed(Vec2::new(51., 0.), Vec2::new(49., 0.), 1.));
        assert!(gate.crossed(Vec2::new(51., 0.), Vec2::new(49., 0.), -1.));
        assert!(!gate.crossed(Vec2::new(49., 9.), Vec2::new(51., 9.), 1.));
    }

    #[test]
    fn timed_laps_use_the_same_geometry_in_both_directions() {
        let course = square();
        for sign in [1.0, -1.0] {
            let grid: [_; 4] =
                std::array::from_fn(|i| course.pose(-4.0 - i as f32 * 6.0, 0.0, sign));
            let mut race = RaceRun::new(&course, &grid, 3, sign < 0.0);
            for m in -21..=801 {
                race.step(
                    &course,
                    33,
                    course.pose(m as f32, 0.0, sign).pos.xz(),
                    2,
                    &[0.8, 0.9, 1.0],
                );
            }
            assert_eq!(race.laps_done, 2);
            assert_eq!(race.passed, 9);
            assert_eq!(race.best_ms, Some(13_200));
            assert_eq!(race.position, 1);
            assert!(race.rivals[2].meters > race.rivals[0].meters);
            let finished = race.clone();
            race.step(&course, 83, Vec2::ZERO, 2, &[1.0; 3]);
            assert_eq!(race, finished);
        }
    }

    #[test]
    #[ignore = "requires LHR_GAME_ROOT pointing to an original PC installation"]
    fn installed_course_can_be_driven_through_every_gate_in_both_directions() {
        let root = std::env::var_os("LHR_GAME_ROOT").expect("set LHR_GAME_ROOT");
        let assets = lhr_assets::Installation::open(root).unwrap();
        let mut nav = crate::mission_session_navigation::SessionNavigation::new();
        nav.load(&assets, "missions/mise06-autodrom/check.bin")
            .unwrap();
        let course = RaceCourse::from_web(nav.web_path().unwrap()).unwrap();
        assert_eq!((course.gate_count(), course.route().len()), (27, 140));
        for sign in [1.0, -1.0] {
            let grid: [_; 4] =
                std::array::from_fn(|i| course.pose(-10.0 - 8.0 * i as f32, 0.0, sign));
            let mut run = RaceRun::new(&course, &grid, 3, sign < 0.0);
            for meter in -34..=(2.0 * course.length_m()) as i32 + 3 {
                let pose = course.pose(meter as f32, 0.0, sign);
                run.step(&course, 40, pose.pos.xz(), 2, &[1.0, 0.96, 0.92]);
            }
            assert_eq!(run.laps_done, 2, "direction {sign}, next gate {}", run.next);
            assert_eq!(run.passed, 55);
            assert!(run.rivals.iter().all(|r| r.meters > course.length_m()));
        }
    }

    #[test]
    fn finish_order_survives_overtaking_after_the_line() {
        let course = square();
        let grid = [course.pose(-10., 0., 1.); 4];
        let mut race = RaceRun::new(&course, &grid, 3, false);
        race.elapsed_ms = 25_000;
        for (r, (meters, time)) in
            race.rivals
                .iter_mut()
                .zip([(490., Some(23_000)), (470., Some(21_000)), (316., None)])
        {
            r.meters = meters;
            r.finish_ms = time;
            r.speed = 23.0;
        }
        race.step(&course, 100, race.previous, 1, &[1.; 3]);
        assert!(race.rivals[0].meters > 490.);
        assert_eq!(race.rivals[0].finish_ms, Some(23_000));
        assert_eq!(race.rivals[0].best_ms, None);
        assert_eq!(race.running_order(false), [2, 1, 3, 0]);
        assert_eq!(race.running_order(true), [2, 1, 0, 3]);
        assert_eq!(race.position, 4);
    }

    #[test]
    fn missing_path_or_skipped_gate_never_finishes() {
        assert!(RaceCourse::from_path(&WebPath::new()).is_err());
        let course = square();
        let grid = [course.pose(-10., 0., 1.); 4];
        let mut race = RaceRun::new(&course, &grid, 3, false);
        for _ in 0..5 {
            for x in [51., 49.] {
                race.step(&course, 30, Vec2::new(x, 0.), 1, &[1.; 3]);
            }
        }
        assert_eq!((race.passed, race.laps_done), (1, 0));
        assert!(race.meters <= 100.);
    }

    #[test]
    fn mission_field_counts_every_rival_and_freezes_at_five_laps() {
        let course = square();
        let grid: [_; 13] = std::array::from_fn(|i| {
            course.pose(
                -2.0 - 3.0 * i as f32,
                if i % 2 == 0 { -0.5 } else { 0.5 },
                1.,
            )
        });
        let mut run = RaceRun::new(&course, &grid, 5, false);
        assert_eq!((run.position, run.rivals.len()), (6, 12));
        assert!(run.rivals[4].meters > run.meters && run.rivals[5].meters < run.meters);
        let paces = [1.0; 12];
        for meter in -16..=2000 {
            run.step(
                &course,
                25,
                course.pose(meter as f32, 0., 1.).pos.xz(),
                5,
                &paces,
            );
            assert_eq!(run.laps_done, meter.max(0) as u32 / 400);
            assert!((1..=13).contains(&run.position));
        }
        assert_eq!(
            (run.position, run.best_ms, run.passed),
            (1, Some(10_000), 21)
        );
        assert!(run.rivals.iter().all(|r| r.meters > course.length_m()));
        let finished = run.clone();
        run.step(&course, 500, Vec2::ZERO, 5, &paces);
        assert_eq!(run, finished);

        for (i, r) in run.rivals.iter_mut().enumerate() {
            r.finish_ms = Some(30_000 + i as u32);
        }
        assert_eq!(run.player_position(true), 13);
        assert_eq!(run.running_order(true)[12], 0);
        run.rivals[11].finish_ms = Some(run.elapsed_ms);
        assert_eq!(run.player_position(true), 12);
        assert_eq!(run.running_order(true)[11], 0);
    }

    #[test]
    fn following_car_keeps_bumper_clear_on_the_inside_of_a_blocked_turn() {
        let course = square();
        let grid = [
            course.pose(55.6, -0.28, 1.),
            course.pose(55.6, 0.28, 1.),
            course.pose(47., -0.28, 1.),
            course.pose(25., 0.28, 1.),
            course.pose(10., 0., 1.),
        ];
        let mut run = RaceRun::new(&course, &grid, 4, false);
        for _ in 0..100 {
            run.step(&course, 33, run.previous, 5, &[0., 0., 1., 0.]);
            let front = run.rival_pose(&course, 0);
            let back = run.rival_pose(&course, 2);
            // Project the two 4.1 x 1.7 m car footprints on the leader's
            // forward axis. The follower enters the bend almost side-on.
            let extent = 2.05 * (1. + front.dir.dot(back.dir).abs())
                + 0.85 * front.dir.cross(back.dir).length();
            assert!((front.pos - back.pos).dot(front.dir) >= extent);
        }
        assert!(run.rivals[2].meters > 47.);
        assert_eq!(run.rivals[2].speed, 0.);
    }

    #[test]
    fn pack_passes_a_stalled_car_across_start_without_sharing_its_lane() {
        let course = square();
        let grid: [_; 13] = std::array::from_fn(|i| course.pose(1.0 - 8.0 * i as f32, 0.4, 1.));
        let mut run = RaceRun::new(&course, &grid, 5, false);
        run.rivals[0].meters += course.length_m();
        let mut paces = [0.; 12];
        paces[1] = 1.;
        for _ in 0..160 {
            run.step(&course, 33, run.previous, 5, &paces);
            let a = run.rival_pose(&course, 0);
            let b = run.rival_pose(&course, 1);
            assert!(a.pos.distance(b.pos) >= 2.15, "overlap at {b:?}");
        }
        assert_eq!(run.rivals[0].meters, 401.);
        assert!(run.rivals[1].meters > 6.);
    }

    #[test]
    fn rival_steering_ramming_impulse_recovery_and_start_lights_countdown() {
        let mut course = square();
        // Default course starts immediately (phase 0 = GO) so legacy tests stay green.
        assert_eq!(course.start_countdown_ms, 0);
        assert_eq!(course.start_light_phase(), 0);

        // 1. 3-2-1-GO start lights progression & grid hold while countdown is active.
        course.begin_start_countdown(3000);
        assert_eq!(course.start_light_phase(), 3);
        let grid: [_; 4] = std::array::from_fn(|i| course.pose(-4.0 - i as f32 * 6.0, 0.0, 1.0));
        let mut run = RaceRun::new(&course, &grid, 3, false);
        let start_m0 = run.rivals[0].meters;
        run.step(&course, 500, run.previous, 2, &[1.0, 1.0, 1.0]);
        assert_eq!(
            run.rivals[0].meters, start_m0,
            "rivals must stay held on the starting grid during 3-2-1 countdown"
        );
        assert_eq!(course.tick_start_countdown(500), 3); // 2500 ms -> 3
        assert_eq!(course.tick_start_countdown(500), 2); // 2000 ms -> 2
        assert_eq!(course.tick_start_countdown(1000), 1); // 1000 ms -> 1
        assert_eq!(course.tick_start_countdown(1000), 0); // 0 ms -> GO!
        run.step(&course, 500, run.previous, 2, &[1.0, 1.0, 1.0]);
        assert!(
            run.rivals[0].meters > start_m0,
            "rivals must launch cleanly once start lights hit 0 = GO"
        );

        // 2. Front-wheel steering responds cleanly to upcoming corners on both directions.
        let straight_steer = course.curve_steer_angle_rad(0.0, 1.0);
        // Gate 0 is at x=50, z=0; corner at x=100, z=0 is at meters = +50 (turning toward +Z = left).
        let corner_left_steer = course.curve_steer_angle_rad(44.0, 1.0);
        let corner_right_steer = course.curve_steer_angle_rad(44.0, -1.0);
        assert!(
            straight_steer.abs() < 0.05,
            "straightaway steering should be ~0, got {straight_steer}"
        );
        assert!(
            corner_left_steer < -0.15,
            "approaching left bend should steer left (-rad), got {corner_left_steer}"
        );
        assert!(
            corner_right_steer > 0.15,
            "reversed direction approaching right bend should steer right (+rad), got {corner_right_steer}"
        );
        assert!(run.rival_front_steer(&course, 0).is_finite());

        // 3. `RaceRival::apply_ram_impulse` displaces & spins rival then damps cleanly back onto line.
        let mut rival_dyn = RaceRival::default();
        rival_dyn.apply_ram_impulse(6.0, -3.5);
        assert!(rival_dyn.lateral_vel_mps > 5.0);
        assert!(rival_dyn.spin_offset_rad < -0.1);

        let dt = 1.0 / 60.0;
        let mut peak_offset = 0.0_f32;
        for _ in 0..20 {
            rival_dyn.step_dynamics(&course, 0.0, 1.0, dt);
            peak_offset = peak_offset.max(rival_dyn.lateral_offset_m.abs());
        }
        assert!(
            peak_offset > 0.4,
            "ramming impulse must displace rival off its lane, peak={peak_offset}"
        );
        let base_pose = course.pose(0.0, 0.0, 1.0);
        let rammed_pose = rival_dyn.apply_to_pose(base_pose, 4.0);
        assert!(
            rammed_pose.pos.distance(base_pose.pos) > 0.2,
            "apply_to_pose should shift rival position laterally"
        );

        // Over 3 seconds of clean recovery, lateral offset & spin damp smoothly back onto racing line.
        for _ in 0..180 {
            rival_dyn.step_dynamics(&course, 0.0, 1.0, dt);
        }
        assert!(
            rival_dyn.lateral_offset_m.abs() < 0.05 && rival_dyn.lateral_vel_mps.abs() < 0.05,
            "lateral displacement should damp back onto racing line: offset={}, vel={}",
            rival_dyn.lateral_offset_m,
            rival_dyn.lateral_vel_mps
        );
        assert!(
            rival_dyn.spin_offset_rad.abs() < 0.05,
            "spin offset should damp cleanly back to 0: {}",
            rival_dyn.spin_offset_rad
        );
    }
}
