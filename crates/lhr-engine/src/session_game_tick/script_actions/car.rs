//! Host USECAR progression. Static PC observations for Game.exe RVA
//! 0x120277 (hash in the parent module) give the car, seat, 3D proximity and
//! speed gates. The host checks absolute speed (including reversing).
//! Door-side approach, blocked retries, passenger choice and
//! placement timing are host rules. Seat transfer uses the existing live
//! vehicle path, without claiming native door animation or driving AI.
#![forbid(unsafe_code)]

use super::super::{
    query_ground_hit_y_in_collision, script_vehicle::borrow_vehicles, GameplaySessionState,
};
use super::{
    actor_error, actor_key, frame_key, frame_position, separation, stop_order, write_pose, Action,
    ActionOwners, ActorReferenceId, ActorWorld, MissionLoadSession, ModelArena, Motion,
    ScriptActionJob,
};
use crate::entity_actor::game_init::ScriptPassenger;
use crate::human_actor::{HumanState, ACTOR_CAR};
use crate::original_program::{ScriptCarStep, ScriptCarUse, ScriptVehicleCommand};

// mafia-re 2a0d9f5 game/vehicles/C_Vehicle.h:1233-1242. The PC stores
// velocity magnitude. Host longitudinal speeds can also encode reverse.
fn car_speed(
    world: &ActorWorld,
    gameplay: &GameplaySessionState,
    car: ActorReferenceId,
) -> Result<f32, String> {
    let speed = world
        .car_speed(car)
        .map_err(actor_error)?
        .ok_or("USECAR target is not a car")?;
    let active = if gameplay.in_car == Some(car) {
        gameplay.car_speed_mps
    } else {
        0.0
    };
    if !active.is_finite() || !speed.is_finite() {
        return Err("invalid USECAR vehicle speed".into());
    }
    Ok(speed.abs().max(active.abs()))
}

impl ActionOwners<'_> {
    /// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:10016-10074,
    /// game/actors/C_human.h:1180-1185, game/actors/C_animations.h:89-92,
    /// game/vehicles/C_car.cpp:737-744.
    /// Game.exe RVAs 0x120277-0x120451 (REA ev_de8ea02106). Check ownership
    /// before speed, then the strict 3D radius before calling Use_Actor.
    pub(in crate::mission_load_session) fn check_car_use(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        gameplay: &GameplaySessionState,
        actor: ActorReferenceId,
        pc: u32,
        request: ScriptCarUse,
    ) -> Result<ScriptCarStep, String> {
        use ScriptCarStep::{Advance, Issue, Wait};
        let rider = world.human(actor).map_err(actor_error)?;
        let ready = || {
            let blocking = rider
                .animation_machine()
                .playback()
                .is_some_and(|p| p.ext_on && p.ext_blocks_ready);
            rider.is_ready(blocking)
        };
        let active = world
            .entity(actor)
            .map_err(actor_error)?
            .game_init_state()
            .action_manager
            .script_job;
        let held = active.filter(|job| {
            job.program_counter == pc
                && matches!(
                    job.action,
                    Action::EnterCar { .. } | Action::LeaveCar { .. }
                )
        });
        let step = match request {
            ScriptCarUse::Enter { .. } if rider.car().is_some() || rider.using_car().is_some() => {
                if ready() {
                    Advance
                } else {
                    Wait
                }
            }
            ScriptCarUse::Enter {
                target: Some(car),
                seat,
            } if world.actor_type_word(car).map_err(actor_error)? == ACTOR_CAR => {
                let vehicle = world.car(car).map_err(actor_error)?;
                let occupied = usize::try_from(seat).is_ok_and(|index| {
                    vehicle.v_seat_occupied(index) == Some(true)
                        && (vehicle
                            .seat_owner(index)
                            .is_some_and(|id| world.state(id).is_ok())
                            || other_rider(world, actor, car, seat))
                });
                let action = Action::EnterCar { car, seat };
                let approaching = active.is_some_and(|job| match job.action {
                    Action::ApproachCar {
                        car: requested,
                        seat: index,
                        ..
                    } => (requested, index) == (car, seat),
                    _ => job.action == action && job.approach_run.is_some(),
                });
                if occupied {
                    Advance
                } else if approaching {
                    // The host can reach USECAR while the preceding MOVE_TO_CAR
                    // still owns a route. Keep that route walking to the door.
                    Issue(action)
                } else if car_speed(world, gameplay, car)? > 0.1 {
                    Wait
                } else {
                    let car_frame = actor_key(world, arena, car)?;
                    let car_pos = frame_position(arena, car_frame)?;
                    let actor_frame = actor_key(world, arena, actor)?;
                    let from = frame_position(arena, actor_frame)?;
                    if separation(from, car_pos)?.1 < 9.0 {
                        Issue(action)
                    } else {
                        Advance
                    }
                }
            }
            ScriptCarUse::Enter { .. } => Wait,
            ScriptCarUse::Leave if !ready() => Wait,
            ScriptCarUse::Leave => match rider.car() {
                Some(car)
                    if world.actor_type_word(car).map_err(actor_error)? == ACTOR_CAR
                        && rider.using_car().is_none() =>
                {
                    if car_speed(world, gameplay, car)? < 0.5 {
                        Issue(Action::LeaveCar { car })
                    } else {
                        Wait
                    }
                }
                _ => Advance,
            },
        };
        if let Some(job) = held {
            // A claim, a moved frame or a new register value can invalidate
            // a pending entry. Never retire an unrelated actor order.
            let same_target = match (request, job.action) {
                (ScriptCarUse::Enter { target, seat }, Action::EnterCar { car, seat: index }) => {
                    target == Some(car) && seat == index
                }
                (ScriptCarUse::Leave, Action::LeaveCar { car }) => rider.car() == Some(car),
                _ => false,
            };
            if step == Advance || !same_target {
                stop_order(world, self.follow, actor);
            } else {
                return Ok(Wait);
            }
        }
        Ok(step)
    }
}

// A previous host may have set only the human's car latch. Both the VM
// and the boarding controller must observe that live rider.
fn other_rider(
    world: &ActorWorld,
    actor: ActorReferenceId,
    car: ActorReferenceId,
    seat: i32,
) -> bool {
    world.owned_actor_references().any(|other| {
        other != actor
            && world
                .human(other)
                .is_ok_and(|h| h.car() == Some(car) && h.seat() == seat)
    })
}

fn available_seat(
    world: &ActorWorld,
    actor: ActorReferenceId,
    car: ActorReferenceId,
    seat: i32,
) -> Result<bool, String> {
    let vehicle = world.car(car).map_err(actor_error)?;
    if seat < 0 || seat as usize >= vehicle.num_seats() {
        return Err(format!("invalid script vehicle seat {seat}"));
    }
    let index = seat as usize;
    // Explicit entity USECAR bypasses the player Can_EnterToCar gate
    // (mafia-re 2a0d9f5 game/actors/C_human.cpp:6755-6777). A mission can
    // lock a taxi or disable its using-objects before ordering a passenger in.
    // "occupied" marks a seat present in the model. The actual rider
    // is separate (mafia-re 2a0d9f5 game/vehicles/C_car.cpp:715,739).
    if vehicle.invisible()
        || vehicle.v_seat_occupied(index) != Some(true)
        || vehicle.seat_owner(index).is_some_and(|other| {
            // A seat can already be claimed before its rider's entry is
            // complete. Only a genuinely stale generation is reusable.
            other != actor && world.state(other).is_ok()
        })
    {
        return Ok(false);
    }
    let rider = world.human(actor).map_err(actor_error)?;
    if rider.carrying_box() || rider.carrying_dead_body() || rider.using_car().is_some() {
        return Ok(false);
    }
    Ok(!other_rider(world, actor, car, seat))
}

impl MissionLoadSession {
    fn script_car_speed(&self, car: ActorReferenceId) -> Result<f32, String> {
        car_speed(self.action_world()?, &self.gameplay_tick, car)
    }

    /// The seat coordinates are car-local. Choose its side from the stored
    /// position and transform the approach/exit point through the live frame.
    fn script_door_position(
        &mut self,
        car: ActorReferenceId,
        seat: i32,
        entering: bool,
    ) -> Result<[f32; 3], String> {
        let world = self.action_world()?;
        let vehicle = world.car(car).map_err(actor_error)?;
        let key = actor_key(world, &self.arena, car)?;
        let index = usize::try_from(seat).map_err(|_| "negative USECAR seat")?;
        let mut local = vehicle
            .v_seat_pos(index)
            .or_else(|| vehicle.seat_pos(index))
            .ok_or("missing USECAR seat position")?;
        let offset = if entering {
            HumanState::enter_side_offset(local[0] >= 0.0)
        } else {
            HumanState::drop_side_offset(local[0] >= 0.0)
        };
        local[1] = 0.0;
        let local = HumanState::drop_exit_point(local, offset);
        let matrix = self
            .arena
            .world_matrix(key)
            .map_err(|e| format!("USECAR car matrix: {e:?}"))?;
        let mut door = matrix
            .try_transform_point(local)
            .map_err(|e| format!("USECAR door: {e:?}"))?;
        if let Some(y) = query_ground_hit_y_in_collision(&self.collision, door) {
            door[1] = y;
        }
        Ok(door)
    }

    fn board_script_passenger(
        &mut self,
        actor: ActorReferenceId,
        car: ActorReferenceId,
        seat: i32,
        follow_run: Option<bool>,
        dt_ms: u32,
    ) -> Result<bool, String> {
        let rider = self.action_world()?.human(actor).map_err(actor_error)?;
        if let Some(current) = rider.car() {
            if current == car
                && rider.seat() == seat
                && self
                    .action_world()?
                    .car(car)
                    .map_err(actor_error)?
                    .seat_owner(seat as usize)
                    == Some(actor)
            {
                return Ok(true);
            }
            return Err("USECAR seat changed during approach".into());
        }
        let car_pos = self.action_position(car)?;
        let from = self.action_position(actor)?;
        let (_, distance_sq, _) = separation(from, car_pos)?;
        if distance_sq >= 9.0 {
            if let Some(run) = follow_run {
                let goal = self.script_door_position(car, seat, true)?;
                self.walk_script_door(actor, goal, run, dt_ms)?;
            } else {
                self.mark_motion(actor, car_pos, None, Motion::Blocked, dt_ms, false)?;
            }
            return Ok(false);
        }

        let eye = [from[0], from[1] + 1.0, from[2]];
        let inside = [car_pos[0], car_pos[1] + 1.0, car_pos[2]];
        let wall_between = self.raycast_static_fraction(eye, inside).is_some();
        if wall_between {
            if let Some(run) = follow_run {
                let goal = self.script_door_position(car, seat, true)?;
                self.walk_script_door(actor, goal, run, dt_ms)?;
                return Ok(false);
            }
        }
        if self.script_car_speed(car)? > 0.1
            || !available_seat(self.action_world()?, actor, car, seat)?
            || wall_between
        {
            self.mark_motion(actor, car_pos, None, Motion::Blocked, dt_ms, false)?;
            return Ok(false);
        }
        let key = actor_key(self.action_world()?, &self.arena, actor)?;
        let parent = self
            .arena
            .links(key)
            .map_err(|e| format!("USECAR parent: {e:?}"))?
            .parent
            .map(|key| self.arena.lookup_reference(key));
        self.mark_motion(actor, car_pos, None, Motion::Arrived, dt_ms, false)?;
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("USECAR world missing")?
            .content
            .actors
            .world;
        // The shared seat transfer observes the return link. On an error
        // retire only our own partial claim before isolating the program.
        let ride = ScriptPassenger {
            car,
            car_frame: self
                .arena
                .lookup_reference(actor_key(world, &self.arena, car)?),
            rider_frame: self.arena.lookup_reference(key),
            parent,
        };
        world
            .entity_mut(actor)
            .map_err(actor_error)?
            .game_init_state_mut()
            .script_passenger = Some(ride);
        let claim = borrow_vehicles!(self).execute_with_police(
            world,
            &mut self.arena,
            &mut self.game_inline,
            self.indicators.as_mut(),
            &mut self.police_init,
            &mut super::borrow_actions!(self),
            ScriptVehicleCommand::ForceSeat {
                human: Some(actor),
                car: Some(car),
                seat,
            },
        );
        if let Err(error) = claim {
            self.release_script_passenger(actor, ride);
            return Err(error);
        }
        if self.script_human_seat(actor) != Some(seat as usize)
            || self
                .action_world()?
                .human(actor)
                .map_err(actor_error)?
                .car()
                != Some(car)
        {
            self.release_script_passenger(actor, ride);
            return Err("USECAR failed to establish seat ownership".into());
        }
        self.refresh_human_weapon_model(actor, false)?;
        Ok(true)
    }

    pub(in crate::mission_load_session::game_tick) fn exit_script_passenger(
        &mut self,
        actor: ActorReferenceId,
        car: ActorReferenceId,
    ) -> Result<bool, String> {
        if self.script_car_speed(car)? >= 0.5 {
            return Ok(false);
        }
        let human = self.action_world()?.human(actor).map_err(actor_error)?;
        if human.car() != Some(car)
            || human.using_car().is_some()
            || self.script_human_seat(actor).is_none()
        {
            return Ok(false);
        }
        let seat = human.seat();
        let door = self.script_door_position(car, seat, false)?;
        let pos = self.action_position(car)?;
        let eye = [pos[0], pos[1] + 1.0, pos[2]];
        let outside = [door[0], door[1] + 1.0, door[2]];
        if self.raycast_static_fraction(eye, outside).is_some() {
            return Ok(false);
        }
        let key = actor_key(self.action_world()?, &self.arena, actor)?;
        let car_frame = actor_key(self.action_world()?, &self.arena, car)?;
        let saved = self
            .action_world()?
            .entity(actor)
            .map_err(actor_error)?
            .game_init_state()
            .script_passenger;
        let parent = if let Some(ride) = saved.filter(|ride| ride.car == car) {
            ride.parent
                .map(|frame| frame_key(&self.arena, frame))
                .transpose()?
        } else {
            self.arena
                .links(car_frame)
                .map_err(|e| format!("USECAR exit parent: {e:?}"))?
                .parent
        };
        if !self
            .arena
            .link_frame_to_safe(key, parent)
            .map_err(|e| format!("USECAR exit link: {e:?}"))?
        {
            return Err("USECAR rejected exit link".into());
        }
        let dir = separation(pos, door)?.2;
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("USECAR world missing")?
            .content
            .actors
            .world;
        write_pose(world, &mut self.arena, actor, key, Some(door), dir)?;
        self.leave_gameplay_seat(Some(actor))?;
        self.refresh_human_weapon_model(actor, false)?;
        self.sync_script_collisions(actor)?;
        self.action_world_mut()?
            .entity_mut(actor)
            .map_err(actor_error)?
            .game_init_state_mut()
            .script_passenger = None;
        Ok(true)
    }

    pub(super) fn tick_script_car_order(
        &mut self,
        actor: ActorReferenceId,
        job: ScriptActionJob,
        dt_ms: u32,
    ) -> Result<bool, String> {
        match job.action {
            Action::ApproachCar { car, seat, run } => {
                let goal = self.script_door_position(car, seat, true)?;
                self.walk_script_door(actor, goal, run, dt_ms)
            }
            Action::EnterCar { car, seat } => {
                // A chained USECAR inherits MOVE_TO_CAR's walk. Re-read the
                // door even inside the car's use radius. The usual seat,
                // speed and sight checks still run after the last step.
                if let Some(run) = job.approach_run {
                    if self
                        .action_world()?
                        .human(actor)
                        .map_err(actor_error)?
                        .car()
                        .is_none()
                    {
                        let door = self.script_door_position(car, seat, true)?;
                        if !self.walk_script_door(actor, door, run, dt_ms)? {
                            return Ok(false);
                        }
                    }
                }
                self.board_script_passenger(actor, car, seat, None, dt_ms)
            }
            Action::LeaveCar { car } => self.exit_script_passenger(actor, car),
            _ => Err("non-car entity order at USECAR controller".into()),
        }
    }

    /// Host subset of linked FOLLOW. See mafia-re 2a0d9f5
    /// game/ai/jp_ai_groups.cpp:645. The passenger follows a human leader
    /// into a free passenger seat and exits again when the leader does.
    /// No driver takeover or destination autopilot is implied.
    pub(super) fn follow_script_passenger(
        &mut self,
        actor: ActorReferenceId,
        leader: ActorReferenceId,
        dt_ms: u32,
    ) -> Result<bool, String> {
        let world = self.action_world()?;
        let leader_car = world.human(leader).map_err(actor_error)?.car();
        if let Some(car) = world.human(actor).map_err(actor_error)?.car() {
            // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:2217-2234.
            // Game.exe RVAs 0x10a931-0x10a9dc (REA ev_b4bd3d450e).
            // FOLLOW requests an unlink from the current car. The saved
            // USECAR parent is optional for a rider placed by FORCE_SETTOCAR.
            if leader_car != Some(car) {
                self.exit_script_passenger(actor, car)?;
            }
            return Ok(true);
        }
        let Some(car) = leader_car else {
            return Ok(false);
        };
        let vehicle = world.car(car).map_err(actor_error)?;
        // Only automatic seat choice obeys the vehicle's public access
        // controls. An explicit script seat is handled above.
        let locked = vehicle.vehicle_locked()
            || vehicle.car_lock_count().is_some_and(|count| count > 0)
            || vehicle.enter_protect_flag() == Some(true);
        for index in 1..vehicle.num_seats() {
            if !locked
                && (!vehicle.game_init_entered() || vehicle.seat_enabled(index as u32))
                && available_seat(world, actor, car, index as i32)?
            {
                self.board_script_passenger(actor, car, index as i32, Some(true), dt_ms)?;
                return Ok(true);
            }
        }
        // Remain close to a full car but keep WAIT parked for the rider.
        let goal = self.action_position(car)?;
        if self.walk_script_order(actor, goal, 2.5, false, true, dt_ms)? == Motion::Arrived {
            self.mark_motion(actor, goal, None, Motion::Blocked, dt_ms, false)?;
        }
        Ok(true)
    }

    pub(super) fn script_passenger_attached(
        &self,
        actor: ActorReferenceId,
        ride: ScriptPassenger,
    ) -> bool {
        let Some(rider) = self.resolve_live_actor_frame(actor) else {
            return false;
        };
        let Some(car) = self.resolve_live_actor_frame(ride.car) else {
            return false;
        };
        self.arena.lookup_reference(rider) == ride.rider_frame
            && self.arena.lookup_reference(car) == ride.car_frame
            && self
                .arena
                .links(rider)
                .is_ok_and(|links| links.parent == Some(car))
            && self.script_human_seat(actor).is_some()
    }

    /// Cleanup deliberately ignores the usual motion/speed gates. Releasing
    /// a host ride must never touch a later unrelated car or a reused frame.
    pub(super) fn release_script_passenger(
        &mut self,
        actor: ActorReferenceId,
        ride: ScriptPassenger,
    ) {
        let frame = self
            .resolve_live_actor_frame(actor)
            .filter(|&key| self.arena.lookup_reference(key) == ride.rider_frame);
        // The car actor may have been destroyed or redirected after entry.
        // Restore only the original, still-live link, never its replacement.
        let car_frame = frame_key(&self.arena, ride.car_frame).ok();
        let still_seated = self
            .action_world()
            .ok()
            .and_then(|w| w.human(actor).ok())
            .and_then(|h| h.car())
            == Some(ride.car);
        if still_seated {
            if let (Some(frame), Some(car_frame)) = (frame, car_frame) {
                if self
                    .arena
                    .links(frame)
                    .is_ok_and(|links| links.parent == Some(car_frame))
                {
                    let parent = ride.parent.and_then(|id| frame_key(&self.arena, id).ok());
                    let pos = frame_position(&mut self.arena, frame).ok();
                    if self
                        .arena
                        .link_frame_to_safe(frame, parent)
                        .unwrap_or(false)
                    {
                        if let Some(loader) = &mut self.loader {
                            let _ = write_pose(
                                &mut loader.content.actors.world,
                                &mut self.arena,
                                actor,
                                frame,
                                pos,
                                None,
                            );
                        }
                    }
                }
            }
            let _ = self.leave_gameplay_seat(Some(actor));
        }
        if let Some(loader) = &mut self.loader {
            let world = &mut loader.content.actors.world;
            if let Ok(car) = world.car_mut(ride.car) {
                let _ = car.try_release_seat(actor);
                let protect = car.enter_protect_flag() == Some(true);
                let _ = Self::sync_car_seat_objects(car, ride.car, &mut self.using_object, protect);
            }
            if let Ok(entity) = world.entity_mut(actor) {
                entity.game_init_state_mut().script_passenger = None;
            }
        }
    }
}
