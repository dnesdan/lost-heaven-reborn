//! Circuit geometry shared by the standalone race and the championship.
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GridPose {
    pub pos: Vec3,
    pub dir: Vec3,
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
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Rival {
    pub meters: f32,
    pub speed: f32,
    pub lap_start_ms: u32,
    pub best_ms: Option<u32>,
    pub finish_ms: Option<u32>,
    pub(crate) start_lane: f32,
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
    pub rivals: [Rival; 3],
    pub meters: f32,
    pub previous: Vec2,
    pub position: u32,
    pub started: bool,
}

impl RaceRun {
    /// Grid poses are ordered by running order, with the player in fourth.
    pub fn new(course: &RaceCourse, grid: &[GridPose; 4], reversed: bool) -> Self {
        let sign = if reversed { -1.0 } else { 1.0 };
        let previous = grid[3].pos.xz();
        let meters = course.signed_distance(previous) * sign;
        let started = meters >= 0.0;
        let rivals = std::array::from_fn(|i| {
            let meters = course.signed_distance(grid[i].pos.xz()) * sign;
            let station = course.gates[0].station + sign * meters;
            let center = course.sample(station);
            let dir = course.pose(meters, 0.0, sign).dir;
            let right = Vec3::new(dir.z, 0.0, -dir.x).normalize_or_zero();
            let start_lane =
                (grid[i].pos - center.center).dot(right) / (center.half_width - 1.2).max(0.5);
            Rival {
                meters,
                start_lane: start_lane.clamp(-1.0, 1.0),
                ..Rival::default()
            }
        });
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
            position: 4,
        }
    }

    pub fn target(&self, course: &RaceCourse) -> [f32; 2] {
        course.gates[self.next].center().to_array()
    }

    /// Keep adjacent drivers in separate lanes as the start rows merge.
    pub fn rival_pose(&self, course: &RaceCourse, i: usize) -> GridPose {
        let rival = self.rivals[i];
        let merge = (self.elapsed_ms as f32 / 8000.0).clamp(0.0, 1.0);
        let lane = rival.start_lane + ([-0.36, 0.36, 0.0][i] - rival.start_lane) * merge;
        course.pose(rival.meters, lane, self.sign)
    }

    /// A finished car keeps its place even when another car passes it on
    /// the cool-down lap. Equal tick times break by stable competitor index.
    pub fn running_order(&self, finished: bool) -> [usize; 4] {
        let mut order = [0, 1, 2, 3];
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

    pub fn step(
        &mut self,
        course: &RaceCourse,
        dt_ms: u32,
        player: Vec2,
        laps: u32,
        paces: [f32; 3],
    ) {
        if dt_ms == 0 || !player.is_finite() || self.laps_done >= laps {
            return;
        }
        self.elapsed_ms = self.elapsed_ms.saturating_add(dt_ms);
        self.lap_ms = self.lap_ms.saturating_add(dt_ms);
        let dt = dt_ms as f32 * 0.001;
        let finish = course.length * laps as f32;
        for (rival, pace) in self.rivals.iter_mut().zip(paces) {
            if pace <= 0.0 || !pace.is_finite() {
                rival.speed = 0.0;
                continue;
            }
            if rival.finish_ms.is_some() {
                // Clear the finish line without starting another timed lap.
                rival.speed += (12.0 - rival.speed).clamp(-3.0 * dt, 2.0 * dt);
                rival.meters += rival.speed * dt;
                continue;
            }
            let target = course.target_speed(rival.meters, self.sign, pace);
            rival.speed += (target - rival.speed).clamp(-8.0 * dt, 3.8 * pace * dt);
            let before = rival.meters;
            rival.meters += rival.speed * dt;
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
        self.position = 1 + self
            .running_order(self.laps_done >= laps)
            .into_iter()
            .take_while(|&index| index != 0)
            .count() as u32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> RaceCourse {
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
            let grid = std::array::from_fn(|i| course.pose(-4.0 - i as f32 * 6.0, 0.0, sign));
            let mut race = RaceRun::new(&course, &grid, sign < 0.0);
            for m in -21..=801 {
                race.step(
                    &course,
                    33,
                    course.pose(m as f32, 0.0, sign).pos.xz(),
                    2,
                    [0.8, 0.9, 1.0],
                );
            }
            assert_eq!(race.laps_done, 2);
            assert_eq!(race.passed, 9);
            assert_eq!(race.best_ms, Some(13_200));
            assert_eq!(race.position, 1);
            assert!(race.rivals[2].meters > race.rivals[0].meters);
            let finished = race.clone();
            race.step(&course, 83, Vec2::ZERO, 2, [1.0; 3]);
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
            let grid = std::array::from_fn(|i| course.pose(-10.0 - 8.0 * i as f32, 0.0, sign));
            let mut run = RaceRun::new(&course, &grid, sign < 0.0);
            for meter in -34..=(2.0 * course.length_m()) as i32 + 3 {
                let pose = course.pose(meter as f32, 0.0, sign);
                run.step(&course, 40, pose.pos.xz(), 2, [1.0, 0.96, 0.92]);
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
        let mut race = RaceRun::new(&course, &grid, false);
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
        race.step(&course, 100, race.previous, 1, [1.; 3]);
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
        let mut race = RaceRun::new(&course, &grid, false);
        for _ in 0..5 {
            for x in [51., 49.] {
                race.step(&course, 30, Vec2::new(x, 0.), 1, [1.; 3]);
            }
        }
        assert_eq!((race.passed, race.laps_done), (1, 0));
        assert!(race.meters <= 100.);
    }
}
