//! CAR_HUNT and CAR_MOVETO use the session's chase manager. An actor polls
//! the same element across VM visits. The driver owns motion and status.
#![forbid(unsafe_code)]

use super::super::script_vehicle::{borrow_vehicles, ScriptVehicleOwners};
use super::{
    actor_error, frame_key, frame_position, ActionOwners, ActorReferenceId, ActorWorld, FrameKey,
    MissionLoadSession, ModelArena,
};
use crate::collision_query::{CollisionLineOutputs, CollisionLineRequest, CollisionTraversalState};
use crate::game_collision::{GameCollision, NoDynamicCollisionResolver};
use crate::human_actor::{ACTOR_CAR, ACTOR_ENTITY, ACTOR_PLAYER};
use crate::indicators::IndicatorsState;
use crate::original_program::{ScriptDriveOrder, ScriptDriveStatus};
use crate::sledovacka::{
    SledovackaStatus, SLEDOVACKA_RADAR_COLOR, VEHDETAIL_BODY_COLLS_EACH_STEP, VEHDETAIL_WHEEL_RAYS,
};

#[path = "drive_death.rs"]
mod drive_death;
#[path = "drive_tick.rs"]
mod drive_tick;

fn actor_frame(
    world: &ActorWorld,
    arena: &ModelArena,
    actor: ActorReferenceId,
) -> Result<FrameKey, String> {
    let frame = world
        .state(actor)
        .map_err(actor_error)?
        .frame_id()
        .ok_or("chase actor has no frame")?;
    frame_key(arena, frame)
}

// Host binding for TestLineHStatic. Use the session's bounded static line
// query with the original start and delta. Propagate a bad collision level.
fn obstructed(
    collision: &GameCollision,
    origin: [f32; 3],
    delta: [f32; 3],
) -> Result<bool, String> {
    let request = CollisionLineRequest {
        origin,
        delta,
        selector: -1,
        reject_mask: 0,
    };
    let hit = collision
        .test_line_v(
            &request,
            &mut CollisionLineOutputs::default(),
            &mut CollisionTraversalState::default(),
            &mut NoDynamicCollisionResolver,
        )
        .map_err(|error| format!("chase static line: {error:?}"))?;
    Ok(hit.is_some_and(|h| h.fraction < 1.0))
}

impl ActionOwners<'_> {
    /// Host cleanup after a confirmed seat change. MOVETO skips a different
    /// car *before* polling (mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:10268-10286,
    /// Game.exe RVAs 0x1209d4-0x1209e4). HUNT may be issued from outside.
    pub(in crate::mission_load_session) fn cancel_departed_move(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        vehicles: &mut ScriptVehicleOwners<'_>,
        actor: ActorReferenceId,
        car: ActorReferenceId,
        old_seat: i32,
    ) -> Result<(), String> {
        let move_owned = self
            .chase
            .elements()
            .iter()
            .rfind(|entry| entry.car == car)
            .is_some_and(|entry| {
                entry.script_owner == Some(actor)
                    && entry.vole_mode == crate::sledovacka::VOLE_MOVE_TO
            });
        if move_owned {
            restore_car(self.chase, world, arena, vehicles, car)?;
            world
                .entity_mut(actor)
                .map_err(actor_error)?
                .game_init_state_mut()
                .command_state = 0;
        } else if old_seat == 0
            && !self.chase.has_car(car)
            && !autonomous_driver(vehicles.gameplay, car)
            && world.car(car).map_err(actor_error)?.seat_owner(0).is_none()
        {
            // PLACEMENT has released the real seat but has not yet retired
            // the player's in_car projection. It no longer owns motion.
            clear_host_motion(vehicles.gameplay, world, car)?;
        }
        Ok(())
    }

    /// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:10162-10212,10260-10308.
    /// Process branches checked at Game.exe RVAs 0x1206b5-0x12084d,
    /// 0x1209af-0x120b09. In particular FAILED leaves the state and PC held.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::mission_load_session) fn drive(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        vehicles: &mut ScriptVehicleOwners<'_>,
        hud: Option<&mut IndicatorsState>,
        owner: ActorReferenceId,
        car: ActorReferenceId,
        order: ScriptDriveOrder,
    ) -> Result<ScriptDriveStatus, String> {
        let starting = world
            .entity(owner)
            .map_err(actor_error)?
            .game_init_state()
            .command_state
            != 1;
        // A stale actor is never an absent (and therefore completed) order.
        world.car(car).map_err(actor_error)?;
        let destination = if let ScriptDriveOrder::MoveTo { destination, .. } = order {
            let key = frame_key(arena, destination)?;
            Some(frame_position(arena, key)?)
        } else {
            None
        };
        if starting {
            if !self.chase.has_car(car) {
                match order {
                    ScriptDriveOrder::Hunt { target, flags } => {
                        self.hunt(
                            world, arena, vehicles, hud, owner, car, target, flags, 15_000, 1.0,
                        )?;
                    }
                    ScriptDriveOrder::MoveTo {
                        backwards,
                        stop,
                        flags,
                        ..
                    } => {
                        let frame = actor_frame(world, arena, car)?;
                        let running = start_car(world, vehicles, car, frame)?;
                        let start = frame_position(arena, frame)?;
                        let local = arena
                            .frame_local_position(frame)
                            .map_err(|e| format!("MOVETO car position: {e:?}"))?;
                        // AddCarMoveTo may return false after publishing its
                        // element. Process ignores the Boolean and polls it.
                        let route = self.chase.push_move_to(
                            car,
                            destination.ok_or("MOVETO missing destination")?,
                            backwards,
                            stop,
                            flags,
                            self.roads,
                            start,
                            || local,
                        );
                        self.bind_drive_owner(car, owner)?;
                        route.map_err(|error| format!("MOVETO road search: {error:?}"))?;
                        if running && !backwards && self.roads.is_none() {
                            return Err("MOVETO requires the mission road network".into());
                        }
                    }
                }
            }
            world
                .entity_mut(owner)
                .map_err(actor_error)?
                .game_init_state_mut()
                .command_state = 1;
        }
        let status = match self.chase.action_status(car) {
            s if s == SledovackaStatus::Done as u32 => ScriptDriveStatus::Done,
            s if s == SledovackaStatus::Failed as u32 => ScriptDriveStatus::Failed,
            s if s == SledovackaStatus::DriverDead as u32 => ScriptDriveStatus::DriverDead,
            _ => return Ok(ScriptDriveStatus::Running),
        };

        // mafia-re 2a0d9f5 game/ai/C_sledovacka.cpp:452-480,2019-2026.
        // A missing element is DONE and causes no vehicle restoration.
        restore_car(self.chase, world, arena, vehicles, car)?;
        if status == ScriptDriveStatus::Failed {
            world
                .car_mut(car)
                .map_err(actor_error)?
                .set_drive_has_driver(true)?;
        } else if status == ScriptDriveStatus::Done {
            world
                .entity_mut(owner)
                .map_err(actor_error)?
                .game_init_state_mut()
                .command_state = 0;
        }
        Ok(status)
    }

    // Record ownership as soon as the manager publishes an element. A
    // later HUD, tuning or routing error must leave it available to release.
    fn bind_drive_owner(
        &mut self,
        car: ActorReferenceId,
        owner: ActorReferenceId,
    ) -> Result<(), String> {
        let entry = self
            .chase
            .elements_mut()
            .last_mut()
            .filter(|e| e.car == car)
            .ok_or("missing new chase element")?;
        entry.script_owner = Some(owner);
        Ok(())
    }

    /// AddCarHunt admits only player/entity targets. The two mandatory
    /// operands and all longer forms share time=15000 and factor=1.
    /// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8173-8212 and
    /// game/ai/C_sledovacka.cpp:104-182.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn hunt(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        vehicles: &mut ScriptVehicleOwners<'_>,
        hud: Option<&mut IndicatorsState>,
        owner: ActorReferenceId,
        car: ActorReferenceId,
        target: ActorReferenceId,
        flags: u32,
        hunt_time: u32,
        speed_factor: f32,
    ) -> Result<(), String> {
        if !matches!(
            world.actor_type_word(target).map_err(actor_error)?,
            ACTOR_PLAYER | ACTOR_ENTITY
        ) {
            return Ok(());
        }
        let frame = actor_frame(world, arena, car)?;
        let running = start_car(world, vehicles, car, frame)?;
        let chased = world.human(target).map_err(actor_error)?.car();
        self.chase.push_hunt(
            car,
            Some((target, chased)),
            flags,
            hunt_time,
            [0.0; 3],
            speed_factor,
        );
        self.bind_drive_owner(car, owner)?;
        world
            .car_mut(car)
            .map_err(actor_error)?
            .set_drive_handbrake_lock(true)?;
        let hud = hud.ok_or("CAR_HUNT requires the session radar")?;
        hud.radar_remove_car(car);
        hud.radar_add_car(Some(car), SLEDOVACKA_RADAR_COLOR);
        self.chase.bind_hunt_roads();
        if self.chase.change_tables() {
            let levels = world.car(car).map_err(actor_error)?.drive_level_count()?;
            if levels > 1 {
                MissionLoadSession::select_driving_level_in_world(
                    world,
                    arena,
                    self.installation,
                    car,
                    (levels - 1) as u32,
                )?;
            }
        }
        if !running {
            // Let the manager classify the wreck against the live target.
            return Ok(());
        }
        let target_frame = actor_frame(world, arena, target)?;
        let mut goal = frame_position(arena, target_frame)?;
        goal[1] += 1.0;
        // Player and city movement update the frame without running the
        // native vehicle step. Project GetVehiclePos from that live frame.
        let matrix = arena
            .world_matrix(frame)
            .map_err(|e| format!("chase origin transform: {e:?}"))?;
        let origin = world
            .car(car)
            .map_err(actor_error)?
            .drive_position_at(&matrix)?;
        let delta: [f32; 3] = std::array::from_fn(|i| goal[i] - origin[i]);
        let [x, y, z] = delta;
        if (x * x + y * y + z * z).sqrt() < 12.0 && !obstructed(vehicles.collision, origin, delta)?
        {
            if let Some(other) = chased {
                if world.actor_type_word(other).map_err(actor_error)? == ACTOR_CAR
                    && world
                        .car(other)
                        .map_err(actor_error)?
                        .drive_power_applied()?
                {
                    return Ok(());
                }
            }
            self.chase.set_action_status(car, SledovackaStatus::Done);
        }
        Ok(())
    }
}

/// A player riding alongside a scripted driver is a passenger. Only a
/// separate motion owner can keep integrating the vehicle after removal.
fn other_driver(
    gameplay: &super::super::GameplaySessionState,
    world: &ActorWorld,
    car: ActorReferenceId,
) -> Result<bool, String> {
    if gameplay.in_car == Some(car) {
        let vehicle = world.car(car).map_err(actor_error)?;
        let passenger = (1..vehicle.num_seats()).any(|seat| {
            vehicle.seat_owner(seat).is_some_and(|rider| {
                world.player(rider).is_ok()
                    && world
                        .human(rider)
                        .is_ok_and(|human| human.car() == Some(car) && human.seat() == seat as i32)
            })
        });
        if !passenger {
            return Ok(true);
        }
    }
    Ok(autonomous_driver(gameplay, car))
}

fn autonomous_driver(gameplay: &super::super::GameplaySessionState, car: ActorReferenceId) -> bool {
    gameplay.race_opponents().any(|r| r.car_actor == Some(car))
        || gameplay
            .city_tick
            .traffic_cars
            .iter()
            .any(|r| r.car_actor == Some(car))
}

/// A player's passenger speed is a projection of this controller. USECAR
/// checks both the vehicle and that projection before admitting an exit.
fn stop_host_motion(
    gameplay: &mut super::super::GameplaySessionState,
    world: &mut ActorWorld,
    car: ActorReferenceId,
) -> Result<(), String> {
    if other_driver(gameplay, world, car)? {
        return Ok(());
    }
    clear_host_motion(gameplay, world, car)
}

fn clear_host_motion(
    gameplay: &mut super::super::GameplaySessionState,
    world: &mut ActorWorld,
    car: ActorReferenceId,
) -> Result<(), String> {
    world
        .car_mut(car)
        .map_err(actor_error)?
        .stop_drive_motion()?;
    if gameplay.in_car == Some(car) {
        gameplay.car_speed_mps = 0.0;
        gameplay.prev_car_speed_mps = 0.0;
        gameplay.vehicle_drive.speed_mps = 0.0;
    }
    Ok(())
}

pub(super) fn restore_car(
    chase: &mut crate::sledovacka::SledovackaState,
    world: &mut ActorWorld,
    arena: &mut ModelArena,
    vehicles: &mut ScriptVehicleOwners<'_>,
    car: ActorReferenceId,
) -> Result<bool, String> {
    let scripted = chase
        .elements()
        .iter()
        .rfind(|entry| entry.car == car)
        .is_some_and(|entry| entry.script_owner.is_some());
    chase.remove_live_car(car, |brake, reset_level| {
        let vehicle = world.car_mut(car).map_err(actor_error)?;
        vehicle.set_drive_handbrake_lock(false)?;
        vehicle.set_drive_horn(false)?;
        let hidden = vehicle.invisible();
        vehicle.set_invisible(false)?;
        // A failed scene binding retains the already reached control writes
        // and leaves this chase in the manager until explicit recovery.
        let frame = actor_frame(world, arena, car)?;
        if hidden {
            arena
                .set_frame_on(frame, 1)
                .map_err(|e| format!("chase vehicle visibility: {e:?}"))?;
        }
        let vehicle = world.car_mut(car).map_err(actor_error)?;
        vehicles.switch_collisions(vehicle, arena, frame, true)?;
        if brake {
            vehicle.set_drive_power(0.0, true)?;
            vehicle.set_drive_brake(1.0)?;
        }
        if reset_level && vehicle.drive_level()? > 0 {
            MissionLoadSession::select_driving_level_in_world(
                world,
                arena,
                vehicles.installation,
                car,
                0,
            )?;
        }
        let vehicle = world.car_mut(car).map_err(actor_error)?;
        vehicle.set_drive_axis(0)?;
        vehicle.set_drive_max_cut_time(1.0)?;
        // RemoveCar releases the native controller. Our bounded host has
        // no free-running physics pass left to consume braking or inertia.
        // DRIVER_DEAD still bypasses both native pedal writes above.
        if brake || scripted {
            stop_host_motion(vehicles.gameplay, world, car)?;
        }
        Ok(())
    })
}

impl MissionLoadSession {
    fn stop_host_drive(&mut self, car: ActorReferenceId) -> Result<(), String> {
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing chase world")?
            .content
            .actors
            .world;
        stop_host_motion(&mut self.gameplay_tick, world, car)
    }

    pub(in crate::mission_load_session) fn retire_script_drive(
        &mut self,
        car: ActorReferenceId,
    ) -> Result<(), String> {
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing chase world")?
            .content
            .actors
            .world;
        restore_car(
            &mut self.sledovacka,
            world,
            &mut self.arena,
            &mut borrow_vehicles!(self),
            car,
        )?;
        Ok(())
    }

    /// Host teardown only. An ordinary RemoveCar keeps the radar marker.
    /// Leave other manager clients and their vehicles entirely untouched.
    pub(in crate::mission_load_session::game_tick) fn release_script_drives(
        &mut self,
    ) -> Result<(), String> {
        let Some(loader) = &mut self.loader else {
            return Ok(());
        };
        let world = &mut loader.content.actors.world;
        let mut vehicles = borrow_vehicles!(self);
        for i in (0..self.sledovacka.elements().len()).rev() {
            let entry = &self.sledovacka.elements()[i];
            let Some(owner) = entry.script_owner else {
                continue;
            };
            let car = entry.car;
            let hunt = entry.target.is_some();
            restore_car(
                &mut self.sledovacka,
                world,
                &mut self.arena,
                &mut vehicles,
                car,
            )?;
            if hunt {
                if let Some(hud) = &mut self.indicators {
                    hud.radar_remove_car(car);
                }
            }
            if let Ok(entity) = world.entity_mut(owner) {
                entity.game_init_state_mut().command_state = 0;
            }
        }
        Ok(())
    }
}

fn start_car(
    world: &mut ActorWorld,
    vehicles: &mut ScriptVehicleOwners<'_>,
    car: ActorReferenceId,
    frame: FrameKey,
) -> Result<bool, String> {
    let disabled =
        world.actor_dead(car).map_err(actor_error)? || vehicles.gameplay.vehicle_disabled(frame);
    let vehicle = world.car_mut(car).map_err(actor_error)?;
    if disabled {
        vehicle.disable_drive()?;
        return Ok(false);
    }
    vehicle.set_drive_axis(VEHDETAIL_BODY_COLLS_EACH_STEP | VEHDETAIL_WHEEL_RAYS)?;
    vehicle.start_drive_engine()?;
    vehicles.gameplay.commandeer_traffic_car(car, frame);
    Ok(true)
}
