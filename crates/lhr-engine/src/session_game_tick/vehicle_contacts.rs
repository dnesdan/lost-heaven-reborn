//! Host vehicle contact sharing. The player, race and mission passes can
//! sweep the same pair in either direction during one simulation step.
#![forbid(unsafe_code)]

use super::{FrameKey, MissionLoadSession, VehicleContact};
use crate::mission_load_session::collision_response::MovingCar;

impl MissionLoadSession {
    /// Keep a chauffeured player in the candidate list once, at the live
    /// driver's speed. A frame index on its own cannot identify a car after
    /// the scene has released or rebound it.
    pub(in crate::mission_load_session) fn controlled_collision_cars(&mut self) -> Vec<MovingCar> {
        let mut cars = Vec::<MovingCar>::new();
        let Some(loader) = &self.loader else {
            return cars;
        };
        let world = &loader.content.actors.world;
        let player = self.gameplay_tick.in_car;
        let passenger = self.player_is_passenger();
        let scripted = self
            .sledovacka
            .elements()
            .iter()
            .filter_map(|order| order.script_owner.map(|_| order.car));
        for actor in player.into_iter().chain(scripted) {
            let Some(frame) = self.resolve_live_actor_frame(actor) else {
                continue;
            };
            let Ok(car) = world.car(actor) else { continue };
            if car.invisible()
                || !self.arena.graph.frame_is_on(frame).unwrap_or(false)
                || cars
                    .iter()
                    .any(|other| other.frame == frame || other.car_actor == Some(actor))
            {
                continue;
            }
            let (Ok(pos), Ok(dir)) = (
                self.arena.frame_world_position(frame),
                self.arena.frame_world_direction(frame),
            ) else {
                continue;
            };
            let speed_mps = if world.actor_dead(actor) == Ok(true)
                || self.gameplay_tick.vehicle_disabled(frame)
            {
                0.0
            } else if Some(actor) == player && !passenger {
                self.gameplay_tick.car_speed_mps
            } else {
                car.script_speed_mps()
            };
            cars.push(MovingCar {
                frame,
                car_actor: Some(actor),
                pos,
                dir,
                speed_mps,
            });
        }
        cars
    }

    pub(in crate::mission_load_session::game_tick) fn clear_vehicle_contacts(&mut self) {
        self.gameplay_tick.vehicle_damage.contacts.clear();
    }

    /// Claim before either damage callback. A failure on the second car
    /// must never charge the first one again on the opposite sweep.
    pub(super) fn claim_vehicle_contact(&mut self, mover: FrameKey, other: FrameKey) -> bool {
        if mover == other || self.arena.frame(mover).is_err() || self.arena.frame(other).is_err() {
            return false;
        }
        let a = self.arena.lookup_reference(mover);
        let b = self.arena.lookup_reference(other);
        let pairs = &mut self.gameplay_tick.vehicle_damage.contacts;
        if pairs.contains(&(a, b)) || pairs.contains(&(b, a)) {
            return false;
        }
        pairs.push((a, b));
        true
    }

    /// Script and race drivers use the same live C_car impact gates and
    /// host damage/fuse policy for each participant. A wall loss belongs to
    /// the mover alone and cannot amplify an unrelated bumper contact.
    pub(in crate::mission_load_session) fn damage_driven_vehicle_contact(
        &mut self,
        mover: FrameKey,
        contact: VehicleContact,
    ) -> Result<(), String> {
        let loss = contact.speed_loss_mps;
        if !loss.is_finite() || loss <= 0.0 || !self.claim_vehicle_contact(mover, contact.frame) {
            return Ok(());
        }
        self.damage_vehicle_at_impact(
            VehicleContact {
                frame: mover,
                ..contact
            },
            loss,
        )?;
        self.damage_vehicle_at_impact(contact, loss)
    }
}
