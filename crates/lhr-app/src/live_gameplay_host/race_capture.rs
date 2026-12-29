//! QA input for captures on an installed circuit. This is a host test driver,
//! never a player aid or opponent controller. It only supplies the four
//! ordinary pedal/steering inputs to the same tick as the windowed game.
#![forbid(unsafe_code)]

use super::{GameplayInputState, MissionLoadSession};
use glam::Vec2;
use lhr_engine::session_vehicle_audio_bridge::VehicleDriveParams;

#[cfg(test)]
#[path = "race_capture/tests.rs"]
pub(super) mod tests;

pub(super) struct CaptureDriver {
    path: Vec<Vec2>,
    vehicle: VehicleDriveParams,
}

impl CaptureDriver {
    pub fn from_grid(session: &MissionLoadSession) -> Result<Self, String> {
        let state = session.gameplay_tick_state();
        let car = state
            .in_car
            .ok_or("race capture requires a seated driver")?;
        let path: Vec<_> = state
            .race_route()
            .ok_or("race capture requires an installed circuit")?
            .into_iter()
            .map(Vec2::from_array)
            .collect();
        if path.len() < 3 || !path.iter().all(|p| p.is_finite()) {
            return Err("invalid race capture route".into());
        }
        Ok(Self {
            path,
            vehicle: VehicleDriveParams::from_session_car(session, car),
        })
    }

    /// Nearest point on any edge and the first vertex ahead of that point.
    fn project(&self, p: Vec2, reversed: bool) -> (Vec2, usize) {
        let mut closest = (f32::INFINITY, p, 0);
        for (i, &from) in self.path.iter().enumerate() {
            let next = (i + 1) % self.path.len();
            let step = self.path[next] - from;
            let t = (step.dot(p - from) / step.length_squared().max(f32::EPSILON)).clamp(0.0, 1.0);
            let projected = from + step * t;
            let distance = projected.distance_squared(p);
            if distance < closest.0 {
                closest = (
                    distance,
                    from.lerp(self.path[next], t),
                    if reversed { i } else { next },
                );
            }
        }
        (closest.1, closest.2)
    }

    pub fn input(&self, session: &MissionLoadSession, pos: [f32; 3]) -> GameplayInputState {
        let state = session.gameplay_tick_state();
        if state.in_car.is_none() || state.autodrom_race.finished || state.combat.game_over {
            return GameplayInputState::default();
        }
        let reversed =
            state.championship.active && state.championship.current_round_spec().reversed;
        let speed = state.car_speed_mps;
        let p = Vec2::new(pos[0], pos[2]);
        let (start, first) = self.project(p, reversed);
        let n = self.path.len();
        let increment = if reversed { n - 1 } else { 1 };
        let mut target = start;
        let mut lookahead = (6.8 + speed * 0.38).clamp(5.5, 23.0);
        let mut index = first;
        for _ in 0..n {
            let step = self.path[index] - target;
            if step.length() > lookahead {
                target += step.normalize() * lookahead;
                break;
            }
            lookahead -= step.length();
            target = self.path[index];
            index = (index + increment) % n;
        }

        // Pure pursuit in the driver's XZ plane, normalized to steering input.
        let cfg = &self.vehicle;
        let offset = target - p;
        let right = Vec2::new(state.player_yaw.cos(), -state.player_yaw.sin());
        let fraction = (speed / cfg.max_forward_speed_mps).clamp(0.0, 1.0);
        let lock =
            cfg.steer_max_slow_rad + (cfg.steer_max_fast_rad - cfg.steer_max_slow_rad) * fraction;
        let curvature = 2.0 * right.dot(offset) / offset.length_squared().max(0.001);
        let steer = ((cfg.wheelbase_m * curvature).atan() / lock.max(0.001)).clamp(-1.0, 1.0);

        // Estimate the braking distance from upcoming changes in road tangent.
        let mut limit = 43.0_f32;
        let mut travelled = 0.0;
        let mut last = start;
        let mut index = first;
        for _ in 0..n {
            let here = self.path[index];
            travelled += here.distance(last);
            if travelled > 150.0 {
                break;
            }
            let incoming = here - self.path[(index + n - 1) % n];
            let outgoing = self.path[(index + 1) % n] - here;
            let turn = (incoming.normalize_or_zero() - outgoing.normalize_or_zero()).length();
            let radius = 0.5 * (incoming.length() + outgoing.length()) / turn.max(0.001);
            limit = limit.min((radius * 8.75 + 2.0 * 7.5 * (travelled - 8.0).max(0.0)).sqrt());
            last = here;
            index = (index + increment) % n;
        }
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
