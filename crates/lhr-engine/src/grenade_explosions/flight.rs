//! Host flight between live collision queries. All distances, times and
//! velocities use binary32, with the session's TestLineV handling its own
//! precision. The host keeps its launch, gravity and bounce coefficients.
#![forbid(unsafe_code)]

use super::{
    ThrownProjectile, GRENADE_BOUNCE_FRICTION, GRENADE_GRAVITY_MPS2, GRENADE_RESTITUTION,
    PROJECTILE_FALL_SPEED_DISCARD_MPS, PROJECTILE_RADIUS_M, TAU,
};
use glam::Vec3;

#[cfg(test)]
#[path = "flight_tests.rs"]
mod tests;

// Bound the chord error of gravity's arc to g*dt²/8 < 0.125 mm. Every chord
// is traced continuously, including any travel left after a reflection.
const MAX_CHORD_MS: u32 = 10;
const MAX_CONTACTS_PER_CHORD: usize = 8;

#[derive(Clone, Copy)]
pub(crate) struct FlightSegment {
    start: Vec3,
    step: Vec3,
    length: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct FlightContact {
    fraction: f32,
    position: Vec3,
    normal: Vec3,
}

impl FlightSegment {
    /// C_bottle::AI tests the full move plus one radius along the direction
    /// of travel. This is a finite line, including for a glancing impact.
    /// mafia-re 2a0d9f5 game/actors/C_bottle.cpp:68-102.
    pub(crate) fn line(self) -> ([f32; 3], [f32; 3]) {
        let ray = self.step + (self.step / self.length) * PROJECTILE_RADIUS_M;
        (self.start.to_array(), ray.to_array())
    }

    pub(crate) fn hit(self, fraction: f32, normal: [f32; 3]) -> Result<FlightContact, String> {
        if !(0.0..=1.0).contains(&fraction) {
            return Err("invalid thrown object contact fraction".into());
        }
        let mut normal = Vec3::from_array(normal)
            .try_normalize()
            .ok_or("invalid thrown object contact normal")?;
        if self.step.dot(normal) > 0.0 {
            normal = -normal;
        }
        // Convert the extended line's distance back to centre travel.
        // A surface already within the radius consumes no more travel.
        let distance = fraction * (self.length + PROJECTILE_RADIUS_M) - PROJECTILE_RADIUS_M;
        let fraction = (distance / self.length).clamp(0.0, 1.0);
        Ok(FlightContact {
            fraction,
            position: self.start + self.step * fraction,
            normal,
        })
    }

    pub(super) fn end(self) -> [f32; 3] {
        (self.start + self.step).to_array()
    }

    /// The height-only API and sessions without a KLZ retain their host
    /// floor. A nearer registered dynamic object can still win the segment.
    pub(crate) fn with_floor(
        self,
        ground: f32,
        obstruction: Option<FlightContact>,
    ) -> Option<FlightContact> {
        let floor = if ground.is_finite() { ground } else { 0.0 } + PROJECTILE_RADIUS_M;
        if self.step.y >= 0.0 || self.start.y + self.step.y > floor {
            return obstruction;
        }
        let fraction = ((floor - self.start.y) / self.step.y).clamp(0.0, 1.0);
        if obstruction.is_some_and(|hit| hit.fraction <= fraction) {
            return obstruction;
        }
        let mut position = self.start + self.step * fraction;
        position.y = floor;
        Some(FlightContact {
            position,
            normal: Vec3::Y,
            fraction,
        })
    }
}

impl ThrownProjectile {
    pub(super) fn detonates(&self) -> bool {
        (self.impact_detonate && self.bounces != 0)
            || (self.timer_detonate && self.fuse_remaining_ms == 0)
    }

    pub(super) fn advance<E>(
        mut self,
        dt_ms: u32,
        trace: &mut impl FnMut(FlightSegment) -> Result<Option<FlightContact>, E>,
    ) -> Result<Option<Self>, E> {
        let mut travel_ms = if self.timer_detonate {
            dt_ms.min(self.fuse_remaining_ms)
        } else {
            dt_ms
        };
        while travel_ms > 0 && !self.at_rest && !self.detonates() {
            let span = travel_ms.min(MAX_CHORD_MS);
            travel_ms -= span;
            if !self.fly(span as f32 * 0.001, trace)? {
                return Ok(None);
            }
        }
        // Contact precedes the fuse and impact decisions. An impact bottle
        // must never advance beyond its first contact in a long tick.
        // mafia-re 2a0d9f5 game/actors/C_grenade.cpp:37-79.
        if self.timer_detonate {
            self.fuse_remaining_ms = self.fuse_remaining_ms.saturating_sub(dt_ms);
        }
        Ok(Some(self))
    }

    fn fly<E>(
        &mut self,
        mut seconds: f32,
        trace: &mut impl FnMut(FlightSegment) -> Result<Option<FlightContact>, E>,
    ) -> Result<bool, E> {
        // Bound zero-distance contacts in a tight corner. Never spend the
        // remainder by advancing through an untested obstruction.
        for _ in 0..MAX_CONTACTS_PER_CHORD {
            let start = Vec3::from_array(self.pos);
            let mut velocity = Vec3::from_array(self.vel);
            let mut step = velocity * seconds;
            step.y += 0.5 * GRENADE_GRAVITY_MPS2 * seconds * seconds;
            let length = step.length();
            if !(start + step).is_finite()
                || !length.is_finite()
                || -velocity.y > PROJECTILE_FALL_SPEED_DISCARD_MPS
            {
                return Ok(false);
            }
            let contact = if length > 0.0 {
                trace(FlightSegment {
                    start,
                    step,
                    length,
                })?
            } else {
                None
            };
            let elapsed = seconds * contact.map_or(1.0, |hit| hit.fraction);
            velocity.y += GRENADE_GRAVITY_MPS2 * elapsed;
            if !velocity.is_finite() || -velocity.y > PROJECTILE_FALL_SPEED_DISCARD_MPS {
                return Ok(false);
            }
            self.spin_angle_rad = (self.spin_angle_rad + self.spin_rate_rad_s * elapsed) % TAU;
            let Some(hit) = contact else {
                self.pos = (start + step).to_array();
                self.vel = velocity.to_array();
                break;
            };
            self.pos = hit.position.to_array();
            self.bounces = self.bounces.saturating_add(1);
            if self.impact_detonate {
                break;
            }

            // Reflect about the actual surface. Apply the existing floor
            // damping in its tangent plane. A wall cannot support a grenade.
            // mafia-re 2a0d9f5 game/actors/C_bottle.cpp:103-126.
            let approach = velocity.dot(hit.normal);
            let tangent = (velocity - hit.normal * approach) * GRENADE_BOUNCE_FRICTION;
            let rebound = approach.abs() * GRENADE_RESTITUTION;
            if hit.normal.y > 0.5_f32.cos() && rebound < 0.6 && tangent.length_squared() < 0.4 {
                self.at_rest = true;
                self.spin_rate_rad_s = 0.0;
                self.vel = [0.0; 3];
                break;
            }
            let reflected = tangent + hit.normal * rebound;
            self.vel = reflected.to_array();
            self.pos = (hit.position + reflected.normalize_or_zero() * 0.01).to_array();
            seconds -= elapsed;
            if seconds <= 0.0 {
                break;
            }
        }
        Ok(true)
    }
}
