//! Immediate C_program vehicle effects. Both GameInit globals and live actor
//! programs borrow these owners for the duration of a dispatch. In particular
//! HUMAN_GETOWNER and the garage can observe a seat in the same command block.
//! This is host composition, with no additional original-function credit.
#![forbid(unsafe_code)]

use super::script_actions::{borrow_actions, ActionOwners};
use super::*;
use crate::actor_world::{ActorWorld, ActorWorldError, ACTSTATE_ACTIVE};
use crate::car_actor::CarActorState;
use crate::game_camera_runtime::GameCameraRuntime;
use crate::game_collision::GameCollision;
use crate::game_housekeeping::GameInlineState;
use crate::human_actor::{HumanState, ACTOR_CAR, ACTOR_ENTITY, HUMAN_ACTION_CAR, HUMAN_COLLS_ALL};
use crate::indicators::{IndicatorsState, INDF_CROSSHAIR, INDF_RADAR, INDF_SPEED_LIMITER};
use crate::original_program::ScriptVehicleCommand;
use crate::using_object::UsingObjects;
use crate::vehicle_small_accessors::car_set_dynamic_colls_off;

#[path = "script_vehicle_entry.rs"]
mod entry;
#[path = "script_vehicle_lights.rs"]
mod lights;
pub(super) use lights::apply as apply_script_car_light;
#[path = "script_vehicle_placement.rs"]
mod placement;
#[path = "script_vehicle_visibility.rs"]
mod visibility;

pub(crate) struct ScriptVehicleOwners<'a> {
    pub(crate) gameplay: &'a mut GameplaySessionState,
    pub(crate) collision: &'a mut GameCollision,
    pub(crate) using_objects: &'a mut UsingObjects,
    pub(crate) camera: &'a mut GameCameraRuntime,
    pub(crate) installation: &'a lhr_assets::Installation,
    pub(in crate::mission_load_session) pedestrians:
        &'a mut crate::traffic_generator::TrafficGeneratorStatics,
    pub(in crate::mission_load_session) traffic:
        &'a mut crate::traffic_car_actor::TrafficCarStatics,
    pub(in crate::mission_load_session) railways: &'a mut crate::railway_actor::RailwayGlobalState,
}

// Split only these borrows. The same dispatch also owns the mission world,
// arena, HUD and game state independently.
macro_rules! borrow_vehicles {
    ($session:ident) => {
        $crate::mission_load_session::game_tick::script_vehicle::ScriptVehicleOwners {
            gameplay: &mut $session.gameplay_tick,
            collision: &mut $session.collision,
            using_objects: &mut $session.using_object,
            camera: &mut $session.camera_runtime,
            installation: &$session.installation,
            pedestrians: &mut $session.traffic_generator,
            traffic: &mut $session.traffic_car_statics,
            railways: &mut $session.railway_globals,
        }
    };
}
pub(in crate::mission_load_session) use borrow_vehicles;

fn actor_error(error: ActorWorldError) -> String {
    format!("script vehicle actor: {error:?}")
}

fn live_frame(
    world: &ActorWorld,
    arena: &ModelArena,
    actor: ActorReferenceId,
) -> Result<FrameKey, String> {
    let frame = world
        .state(actor)
        .map_err(actor_error)?
        .frame
        .ok_or_else(|| format!("script actor {actor:?} has no frame"))?;
    let key = FrameKey(frame.identity());
    if arena.lookup_reference(key) != frame || arena.frame(key).is_err() {
        return Err(format!("stale script vehicle frame {frame:?}"));
    }
    Ok(key)
}

fn activate_car(
    world: &mut ActorWorld,
    game: &mut GameInlineState,
    car: ActorReferenceId,
) -> Result<(), String> {
    world
        .set_actor_act_state(car, ACTSTATE_ACTIVE, Some(game.act_state_changed_mut()))
        .map_err(actor_error)?;
    Ok(())
}

impl ScriptVehicleOwners<'_> {
    /// The script backends also own the police registry. Update it only after
    /// a real transfer, before the next instruction can query the actor.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::mission_load_session) fn execute_with_police(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        game: &mut GameInlineState,
        hud: Option<&mut IndicatorsState>,
        police: &mut crate::police_state::PoliceGameInitState,
        actions: &mut ActionOwners<'_>,
        command: ScriptVehicleCommand,
    ) -> Result<(), String> {
        let picking = self.gameplay.lockpick;
        let result = self.execute(world, arena, game, hud, actions, command);
        if let Some(pick) = picking.filter(|_| self.gameplay.lockpick.is_none()) {
            pick.clear_action(world, police);
        }
        result?;
        if let ScriptVehicleCommand::ForceSeat {
            human: Some(human),
            car: Some(car),
            seat: 0,
        } = command
        {
            if police.active()
                && world.human(human).is_ok_and(|rider| {
                    rider.car() == Some(car)
                        && rider.seat() == 0
                        && !rider.carrying_box()
                        && !rider.carrying_dead_body()
                })
            {
                police.drive_car(human.identity(), car.identity());
            }
        }
        Ok(())
    }

    fn execute(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        game: &mut GameInlineState,
        mut hud: Option<&mut IndicatorsState>,
        actions: &mut ActionOwners<'_>,
        command: ScriptVehicleCommand,
    ) -> Result<(), String> {
        use ScriptVehicleCommand::*;
        let car = match command {
            ForceSeat {
                human: Some(human),
                car: Some(car),
                ..
            } => {
                if !matches!(
                    world.actor_type_word(human).map_err(actor_error)?,
                    ACTOR_PLAYER | ACTOR_ENTITY
                ) {
                    return Ok(());
                }
                car
            }
            ForceSeat { .. } => return Ok(()),
            DestroyMotor { car, .. }
            | EnableUse { car, .. }
            | Explosion { car }
            | Invisible { car, .. }
            | Lights { car, .. }
            | Lock { car, .. }
            | MustSteal { car, .. }
            | SetAxis { car }
            | SetLevel { car, .. }
            | ShowDamage { car, .. }
            | SwitchShowEnergy { car, .. }
            | SetSeatUse { car, .. } => car,
        };
        // Wrong types skip the command. A stale ID or missing derived owner
        // is a binding failure and must stop this program at the instruction.
        if world.actor_type_word(car).map_err(actor_error)? != ACTOR_CAR {
            return Ok(());
        }
        match command {
            ForceSeat {
                human: Some(human),
                seat,
                ..
            } => {
                self.force_seat(
                    world,
                    arena,
                    game,
                    hud.as_deref_mut(),
                    actions,
                    human,
                    car,
                    seat,
                )?;
            }
            ForceSeat { .. } => unreachable!("checked above"),
            Lights { command, .. } => {
                return lights::apply(world, game, self.gameplay, car, command)
            }
            // These stores have no bearing on the seat or an ongoing theft.
            // SHOWCARDAMAGE is sampled on a strike, not at script dispatch.
            ShowDamage { show, .. } => {
                return world
                    .car_mut(car)
                    .map_err(actor_error)?
                    .set_show_damage(show);
            }
            SwitchShowEnergy { selector, .. } => {
                return world
                    .car_mut(car)
                    .map_err(actor_error)?
                    .set_show_energy(selector);
            }
            DestroyMotor { enabled, .. } => {
                world
                    .car_mut(car)
                    .map_err(actor_error)?
                    .set_destroy_motor(enabled)?;
            }
            EnableUse { enabled, .. } => {
                let state = world.car_mut(car).map_err(actor_error)?;
                MissionLoadSession::set_car_entry_in_world(
                    state,
                    car,
                    self.using_objects,
                    !enabled,
                )?;
            }
            Invisible { hidden, .. } => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:7433-7443.
                // The live scene uses the root switch for visibility. Keep
                // the car's visibility and the using-object gate independent.
                let frame = live_frame(world, arena, car)?;
                let state = world.car_mut(car).map_err(actor_error)?;
                self.switch_collisions(state, arena, frame, !hidden)?;
                state.set_invisible(hidden)?;
                arena
                    .set_frame_on(frame, u32::from(!hidden))
                    .map_err(|e| format!("CAR_INVISIBLE SetOn: {e:?}"))?;
                MissionLoadSession::set_car_entry_in_world(state, car, self.using_objects, hidden)?;
            }
            Lock {
                owner, all, lock, ..
            } => {
                if all {
                    let (state, services) = world.car_and_services_mut(car).map_err(actor_error)?;
                    state.lock_vehicle(services, lock)?;
                } else {
                    world.car_mut(car).map_err(actor_error)?.lock_car(lock)?;
                }
                // The lock happens first. Unlocking does not clear the
                // entity's reference (mafia-re 2a0d9f5 game/mission/C_program.cpp:7723-7748).
                if let Some(owner) = owner.filter(|_| lock) {
                    if world.actor_type_word(owner).map_err(actor_error)? == ACTOR_ENTITY {
                        let runtime = &mut world.human_mut(owner).map_err(actor_error)?.runtime;
                        if all {
                            runtime.locked_vehicle = Some(car);
                        } else {
                            runtime.locked_car = Some(car);
                        }
                    }
                }
            }
            MustSteal { enabled, .. } => {
                world
                    .car_mut(car)
                    .map_err(actor_error)?
                    .set_must_steal(enabled)?;
            }
            SetAxis { .. } => {
                return world
                    .car_mut(car)
                    .map_err(actor_error)?
                    .set_axis(crate::vehicle_runtime_ops::VEHDETAIL_AXLES);
            }
            SetLevel { level, .. } => {
                // Out-of-range levels are ignored by SetActualLevel itself.
                MissionLoadSession::select_driving_level_in_world(
                    world,
                    arena,
                    self.installation,
                    car,
                    level as u32,
                )?;
            }
            SetSeatUse { seat, enabled, .. } => {
                let state = world.car_mut(car).map_err(actor_error)?;
                if seat < 0 || seat as usize >= state.num_seats() {
                    return Ok(());
                }
                state.enable_seat(seat as u32, enabled)?;
                activate_car(world, game, car)?;
                // Reconcile on this dispatch because the host does not run
                // the full C_car::Update list maintenance between instructions.
                let state = world.car_mut(car).map_err(actor_error)?;
                let protected = state.enter_protect_flag() == Some(true);
                MissionLoadSession::sync_car_seat_objects(
                    state,
                    car,
                    self.using_objects,
                    protected,
                )?;
            }
            Explosion { .. } => {
                return Err("CAR_EXPLOSION requires a live session dispatch".into());
            }
        }
        if self
            .gameplay
            .lockpick
            .is_some_and(|pick| pick.car_actor == car)
            && (!allows_driver_entry(world, car)
                || matches!(command, MustSteal { enabled: false, .. }))
        {
            self.gameplay.lockpick = None;
            if let Some(hud) = hud {
                hud.remove_flags(INDF_THIEF);
                hud.thief_indicator_set_value(0.0);
            }
        }
        Ok(())
    }

    pub(super) fn switch_collisions(
        &mut self,
        state: &mut CarActorState,
        arena: &mut ModelArena,
        frame: FrameKey,
        on: bool,
    ) -> Result<(), String> {
        let (on, upper) = car_set_dynamic_colls_off(!on, state.dynamic_colls_unknown());
        self.set_dynamic_collisions(state, arena, frame, on, upper)
    }

    fn set_dynamic_collisions(
        &mut self,
        state: &mut CarActorState,
        arena: &mut ModelArena,
        frame: FrameKey,
        on: bool,
        upper: bool,
    ) -> Result<(), String> {
        state.set_dynamic_colls_on(on, upper);
        // Keep the actual objects for reactivation and GameDone. Only their
        // grid membership changes, with fresh positions when shown again.
        let handles = state.session_handles_mut();
        for object in &mut handles.dyn_coll_objects {
            if on && !object.in_cell() {
                object.sphere_pos = arena
                    .frame_world_position(frame)
                    .map_err(|e| format!("vehicle collision position: {e:?}"))?;
                self.collision
                    .dyn_insert(object)
                    .map_err(|e| format!("vehicle DynInsert: {e:?}"))?;
                if object.in_cell() && !handles.dyn_colls.contains(&object.key()) {
                    handles.dyn_colls.push(object.key());
                }
            } else if !on && object.in_cell() {
                self.collision
                    .dyn_erase(object)
                    .map_err(|e| format!("vehicle DynErase: {e:?}"))?;
                handles.dyn_colls.retain(|key| *key != object.key());
            }
        }
        Ok(())
    }

    /// The supported slice of C_human::Intern_UseCar(car, seat),
    /// mafia-re 2a0d9f5 game/actors/C_human.cpp:5607-5688. The live host
    /// provides driving and player animation. Native seat mass, force
    /// feedback, pose interpolation and traffic notifications remain open.
    #[allow(clippy::too_many_arguments)]
    fn force_seat(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        game: &mut GameInlineState,
        mut hud: Option<&mut IndicatorsState>,
        actions: &mut ActionOwners<'_>,
        human: ActorReferenceId,
        car: ActorReferenceId,
        seat: i32,
    ) -> Result<(), String> {
        let state = world.car(car).map_err(actor_error)?;
        let count = state.num_seats();
        if seat < 0 || seat as usize >= count {
            return Ok(());
        }
        let rider = world.human(human).map_err(actor_error)?;
        if rider.carrying_box() || rider.carrying_dead_body() {
            return Ok(());
        }
        let previous = rider.car();
        let old_seat = rider.seat();
        let index = seat as usize;
        let pos = state
            .v_seat_pos(index)
            .or_else(|| state.seat_pos(index))
            .filter(|pos| pos.iter().all(|v| v.is_finite()))
            .ok_or_else(|| format!("vehicle {car:?} seat {seat} has no placement"))?;
        let person_frame = live_frame(world, arena, human)?;
        let car_frame = live_frame(world, arena, car)?;
        let player = game.get_player() == Some(human);
        let saved_parent = if player && self.gameplay.in_tram.is_some() {
            self.gameplay.player_pre_tram_parent
        } else if player && self.gameplay.in_car.is_none() {
            arena
                .links(person_frame)
                .map_err(|e| format!("seat parent: {e:?}"))?
                .parent
        } else {
            self.gameplay.player_pre_car_parent
        };

        // A forced placement bypasses locks and entry protection. It must
        // not displace a different live owner without an exit operation.
        if let Some(other) = state.seat_owner(index).filter(|owner| *owner != human) {
            if world
                .human(other)
                .is_ok_and(|r| r.car() == Some(car) && r.seat() == seat)
            {
                return Err(format!("vehicle {car:?} seat {seat} belongs to {other:?}"));
            }
            world
                .car_mut(car)
                .map_err(actor_error)?
                .try_release_seat(other)?;
        }
        if let Some(old) = previous.filter(|&old| old != car || old_seat != seat) {
            if let Ok(old_state) = world.car_mut(old) {
                old_state.try_release_seat(human)?;
                if old != car {
                    let protected = old_state.enter_protect_flag() == Some(true);
                    MissionLoadSession::sync_car_seat_objects(
                        old_state,
                        old,
                        self.using_objects,
                        protected,
                    )?;
                }
                // A passenger changing places within the same car keeps a
                // pending MOVETO. Giving up the wheel also releases motion.
                if old != car || old_seat == 0 {
                    actions.cancel_departed_move(world, arena, self, human, old, old_seat)?;
                }
            }
        }
        let state = world.car_mut(car).map_err(actor_error)?;
        state.claim_seat(index, human)?;
        let protected = state.enter_protect_flag() == Some(true);
        MissionLoadSession::sync_car_seat_objects(state, car, self.using_objects, protected)?;
        activate_car(world, game, car)?;

        if !player
            && world
                .entity(human)
                .is_ok_and(|actor| actor.game_init_state().script_passenger.is_none())
        {
            // USECAR owns its return link. For a direct script placement the
            // city frame owner restores the original parent at host teardown.
            city_tick::save_frame_state_once(
                arena,
                &mut self.gameplay.city_tick.saved_frames,
                person_frame,
            );
        }
        let rider = world.human_mut(human).map_err(actor_error)?;
        rider.runtime.track_test = 0;
        rider.apply_do_aimed(false);
        rider.pose_null_rotate();
        rider_collisions(rider, self.collision, arena, false)?;
        rider.set_fire_held(false);
        rider.runtime.no_fuel_car = 0;
        if !rider.apply_intern_use_car(car, seat, count as i32) {
            return Err("forced seat rejected after admission".into());
        }
        rider.runtime.last_car = Some(car);
        let speed_limiter = rider.speed_limiter();
        let dir = [0.0, 0.0, 1.0];
        rider.runtime.pos = pos;
        rider.set_dir(dir);
        let base = world.state_mut_inner(human).map_err(actor_error)?;
        base.set_pos(pos);
        base.set_dir(dir);
        arena
            .set_frame_position(person_frame, pos)
            .map_err(|e| format!("seat SetPos: {e:?}"))?;
        arena
            .set_frame_direction(person_frame, dir, 0.0)
            .map_err(|e| format!("seat SetDir: {e:?}"))?;
        arena
            .update_frame(person_frame)
            .map_err(|e| format!("seat Update: {e:?}"))?;
        arena
            .link_frame(person_frame, Some(car_frame), 0)
            .map_err(|e| format!("seat LinkTo: {e:?}"))?;
        arena
            .update_frame(person_frame)
            .map_err(|e| format!("seat linked Update: {e:?}"))?;

        if player {
            self.gameplay.player_pre_car_parent = saved_parent;
            self.camera
                .set_car(arena, Some(car_frame), &mut GameplayCameraSettings)
                .map_err(|e| format!("seat SetCar: {e:?}"))?;
            if let Some(hud) = hud.as_deref_mut() {
                hud.remove_flags(INDF_THIEF);
                hud.thief_indicator_set_value(0.0);
                if seat == 0 {
                    hud.add_flags(INDF_RADAR | INDF_TACHOMETR);
                    hud.remove_flags(INDF_CROSSHAIR);
                    hud.radar_set_player_car(Some(car));
                } else {
                    hud.remove_flags(INDF_TACHOMETR);
                    hud.radar_set_player_car(None);
                }
            }
            world
                .player_mut(human)
                .map_err(actor_error)?
                .apply_fade_reset();
            self.gameplay.discard_tram_rider(world);
            let state = world.car_mut(car).map_err(actor_error)?;
            if state.invisible() {
                state.set_invisible(false)?;
                arena
                    .set_frame_on(car_frame, 1)
                    .map_err(|e| format!("seat show car: {e:?}"))?;
            }
            self.switch_collisions(state, arena, car_frame, true)?;
            let gt = &mut *self.gameplay;
            if previous != Some(car) || seat != 0 {
                gt.city_tick.headlights_override = None;
                MissionLoadSession::restore_brake_lights_in_arena(gt, arena);
            }
            if seat == 0 {
                gt.commandeer_traffic_car(car, car_frame);
            }
            gt.lockpick = None;
            gt.in_tram = None;
            gt.in_tram_frame = None;
            gt.player_pre_tram_parent = None;
            gt.in_car = Some(car);
            let reference = arena.lookup_reference(car_frame);
            MissionLoadSession::sync_vehicle_gauges(gt, arena, Some(reference));
            gt.crouching = false;
            gt.airborne = false;
            gt.vertical_vel_mps = 0.0;
            gt.apply_driver_limiter(seat == 0 && speed_limiter, hud);
            if seat == 0 && !gt.unlocked_cars.contains(&car) {
                gt.unlocked_cars.push(car);
            }
            let direction = arena
                .frame_world_direction(car_frame)
                .map_err(|e| format!("seat car direction: {e:?}"))?;
            gt.player_yaw = yaw_from_direction(direction);
            if previous != Some(car) {
                gt.vehicle_drive = VehicleDriveState::default();
                gt.car_speed_mps = state.script_speed_mps();
                gt.prev_car_speed_mps = gt.car_speed_mps;
                gt.vehicle_drive.speed_mps = gt.car_speed_mps;
                gt.car_steer_rad = 0.0;
            }
            gt.car_gear = if seat == 0 {
                state.gear().unwrap_or(1)
            } else {
                0
            };
            gt.car_rpm = if seat == 0 { 0.15 } else { 0.0 };
            game.set_player_pos(
                arena
                    .frame_world_position(car_frame)
                    .map_err(|e| format!("seat car position: {e:?}"))?,
            );
            game.set_player_speed(gt.car_speed_mps.abs());
        }
        // mafia-re 2a0d9f5 game/actors/C_human.cpp:5607-5688,6818-6830.
        // SetInCar(true) never looks up an item or produces a drop.
        let rider = world.human_mut(human).map_err(actor_error)?;
        rider
            .inventory_mut()
            .system_mut()
            .set_in_car(true, None, &[]);
        arena.set_rider_weapons_on(human, Some(person_frame), rider, false)
    }
}

fn allows_driver_entry(world: &ActorWorld, actor: ActorReferenceId) -> bool {
    let Ok(car) = world.car(actor) else {
        return false;
    };
    world.actor_dead(actor) == Ok(false)
        && !car.invisible()
        && !car.vehicle_locked()
        && car.car_lock_count().is_none_or(|locks| locks <= 0)
        && car.enter_protect_flag() != Some(true)
        && car.v_seat_occupied(0) != Some(false)
        && (!car.game_init_entered() || car.num_seats() == 0 || car.seat_enabled(0))
        && !car.seat_owner(0).is_some_and(|owner| {
            world
                .human(owner)
                .is_ok_and(|rider| rider.car() == Some(actor) && rider.seat() == 0)
        })
}

/// Keep each collision object and its original frame association across the
/// ride. Erasing the allocation itself would leave nothing to reinsert on exit.
pub(super) fn rider_collisions(
    rider: &mut HumanState,
    collision: &mut GameCollision,
    arena: &mut ModelArena,
    active: bool,
) -> Result<(), String> {
    let flags: Vec<_> = rider
        .runtime
        .coll_objects
        .iter()
        .flatten()
        .map(|o| o.flags)
        .collect();
    let selected = if active {
        rider
            .apply_activate_colls(false, HUMAN_COLLS_ALL, &flags)
            .ok_or("occupied human cannot reactivate collisions")?
    } else {
        rider.apply_deactivate_colls(false, &flags)
    };
    rider.runtime.colls_active = active && !flags.is_empty();
    let frames = rider.runtime.coll_frames;
    for ((slot, object), selected) in rider
        .runtime
        .coll_objects
        .iter_mut()
        .enumerate()
        .filter_map(|(slot, obj)| Some((slot, obj.as_mut()?)))
        .zip(selected)
    {
        if selected && active {
            if let Some(frame) = frames[slot] {
                object.sphere_pos = arena
                    .frame_world_position(frame)
                    .map_err(|e| format!("rider collision position: {e:?}"))?;
            }
            collision
                .dyn_insert(object)
                .map_err(|e| format!("rider DynInsert: {e:?}"))?;
        } else if selected {
            collision
                .dyn_erase(object)
                .map_err(|e| format!("rider DynErase: {e:?}"))?;
        }
    }
    Ok(())
}

impl GameplaySessionState {
    /// Only the driver applies the human's preference to the host speed cap and HUD.
    fn apply_driver_limiter(&mut self, enabled: bool, hud: Option<&mut IndicatorsState>) {
        self.speed_limiter_enabled = enabled;
        if let Some(hud) = hud {
            if enabled {
                hud.add_flags(INDF_SPEED_LIMITER);
            } else {
                hud.remove_flags(INDF_SPEED_LIMITER);
            }
        }
    }

    /// Host traffic must relinquish the driver's car on both scripted and
    /// interactive entry. The city owner still restores the original frames.
    pub(super) fn commandeer_traffic_car(&mut self, actor: ActorReferenceId, frame: FrameKey) {
        let city = &mut self.city_tick;
        let commandeered = &mut city.commandeered_traffic_cars;
        city.traffic_cars.retain(|traffic| {
            if traffic.frame != frame && traffic.car_actor != Some(actor) {
                return true;
            }
            if !commandeered
                .iter()
                .any(|&(index, _, _)| index == traffic.pool_index)
            {
                commandeered.push((traffic.pool_index, actor, traffic.frame));
            }
            false
        });
    }
}

impl MissionLoadSession {
    pub(in crate::mission_load_session) fn traffic_car_hidden(
        &self,
        actor: ActorReferenceId,
    ) -> bool {
        self.loader
            .as_ref()
            .and_then(|loader| loader.content.actors.world.car(actor).ok())
            .is_some_and(CarActorState::invisible)
    }

    /// Host traffic activation shows a previously deactivated car. Only lift
    /// the original pool protection. A subsequent CAR_ENABLEUS or CAR_INVISIBLE
    /// owns this gate. City materialization never allocates new using-objects.
    pub(in crate::mission_load_session) fn deploy_pooled_car_entry(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.materialize_pooled_car_entry(actor, false)
    }

    pub(super) fn materialize_pooled_car_entry(
        &mut self,
        actor: ActorReferenceId,
        unlocked: bool,
    ) -> Result<(), String> {
        if let Some(car) = self
            .loader
            .as_mut()
            .and_then(|loader| loader.content.actors.world.car_mut(actor).ok())
        {
            if car.session_handles().pool_entry_protection {
                // mafia-re 2a0d9f5 game/vehicles/C_trf_c.cpp:1007. Verified
                // the activation store at GAME 0x4aef86. Do this only when
                // deploying the pool entry, before later script overrides.
                // A saved theft already completed on the original deployment.
                car.set_must_steal(!unlocked)?;
                car.set_enter_protect_flag(false)?;
                car.session_handles_mut().pool_entry_protection = false;
            }
        }
        Ok(())
    }

    /// Host road-graph motion uses the same motor brake latch as the player.
    /// A hidden or physically locked car cannot be advanced by the city tick.
    pub(in crate::mission_load_session) fn traffic_car_brakes(
        &mut self,
        actor: Option<ActorReferenceId>,
        speed: f32,
    ) -> Result<Option<bool>, String> {
        let Some(car) = actor.and_then(|actor| {
            self.loader
                .as_mut()?
                .content
                .actors
                .world
                .car_mut(actor)
                .ok()
        }) else {
            return Ok(Some(false));
        };
        if car.invisible() || car.vehicle_locked() {
            car.set_script_speed_mps(0.0);
            return Ok(None);
        }
        Ok(Some(
            car.destroy_motor_brakes(speed)? || car.car_lock_count().is_some_and(|locks| locks > 0),
        ))
    }

    pub(in crate::mission_load_session) fn script_human_seat(
        &self,
        actor: ActorReferenceId,
    ) -> Option<usize> {
        let world = &self.loader.as_ref()?.content.actors.world;
        let human = world.human(actor).ok()?;
        let car = world.car(human.car()?).ok()?;
        let index = human.seat().try_into().ok()?;
        (car.seat_owner(index) == Some(actor)).then_some(index)
    }

    fn player_car_seat(&self, car: ActorReferenceId) -> Option<usize> {
        let world = &self.loader.as_ref()?.content.actors.world;
        let human = world.human(self.resolve_gameplay_player_actor()?).ok()?;
        if human.car() != Some(car) || human.action_state() != HUMAN_ACTION_CAR {
            return None;
        }
        human.seat().try_into().ok()
    }

    pub(in crate::mission_load_session) fn player_is_passenger(&self) -> bool {
        self.gameplay_tick
            .in_car
            .and_then(|car| self.player_car_seat(car))
            .is_some_and(|seat| seat != 0)
    }

    /// The occupied car is also reported for passengers. Driver controls
    /// require the live rider and, on cars with a seat table, its matching claim.
    pub fn player_driven_car(&self) -> Option<ActorReferenceId> {
        let car = self.gameplay_tick.in_car?;
        let player = self.resolve_gameplay_player_actor()?;
        let world = &self.loader.as_ref()?.content.actors.world;
        let vehicle = world.car(car).ok()?;
        self.resolve_live_actor_frame(car)?;
        self.resolve_live_actor_frame(player)?;
        (self.player_car_seat(car) == Some(0)
            && (vehicle.num_seats() == 0 || vehicle.seat_owner(0) == Some(player)))
        .then_some(car)
    }

    /// A driver can remain seated while the vehicle is locked or disabled.
    pub(super) fn player_controlled_car(&self) -> Option<ActorReferenceId> {
        let car = self.player_driven_car()?;
        let world = &self.loader.as_ref()?.content.actors.world;
        (!self.gameplay_tick.player_vehicle_disabled()
            && !world.actor_dead(car).ok()?
            && !world.car(car).ok()?.vehicle_locked())
        .then_some(car)
    }

    pub(super) fn player_speed_limiter(&self) -> bool {
        self.resolve_gameplay_player_actor()
            .and_then(|id| self.loader.as_ref()?.content.actors.world.human(id).ok())
            .is_some_and(HumanState::speed_limiter)
    }

    pub(super) fn sync_driver_limiter(&mut self) {
        let enabled = self.player_driven_car().is_some() && self.player_speed_limiter();
        self.gameplay_tick
            .apply_driver_limiter(enabled, self.indicators.as_mut());
    }

    /// F5, the profile default and save restoration share the live player's
    /// preference. See mafia-re 2a0d9f5 game/actors/C_player.cpp:750-763,
    /// verified at GAME 0x591f2c-0x591f83, and C_human.cpp:5607-5661.
    pub fn set_player_speed_limiter(&mut self, enabled: bool) {
        let player = self.resolve_gameplay_player_actor();
        if let (Some(id), Some(loader)) = (player, self.loader.as_mut()) {
            if let Ok(human) = loader.content.actors.world.human_mut(id) {
                human.set_speed_limiter(enabled);
            }
        }
        self.sync_driver_limiter();
    }

    pub(super) fn current_player_seat(&self) -> Option<(ActorReferenceId, usize)> {
        let car = self.gameplay_tick.in_car?;
        Some((car, self.player_car_seat(car).unwrap_or(0)))
    }

    /// A live program can transfer the player after the motion/camera pass.
    /// Bind the new pose before publishing this frame or its audio listener,
    /// without running input, physics or animation time a second time.
    pub(super) fn refresh_script_seat(&mut self, core: &mut CoreTickOutput) -> Result<(), String> {
        core.player_pos = self.game_inline.player_pos();
        core.drive_step = None;
        let in_car = self.gameplay_tick.in_car.is_some();
        if let Some(frame) =
            self.resolve_gameplay_player_frame(self.resolve_gameplay_player_actor())
        {
            let key = self.desired_player_anim_key(&GameplayInputState::default(), in_car, false);
            core.player_anim_ticked |=
                self.apply_player_blended_animation(frame, key, 0, 0.0, true)?;
        }
        let scene = self
            .scene()
            .map_err(|error| format!("vehicle seat scene: {error:?}"))?;
        let camera = scene.and_then(|scene| self.arena.scene_active_camera(scene).ok().flatten());
        let primary = scene
            .and_then(|scene| self.arena.scene_primary_sector(scene).ok())
            .map(|sector| sector.frame());
        (core.camera_pos, core.camera_target) =
            self.tick_chase_camera(camera, primary, core.player_pos, 0.0, in_car, false)?;
        Ok(())
    }

    /// Preserve the seat chosen during GameInitEnd on the first frame.
    /// Only the legacy host entry path allows a car without a seat table.
    pub(super) fn player_seat_offset(&self, car: ActorReferenceId) -> [f32; 3] {
        let index = self.player_car_seat(car).unwrap_or(0);
        self.loader
            .as_ref()
            .and_then(|l| l.content.actors.world.car(car).ok())
            .and_then(|state| state.v_seat_pos(index).or_else(|| state.seat_pos(index)))
            .unwrap_or(DRIVER_SEAT_LOCAL_OFFSET)
    }

    /// The host has one interactive entry action, taking the driver's seat.
    /// Do not offer hijacking another live script owner or overriding a lock
    /// through the ordinary timed lockpick path.
    pub(super) fn script_allows_boarding(&self, actor: ActorReferenceId) -> bool {
        let Some(loader) = &self.loader else {
            return false;
        };
        let world = &loader.content.actors.world;
        if self
            .resolve_gameplay_player_actor()
            .and_then(|player| world.human(player).ok())
            .is_some_and(|player| player.carrying_box() || player.carrying_dead_body())
        {
            return false;
        }
        allows_driver_entry(world, actor)
    }

    /// Use exactly the same owner transfer as HUMAN_FORCE_SETTOCAR whenever
    /// both live actors and the vehicle seat list are present.
    pub(super) fn board_live_driver(
        &mut self,
        player: Option<ActorReferenceId>,
        car: ActorReferenceId,
    ) -> Result<bool, String> {
        let Some(human) = player.filter(|id| Some(*id) == self.game_inline.get_player()) else {
            return Ok(false);
        };
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("car world unavailable")?
            .content
            .actors
            .world;
        if world.car(car).map_err(actor_error)?.num_seats() == 0 {
            return Ok(false);
        }
        borrow_vehicles!(self).execute_with_police(
            world,
            &mut self.arena,
            &mut self.game_inline,
            self.indicators.as_mut(),
            &mut self.police_init,
            &mut borrow_actions!(self),
            ScriptVehicleCommand::ForceSeat {
                human: Some(human),
                car: Some(car),
                seat: 0,
            },
        )?;
        Ok(true)
    }

    pub(in crate::mission_load_session) fn leave_gameplay_seat(
        &mut self,
        player: Option<ActorReferenceId>,
    ) -> Result<(), String> {
        if player.is_some() && player == self.resolve_gameplay_player_actor() {
            self.gameplay_tick.city_tick.headlights_override = None;
            self.gameplay_tick
                .apply_driver_limiter(false, self.indicators.as_mut());
        }
        let (Some(human), Some(loader)) = (player, self.loader.as_mut()) else {
            return Ok(());
        };
        let world = &mut loader.content.actors.world;
        let rider = world.human_mut(human).map_err(actor_error)?;
        let Some(car) = rider.car() else {
            return Ok(());
        };
        let driver = rider.seat() == 0;
        if driver && self.police_init.active() {
            self.police_init
                .apply_drive_car_for_human(human.identity(), None);
        }
        if rider.apply_intern_from_car(true, true) {
            rider_collisions(rider, &mut self.collision, &mut self.arena, true)?;
        } else {
            // Older host saves can have only the car latch.
            rider.set_car(None);
        }
        if let Ok(state) = world.car_mut(car) {
            state.try_release_seat(human)?;
            if driver {
                state.stop_drive_motion()?;
            }
            let protected = state.enter_protect_flag() == Some(true);
            Self::sync_car_seat_objects(state, car, &mut self.using_object, protected)?;
        }
        self.leave_car_inventory(human)?;
        // The script placement exit has its own ChangeWeaponModel pass.
        // A host seat release must also restore both retained roots.
        let frame = self.resolve_live_actor_frame(human);
        let world = &self
            .loader
            .as_ref()
            .ok_or("car world unavailable")?
            .content
            .actors
            .world;
        self.arena.set_rider_weapons_on(
            human,
            frame,
            world.human(human).map_err(actor_error)?,
            true,
        )
    }

    /// Direct HUMAN_FORCE_SETTOCAR placements survive the end of the issuing
    /// program. Release their remaining claims after the action and city hosts
    /// have restored the frame links they own.
    pub(super) fn release_script_vehicle_seats(&mut self) -> Result<(), String> {
        let Some(loader) = &self.loader else {
            return Ok(());
        };
        let occupants: Vec<_> = loader
            .content
            .actors
            .world
            .owned_actor_references()
            .filter(|&actor| self.script_human_seat(actor).is_some())
            .collect();
        for actor in occupants {
            self.leave_gameplay_seat(Some(actor))?;
        }
        Ok(())
    }

    /// C_car::AI cuts the driving pedal when locked, then applies the motor
    /// brake latch (mafia-re 2a0d9f5 game/vehicles/C_car.cpp:1289-1302).
    /// The host combines braking with reverse. Keep it from engaging the
    /// opposite gear while a script holds propulsion.
    pub(super) fn script_drive_pedals(
        &mut self,
        car: ActorReferenceId,
        forward: f32,
        backward: f32,
    ) -> Result<(f32, f32), String> {
        let Some(loader) = self.loader.as_mut() else {
            return Ok((forward, backward));
        };
        let state = loader
            .content
            .actors
            .world
            .car_mut(car)
            .map_err(actor_error)?;
        let speed = self.gameplay_tick.car_speed_mps;
        let reverse = self.gameplay_tick.vehicle_drive.gear < 0;
        let locked = state.car_lock_count().is_some_and(|count| count > 0);
        let braking = state.destroy_motor_brakes(speed)?;
        if braking {
            return Ok(if reverse { (1.0, 0.0) } else { (0.0, 1.0) });
        }
        if !locked {
            return Ok((forward, backward));
        }
        Ok(if reverse && speed < -0.35 {
            (forward, 0.0)
        } else if !reverse && speed > 0.35 {
            (0.0, backward)
        } else {
            (0.0, 0.0)
        })
    }

    /// A passenger follows the live car frame. The player's steering,
    /// accelerator and brake must never write the driver's transform.
    pub(super) fn follow_script_car(
        &mut self,
        car: ActorReferenceId,
        frame: FrameKey,
        pos: [f32; 3],
        player_frame: Option<FrameKey>,
        dt_ms: u32,
        player_anim_ticked: &mut bool,
    ) -> Result<bool, String> {
        let passenger = self.player_is_passenger();
        let Some(loader) = self.loader.as_mut() else {
            return Ok(false);
        };
        let state = loader
            .content
            .actors
            .world
            .car_mut(car)
            .map_err(actor_error)?;
        if !passenger && !state.vehicle_locked() {
            return Ok(false);
        }
        if state.vehicle_locked() {
            state.stop_drive_motion()?;
        }
        let speed = state.script_speed_mps();
        let direction = self
            .arena
            .frame_world_direction(frame)
            .map_err(|error| format!("occupied car direction: {error:?}"))?;
        self.gameplay_tick.player_yaw = yaw_from_direction(direction);
        self.gameplay_tick.car_speed_mps = speed;
        self.gameplay_tick.prev_car_speed_mps = speed;
        self.gameplay_tick.vehicle_drive.speed_mps = speed;
        if passenger {
            self.gameplay_tick.car_rpm = 0.0;
            self.gameplay_tick.car_gear = 0;
        }
        self.game_inline.set_player_pos(pos);
        self.game_inline.set_player_speed(speed.abs());
        if let Some(person) = player_frame {
            self.arena
                .update_frame(person)
                .map_err(|e| format!("occupied car Update: {e:?}"))?;
            let key = self.desired_player_anim_key(&GameplayInputState::default(), true, false);
            *player_anim_ticked =
                self.apply_player_blended_animation(person, key, dt_ms, 0.0, false)?;
        }
        Ok(true)
    }
}

#[cfg(test)]
#[path = "script_vehicle_tests.rs"]
pub(in crate::mission_load_session) mod tests;
