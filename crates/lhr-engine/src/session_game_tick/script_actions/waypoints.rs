//! Script points on the live entity action manager. Game.exe SHA-256
//! 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27,
//! REA ev_de8ea02106b4. The PC order/flag observations below are distinct
//! from host scheduling, waypoint arrival, route selection and collision.
//! No native actionTick, ForceAI or callback completion is synthesized.
#![forbid(unsafe_code)]

use super::{
    actor_error, actor_key, flags, frame_key, frame_position, live_human, separation, stop_order,
    write_pose, Action, ActionOwners, ActorReferenceId, ActorWorld, MissionLoadSession, ModelArena,
    Motion, ScriptActionJob, ESCRIPTF_STOPPED, JOB_RUNNING, LOOK_JOB, NO_NEXT, RUN,
};
use crate::game_collision::{DynamicCollisionKey, GameCollision};
use crate::game_free_helpers_a::{human_look_to, HumanMovementState, Vec3};
use crate::human_actor::{HUMAN_ACTION_STAND, HUMAN_ACTION_WALK};
use crate::mission_components::{WebPathView, WEBF_BLOCKED};
use crate::mission_load_session::collision_response::MAX_FOOT_STEP_HEIGHT_M;
use crate::mission_load_session::EntityBlockWorld;
use crate::original_program::ScriptLookTarget;

#[path = "waypoints/route.rs"]
mod route;

const ROUTE_RETRY_MS: u32 = 500;

pub(super) enum ContactStep {
    Blocked,
    ReachedCorner,
    Moved([f32; 3]),
}

fn web_path<'a, 'web>(web: &'a Option<WebPathView<'web>>) -> Result<&'a WebPathView<'web>, String> {
    web.as_ref()
        .ok_or_else(|| "entity order needs the mission web".into())
}

fn look_position(
    world: &ActorWorld,
    arena: &mut ModelArena,
    owners: &ActionOwners<'_>,
    target: ScriptLookTarget,
) -> Result<[f32; 3], String> {
    // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8057-8065. The PC decoder
    // stores a position. The host resolves the immutable web position at
    // dispatch instead, as its compiler does not borrow the mission web.
    let key = match target {
        ScriptLookTarget::Node(id) => {
            let web = web_path(&owners.web)?;
            let index = usize::try_from(web.find_node_id(id)?)
                .map_err(|_| format!("LOOKTO web point {id} is missing"))?;
            return route::point(web, index);
        }
        ScriptLookTarget::Frame(frame) => frame_key(arena, frame)?,
        ScriptLookTarget::Actor(actor) => actor_key(world, arena, actor)?,
    };
    frame_position(arena, key)
}

pub(super) fn install(
    world: &mut ActorWorld,
    arena: &mut ModelArena,
    owners: &mut ActionOwners<'_>,
    collision: &mut GameCollision,
    actor: ActorReferenceId,
    pc: u32,
    action: Action,
) -> Result<(), String> {
    let current = world
        .entity(actor)
        .map_err(actor_error)?
        .game_init_state()
        .action_manager
        .script_job;
    let goal = match action {
        Action::Move { node_id, .. } => {
            let web = web_path(&owners.web)?;
            // Game.exe RVAs 0x11fe78-0x11fe80 branch to NextCommand for a
            // missing ID. No job, posture change, or completion is published.
            let Ok(index) = usize::try_from(web.find_node_id(node_id)?) else {
                return Ok(());
            };
            let goal = route::point(web, index)?;
            let frame = actor_key(world, arena, actor)?;
            frame_position(arena, frame)?;
            goal
        }
        Action::LookTo { target } => {
            actor_key(world, arena, actor)?;
            look_position(world, arena, owners, target)?
        }
        _ => unreachable!(),
    };
    live_human(world, actor)?;
    let queued = matches!(action, Action::LookTo { .. })
        && current.is_some_and(|job| matches!(job.action, Action::Move { .. }));
    if !queued && current.is_some() {
        stop_order(world, owners.follow, actor);
    }
    if matches!(action, Action::Move { .. }) {
        // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:9852-9872.
        // Game.exe RVAs 0x11feda, 0x11fee3 and 0x11ff00-0x11ff31.
        let human = world.human(actor).map_err(actor_error)?;
        let must_probe = human.crouching() && !human.carrying_box() && !human.carrying_dead_body();
        let clear =
            !must_probe || EntityBlockWorld::actor_headroom_clear(world, collision, arena, actor)?;
        let human = world.human_mut(actor).map_err(actor_error)?;
        human.apply_do_crouched(false, clear);
        human.apply_do_aimed(false);
    }
    let entity = world.entity_mut(actor).map_err(actor_error)?;
    let init = entity.game_init_state_mut();
    let manager = &mut init.action_manager;
    let job = ScriptActionJob {
        uid: manager.gen_uid(),
        program_counter: pc,
        action,
        restore_crouch: false,
        approach_run: None,
        cooldown_ms: 0,
        reload_weapon: None,
    };
    if let Action::Move { run, .. } = action {
        manager.script_job = Some(job);
        // Select the ingress on the first actual walking step. The session
        // then owns the live collision probes and the actor's current pose.
        manager.script_route.clear();
        init.walk_target = goal;
        init.walk_retry_time = 0;
        // The PC admits a running AI job. Host WAIT is gated immediately
        // because the host does not switch the VM to an AI substate.
        let set = JOB_RUNNING | if run { RUN } else { 0 };
        flags(entity, ESCRIPTF_STOPPED | RUN | LOOK_JOB | NO_NEXT, set);
        entity.bind_event_job(job);
    } else {
        // Game.exe RVAs 0x120039-0x12005f. LOOKTO writes a fixed point.
        // Host scheduling preserves a MOVE issued without an intervening
        // WAIT. Only the most recently requested turn survives.
        init.look_pos = goal;
        if queued {
            manager.turn_after_move = Some(job);
        } else {
            manager.script_job = Some(job);
        }
        flags(entity, ESCRIPTF_STOPPED, LOOK_JOB);
    }
    Ok(())
}

impl MissionLoadSession {
    fn script_on_foot_ready(&self, actor: ActorReferenceId) -> Result<bool, String> {
        let human = self.action_world()?.human(actor).map_err(actor_error)?;
        Ok(human.car().is_none()
            && matches!(human.action_state(), HUMAN_ACTION_STAND | HUMAN_ACTION_WALK))
    }

    fn walk_web_point(
        &mut self,
        actor: ActorReferenceId,
        from: [f32; 3],
        mut point: [f32; 3],
        run: bool,
        dt_ms: u32,
    ) -> Result<Motion, String> {
        // A web marker may be above the soles by a step. Only the ground
        // sweep changes height. Keep the actual XZ goal and reject other floors.
        if (point[1] - from[1]).abs() <= MAX_FOOT_STEP_HEIGHT_M {
            point[1] = from[1];
        }
        self.walk_script_order(actor, point, 0.0, false, run, dt_ms)
    }

    // mafia-re 2a0d9f5 game/ai/jp_ai_checkpoints.cpp:2471-2530,3003-3009
    // and game/actors/C_human.cpp:5441-5471. Host response to an obstruction.
    // Probe a lane beside a swung leaf without toggling or ghosting it.
    pub(super) fn step_past_obstacle(
        &mut self,
        actor: ActorReferenceId,
        from: [f32; 3],
        goal: [f32; 3],
        hit: DynamicCollisionKey,
        dt_ms: u32,
    ) -> Result<ContactStep, String> {
        let DynamicCollisionKey::Actor { actor: other, .. } = hit else {
            return Ok(ContactStep::Blocked);
        };
        let world = self.action_world()?;
        let manager = &world
            .entity(actor)
            .map_err(actor_error)?
            .game_init_state()
            .action_manager;
        if let Ok(door) = world.door(other) {
            if door.motion_state() != Some(crate::door_actor::DoorMotionState::Open)
                || door.angle == 0.0
                || !matches!(
                    manager.script_job.map(|j| j.action),
                    Some(
                        Action::Move { .. }
                            | Action::ApproachCar { .. }
                            | Action::EnterCar { .. }
                            | Action::Follow { .. }
                    )
                )
            {
                return Ok(ContactStep::Blocked);
            }
            let center = door.coll.sphere_pos;
            let [dx, _, dz] = world.human(actor).map_err(actor_error)?.dir();
            let right = (center[0] - from[0]) * dz <= (center[2] - from[2]) * dx;
            let corner = route::doorway_exit(self, from, &manager.script_route.nodes)?;
            if let Some(exit) = corner {
                if route::clear_leg(self, from, exit, Some(actor))? {
                    return Ok(ContactStep::ReachedCorner);
                }
            }
            return self.try_sidestep(actor, from, right, dt_ms, Some(corner.unwrap_or(goal)));
        }

        // A grazing contact or a passing walker can be skirted straight
        // away. Try the web first for a stationary person on the centre
        // line, then allow a measured sidestep if no detour exists.
        let Ok(pedestrian) = world.entity(other) else {
            return Ok(ContactStep::Blocked);
        };
        let obstacle = world
            .resolve_dynamic_collision_object(hit)
            .ok_or("lost pedestrian contact")?;
        let center = obstacle.sphere_pos;
        let [dx, _, dz] = world.human(actor).map_err(actor_error)?.dir();
        let lateral = (center[0] - from[0]) * dz - (center[2] - from[2]) * dx;
        let passing = match manager.script_job.map(|job| job.action) {
            Some(Action::ApproachCar { .. } | Action::EnterCar { .. } | Action::Follow { .. }) => {
                true
            }
            Some(Action::Move { .. }) => {
                manager.script_route.no_detour
                    || lateral.abs() > obstacle.sphere_radius
                    || pedestrian
                        .game_init_state()
                        .action_manager
                        .script_job
                        .is_some_and(|job| {
                            matches!(
                                job.action,
                                Action::Move { .. }
                                    | Action::ApproachCar { .. }
                                    | Action::EnterCar { .. }
                            )
                        })
            }
            _ => false,
        };
        if !passing
            || super::human_ended(world, other)?
            || world.human(other).map_err(actor_error)?.car().is_some()
        {
            return Ok(ContactStep::Blocked);
        }
        if (goal[0] - center[0]) * dx + (goal[2] - center[2]) * dz <= 0.0 {
            return Ok(ContactStep::Blocked);
        }
        self.try_sidestep(actor, from, lateral <= 0.0, dt_ms, None)
    }

    fn try_sidestep(
        &mut self,
        actor: ActorReferenceId,
        from: [f32; 3],
        right: bool,
        dt_ms: u32,
        doorway: Option<[f32; 3]>,
    ) -> Result<ContactStep, String> {
        for go_right in [right, !right] {
            let human = self
                .action_world_mut()?
                .human_mut(actor)
                .map_err(actor_error)?;
            let moving = if go_right {
                human.apply_go_right(false, false)
            } else {
                human.apply_go_left(false, false)
            };
            if !moving {
                return Ok(ContactStep::Blocked);
            }
            let [vx, _, vz] = human.velocity();
            let mut seconds = dt_ms as f32 * 0.001;
            if let Some(exit) = doorway {
                let Some(duration) = route::passage_time(self, actor, from, [vx, vz], exit)? else {
                    continue;
                };
                seconds = seconds.min(duration);
            }
            let desired = [from[0] + vx * seconds, from[1], from[2] + vz * seconds];
            if !desired.into_iter().all(f32::is_finite) {
                return Err("non-finite script sidestep".into());
            }
            let step = self.resolve_session_npc_move(from, desired);
            if !step.hit_wall
                && !step.hit_step
                && separation(from, step.pos)?.0 > 0.0
                && self.on_foot_dynamic_hit(actor, from, step.pos)?.is_none()
            {
                return Ok(ContactStep::Moved(step.pos));
            }
        }
        Ok(ContactStep::Blocked)
    }

    /// MOVE_TO_CAR owns both a seat destination and a path (mafia-re
    /// 2a0d9f5 game/ai/jp_ai_entity.cpp:12799-12821). The host uses the
    /// walking web for walls and for persistent dynamic contacts.
    /// The sweep only selects a route. Each actual step still goes through
    /// the human and collision owners, including the last leg to the car.
    pub(super) fn walk_script_door(
        &mut self,
        actor: ActorReferenceId,
        door: [f32; 3],
        run: bool,
        dt_ms: u32,
    ) -> Result<bool, String> {
        const REACH: f32 = 0.15;
        let direct = |session: &mut Self| {
            session
                .walk_script_order(actor, door, REACH, false, run, dt_ms)
                .map(|motion| motion == Motion::Arrived)
        };
        let init = self
            .action_world()?
            .entity(actor)
            .map_err(actor_error)?
            .game_init_state();
        // Allow linked FOLLOW passengers to route around walls/buildings via
        // the walking web when boarding the leader's car; on-foot FOLLOW clears
        // any leftover route once the leader exits the car.
        if !matches!(
            init.action_manager.script_job.map(|job| job.action),
            Some(Action::ApproachCar { .. } | Action::EnterCar { .. } | Action::Follow { .. })
        ) {
            return direct(self);
        }
        let mut next = init.action_manager.script_route.next();
        let mut destination = init.walk_target;
        let retry = init.walk_retry_time;
        let starting = next.is_none() && init.script_walking == 0 && retry == 0;
        let from = self.action_position(actor)?;
        let web = self.navigation.web_path();
        let blocked_nodes = self.gameplay_tick.mission_scripts.blocked_web_nodes.clone();
        let blocked = next.is_some_and(|index| {
            web.as_ref()
                .and_then(|web| web.node(index))
                .is_none_or(|node| {
                    node.flags() & WEBF_BLOCKED != 0 || blocked_nodes.contains(&node.id())
                })
        });
        let moved = next.is_some() && separation(destination, door)?.1 > REACH * REACH;
        let retrying = retry >= ROUTE_RETRY_MS && !moved && !blocked;
        if starting || moved || blocked || retrying {
            // Give the walk a chance to open a closed leaf before taking
            // dynamic obstructions into account on the next search.
            let route = if web.is_none()
                || route::clear_leg(self, from, door, retrying.then_some(actor))?
            {
                Some(Default::default())
            } else {
                route::plan(
                    self,
                    actor,
                    from,
                    route::Destination::Door(door),
                    retrying,
                    &blocked_nodes,
                )?
            };
            destination = door;
            let init = self
                .action_world_mut()?
                .entity_mut(actor)
                .map_err(actor_error)?
                .game_init_state_mut();
            if let Some(route) = route {
                init.action_manager.script_route = route;
            } else if moved || blocked {
                init.action_manager.script_route.clear();
            }
            next = init.action_manager.script_route.next();
            init.walk_retry_time = 0;
        }
        let Some(index) = next else {
            return direct(self);
        };
        let web = self
            .navigation
            .web_path()
            .ok_or("lost the car approach web")?;
        let point = route::point(&web, index)?;
        let motion = self.walk_web_point(actor, from, point, run, dt_ms)?;
        let entity = self
            .action_world_mut()?
            .entity_mut(actor)
            .map_err(actor_error)?;
        let init = entity.game_init_state_mut();
        init.walk_target = destination;
        if motion == Motion::Arrived {
            init.action_manager.script_route.advance();
            // Even the last web point is only an approach. WAIT can
            // resume once the live door itself has been reached.
            flags(entity, ESCRIPTF_STOPPED, 0);
        }
        Ok(false)
    }

    pub(super) fn tick_script_move(
        &mut self,
        actor: ActorReferenceId,
        node_id: u16,
        run: bool,
        dt_ms: u32,
        blocked_web_nodes: &std::collections::BTreeSet<u16>,
    ) -> Result<bool, String> {
        if !self.script_on_foot_ready(actor)? {
            return Ok(false);
        }
        let from = self.action_position(actor)?;
        let init = self
            .action_world()?
            .entity(actor)
            .map_err(actor_error)?
            .game_init_state();
        let mut pending = init.action_manager.script_route.next();
        let retry = init.walk_retry_time;
        let mut target = init.walk_target;
        if (pending.is_none() && retry == 0) || retry >= ROUTE_RETRY_MS {
            // Both a WEBF_BLOCKED node and an impassable physical step
            // leave the original job, its UID and any queued turn in place.
            let web = self
                .navigation
                .web_path()
                .ok_or("lost the mission web during MOVE")?;
            let index = usize::try_from(web.find_node_id(node_id)?)
                .map_err(|_| format!("MOVE lost web point {node_id}"))?;
            target = route::point(&web, index)?;
            let route = route::plan(
                self,
                actor,
                from,
                route::Destination::Node(index),
                pending.is_some(),
                blocked_web_nodes,
            )?;
            let init = self
                .action_world_mut()?
                .entity_mut(actor)
                .map_err(actor_error)?
                .game_init_state_mut();
            init.walk_retry_time = 0;
            // Keep the blocked edge until there is an actual detour. Dropping
            // the route would turn the next retry into a fresh entry search
            // with no dynamic sweep. It could then skip a nearby blocked
            // corner by treating it as the walker's starting point.
            if let Some(route) = route {
                pending = route.next();
                init.action_manager.script_route = route;
            } else if pending.is_some() {
                init.action_manager.script_route.no_detour = true;
            }
        }
        let web = self
            .navigation
            .web_path()
            .ok_or("lost the mission web during MOVE")?;
        let waypoint = if let Some(index) = pending {
            let step = web
                .node(index)
                .ok_or_else(|| format!("MOVE lost web node {index}"))?;
            if step.flags() & WEBF_BLOCKED == 0 && !blocked_web_nodes.contains(&step.id()) {
                Some(route::point(&web, index)?)
            } else {
                None
            }
        } else {
            None
        };
        let Some(goal) = waypoint else {
            self.mark_motion(actor, target, None, Motion::Blocked, dt_ms, false)?;
            return Ok(false);
        };
        let motion = self.walk_web_point(actor, from, goal, run, dt_ms)?;
        if motion != Motion::Arrived {
            return Ok(false);
        }
        let entity = self
            .action_world_mut()?
            .entity_mut(actor)
            .map_err(actor_error)?;
        let manager = &mut entity.game_init_state_mut().action_manager;
        manager.script_route.advance();
        if !manager.script_route.is_empty() {
            flags(entity, ESCRIPTF_STOPPED, 0);
            return Ok(false);
        }
        if let Some(turn) = manager.turn_after_move.take() {
            manager.script_job = Some(turn);
            flags(entity, ESCRIPTF_STOPPED | RUN | JOB_RUNNING, LOOK_JOB);
            return Ok(false);
        }
        Ok(true)
    }

    // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:11724-11735,11836-11844
    // and game/actors/C_movement.cpp:12-56 (both 100%). Use the existing
    // binary32 HumanLookTo helper, with the live frame's world bearing
    // and current Speed. The host writes through the parent transform.
    pub(super) fn tick_script_turn(
        &mut self,
        actor: ActorReferenceId,
        dt_ms: u32,
    ) -> Result<bool, String> {
        if !self.script_on_foot_ready(actor)? {
            return Ok(false);
        }
        let frame = actor_key(self.action_world()?, &self.arena, actor)?;
        let from = frame_position(&mut self.arena, frame)?;
        let direction = self
            .arena
            .frame_world_direction(frame)
            .map_err(|e| format!("LOOKTO facing: {e:?}"))?;
        // AngleTo2 gives a vertical heading zero azimuth (atan2(0, 0)).
        // The host needs a horizontal unit vector at that azimuth to step
        // away from a vertical ACTOR_SETDIR instead of rotating a zero XZ.
        // mafia-re 2a0d9f5 game/actors/C_actor.cpp:1761-1787.
        let heading = separation([0.0; 3], direction)?
            .2
            .unwrap_or([1.0, 0.0, 0.0]);
        let world = self.action_world()?;
        let to = world
            .entity(actor)
            .map_err(actor_error)?
            .game_init_state()
            .look_pos;
        // Validate the arithmetic, but let HumanLookTo normalize coincident
        // points. Its zero-vector branch produces +Y on the final step.
        separation(from, to)?;
        let human = world.human(actor).map_err(actor_error)?;
        let speed = human.current_properties().speed_factor();
        if !speed.is_finite() || speed < 0.0 || !(speed * 0.003 * dt_ms as f32).is_finite() {
            return Err("invalid LOOKTO turn speed".into());
        }
        let vec = |[x, y, z]: [f32; 3]| Vec3::new(x, y, z);
        let mut step = HumanMovementState {
            pos: vec(from),
            dir: vec(heading),
            speed_property: speed,
            next_anim_id: human.next_anim_id() as u32,
            ..Default::default()
        };
        let turning = human_look_to(&mut step, vec(to), dt_ms, true, true);
        let facing = [step.dir.x, step.dir.y, step.dir.z];
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing LOOKTO world")?
            .content
            .actors
            .world;
        write_pose(world, &mut self.arena, actor, frame, None, Some(facing))?;
        if turning {
            world
                .human_mut(actor)
                .map_err(actor_error)?
                .apply_script_turn_step(step.next_anim_id as i32);
        }
        self.sync_script_collisions(actor)?;
        Ok(!turning)
    }
}
