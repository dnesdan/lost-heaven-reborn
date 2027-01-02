//! Host controller for script-issued NPC orders on the live entity, human,
//! scene and collision owners. The action and VM timings here are deliberately
//! bounded host behavior. Neither the incomplete reference C_entity::Process
//! nor the native AI path planner, actionTick or event machinery is claimed.
//! Numeric policy is binary32 under the mission tick's PC24 scope, using the
//! existing checked affine helpers and on-foot collision resolver.
#![forbid(unsafe_code)]

use super::{
    mission_script_tick::ScriptActorFrontier, ActorReferenceId, FrameKey, FrameReferenceId,
    MissionLoadSession, MissionScriptTickReport, MissionScriptTickState, ModelArena,
};
use crate::actor_world::{ActorProgramKind, ActorWorld, ActorWorldError, ACTSTATE_ACTIVE};
use crate::ai_manager::AiFollowManager;
use crate::entity_actor::{
    game_init::{ScriptActionJob, ScriptJobKey, ESCRIPTF_STOPPED},
    EntityState,
};
use crate::game_definition_tables::GameDefinitionTables;
use crate::original_program::{RuntimeStage, ScriptEntityAction as Action};
use crate::runtime_audio::PcmSource;

#[path = "script_actions/arrest.rs"]
mod arrest;
#[path = "script_actions/car.rs"]
mod car;
#[path = "script_actions/combat.rs"]
mod combat;
#[path = "script_actions/control.rs"]
mod control;
#[path = "script_actions/door.rs"]
mod door;
#[path = "script_actions/drive.rs"]
mod drive;
#[path = "script_actions/human.rs"]
mod human;
#[path = "script_actions/officer_tick.rs"]
mod officer_tick;
#[path = "script_actions/waypoints.rs"]
mod waypoints;
pub(in crate::mission_load_session) use control::ControlUpdate;
pub(in crate::mission_load_session) use human::apply_human_action;
#[cfg(test)]
#[path = "script_actions/tests.rs"]
pub(in crate::mission_load_session) mod tests;

// Script flags are the entity process owner's real word. See mafia-re
// 2a0d9f5 game/ai/jp_ai_entity.h:109 and Game.exe RVAs 0x12025c,
// 0x120ce1, 0x120d03 and 0x12313f, SHA-256
// 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27.
const RUN: u32 = 0x4;
const LOOK_JOB: u32 = 0x8;
const TALKING: u32 = 0x20;
const JOB_RUNNING: u32 = 0x800;
const NO_NEXT: u32 = 0x1000;
const ARRIVAL_EPSILON: f32 = 0.001;

fn actor_error(error: ActorWorldError) -> String {
    format!("script action actor: {error:?}")
}

fn flags(entity: &mut EntityState, clear: u32, set: u32) {
    let mut process = entity.process_state();
    process.process_flags = (process.process_flags & !clear) | set;
    entity.store_process_state(&process);
}

fn frame_key(arena: &ModelArena, frame: FrameReferenceId) -> Result<FrameKey, String> {
    let key = FrameKey(frame.identity());
    if arena.lookup_reference(key) != frame || arena.frame(key).is_err() {
        return Err(format!("stale script action frame {frame:?}"));
    }
    Ok(key)
}

fn actor_key(
    world: &ActorWorld,
    arena: &ModelArena,
    actor: ActorReferenceId,
) -> Result<FrameKey, String> {
    let base = world.state(actor).map_err(actor_error)?;
    if base.get_dead() {
        return Err(format!("dead script action actor {actor:?}"));
    }
    let frame = base.frame_id().ok_or("script action actor has no frame")?;
    frame_key(arena, frame)
}

fn human_ended(world: &ActorWorld, actor: ActorReferenceId) -> Result<bool, String> {
    let base = world.state(actor).map_err(actor_error)?;
    let human = world.human(actor).map_err(actor_error)?;
    Ok(base.get_dead() || !base.alive() || !human.alive() || human.runtime.dead)
}

fn live_human(world: &ActorWorld, actor: ActorReferenceId) -> Result<(), String> {
    if human_ended(world, actor)? {
        return Err(format!("inactive or dead script human {actor:?}"));
    }
    Ok(())
}

// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:10538-10589,2450-2459.
// Process accepts a target even after death. The FIRE tick returns DONE
// before range, frame or ammunition work (Game.exe RVAs 0x121353-0x1214c2
// and 0x10b216-0x10b253). Keep stale handles and wrong actor types errors.
fn fire_target_ended(world: &ActorWorld, target: ActorReferenceId) -> Result<bool, String> {
    let base = world.state(target).map_err(actor_error)?;
    world.human(target).map_err(actor_error)?;
    Ok(base.get_dead() || !base.alive())
}

fn frame_position(arena: &mut ModelArena, key: FrameKey) -> Result<[f32; 3], String> {
    let position = arena
        .frame_world_position(key)
        .map_err(|e| format!("script action frame position: {e:?}"))?;
    if !position.into_iter().all(f32::is_finite) {
        return Err("non-finite script action position".into());
    }
    Ok(position)
}

fn separation(from: [f32; 3], to: [f32; 3]) -> Result<(f32, f32, Option<[f32; 3]>), String> {
    let [dx, dy, dz] = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let horizontal = (dx * dx + dz * dz).sqrt();
    let distance_sq = dx * dx + dy * dy + dz * dz;
    if !distance_sq.is_finite() {
        return Err("invalid script action separation".into());
    }
    let facing = (horizontal > 1e-6).then(|| [dx / horizontal, 0.0, dz / horizontal]);
    Ok((horizontal, distance_sq, facing))
}

fn write_pose(
    world: &mut ActorWorld,
    arena: &mut ModelArena,
    actor: ActorReferenceId,
    frame: FrameKey,
    pos: Option<[f32; 3]>,
    dir: Option<[f32; 3]>,
) -> Result<(), String> {
    write_actor_pose(world, arena, actor, frame, pos, dir)?;
    let human = world.human_mut(actor).map_err(actor_error)?;
    if let Some(p) = pos {
        human.runtime.pos = p;
    }
    if let Some(d) = dir {
        human.set_dir(d);
    }
    Ok(())
}

/// Derive local coordinates from the current parent without interpreting
/// world directions as local directions under rotated or scaled ancestors.
fn write_actor_pose(
    world: &mut ActorWorld,
    arena: &mut ModelArena,
    actor: ActorReferenceId,
    frame: FrameKey,
    pos: Option<[f32; 3]>,
    dir: Option<[f32; 3]>,
) -> Result<(), String> {
    let (mut local_pos, mut local_dir) = (pos, dir);
    if let Some(parent) = arena
        .links(frame)
        .map_err(|e| format!("script parent: {e:?}"))?
        .parent
    {
        let matrix = arena
            .world_matrix(parent)
            .map_err(|e| format!("script parent matrix: {e:?}"))?;
        let (mut inverse, valid) = matrix
            .inverse()
            .map_err(|e| format!("script parent inverse: {e:?}"))?;
        if !valid {
            return Err("singular script action parent".into());
        }
        if let Some(p) = pos {
            local_pos = Some(
                inverse
                    .try_transform_point(p)
                    .map_err(|e| format!("script position: {e:?}"))?,
            );
        }
        if let Some(d) = dir {
            inverse.elements[12..15].fill(0.0);
            local_dir = Some(
                inverse
                    .try_transform_point(d)
                    .map_err(|e| format!("script direction: {e:?}"))?,
            );
        }
    }
    if let Some(p) = local_pos {
        arena
            .set_frame_position(frame, p)
            .map_err(|e| format!("script SetPos: {e:?}"))?;
    }
    if let Some(d) = local_dir {
        arena
            .set_frame_direction(frame, d, 0.0)
            .map_err(|e| format!("script SetDir: {e:?}"))?;
    }
    arena
        .update_frame(frame)
        .map_err(|e| format!("script frame Update: {e:?}"))?;
    if let Some(p) = pos {
        world
            .state_mut_inner(actor)
            .map_err(actor_error)?
            .set_pos(p);
    }
    if let Some(d) = dir {
        world
            .state_mut_inner(actor)
            .map_err(actor_error)?
            .set_dir(d);
    }
    Ok(())
}

pub(in crate::mission_load_session) fn stop_order(
    world: &mut ActorWorld,
    follow: &mut AiFollowManager,
    owner: ActorReferenceId,
) {
    retire_order(world, follow, owner, None);
}

fn retire_order(
    world: &mut ActorWorld,
    follow: &mut AiFollowManager,
    owner: ActorReferenceId,
    completed: Option<ScriptJobKey>,
) {
    use crate::ai_entity_core::{ESCRIPTF_JOB_DONE, ESCRIPTF_JOB_DONE2};
    let Ok((human, entity)) = world.human_and_entity_mut(owner) else {
        follow.remove_script_follower(owner);
        return;
    };
    // The host uses natural completion to stand in for the return from AI.
    // The priority arbitration is still open. A callback may already have
    // replaced this order, in which case leave the replacement alone.
    // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:11887-11893,12008-12018.
    // Game.exe RVAs 0x123cbb-0x123ce8 (REA ev_de8ea02106).
    let event = entity.script_flags() & ESCRIPTF_JOB_DONE != 0;
    let init = entity.game_init_state_mut();
    let active = init.action_manager.script_job.map(ScriptActionJob::key);
    let waiting = init.action_manager.event_job;
    let acknowledge = match completed {
        Some(key) if active != Some(key) => return,
        Some(key) => event && waiting == Some(key),
        None => false,
    };
    if !acknowledge && waiting.is_some() {
        init.action_manager.event_job = None;
        init.command_state = 0;
    }
    if let Some(job) = init.action_manager.script_job.take() {
        match job.action {
            Action::Follow { .. } => {
                follow.remove_script_follower(owner);
                human.apply_do_crouched(job.restore_crouch, true);
            }
            Action::Fire { .. } => {
                human.set_fire_target(None);
                human.set_fire_held(false);
                if job.reload_weapon.is_some() {
                    human.set_reloading(false);
                }
                human.apply_do_aimed(false);
                init.fight_target = None;
                init.weapon_armed = false;
            }
            Action::RunAway { .. } => init.flee_from = None,
            _ => {}
        }
    }
    init.action_manager.script_route.clear();
    init.action_manager.turn_after_move = None;
    human.stop_script_motion();
    init.walk_dir = [0.0; 3];
    init.walk_target = [0.0; 3];
    init.script_walking = 0;
    init.walk_retry_time = 0;
    let mut clear = RUN | LOOK_JOB | JOB_RUNNING | NO_NEXT;
    let mut set = ESCRIPTF_STOPPED;
    if acknowledge {
        set |= JOB_RUNNING | ESCRIPTF_JOB_DONE2;
    } else if waiting.is_some() {
        clear |= ESCRIPTF_JOB_DONE2;
    }
    flags(entity, clear, set);
}

pub(in crate::mission_load_session) struct ActionOwners<'a> {
    pub(in crate::mission_load_session) web: Option<crate::mission_components::WebPathView<'a>>,
    pub(in crate::mission_load_session) installation: &'a lhr_assets::Installation,
    pub(in crate::mission_load_session) definitions: &'a GameDefinitionTables,
    pub(in crate::mission_load_session) follow: &'a mut AiFollowManager,
    pub(in crate::mission_load_session) groups: &'a mut crate::ai_manager::AiGroups,
    pub(in crate::mission_load_session) chase: &'a mut crate::sledovacka::SledovackaState,
    pub(in crate::mission_load_session) roads: Option<&'a crate::road_network::RoadNetwork>,
}

// GameInit globals and gameplay commands must see the same membership and
// chase owners, including changes made earlier in the current command block.
macro_rules! borrow_actions {
    ($session:ident) => {
        $crate::mission_load_session::game_tick::script_actions::ActionOwners {
            web: $session.navigation.web_path(),
            installation: &$session.installation,
            definitions: &$session.definition_tables,
            follow: &mut $session.ai_manager.follow,
            groups: &mut $session.ai_manager.groups,
            chase: &mut $session.sledovacka,
            roads: $session.roads.network(),
        }
    };
}
pub(in crate::mission_load_session) use borrow_actions;

/// Synchronous dispatch preserves command ordering inside COMMANDBLOCK. An
/// order is admitted only after the actual actor/seat/frame checks. Tick owns
/// advancement and the only persistent job lives on the entity itself.
pub(in crate::mission_load_session) fn install(
    world: &mut ActorWorld,
    arena: &mut ModelArena,
    owners: &mut ActionOwners<'_>,
    collision: &mut crate::game_collision::GameCollision,
    actor: ActorReferenceId,
    pc: u32,
    action: Action,
) -> Result<(), String> {
    if matches!(action, Action::Move { .. } | Action::LookTo { .. }) {
        return waypoints::install(world, arena, owners, collision, actor, pc, action);
    }
    let follow = &mut *owners.follow;
    let active = world
        .entity(actor)
        .map_err(actor_error)?
        .game_init_state()
        .action_manager
        .script_job;
    if matches!(action, Action::Stop | Action::Clear) {
        // ACTIONSCLEAR only calls Clear(false) (mafia-re 2a0d9f5
        // game/ai/jp_ai_entity.cpp:11343-11347, REA ev_de8ea02106
        // RVA 0x1226c1). It must not consume ESCRIPTF_NONEXT because
        // retail scripts (e.g. mise04-mesto Paulie event 222) issue
        // `enemy_actionsclear` immediately before `enemy_forcescript`,
        // which converts ESCRIPTF_NONEXT into ESCRIPTF_NEXT.
        let preserve_no_next = action == Action::Clear
            && world
                .entity(actor)
                .is_ok_and(|entity| entity.script_flags() & NO_NEXT != 0);
        if action == Action::Stop || active.is_some() {
            stop_order(world, follow, actor);
        }
        if preserve_no_next {
            flags(world.entity_mut(actor).map_err(actor_error)?, 0, NO_NEXT);
        }
        if action == Action::Clear {
            world
                .entity_mut(actor)
                .map_err(actor_error)?
                .game_init_state_mut()
                .action_manager
                .clear(false);
        }
        return Ok(());
    }

    // The last LOOK guard is a null frame, distinct from a stale handle.
    // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:9940-9958, Game.exe
    // RVAs 0x120080-0x12008b,0x123175-0x12317c.
    if let Action::Look { target } = action {
        let Some(link) = world.state(target).map_err(actor_error)?.frame_id() else {
            return Ok(());
        };
        // A valid LOOK retains the host controller's immediate facing until
        // the native look job and its later completion are reconstructed.
        live_human(world, actor)?;
        let owner_frame = actor_key(world, arena, actor)?;
        let frame = frame_key(arena, link)?;
        let from = frame_position(arena, owner_frame)?;
        let mut to = frame_position(arena, frame)?;
        if matches!(
            world.actor_type_word(target).map_err(actor_error)?,
            2 | 3 | 27
        ) {
            to[1] += 1.5;
        }
        let (_, _, dir) = separation(from, to)?;
        if world.human(actor).map_err(actor_error)?.car().is_none() {
            write_pose(world, arena, actor, owner_frame, None, dir)?;
        }
        let entity = world.entity_mut(actor).map_err(actor_error)?;
        entity.game_init_state_mut().look_pos = to;
        if active.is_none() {
            flags(entity, 0, ESCRIPTF_STOPPED);
        }
        return Ok(());
    }
    live_human(world, actor)?;
    actor_key(world, arena, actor)?;
    let target_frame = |target| {
        if actor == target {
            return Err("entity action cannot target its owner".to_string());
        }
        actor_key(world, arena, target)
    };
    // A held PC, or a program looping back to an active FIRE, must neither
    // allocate another order nor reset a weapon's cooldown.
    if active.is_some_and(|job| job.program_counter == pc && job.action == action) {
        return Ok(());
    }
    let mut approach_run = None;
    let mut destination = None;
    match action {
        Action::Follow {
            target,
            destination: frame,
            ..
        } => {
            // A resolved dead leader is a completed FOLLOW on its first
            // tick. Stale handles and invalid actor kinds remain errors.
            if !human_ended(world, target)? {
                target_frame(target)?;
            }
            if let Some(frame) = frame {
                let key = frame_key(arena, frame)?;
                destination = Some(frame_position(arena, key)?);
            }
        }
        Action::Fire { target, .. } => {
            if fire_target_ended(world, target)? {
                combat::draw_script_firearm(
                    owners.definitions,
                    world.human_mut(actor).map_err(actor_error)?,
                );
            } else {
                target_frame(target)?;
                live_human(world, target)?;
                combat::select_script_firearm(
                    owners.definitions,
                    world.human_mut(actor).map_err(actor_error)?,
                )?;
            }
        }
        Action::RunAway { source, .. } => {
            target_frame(source)?;
        }
        Action::ApproachCar { car, seat, .. } | Action::EnterCar { car, seat } => {
            target_frame(car)?;
            let vehicle = world.car(car).map_err(actor_error)?;
            if seat < 0 || seat as usize >= vehicle.num_seats() {
                return Err(format!("invalid script car seat {seat}"));
            }
            let rider = world.human(actor).map_err(actor_error)?;
            if let Some(current) = rider.car() {
                if current == car
                    && rider.seat() == seat
                    && vehicle.seat_owner(seat as usize) == Some(actor)
                {
                    return Ok(());
                }
                return Err("USECAR owner is seated in a different car or seat".into());
            }
            if let Some(ScriptActionJob {
                action:
                    Action::ApproachCar {
                        car: requested,
                        seat: index,
                        run,
                    },
                ..
            }) = active
            {
                if (requested, index) == (car, seat) {
                    approach_run = Some(run);
                }
            }
        }
        Action::LeaveCar { car } => {
            target_frame(car)?;
            world.car(car).map_err(actor_error)?;
            if world.human(actor).map_err(actor_error)?.car() != Some(car) {
                return Err("USECAR exit lost its car".into());
            }
        }
        Action::Talk {
            speaker, speech_id, ..
        } => {
            live_human(world, speaker)?;
            // Host speech clock uses the actual installed WAV duration. The
            // existing gameplay voice queue performs playback independently.
            let name = format!("sounds/{speech_id:08}.wav");
            let bytes = owners
                .installation
                .read(&name)
                .map_err(|e| format!("entity speech {speech_id}: {e:?}"))?;
            let pcm = PcmSource::from_wav(&name, &bytes)
                .map_err(|e| format!("entity speech {speech_id}: {e:?}"))?;
            let duration = pcm.duration_ms();
            if duration == 0 {
                return Err("empty entity speech".into());
            }
            let entity = world.entity_mut(actor).map_err(actor_error)?;
            entity.game_init_state_mut().script_speech = Some((speaker, duration));
            flags(
                entity,
                0,
                TALKING
                    | if active.is_none() {
                        ESCRIPTF_STOPPED
                    } else {
                        0
                    },
            );
            return Ok(());
        }
        Action::Move { .. }
        | Action::LookTo { .. }
        | Action::Look { .. }
        | Action::Stop
        | Action::Clear => unreachable!(),
    }
    if active.is_some() {
        stop_order(world, follow, actor);
    }
    let (human, entity) = world.human_and_entity_mut(actor).map_err(actor_error)?;
    let init = entity.game_init_state_mut();
    let uid = init.action_manager.gen_uid();
    let job = ScriptActionJob {
        uid,
        program_counter: pc,
        action,
        restore_crouch: human.crouching(),
        approach_run,
        cooldown_ms: 0,
        reload_weapon: None,
    };
    init.action_manager.script_job = Some(job);
    let mut set = JOB_RUNNING;
    match action {
        Action::Follow {
            target,
            crouch,
            no_next,
            ..
        } => {
            follow.register_script_follower(actor, target, destination);
            if no_next {
                set |= NO_NEXT;
            }
            human.apply_do_aimed(false);
            if crouch {
                human.apply_do_crouched(true, true);
            }
        }
        Action::Fire { target, .. } => init.fight_target = Some(target),
        Action::RunAway { source, .. } => init.flee_from = Some(source),
        _ => {}
    }
    flags(entity, ESCRIPTF_STOPPED | RUN | NO_NEXT, set);
    entity.bind_event_job(job);
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Motion {
    Moving,
    Arrived,
    Blocked,
}

impl MissionLoadSession {
    /// The ambient hostile host is allowed to borrow a spare scene actor.
    /// A mission actor with its own program already has an owner, even on
    /// the first frame when combat precedes the script bootstrap pass.
    pub(super) fn reserved_for_mission_actor(&self, actor: ActorReferenceId) -> bool {
        let Ok(world) = self.action_world() else {
            return false;
        };
        world.human(actor).is_ok_and(|human| human.car().is_some())
            || world.entity(actor).is_ok_and(|entity| {
                entity.game_init_state().action_manager.script_job.is_some()
                    || entity.program().is_some_and(|program| {
                        program
                            .source()
                            .and_then(|source| source.c_bytes())
                            .is_some_and(|bytes| !bytes.is_empty())
                            || program
                                .runtime()
                                .is_some_and(|runtime| !runtime.instructions.active().is_empty())
                    })
            })
    }

    fn action_world(&self) -> Result<&ActorWorld, String> {
        Ok(&self
            .loader
            .as_ref()
            .ok_or("unavailable entity action world")?
            .content
            .actors
            .world)
    }

    fn action_world_mut(&mut self) -> Result<&mut ActorWorld, String> {
        Ok(&mut self
            .loader
            .as_mut()
            .ok_or("unavailable entity action world")?
            .content
            .actors
            .world)
    }

    fn action_position(&mut self, actor: ActorReferenceId) -> Result<[f32; 3], String> {
        let key = actor_key(self.action_world()?, &self.arena, actor)?;
        frame_position(&mut self.arena, key)
    }

    fn sync_script_collisions(&mut self, actor: ActorReferenceId) -> Result<(), String> {
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing action world")?
            .content
            .actors
            .world;
        world.sync_on_foot_collisions(&mut self.arena, &mut self.collision, actor)
    }

    fn stop_script_order(&mut self, actor: ActorReferenceId) {
        if let Some(loader) = &mut self.loader {
            stop_order(
                &mut loader.content.actors.world,
                &mut self.ai_manager.follow,
                actor,
            );
        }
    }

    pub(super) fn release_actor_script_activity(&mut self, actor: ActorReferenceId) {
        let Some(init) = self
            .action_world()
            .ok()
            .and_then(|world| world.entity(actor).ok().map(EntityState::game_init_state))
        else {
            return;
        };
        let passenger = init.script_passenger;
        if init.action_manager.script_job.is_some() || init.action_manager.event_job.is_some() {
            self.stop_script_order(actor);
        }
        self.tick_script_speech(actor, 0, true);
        if let Some(ride) = passenger {
            self.release_script_passenger(actor, ride);
        }
    }

    fn prune_script_followers(&mut self) {
        let Some(loader) = &self.loader else { return };
        let world = &loader.content.actors.world;
        self.ai_manager
            .follow
            .retain_script_followers(|actor, leader| {
                world.entity(actor).is_ok_and(|entity| {
                    matches!(
                        entity.game_init_state().action_manager.script_job,
                        Some(ScriptActionJob { action: Action::Follow { target, .. }, .. })
                            if target == leader
                    )
                })
            });
    }

    fn mark_motion(
        &mut self,
        actor: ActorReferenceId,
        goal: [f32; 3],
        dir: Option<[f32; 3]>,
        status: Motion,
        dt_ms: u32,
        run: bool,
    ) -> Result<Motion, String> {
        let (human, entity) = self
            .action_world_mut()?
            .human_and_entity_mut(actor)
            .map_err(actor_error)?;
        let init = entity.game_init_state_mut();
        init.walk_target = goal;
        init.script_walking = i32::from(status == Motion::Moving);
        init.walk_retry_time = if status == Motion::Blocked {
            init.walk_retry_time.saturating_add(dt_ms)
        } else {
            0
        };
        init.walk_dir = if status == Motion::Moving {
            dir.unwrap_or_default()
        } else {
            [0.0; 3]
        };
        let mut set = 0;
        if status != Motion::Moving {
            human.stop_script_motion();
            // A firing actor may already be stationary and aiming, yet
            // still be reloading or blocked by cover. Host WAIT follows
            // FIRE until the job actually ends in stop_order.
            if status == Motion::Arrived
                && !init
                    .action_manager
                    .script_job
                    .is_some_and(|job| matches!(job.action, Action::Fire { .. }))
            {
                set |= ESCRIPTF_STOPPED;
            }
        } else if run && !human.crouching() {
            set |= RUN;
        }
        flags(entity, RUN | ESCRIPTF_STOPPED, set);
        // Even a stationary turn can move the base bone's sphere or follow
        // a preceding change to the frame's parent transform.
        if dir.is_some() {
            self.sync_script_collisions(actor)?;
        }
        Ok(status)
    }

    /// The host follows the direct horizontal bearing and sweeps the same
    /// static collision as on-foot gameplay. Check the resulting step against
    /// live dynamic shapes before committing it. Blocked orders retry next tick.
    fn walk_script_order(
        &mut self,
        actor: ActorReferenceId,
        goal: [f32; 3],
        distance: f32,
        fleeing: bool,
        run: bool,
        dt_ms: u32,
    ) -> Result<Motion, String> {
        let frame = actor_key(self.action_world()?, &self.arena, actor)?;
        let from = frame_position(&mut self.arena, frame)?;
        let (horizontal, distance_sq, facing) = separation(from, goal)?;
        let arrived = |sq: f32| {
            if fleeing {
                sq.sqrt() + ARRIVAL_EPSILON >= distance
            } else {
                sq.sqrt() <= distance + ARRIVAL_EPSILON
            }
        };
        // A target on a different floor may be directly above the actor.
        // Bound each horizontal step by the remaining three-dimensional
        // radius. Only the collision resolver can change the floor height.
        let vertical = goal[1] - from[1];
        let radius = (distance * distance - vertical * vertical).max(0.0).sqrt();
        let left = if fleeing {
            radius - horizontal
        } else {
            horizontal - radius
        };
        let mut dir = facing;
        if fleeing {
            // At a coincident source, continue in the actor's current heading.
            dir = match facing {
                Some([x, _, z]) => Some([-x, 0.0, -z]),
                None => {
                    let forward = self
                        .arena
                        .frame_world_direction(frame)
                        .map_err(|e| format!("flee heading: {e:?}"))?;
                    separation([0.0; 3], forward)?.2
                }
            };
        }
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing action world")?
            .content
            .actors
            .world;
        if world.human(actor).map_err(actor_error)?.car().is_some() {
            return self.mark_motion(actor, goal, None, Motion::Blocked, dt_ms, false);
        }
        if let Some(dir) = dir {
            write_pose(world, &mut self.arena, actor, frame, None, Some(dir))?;
        }
        if arrived(distance_sq) {
            return self.mark_motion(actor, goal, dir, Motion::Arrived, dt_ms, false);
        }
        let Some(direction) = dir else {
            return self.mark_motion(actor, goal, None, Motion::Blocked, dt_ms, false);
        };
        if left <= 0.0 {
            return self.mark_motion(actor, goal, dir, Motion::Blocked, dt_ms, false);
        }
        let human = world.human_mut(actor).map_err(actor_error)?;
        if !human.apply_go_front(run, false) {
            return self.mark_motion(actor, goal, dir, Motion::Blocked, dt_ms, false);
        }
        let velocity = human.velocity();
        let speed = direction[0] * velocity[0] + direction[2] * velocity[2];
        if !speed.is_finite() || speed <= 0.0 {
            return self.mark_motion(actor, goal, dir, Motion::Blocked, dt_ms, false);
        }
        let step = (speed * (dt_ms as f32 * 0.001)).min(left);
        let desired = [
            from[0] + direction[0] * step,
            from[1],
            from[2] + direction[2] * step,
        ];
        if !desired.into_iter().all(f32::is_finite) {
            return Err("non-finite script step".into());
        }
        let motion = self.resolve_session_npc_move(from, desired);
        let (after, after_sq, _) = separation(motion.pos, goal)?;
        let progress = if fleeing {
            after - horizontal
        } else {
            horizontal - after
        };
        if progress <= 0.0 {
            return self.mark_motion(actor, goal, dir, Motion::Blocked, dt_ms, false);
        }
        let (pos, after_sq, run) =
            if let Some(hit) = self.script_dynamic_contact(actor, from, motion.pos)? {
                let side = match self.step_past_obstacle(actor, from, goal, hit, dt_ms)? {
                    waypoints::ContactStep::Moved(pos) => pos,
                    waypoints::ContactStep::ReachedCorner => {
                        return self.mark_motion(actor, goal, dir, Motion::Arrived, dt_ms, false);
                    }
                    waypoints::ContactStep::Blocked => {
                        return self.mark_motion(actor, goal, dir, Motion::Blocked, dt_ms, false);
                    }
                };
                // Only the accepted step can publish motion or finish the order.
                dir = separation(from, side)?.2;
                (side, separation(side, goal)?.1, false)
            } else {
                (motion.pos, after_sq, run)
            };
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing action world")?
            .content
            .actors
            .world;
        write_pose(world, &mut self.arena, actor, frame, Some(pos), None)?;
        let status = if arrived(after_sq) {
            Motion::Arrived
        } else {
            Motion::Moving
        };
        self.mark_motion(actor, goal, dir, status, dt_ms, run)
    }

    fn advance_script_order(
        &mut self,
        state: &mut MissionScriptTickState,
        report: &mut MissionScriptTickReport,
        actor: ActorReferenceId,
        job: ScriptActionJob,
        dt_ms: u32,
    ) -> Result<bool, String> {
        match job.action {
            Action::Move { node_id, run } => {
                self.tick_script_move(actor, node_id, run, dt_ms, &state.blocked_web_nodes)
            }
            Action::LookTo { .. } => self.tick_script_turn(actor, dt_ms),
            Action::Follow {
                target,
                distance,
                link,
                return_requested,
                ..
            } => {
                // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:2172-2191,
                // 2258-2267,2356-2366. Game.exe RVAs 0x10a78d-0x10a82c and
                // 0x10af27-0x10af3e (REA ev_b4bd3d450e).
                // Returning Done lets stop_order retire this follower and
                // restore its posture. A normal arrival keeps following.
                if human_ended(self.action_world()?, target)? {
                    return Ok(true);
                }
                let radius = distance.metres();
                if link && return_requested {
                    let from = self.action_position(actor)?;
                    let to = self.action_position(target)?;
                    if separation(from, to)?.1 < radius * radius {
                        return Ok(true);
                    }
                }
                if link && self.follow_script_passenger(actor, target, dt_ms)? {
                    return Ok(false);
                }
                if link {
                    let init = self
                        .action_world_mut()?
                        .entity_mut(actor)
                        .map_err(actor_error)?
                        .game_init_state_mut();
                    if init.action_manager.script_route.next().is_some() {
                        init.action_manager.script_route.clear();
                        init.walk_retry_time = 0;
                    }
                }
                let goal = self.action_position(target)?;
                let from = self.action_position(actor)?;
                let gap = separation(from, goal)?.0 - radius;
                self.action_world_mut()?
                    .entity_mut(actor)
                    .map_err(actor_error)?
                    .game_init_state_mut()
                    .look_pos = goal;
                // Host catch-up policy, with walking for the last two metres.
                let motion =
                    self.walk_script_order(actor, goal, radius, false, gap > 2.0, dt_ms)?;
                Ok(return_requested && motion == Motion::Arrived)
            }
            Action::RunAway {
                source, distance, ..
            } => {
                let goal = self.action_position(source)?;
                let status =
                    self.walk_script_order(actor, goal, distance.metres(), true, true, dt_ms)?;
                Ok(status == Motion::Arrived)
            }
            Action::Fire { target, range } => {
                self.fire_script_order(state, report, actor, target, range, dt_ms)
            }
            Action::ApproachCar { .. } | Action::EnterCar { .. } | Action::LeaveCar { .. } => {
                self.tick_script_car_order(actor, job, dt_ms)
            }
            Action::Look { .. } | Action::Talk { .. } | Action::Stop | Action::Clear => {
                Err("instant entity command stored as a job".into())
            }
        }
    }

    fn tick_script_speech(&mut self, actor: ActorReferenceId, dt_ms: u32, cancel: bool) {
        let Ok(world) = self.action_world_mut() else {
            return;
        };
        let Some((speaker, remaining)) = world
            .entity(actor)
            .ok()
            .and_then(|e| e.game_init_state().script_speech)
        else {
            return;
        };
        let ended = cancel || remaining <= dt_ms || live_human(world, speaker).is_err();
        if let Ok(entity) = world.entity_mut(actor) {
            if ended {
                entity.game_init_state_mut().script_speech = None;
                flags(entity, TALKING, 0);
            } else {
                entity.game_init_state_mut().script_speech = Some((speaker, remaining - dt_ms));
            }
        }
    }

    pub(in crate::mission_load_session) fn tick_script_actions(
        &mut self,
        state: &mut MissionScriptTickState,
        report: &mut MissionScriptTickReport,
        dt_ms: u32,
    ) {
        self.retire_lost_officer_orders(state, report);
        self.tick_script_drives(state, report, dt_ms);
        self.tick_officer_arrests(state, report, dt_ms);
        self.tick_m59_script_orders(state, dt_ms);
        self.tick_m62_setpieces(state, dt_ms);
        self.prune_script_followers();
        let Ok(world) = self.action_world() else {
            return;
        };
        let actors: Vec<_> = world
            .owned_actor_references()
            .filter(|&id| {
                world.entity(id).is_ok_and(|entity| {
                    let init = entity.game_init_state();
                    init.action_manager.script_job.is_some()
                        || init.action_manager.event_job.is_some()
                        || init.script_speech.is_some()
                        || init.script_passenger.is_some()
                })
            })
            .collect();

        for actor in actors {
            let Ok(world) = self.action_world() else {
                break;
            };
            let Ok(entity) = world.entity(actor) else {
                continue;
            };
            let init = entity.game_init_state();
            let job = init.action_manager.script_job;
            let event_waiting = init.action_manager.event_job.is_some();
            let passenger = init.script_passenger;
            let program = entity.program().and_then(|p| p.runtime());
            if live_human(world, actor).is_err() {
                self.release_actor_script_activity(actor);
                continue;
            }
            let cancelled = state.is_actor_paused(actor, ActorProgramKind::Entity)
                || program.is_none_or(|runtime| runtime.stage != RuntimeStage::Ready);
            let invalid_car = passenger.filter(|ride| {
                world.actor_dead(ride.car) != Ok(false)
                    || world.human(actor).map(|h| h.car()) != Ok(Some(ride.car))
                    || !self.script_passenger_attached(actor, *ride)
            });
            let active =
                !entity.is_ai_blocked() && world.actor_act_state_word(actor) == Ok(ACTSTATE_ACTIVE);
            // A later VM failure must not undo an already completed entry
            // or truncate a line already handed to the speech queue.
            self.tick_script_speech(actor, dt_ms, false);
            if let Some(ride) = invalid_car {
                self.release_script_passenger(actor, ride);
            }
            if cancelled && (job.is_some() || event_waiting) {
                self.stop_script_order(actor);
                continue;
            }
            let Some(job) = job else { continue };
            let held_by_animation =
                self.resolve_live_actor_frame(actor)
                    .is_some_and(|frame| match job.action {
                        Action::Move { .. }
                        | Action::LookTo { .. }
                        | Action::Fire { .. }
                        | Action::Follow { .. }
                        | Action::RunAway { .. } => self.animation_holds_order(actor, frame),
                        _ => self.script_controls_animation(frame),
                    });
            if !active || held_by_animation {
                if let Ok(world) = self.action_world_mut() {
                    if let Ok((human, entity)) = world.human_and_entity_mut(actor) {
                        human.stop_script_motion();
                        human.set_fire_held(false);
                        let init = entity.game_init_state_mut();
                        init.script_walking = 0;
                        init.walk_dir = [0.0; 3];
                        if !matches!(job.action, Action::Move { run: true, .. }) {
                            flags(entity, RUN, 0);
                        }
                    }
                }
                continue;
            }
            match self.advance_script_order(state, report, actor, job, dt_ms) {
                Ok(false) => {}
                Ok(true) => {
                    if let Some(loader) = &mut self.loader {
                        retire_order(
                            &mut loader.content.actors.world,
                            &mut self.ai_manager.follow,
                            actor,
                            Some(job.key()),
                        );
                    }
                }
                Err(reason) => {
                    self.stop_script_order(actor);
                    self.record_action_error(
                        state,
                        report,
                        actor,
                        Some(job.program_counter),
                        reason,
                    );
                }
            }
        }
    }

    fn record_action_error(
        &self,
        state: &mut MissionScriptTickState,
        report: &mut MissionScriptTickReport,
        actor: ActorReferenceId,
        pc: Option<u32>,
        reason: String,
    ) {
        let program = self
            .action_world()
            .ok()
            .and_then(|w| w.entity(actor).ok())
            .and_then(|e| e.program())
            .and_then(|p| p.runtime());
        let program_counter =
            pc.unwrap_or_else(|| program.map_or(0, |p| p.fields.program_counter()));
        let opcode = program
            .and_then(|runtime| runtime.instructions.active().get(program_counter as usize))
            .map(|i| i.opcode);
        if state.record_frontier(ScriptActorFrontier {
            actor,
            kind: ActorProgramKind::Entity,
            stage: program.map_or(RuntimeStage::ProcessInterrupted, |r| r.stage),
            program_counter,
            opcode,
            reason,
        }) {
            report.newly_isolated_actors += 1;
        }
    }

    pub(in crate::mission_load_session) fn release_script_actions(&mut self) {
        self.release_officer_arrests();
        // The legacy release API cannot return an error. A failed restore
        // keeps the manager entry for release_gameplay_tick_host to report.
        let _ = self.release_script_drives();
        self.ai_manager.follow.retain_script_followers(|_, _| false);
        let Ok(world) = self.action_world() else {
            return;
        };
        let actors: Vec<_> = world
            .owned_actor_references()
            .filter(|&actor| world.entity(actor).is_ok())
            .collect();
        for actor in actors {
            self.release_actor_script_activity(actor);
        }
    }
}
