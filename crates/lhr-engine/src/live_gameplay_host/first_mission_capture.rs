//! QA inputs shared by the installation tests and `mise01-playthrough`.
//! The script starts and ends the chase. Only the noninteractive capture
//! uses this driver. It has read-only access to the live vehicle and roads.
#![forbid(unsafe_code)]

use super::{GameplayInputState, MissionLoadSession};
use glam::Vec2;
use lhr_engine::road_network::{
    dijkstra_zones, edge_lane, emit_chain, road_node_base, road_node_has_zone, RoadNetwork,
    ROAD_INVALID_NODE,
};
use lhr_engine::session_vehicle_audio_bridge::VehicleDriveParams;

fn xz(v: [f32; 3]) -> Vec2 {
    Vec2::new(v[0], v[2])
}

// Take the southbound street ahead of the taxi, then the western bridge.
// The QA itinerary only selects crossings. Each turn, lane and intermediate
// point is resolved against the installed city's actual road graph.
fn streets(roads: &RoadNetwork) -> Result<Vec<Vec2>, String> {
    let mut path = Vec::new();
    let mut chain = Vec::new();
    for leg in [169, 106, 82, 147].windows(2) {
        let crossings = dijkstra_zones(roads, leg[0], leg[1])
            .map_err(|e| format!("road path {leg:?}: {e:?}"))?;
        for pair in crossings.windows(2) {
            let from = pair[0];
            let to = pair[1];
            let lane = edge_lane(roads, from, to, true)
                .map_err(|e| format!("road lane: {e:?}"))?
                .ok_or_else(|| format!("no lane {from} -> {to}"))?;
            let start = &roads.nodes[usize::from(from)];
            chain.clear();
            emit_chain(
                roads,
                from,
                start.lane_flag(lane),
                &mut chain,
                ROAD_INVALID_NODE,
                to,
            )
            .map_err(|e| format!("street: {e:?}"))?;
            if chain.pop() != Some(to) {
                return Err(format!("broken street {from} -> {to}"));
            }
            for &id in &chain {
                path.push(xz(if road_node_has_zone(id) {
                    roads.links[usize::from(road_node_base(id))].position()
                } else {
                    roads.nodes[usize::from(id)].position()
                }));
            }
        }
    }
    path.push(xz(roads.nodes[147].position()));

    // Follow the right lane through the bends instead of cutting across traffic.
    let center = path.clone();
    for (i, point) in path.iter_mut().enumerate() {
        let incoming = (*point - center[i.saturating_sub(1)]).normalize_or_zero();
        let outgoing = (center[(i + 1).min(center.len() - 1)] - *point).normalize_or_zero();
        let heading = (incoming + outgoing).normalize_or_zero();
        *point += Vec2::new(heading.y, -heading.x) * 1.3;
    }
    Ok(path)
}

pub(super) struct Driver {
    path: Vec<Vec2>,
    cursor: usize,
    car: VehicleDriveParams,
}

impl Driver {
    pub(super) fn new(s: &MissionLoadSession) -> Result<Self, String> {
        let taxi = s.gameplay_tick_state().in_car.ok_or("no taxi")?;
        Ok(Self {
            path: streets(s.roads().network().ok_or("no city roads")?)?,
            cursor: 0,
            car: VehicleDriveParams::from_session_car(s, taxi),
        })
    }

    pub(super) fn input(&mut self, s: &MissionLoadSession, pos: [f32; 3]) -> GameplayInputState {
        let state = s.gameplay_tick_state();
        let speed = state.car_speed_mps;
        let p = xz(pos);

        // Project onto nearby segments only. Do not jump to a later street
        // when crossing the same road again at a different elevation.
        let mut best = f32::INFINITY;
        let mut start = p;
        for i in self.cursor..(self.cursor + 6).min(self.path.len() - 1) {
            let a = self.path[i];
            let edge = self.path[i + 1] - a;
            let fraction = (edge.dot(p - a) / edge.length_squared().max(0.001)).clamp(0.0, 1.0);
            let nearest = a + edge * fraction;
            let d = nearest.distance_squared(p);
            if d < best {
                best = d;
                self.cursor = i;
                start = nearest;
            }
        }

        // Aim a few metres ahead. Plan braking for each bend within sight,
        // leaving 12 m for steering and half the available brake force in reserve.
        let mut aim = start;
        let mut look = (6.4 + speed * 0.37).clamp(6.0, 18.0);
        let mut limit = 30.0_f32;
        let mut distance = 0.0;
        let mut last = start;
        for i in self.cursor + 1..self.path.len() {
            let here = self.path[i];
            distance += here.distance(last);
            if distance > 160.0 {
                break;
            }
            last = here;
            if look > 0.0 {
                let edge = here - aim;
                let length = edge.length();
                aim += edge.normalize_or_zero() * length.min(look);
                look -= length;
            }
            let target = if i + 1 == self.path.len() {
                0.0
            } else {
                let incoming = (here - self.path[i - 1]).normalize_or_zero();
                let outgoing = (self.path[i + 1] - here).normalize_or_zero();
                let bend = (incoming - outgoing).length().max(0.001);
                7.5 * (1.4 / bend).sqrt()
            };
            let braking = self.car.brake_decel_mps2 * (distance - 12.0).max(0.0);
            limit = limit.min((target * target + braking).sqrt());
        }

        // Pure pursuit curvature to steering input on this car's steering lock.
        let offset = aim - p;
        let right = Vec2::new(state.player_yaw.cos(), -state.player_yaw.sin());
        let car = &self.car;
        let fraction = (speed / car.max_forward_speed_mps).clamp(0.0, 1.0);
        let lock =
            car.steer_max_slow_rad + (car.steer_max_fast_rad - car.steer_max_slow_rad) * fraction;
        let curve = 2.0 * right.dot(offset) / offset.length_squared().max(0.001);
        let steer = ((car.wheelbase_m * curve).atan() / lock.max(0.001)).clamp(-1.0, 1.0);
        let pedal = (limit - speed).clamp(-1.0, 1.0);
        GameplayInputState {
            forward: pedal.max(0.0),
            backward: (-pedal).max(0.0),
            left: (-steer).max(0.0),
            right: steer.max(0.0),
            ..Default::default()
        }
    }
}
