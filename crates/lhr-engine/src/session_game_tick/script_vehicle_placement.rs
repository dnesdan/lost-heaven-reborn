//! Vehicle effects of the scene-bound script commands.
#![forbid(unsafe_code)]

use super::*;
use crate::mission_load_session::car_game_init::PlacedCarShadows;
use crate::original_program::ScriptPresentationWorld;

impl ScriptVehicleOwners<'_> {
    // The host movement pass consumes these at the start of the next tick.
    // A seated player's pose is local to the car and must never be used here.
    pub(in crate::mission_load_session) fn sync_foot_placement(
        &mut self,
        game: &mut GameInlineState,
        position: Option<[f32; 3]>,
        direction: Option<[f32; 3]>,
    ) {
        if self.gameplay.in_car.is_none() && self.gameplay.in_tram.is_none() {
            if let Some(position) = position {
                game.set_player_pos(position);
            }
            if let Some(direction) = direction {
                self.gameplay.player_yaw = yaw_from_direction(direction);
            }
        }
    }

    pub(in crate::mission_load_session) fn free_placed_seat(
        &mut self,
        view: &mut ScriptPresentationWorld<'_>,
        game: &mut GameInlineState,
        car: ActorReferenceId,
        seat: i32,
    ) -> Result<(), String> {
        let (state, services) = view.actors.car_and_services_mut(car).map_err(actor_error)?;
        if state.clear_placed_seat(services, view.arena, car, seat, self.using_objects)? {
            activate_car(view.actors, game, car)?;
            view.actors
                .car_mut(car)
                .map_err(actor_error)?
                .wake_after_placement()?;
        }
        Ok(())
    }

    pub(in crate::mission_load_session) fn restore_rider_collisions(
        &mut self,
        rider: &mut HumanState,
        arena: &mut ModelArena,
    ) -> Result<(), String> {
        rider_collisions(rider, self.collision, arena, true)
    }

    // The seat release already retired any unowned host motion. Drop the
    // player's projections even when a different driver keeps moving.
    pub(in crate::mission_load_session) fn leave_placed_car(
        &mut self,
        arena: &mut ModelArena,
        game: &mut GameInlineState,
        pos: [f32; 3],
        dir: [f32; 3],
    ) -> Result<(), String> {
        self.camera
            .set_car(arena, None, &mut GameplayCameraSettings)
            .map_err(|e| format!("Intern_FromCar SetCar: {e:?}"))?;
        let gt = &mut *self.gameplay;
        MissionLoadSession::restore_brake_lights_in_arena(gt, arena);
        gt.punctured_wheel_spark_positions.clear();
        gt.in_car = None;
        gt.player_pre_car_parent = None;
        MissionLoadSession::sync_vehicle_gauges(gt, arena, None);
        gt.car_speed_mps = 0.0;
        gt.prev_car_speed_mps = 0.0;
        gt.car_steer_rad = 0.0;
        gt.car_gear = 0;
        gt.car_rpm = 0.0;
        gt.engine_smoke_alpha = 0.0;
        gt.speed_limiter_enabled = false;
        gt.vehicle_drive = VehicleDriveState::default();
        self.sync_foot_placement(game, Some(pos), Some(dir));
        game.set_player_speed(0.0);
        Ok(())
    }

    // mafia-re 2a0d9f5 game/mission/C_program.cpp:7564-7572.
    pub(in crate::mission_load_session) fn calm_car(
        &mut self,
        view: ScriptPresentationWorld<'_>,
        game: &mut GameInlineState,
        car: ActorReferenceId,
    ) -> Result<(), String> {
        let actor = view.actors.state(car).map_err(actor_error)?;
        if actor.actor_type() != ACTOR_CAR {
            return Ok(());
        }
        let dead = actor.get_dead();
        let (state, services) = view.actors.car_and_services_mut(car).map_err(actor_error)?;
        if !state.script_car_order_usable(services, || dead)? {
            return Ok(());
        }
        live_frame(view.actors, view.arena, car)?;
        let scene = MissionLoadSession::resolve_scene_reference(view.arena, &Some(view.scene))
            .map_err(|error| format!("CAR_CALM scene: {error:?}"))?;
        MissionLoadSession::calm_vehicle_in_world(
            view.actors,
            view.arena,
            self.collision,
            scene,
            car,
            20,
        )?;
        // The host driver keeps a separate signed speed for the next input
        // sample. Do not let it restore the pre-CalmVehicle momentum.
        if self.gameplay.in_car == Some(car) {
            let speed = view
                .actors
                .car(car)
                .map_err(actor_error)?
                .script_speed_mps();
            self.gameplay.car_speed_mps = speed;
            self.gameplay.prev_car_speed_mps = speed;
            self.gameplay.vehicle_drive.speed_mps = speed;
            game.set_player_speed(speed.abs());
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/mission/C_program.cpp:4739-4750,4766-4780,
    // game/vehicles/C_Vehicle.cpp:1426-1543 and game/vehicles/C_car.cpp:2137-2180.
    pub(in crate::mission_load_session) fn reset_placed_car(
        &mut self,
        view: &mut ScriptPresentationWorld<'_>,
        game: &mut GameInlineState,
        shadows: PlacedCarShadows<'_>,
        car: ActorReferenceId,
    ) -> Result<(), String> {
        let frame = live_frame(view.actors, view.arena, car)?;
        let (state, services) = view.actors.car_and_services_mut(car).map_err(actor_error)?;
        state.detach_placement_motion(services, view.arena)?;
        self.set_dynamic_collisions(state, view.arena, frame, false, false)?;
        state.stop_placement_sounds(view.arena)?;
        let (model, pos) = state.reset_placement_frame(services, view.arena, frame)?;
        let scene = MissionLoadSession::resolve_scene_reference(view.arena, &Some(view.scene))
            .map_err(|error| format!("Reset1 scene: {error:?}"))?
            .ok_or("Reset1 scene unavailable")?;
        view.arena
            .set_frame_sector_pos(scene, model, pos)
            .map_err(|e| format!("Reset1 SetFrameSectorPos: {e:?}"))?;
        state.reset_placement_wheels_and_lights(services, view.arena, scene)?;
        self.set_dynamic_collisions(state, view.arena, model, true, true)?;
        state.reset_placement_controls()?;
        if state.script_speed_mps().abs() < 0.3 {
            state.offer_placed_seats(services, car, self.using_objects)?;
        }
        let alive = !view.actors.state(car).map_err(actor_error)?.get_dead();
        let (state, services) = view.actors.car_and_services_mut(car).map_err(actor_error)?;
        if alive {
            shadows.restore(state, view.arena, scene, frame)?;
        }
        if state
            .traffic_car()
            .ok_or("ResetCar traffic state unavailable")?
            && !game.night_mission()
        {
            let primary = view
                .arena
                .scene_primary_sector(scene)
                .map_err(|e| format!("ResetCar primary sector: {e:?}"))?;
            state.set_placement_sector(services, view.arena, Some(primary.frame()))?;
        }
        activate_car(view.actors, game, car)?;
        let dir = view
            .actors
            .car_mut(car)
            .map_err(actor_error)?
            .reset_placement_direction()?;
        view.actors
            .state_mut_inner(car)
            .map_err(actor_error)?
            .set_dir(dir);
        view.actors
            .car_mut(car)
            .map_err(actor_error)?
            .finish_placement()?;
        if self.gameplay.in_car == Some(car) {
            self.gameplay.player_yaw = yaw_from_direction(dir);
            game.set_player_pos(
                view.arena
                    .frame_world_position(frame)
                    .map_err(|e| format!("ResetCar player position: {e:?}"))?,
            );
        }
        Ok(())
    }
}
