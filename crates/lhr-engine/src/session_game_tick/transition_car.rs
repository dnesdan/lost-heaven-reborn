//! Value-only transfer of the player's vehicle. Its actor, seats, tuning
//! tables, meshes, collision objects and garage handle belong to the new world.
#![forbid(unsafe_code)]

use super::*;
use crate::car_actor::CarriedEnergy;
use crate::mission_load_session::car_game_init::PlacedCarShadows;
use crate::mission_load_session::game_tick::destruction::CarriedDamage;
use crate::mission_load_session::game_tick::script_actions::borrow_actions;
use crate::mission_load_session::game_tick::script_vehicle::borrow_vehicles;
use crate::original_program::{ScriptPresentationWorld, ScriptVehicleCommand};

#[cfg(test)]
#[path = "transition_car_tests.rs"]
mod tests;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct CarriedCar {
    pub(super) model: Model,
    pub(super) garage_slot: Option<(usize, u32)>,
    seat: i32,
    level: Option<u32>,
    selector: i32,
    show_damage: bool,
    must_steal: bool,
    destroy_motor: bool,
    speed_mps: f32,
    calm_after_reset: bool,
    unrepaired: Option<Unrepaired>,
    damage: CarriedDamage,
}

#[derive(Clone, Debug, PartialEq)]
struct Unrepaired {
    energy: CarriedEnergy,
    dead: bool,
    engine_on: bool,
    gear: i32,
}

impl CarriedCar {
    pub(super) fn capture(
        session: &MissionLoadSession,
        world: &ActorWorld,
        vehicle: DepartingVehicle,
        request_kmh: f32,
    ) -> Result<Self, String> {
        let DepartingVehicle {
            id,
            seat,
            garage_slot,
        } = vehicle;
        let frame = live_frame(world, &session.arena, id)?;
        let (car, services) = world
            .car_and_services(id)
            .map_err(|e| format!("departing car: {e:?}"))?;
        // Even a released claim must still fit the source car before Close.
        if seat < 0 || seat as usize >= car.num_seats() {
            return Err(format!("invalid departing seat {seat}"));
        }
        let speed_mps = entry_speed(request_kmh, car.script_speed_mps());
        if !speed_mps.is_finite() {
            return Err("non-finite departing car speed".into());
        }
        let unrepaired = if request_kmh < 0.0 {
            Some(Unrepaired {
                energy: car.carried_energy(services)?,
                dead: world
                    .actor_dead(id)
                    .map_err(|e| format!("departing car death: {e:?}"))?,
                engine_on: car.drive_engine_on()?,
                gear: car.gear().ok_or("departing gear unavailable")?,
            })
        } else {
            None
        };
        Ok(Self {
            model: model(&session.arena, frame)?,
            garage_slot,
            seat,
            level: session.car_driving_level(id),
            selector: car.show_energy_selector()?,
            show_damage: car.is_show_damage()?,
            must_steal: car
                .must_steal()
                .ok_or("departing car theft flag unavailable")?,
            destroy_motor: car.destroy_motor(),
            speed_mps,
            // Main tests the command before converting km/h to m/s. Even
            // if a positive speed rounds down to zero, it skips CalmVehicle.
            calm_after_reset: request_kmh == 0.0,
            unrepaired,
            damage: session.departing_car_damage(id, frame, request_kmh >= 0.0)?,
        })
    }

    pub(super) fn restore(
        self,
        session: &mut MissionLoadSession,
        player: ActorReferenceId,
        bound: BoundActor,
    ) -> Result<(), String> {
        let apply = |s: &mut MissionLoadSession| self.restore_in_game(s, player, bound);
        if crate::native_precision::current_precision().is_some() {
            apply(session)
        } else {
            Pc24PrecisionState::run_owner(session, |s| &mut s.precision, apply)
        }
    }

    // mafia-re 2a0d9f5 game/Main.cpp:424-440,490-503. The original keeps
    // the actual car. Our GameInit has rebuilt it at its base tuning, so
    // select the installed level before restoring or repairing any energy.
    fn prepare_car(
        &self,
        session: &mut MissionLoadSession,
        bound: BoundActor,
    ) -> Result<(), String> {
        let BoundActor { id, frame } = bound;
        let world = &session
            .loader()
            .ok_or("incoming car has no world")?
            .content
            .actors
            .world;
        if live_frame(world, &session.arena, id)? != frame
            || !world.car(id).is_ok_and(|car| car.game_init_entered())
        {
            return Err("incoming car was not initialized on its bound frame".into());
        }
        if let Some(level) = self.level {
            if session.car_driving_level(id) != Some(level)
                && !session.select_car_driving_level(id, level)?
            {
                return Err(format!("incoming car rejected driving level {level}"));
            }
        }
        let world = &mut session
            .loader
            .as_mut()
            .ok_or("incoming car has no world")?
            .content
            .actors
            .world;
        world
            .set_actor_dead(id, self.unrepaired.as_ref().is_some_and(|car| car.dead))
            .map_err(|e| format!("incoming car death: {e:?}"))?;
        let (car, services) = world
            .car_and_services_mut(id)
            .map_err(|e| format!("incoming car: {e:?}"))?;
        car.set_show_energy(self.selector)?;
        car.set_show_damage(self.show_damage)?;
        car.set_must_steal(self.must_steal)?;
        car.set_destroy_motor(self.destroy_motor)?;
        if let Some(original) = &self.unrepaired {
            car.set_gear(original.gear)?;
            if original.engine_on {
                car.start_drive_engine()?;
            } else {
                car.disable_drive()?;
            }
            car.restore_carried_energy(services, &original.energy)?;
            let dir = session
                .arena
                .frame_world_direction(frame)
                .map_err(|e| format!("incoming car direction: {e:?}"))?;
            car.set_drive_motion(self.speed_mps, dir)?;
        } else {
            car.set_script_speed_mps(self.speed_mps);
        }
        car.publish_host_fuel(self.damage.fuel())
    }

    fn place_car(
        &self,
        session: &mut MissionLoadSession,
        id: ActorReferenceId,
    ) -> Result<(), String> {
        let scene = session.scene.ok_or("incoming car has no scene")?;
        let world = &mut session
            .loader
            .as_mut()
            .ok_or("incoming car has no world")?
            .content
            .actors
            .world;
        borrow_vehicles!(session).reset_placed_car(
            &mut ScriptPresentationWorld {
                actors: world,
                arena: &mut session.arena,
                scene,
            },
            &mut session.game_inline,
            PlacedCarShadows {
                driver: &mut session.driver,
                resources: &session.resources,
                lists: &mut session.game_lists,
                database: &session.car_database,
            },
            id,
        )?;
        if self.unrepaired.is_some() {
            return Ok(());
        }
        let (car, services) = world
            .car_and_services_mut(id)
            .map_err(|e| format!("reset incoming car: {e:?}"))?;
        car.reset_arrival_motion(self.speed_mps)?;
        car.repair_incoming_car(services)?;
        if self.calm_after_reset {
            let scene = MissionLoadSession::resolve_scene_reference(&session.arena, &Some(scene))
                .map_err(|e| format!("incoming car scene: {e:?}"))?;
            MissionLoadSession::calm_vehicle_in_world(
                world,
                &mut session.arena,
                &session.collision,
                scene,
                id,
                20,
            )?;
        }
        Ok(())
    }

    fn restore_in_game(
        self,
        session: &mut MissionLoadSession,
        player: ActorReferenceId,
        bound: BoundActor,
    ) -> Result<(), String> {
        let BoundActor { id, frame } = bound;
        self.prepare_car(session, bound)?;
        self.place_car(session, id)?;
        let world = &mut session
            .loader
            .as_mut()
            .ok_or("incoming car has no world")?
            .content
            .actors
            .world;
        borrow_vehicles!(session).execute_with_police(
            world,
            &mut session.arena,
            &mut session.game_inline,
            session.indicators.as_mut(),
            &mut session.police_init,
            &mut borrow_actions!(session),
            ScriptVehicleCommand::ForceSeat {
                human: Some(player),
                car: Some(id),
                seat: self.seat,
            },
        )?;
        if session.gameplay_tick.in_car != Some(id)
            || !world
                .human(player)
                .is_ok_and(|rider| rider.car() == Some(id) && rider.seat() == self.seat)
            || !world
                .car(id)
                .is_ok_and(|car| car.seat_owner(self.seat as usize) == Some(player))
        {
            return Err("could not restore the incoming seat".into());
        }
        // ForceSeat also handles an already seated rider. In that case it
        // deliberately leaves the old drive controller alone. Replace the
        // temporary scene's values with the incoming speed and gear here.
        let gt = &mut session.gameplay_tick;
        let gear = self.unrepaired.as_ref().map_or(1, |car| car.gear);
        gt.car_speed_mps = self.speed_mps;
        gt.prev_car_speed_mps = self.speed_mps;
        gt.vehicle_drive = VehicleDriveState {
            speed_mps: self.speed_mps,
            gear,
            target_gear: gear,
            ..Default::default()
        };
        session.game_inline.set_player_speed(self.speed_mps.abs());
        session.restore_car_damage(
            id,
            frame,
            self.damage,
            self.unrepaired.as_ref().map(|original| &original.energy),
        )?;
        // CarIsStolen is an arrival effect even without another user entry.
        // The general HUMAN_FORCE_SETTOCAR path must not update this handle.
        // mafia-re 2a0d9f5 game/Main.cpp:439 and game/ui/g_loadsave.cpp:3670.
        session.remember_entered_car(id)
    }
}
