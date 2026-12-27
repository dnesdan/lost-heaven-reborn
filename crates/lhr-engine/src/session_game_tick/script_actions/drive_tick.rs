//! Session bridge for drive orders. This is a bounded host driver over the
//! chase manager's real route and live vehicle. It does not reconstruct
//! C_driver::Tick, wheel dynamics, lane changes or police interception.
//! Steering, rates and collision substeps below are host-owned. Arithmetic
//! uses the same binary32 PC24 scope and heading helpers as the session.
#![forbid(unsafe_code)]

use super::super::super::{dist_xz_finite, wrap_angle};
use super::super::{
    separation, write_actor_pose, ActorProgramKind, MissionScriptTickReport, MissionScriptTickState,
};
use super::{
    actor_error, actor_frame, frame_position, obstructed, other_driver, ActorReferenceId, FrameKey,
    MissionLoadSession,
};
use crate::actor_world::{ACTSTATE_INACTIVE, ACTSTATE_NONE};
use crate::human_actor::ACTOR_CAR;
use crate::road_network::{find_path, ROAD_INVALID_NODE, ROAD_ZONE_BIT};
use crate::sledovacka::{
    road_get_near_node, SledovackaCarNode, SledovackaStatus, SLEDF_BESIDE, SLEDF_MOVE_BACKWARDS,
    SLEDF_MOVE_ROADS, SLEDF_NATVRDO, SLEDF_PUSH_THROUGH, SLEDF_ROADS, SLEDF_STRAIGHT,
};

fn distance(a: [f32; 3], b: [f32; 3]) -> Result<f32, String> {
    dist_xz_finite([a[0], a[2]], [b[0], b[2]]).ok_or_else(|| "invalid chase distance".into())
}

fn direct_node(pos: [f32; 3]) -> SledovackaCarNode {
    SledovackaCarNode {
        pos: [pos, [0.0; 3], [0.0; 3], [0.0; 3]],
        num_lanes: 1,
        num_type2: 1,
        speed: 1000.0,
        reach_radius: 3.0,
        priority: true,
        ..SledovackaCarNode::default()
    }
}

impl MissionLoadSession {
    /// mafia-re 2a0d9f5 game/ai/C_sledovacka.cpp:943-964,1996-2014.
    /// The incomplete Tick's reverse passes, state gates, 83 ms cap and
    /// seat-zero check were verified at Game.exe RVAs 0xa3e70-0xa3f3f and
    /// 0xa85c8-0xa864a. Other manager clients keep their own tick.
    pub(in crate::mission_load_session::game_tick::script_actions) fn tick_script_drives(
        &mut self,
        state: &mut MissionScriptTickState,
        report: &mut MissionScriptTickReport,
        dt_ms: u32,
    ) {
        let count = self.sledovacka.elements().len();
        for i in (0..count).rev() {
            let element = &self.sledovacka.elements()[i];
            let Some(actor) = element.script_owner else {
                continue;
            };
            if state.is_actor_paused(actor, ActorProgramKind::Entity) {
                continue;
            }
            if element.police_action_id.is_some()
                && self.action_world().is_ok_and(|world| {
                    world
                        .entity(actor)
                        .is_ok_and(|entity| entity.is_ai_blocked())
                })
            {
                continue;
            }
            match self.tick_drive_element(i, dt_ms.min(83)) {
                Ok(true) => break,
                Ok(false) => {}
                Err(reason) => self.record_action_error(state, report, actor, None, reason),
            }
        }
        for i in (0..self.sledovacka.elements().len()).rev() {
            let element = &self.sledovacka.elements()[i];
            let Some(actor) = element.script_owner else {
                continue;
            };
            if element.status == 0
                || element.status == SledovackaStatus::DriverDead as i32
                || state.is_actor_paused(actor, ActorProgramKind::Entity)
            {
                continue;
            }
            if let Err(reason) = self.stop_script_drive(i, actor) {
                self.record_action_error(state, report, actor, None, reason);
            }
        }
        // The script pass is the last vehicle sweep in a game tick. Script
        // ticks also run on their own, without the next player pass.
        self.clear_vehicle_contacts();
    }

    fn stop_script_drive(&mut self, i: usize, owner: ActorReferenceId) -> Result<(), String> {
        let entry = &self.sledovacka.elements()[i];
        let car = entry.car;
        let world = self.action_world()?;
        // The host releases USECAR seats on dead vehicles below this pass.
        // MOVETO skips a mismatched car before polling its status, so retire
        // the failed order here if it will lose its last opportunity to poll.
        let detaching = entry.target.is_none()
            && entry.status == SledovackaStatus::Failed as i32
            && world.actor_dead(car).map_err(actor_error)?
            && world
                .entity(owner)
                .map_err(actor_error)?
                .game_init_state()
                .script_passenger
                .is_some_and(|ride| ride.car == car);
        if !other_driver(&self.gameplay_tick, world, car)? {
            let vehicle = self.action_world_mut()?.car_mut(car).map_err(actor_error)?;
            vehicle.set_drive_auto_gearing(false)?;
            vehicle.set_drive_brake(1.0)?;
            vehicle.set_drive_power(0.0, true)?;
            self.stop_host_drive(car)?;
        }
        if detaching {
            self.retire_script_drive(car)?;
            self.action_world_mut()?
                .entity_mut(owner)
                .map_err(actor_error)?
                .game_init_state_mut()
                .command_state = 0;
        }
        Ok(())
    }

    fn tick_drive_element(&mut self, i: usize, dt_ms: u32) -> Result<bool, String> {
        let element = &self.sledovacka.elements()[i];
        let car = element.car;
        let world = self.action_world()?;
        // A non-VM seat release can also precede this pass. Drop only
        // MOVETO, whose issuer cannot poll once it has left the vehicle.
        if element.vole_mode == crate::sledovacka::VOLE_MOVE_TO {
            if let Some(owner) = element.script_owner {
                if world.human(owner).map_err(actor_error)?.car() != Some(car) {
                    self.retire_script_drive(car)?;
                    self.action_world_mut()?
                        .entity_mut(owner)
                        .map_err(actor_error)?
                        .game_init_state_mut()
                        .command_state = 0;
                    return Ok(false);
                }
            }
        }
        if element.status != 0 && element.status != SledovackaStatus::NoEnergy as i32 {
            return Ok(false);
        }
        let act_state = world.actor_act_state_word(car).map_err(actor_error)?;
        // A dormant car need not have a live target or even a bound frame.
        // A host wreck still needs its terminal status before seat cleanup.
        if matches!(act_state, ACTSTATE_INACTIVE | ACTSTATE_NONE) || element.status != 0 {
            let disabled = world.actor_dead(car).map_err(actor_error)?
                || self
                    .resolve_live_actor_frame(car)
                    .is_some_and(|frame| self.gameplay_tick.vehicle_disabled(frame));
            if !disabled {
                if act_state == ACTSTATE_NONE {
                    self.sledovacka
                        .set_action_status(car, SledovackaStatus::Failed);
                }
                return Ok(false);
            }
        }
        let frame = actor_frame(world, &self.arena, car)?;
        let target = element.target;
        let flags = element.flags;
        let vehicle = world.car(car).map_err(actor_error)?;
        // A released driver's result was captured on its own element by
        // stop_dying_script_drives. Never transfer an unowned car latch.
        if let Some(driver) = vehicle.seat_owner(0) {
            if vehicle.driver_killed()? || world.actor_dead(driver).map_err(actor_error)? {
                self.stop_host_drive(car)?;
                self.sledovacka
                    .set_action_status(car, SledovackaStatus::DriverDead);
                return Ok(true);
            }
        }
        let empty_move = flags & SLEDF_MOVE_ROADS != 0
            && element.driver.path.is_empty()
            && element.driver.next_node == 0;
        let controlled = other_driver(&self.gameplay_tick, world, car)?;
        if self.drive_wrecked(i, frame)? {
            return Ok(false);
        }
        // A failed FindPath on a valid network leaves next_node at zero
        // (Game.exe RVAs 0xa15f8-0xa162e). C_driver::Tick returns false
        // without changing it, then C_sledovacka::Tick tests the cursor,
        // not Tick's result. mafia-re 2a0d9f5 game/ai/C_driver.cpp:164-169,
        // game/ai/C_sledovacka.cpp:1873-1878, RVAs 0x3c52f and 0xa80b3.
        if empty_move {
            self.sledovacka
                .set_action_status(car, SledovackaStatus::Done);
            return Ok(false);
        }
        // Passengers follow the driven frame. A playing track or another
        // driver already owns its motion.
        if self.script_controls_animation(frame) || controlled {
            return Ok(false);
        }
        if self
            .action_world()?
            .car(car)
            .map_err(actor_error)?
            .vehicle_locked()
        {
            self.stop_host_drive(car)?;
            return Ok(false);
        }
        let pos = frame_position(&mut self.arena, frame)?;
        if let Some(target) = target {
            self.tick_hunt(i, target, frame, pos, dt_ms)?;
        } else if flags & (SLEDF_MOVE_BACKWARDS | SLEDF_MOVE_ROADS) != 0 {
            self.tick_move_to(i, pos, dt_ms)?;
        } else {
            return Err("unavailable script chase mode".into());
        }
        Ok(false)
    }

    /// mafia-re 2a0d9f5 game/ai/C_sledovacka.cpp:1123-1143,1312-1330,
    /// 1766-1774,1838-1850. Verified at Game.exe RVAs 0xa4923-0xa4a0f,
    /// 0xa5422-0xa550e, 0xa7c6c-0xa7cc8 and 0xa7f43-0xa7fa4. The second
    /// motor test can overwrite NO_ENERGY in this very pass.
    fn drive_wrecked(&mut self, i: usize, frame: FrameKey) -> Result<bool, String> {
        let entry = &self.sledovacka.elements()[i];
        let (car, target, flags) = (entry.car, entry.target, entry.flags);
        let dead = self.action_world()?.actor_dead(car).map_err(actor_error)?;
        let disabled = dead || self.gameplay_tick.vehicle_disabled(frame);
        if disabled {
            self.action_world_mut()?
                .car_mut(car)
                .map_err(actor_error)?
                .disable_drive()?;
        }
        if target.is_none() && flags & SLEDF_PUSH_THROUGH == 0 {
            // Host policy for ordinary MOVETO. The native node sentinel
            // cannot be reached by a wreck with no physics owner.
            if disabled {
                self.sledovacka
                    .set_action_status(car, SledovackaStatus::Failed);
            }
            return Ok(disabled);
        }
        if self.chase_motor_energy(car, dead)? == 0.0 {
            self.sledovacka
                .set_action_status(car, SledovackaStatus::NoEnergy);
        }
        let outcome = if flags & SLEDF_BESIDE != 0 {
            SledovackaStatus::Done
        } else if flags & SLEDF_PUSH_THROUGH != 0 {
            SledovackaStatus::Failed
        } else if let Some(target) = target {
            let world = self.action_world()?;
            let chased = world
                .human(target)
                .map_err(actor_error)?
                .car()
                .unwrap_or(target);
            let goal_frame = actor_frame(world, &self.arena, chased)?;
            let origin = self.chase_vehicle_position(car, frame)?;
            let goal = frame_position(&mut self.arena, goal_frame)?;
            self.sledovacka.elements_mut()[i].chased = Some(chased);
            if separation(origin, goal)?.1 < 2500.0 {
                SledovackaStatus::Done
            } else {
                SledovackaStatus::Failed
            }
        } else {
            SledovackaStatus::Failed
        };
        if self.chase_motor_energy(car, dead)? < 0.15 || disabled {
            self.sledovacka.set_action_status(car, outcome);
            return Ok(true);
        }
        Ok(false)
    }

    fn chase_motor_energy(&mut self, car: ActorReferenceId, dead: bool) -> Result<f32, String> {
        let (vehicle, services) = self
            .action_world_mut()?
            .car_and_services_mut(car)
            .map_err(actor_error)?;
        let previous = vehicle.show_energy_selector()?;
        vehicle.set_show_energy(1)?;
        let result = vehicle.show_car_energy(services, dead);
        vehicle.set_show_energy(previous)?;
        result
    }

    // Both participants may have moved under another controller. Reading
    // the current model transform keeps the body centre separate from the
    // frame origin used for host integration and nearest-road queries.
    fn chase_vehicle_position(
        &mut self,
        car: ActorReferenceId,
        frame: FrameKey,
    ) -> Result<[f32; 3], String> {
        let matrix = self
            .arena
            .world_matrix(frame)
            .map_err(|e| format!("chase vehicle transform: {e:?}"))?;
        self.action_world()?
            .car(car)
            .map_err(actor_error)?
            .drive_position_at(&matrix)
    }

    /// mafia-re 2a0d9f5 game/ai/C_sledovacka.cpp:1872-1913. The next-node
    /// sentinel and non-NATVRDO stall timer are visible at Game.exe RVAs
    /// 0xa808a-0xa81c1. The host driver below advances an actual lane node.
    fn tick_move_to(&mut self, i: usize, pos: [f32; 3], dt_ms: u32) -> Result<(), String> {
        let element = &self.sledovacka.elements()[i];
        let backwards = element.flags & SLEDF_MOVE_BACKWARDS != 0;
        let car = element.car;
        if element.driver.path.is_empty() {
            return Err("MOVETO has no route to drive".into());
        }
        self.drive_next_node(i, pos, backwards, dt_ms)?;
        let vehicle = self.action_world()?.car(car).map_err(actor_error)?;
        let stopped = vehicle.drive_engine_on()? && vehicle.script_speed_mps().abs() < 1.0;
        let element = &mut self.sledovacka.elements_mut()[i];
        if element.driver.next_node == 0 {
            element.status = SledovackaStatus::Done as i32;
        }
        if !backwards && element.flags & (SLEDF_NATVRDO | SLEDF_PUSH_THROUGH) == 0 {
            element.timer = if stopped {
                element.timer.wrapping_add(dt_ms)
            } else {
                0
            };
            if element.timer > 2000 && element.driver.blocking_car.is_none() {
                element.flags |= SLEDF_PUSH_THROUGH;
                element.timer = 0;
            }
        }
        Ok(())
    }

    /// Road and clear-line phases of a scripted hunt. The actor can enter,
    /// leave or switch cars while the issuing program waits.
    /// mafia-re 2a0d9f5 game/ai/C_sledovacka.cpp:957-1087,1211-1274,
    /// 1377-1396,1798-1811. Game.exe RVAs 0xa3f24-0xa4776,
    /// 0xa4ed1-0xa5269 and 0xa7dbd-0xa7e0e.
    fn tick_hunt(
        &mut self,
        i: usize,
        target: ActorReferenceId,
        car_frame: FrameKey,
        pos: [f32; 3],
        dt_ms: u32,
    ) -> Result<(), String> {
        let world = self.action_world()?;
        let chased = world
            .human(target)
            .map_err(actor_error)?
            .car()
            .unwrap_or(target);
        let frame = actor_frame(world, &self.arena, chased)?;
        let vehicle = world.actor_type_word(chased).map_err(actor_error)? == ACTOR_CAR;
        let car = self.sledovacka.elements()[i].car;
        let origin = self.chase_vehicle_position(car, car_frame)?;
        let mut goal = if vehicle {
            self.chase_vehicle_position(chased, frame)?
        } else {
            frame_position(&mut self.arena, frame)?
        };
        let mut sight = goal;
        if !vehicle {
            sight[1] += 1.0;
            goal[1] += 0.2;
        }
        let gap = separation(origin, goal)?.1.sqrt();
        let line_length = separation(origin, sight)?.1.sqrt();
        let delta = std::array::from_fn(|axis| sight[axis] - origin[axis]);
        let element = &mut self.sledovacka.elements_mut()[i];
        element.chased = Some(chased);
        let mode = element.flags;
        if mode & SLEDF_ROADS != 0 {
            self.hunt_on_roads(i, pos, goal, dt_ms)?;
            let element = &mut self.sledovacka.elements_mut()[i];
            element.timer2 = element.timer2.wrapping_add(dt_ms);
            // The sight test only switches modes. A missing route beyond
            // that range is retried at the next replan, not a VM failure.
            // mafia-re 2a0d9f5 game/ai/C_sledovacka.cpp:967-1087,1116-1122.
            // Game.exe RVAs 0xa42d6-0xa432a, 0xa44d3-0xa4776, 0xa48c2-0xa4923
            // verified against REA ev_8723ae8277.
            if element.timer2 > 200 {
                element.timer2 = 0;
                if line_length < 120.0 {
                    if obstructed(&self.collision, origin, delta)? {
                        if element.driver.path.is_empty() {
                            element.status = SledovackaStatus::Failed as i32;
                        }
                    } else {
                        element.flags = (mode & !SLEDF_ROADS) | SLEDF_STRAIGHT;
                        element.timer = 0;
                        let mut end = direct_node(goal);
                        end.distance[0] = gap;
                        element.driver.path = vec![direct_node(origin), end];
                        element.driver.next_node = 1;
                    }
                }
            }
            // FILD reads the zero-extended words before comparing with m32.
            // Both the u32 counters and f32 thresholds are exact in f64.
            if f64::from(element.driver.next_node) > f64::from(element.limit2) {
                element.timer = element.timer.wrapping_add(dt_ms);
            }
            if f64::from(element.timer) > f64::from(element.limit) {
                element.status = SledovackaStatus::Failed as i32;
            }
            // Host motion has already consumed this tick on the road.
            return Ok(());
        } else if mode & SLEDF_STRAIGHT != 0 {
            element.timer2 = element.timer2.wrapping_add(dt_ms);
            if element.timer2 > 500 {
                element.timer2 = 0;
                if line_length >= 100.0 || obstructed(&self.collision, origin, delta)? {
                    element.flags = (mode & !SLEDF_STRAIGHT) | SLEDF_ROADS;
                    element.driver.path.clear();
                    element.driver.next_node = 0;
                    return self.hunt_on_roads(i, pos, goal, dt_ms);
                }
            }
            // Host steering uses the low-speed threshold. Heading-dependent
            // side-impact manoeuvres are outside this controller.
            if gap < 8.0 {
                element.flags = (mode & !SLEDF_STRAIGHT) | SLEDF_BESIDE;
                element.timer = 0;
                element.timer2 = 0;
                if target == chased {
                    element.status = SledovackaStatus::Done as i32;
                    return Ok(());
                }
            }
        } else if mode & SLEDF_BESIDE != 0 {
            if gap > 10.0 {
                element.flags = (mode & !SLEDF_BESIDE) | SLEDF_STRAIGHT;
                element.timer = 0;
                element.timer2 = 0;
            } else if vehicle {
                let other = self.action_world()?.car(chased).map_err(actor_error)?;
                let powered = other.drive_power_applied()?;
                let speed = other.script_speed_mps().abs();
                let element = &mut self.sledovacka.elements_mut()[i];
                element.timer = if powered {
                    0
                } else {
                    element.timer.wrapping_add(dt_ms)
                };
                if element.timer > 500 && speed < 1.5 {
                    element.status = SledovackaStatus::Done as i32;
                    return Ok(());
                }
            } else {
                element.status = SledovackaStatus::Done as i32;
                return Ok(());
            }
        }
        let element = &mut self.sledovacka.elements_mut()[i];
        if let Some(last) = element.driver.path.last_mut() {
            last.pos[0] = goal;
        }
        let speed = ((gap - 4.0) * 1.2).clamp(0.0, 16.0);
        self.move_script_car(i, pos, goal, speed, dt_ms)
    }

    fn hunt_on_roads(
        &mut self,
        i: usize,
        pos: [f32; 3],
        goal: [f32; 3],
        dt_ms: u32,
    ) -> Result<(), String> {
        let element = &self.sledovacka.elements()[i];
        let path = &element.driver.path;
        if element.driver.next_node == 0
            || (element.driver.next_node as usize) >= path.len().saturating_sub(1)
        {
            let mut route = Vec::new();
            if let Some(roads) = self.roads.network() {
                let from = road_get_near_node(roads, pos);
                let to = road_get_near_node(roads, goal);
                if from != to && from != ROAD_INVALID_NODE && to != ROAD_INVALID_NODE {
                    find_path(roads, from | ROAD_ZONE_BIT, to | ROAD_ZONE_BIT, &mut route)
                        .map_err(|e| format!("chase road search: {e:?}"))?;
                    let driver = &mut self.sledovacka.elements_mut()[i].driver;
                    driver.path = route
                        .into_iter()
                        .map(|road_node| SledovackaCarNode {
                            road_node,
                            ..SledovackaCarNode::default()
                        })
                        .collect();
                    if self.sledovacka.prepare_path(i, roads)
                        && self.sledovacka.recompile_path(i, roads)
                    {
                        let driver = &mut self.sledovacka.elements_mut()[i].driver;
                        for node in &mut driver.path {
                            node.speed = 1000.0;
                        }
                    } else {
                        let driver = &mut self.sledovacka.elements_mut()[i].driver;
                        driver.path.clear();
                        driver.next_node = 0;
                    }
                    let mut start = direct_node(pos);
                    start.reach_radius = 1.5;
                    let driver = &mut self.sledovacka.elements_mut()[i].driver;
                    driver.path.insert(0, start);
                }
            }
            let element = &mut self.sledovacka.elements_mut()[i];
            element.driver.next_node = 1;
            element.limit2 = if element.timer == 0 { 10_000.0 } else { -1.0 };
            element.timer = 1;
        }
        if self.sledovacka.elements()[i].driver.path.len() < 2 {
            return Ok(());
        }
        self.drive_next_node(i, pos, false, dt_ms)
    }

    fn drive_next_node(
        &mut self,
        i: usize,
        pos: [f32; 3],
        reverse: bool,
        dt_ms: u32,
    ) -> Result<(), String> {
        let element = &mut self.sledovacka.elements_mut()[i];
        let driver = &mut element.driver;
        while driver.next_node != 0 {
            let index = driver.next_node as usize;
            let node = driver
                .path
                .get(index)
                .ok_or("chase route node unavailable")?;
            let goal = *node
                .pos
                .get(node.cur_lane as usize)
                .ok_or("invalid chase lane")?;
            let gap = distance(pos, goal)?;
            if !node.reach_radius.is_finite() || !node.speed.is_finite() {
                return Err("invalid chase node".into());
            }
            if gap > node.reach_radius.max(0.1) {
                let speed = node.speed.clamp(0.0, 16.0);
                return self.move_script_car(
                    i,
                    pos,
                    goal,
                    if reverse { -speed } else { speed },
                    dt_ms,
                );
            }
            driver.prev_node = index as i32;
            driver.prev_pos = pos;
            driver.next_node = if index + 1 == driver.path.len() {
                0
            } else {
                driver.next_node + 1
            };
        }
        Ok(())
    }

    /// Bounded host motion: cap acceleration and steering, sweep the
    /// chassis through the same walls, traffic and roadblocks as the player
    /// and publish only the resolved transform and speed.
    fn move_script_car(
        &mut self,
        i: usize,
        pos: [f32; 3],
        goal: [f32; 3],
        desired_speed: f32,
        dt_ms: u32,
    ) -> Result<(), String> {
        let entry = &self.sledovacka.elements()[i];
        let car = entry.car;
        let factor = entry.driver.power_factor;
        let world = self.action_world()?;
        let frame = actor_frame(world, &self.arena, car)?;
        let vehicle = world.car(car).map_err(actor_error)?;
        let speed = vehicle.script_speed_mps();
        if !speed.is_finite() || !desired_speed.is_finite() || !factor.is_finite() {
            return Err("invalid chase vehicle speed".into());
        }
        let no_power = vehicle.break_motor()
            || vehicle.car_lock_count().is_some_and(|locks| locks > 0)
            || !vehicle.drive_engine_on()?;
        // Share the magnitude-based motor brake with the player and
        // traffic (mafia-re 2a0d9f5 game/vehicles/C_car.cpp:1289-1302).
        let braking = self
            .action_world_mut()?
            .car_mut(car)
            .map_err(actor_error)?
            .destroy_motor_brakes(speed)?;
        let disabled = braking || no_power;
        let direction = self
            .arena
            .frame_world_direction(frame)
            .map_err(|e| format!("chase orientation: {e:?}"))?;
        let dt = dt_ms as f32 * 0.001;
        let sign = desired_speed.signum();
        let current = direction[0].atan2(direction[2]);
        let wanted = ((goal[0] - pos[0]) * sign).atan2((goal[2] - pos[2]) * sign);
        let turn = wrap_angle(wanted - current);
        let yaw = if disabled {
            current
        } else {
            current + turn.clamp(-1.6 * dt, 1.6 * dt)
        };
        let (x, z) = yaw.sin_cos();
        let target = if disabled {
            0.0
        } else {
            desired_speed * turn.cos().max(0.0)
        };
        // mafia-re 2a0d9f5 game/ai/C_driver.cpp:725-733, Game.exe RVAs
        // 0x3efb3-0x3efd1. Apply the chase factor to throttle. The host
        // maps that pedal to acceleration, leaving braking independent.
        let accelerating = target.abs() > speed.abs() && target * speed >= 0.0 && dt > 0.0;
        let applied = if accelerating {
            target.signum() * factor
        } else {
            0.0
        };
        let scale = if accelerating { applied.abs() } else { 1.0 };
        let speed = speed + (target - speed).clamp(-5.0 * dt * scale, 4.0 * dt * scale);
        let travel = speed * dt;
        let desired = [pos[0] + x * travel, pos[1], pos[2] + z * travel];
        let result = self.resolve_session_vehicle_move(pos, desired, yaw, speed, car, frame);
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing chase world")?
            .content
            .actors
            .world;
        let dir = [x, 0.0, z];
        write_actor_pose(
            world,
            &mut self.arena,
            car,
            frame,
            Some(result.pos),
            Some(dir),
        )?;
        let matrix = self
            .arena
            .world_matrix(frame)
            .map_err(|e| format!("chase transform: {e:?}"))?;
        let vehicle = world.car_mut(car).map_err(actor_error)?;
        vehicle.set_drive_pose(&matrix, dir, result.adjusted_speed_mps)?;
        vehicle.publish_drive_power(applied)?;
        for object in &mut vehicle.session_handles_mut().dyn_coll_objects {
            object.sphere_pos = result.pos;
            if object.in_cell() {
                self.collision
                    .dyn_update(object)
                    .map_err(|e| format!("chase collider: {e:?}"))?;
            }
        }
        if let Some(mut contact) = result.vehicle_contact {
            let loss = (speed.abs() - result.adjusted_speed_mps.abs()).max(0.0);
            contact.speed_loss_mps = contact.speed_loss_mps.min(loss);
            self.damage_driven_vehicle_contact(frame, contact)?;
        }
        Ok(())
    }
}
