//! Dynamic half of a live pedestrian step. The host still resolves static
//! walls and ground first. It rejects a blocked step instead of emulating
//! TestPanak2's complete slide, push and collision-event response.
#![forbid(unsafe_code)]

use super::{ActorReferenceId, GameCollision, MissionLoadSession};
use crate::actor_world::{live_frame_key, ActorWorld, ActorWorldError};
use crate::collision_swept::{
    add, difference, div, dot, mul, sub, SphereParam, SphereSweepError, SphereSweepRequest,
};
use crate::door_actor::{DOORF_IN_GAMEINIT, DOORF_NO_COLL};
use crate::dynamic_collision_queries::sphere::{headroom_hit, DynamicSphereObjectResult};
use crate::game_collision::{
    DynamicCollisionKey, DynamicCollisionMatrix, DynamicCollisionObject, DYNCOLLF_LOWER,
    DYNCOLLF_UPPER, DYNCOLL_OBB,
};
use crate::human_actor::DynCollUpdateSlot;
use crate::human_move_coll::{
    collect_next_coll_owners, test_move_coll_prefix, TestMoveCollProbe, TEST_MOVE_COLL_LEGS_LIFT,
};
use crate::model_loading::ModelArena;
use std::ops::Range;

fn error(e: impl std::fmt::Debug) -> String {
    format!("on-foot collision: {e:?}")
}

// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:16875-16932 and
// game/ai/jp_ai_checkpoints.cpp:2413-2428,2526-2527,2556-2557.
// Read the live entity's exact actor/slot pairs. Capture-only HumanDynCollId
// values are not actor IDs. A passive probe neither creates nor extends a ghost.
fn ghost_keys(
    world: &ActorWorld,
    arena: &mut ModelArena,
    walker: ActorReferenceId,
    now: u32,
) -> Result<Vec<DynamicCollisionKey>, String> {
    let mut keys = Vec::new();
    let Ok(entity) = world.entity(walker) else {
        return Ok(keys);
    };
    for ghost in entity.game_init_state().ghost.actors.iter().rev() {
        let (Some(actor), Some(slot)) = (ghost.actor, ghost.coll_slot) else {
            continue;
        };
        if ghost.time < now {
            continue;
        }
        let key = DynamicCollisionKey::Actor { actor, slot };
        let Some(object) = world.resolve_dynamic_collision_object(key) else {
            continue;
        };
        if object.key() != key || object.owner != Some(actor) || !object.in_cell() {
            continue;
        }
        let Some(frame) = world.state(actor).map_err(error)?.frame_id() else {
            continue;
        };
        let pos = arena
            .frame_world_position(live_frame_key(arena, frame)?)
            .map_err(error)?;
        let d = difference(ghost.pos, pos).map_err(error)?;
        if dot(d, d, [0, 1, 2]).map_err(error)? <= ghost.radius_sq {
            keys.push(key);
        }
    }
    Ok(keys)
}

// mafia-re 2a0d9f5 game/collision/g_c_sph.cpp:95-111. PC24 bounds
// include the neighbouring cells. Only the upper clamp is unsigned.
fn cells(
    lo: f32,
    hi: f32,
    base: f32,
    step: f32,
    count: u32,
) -> Result<Range<u32>, SphereSweepError> {
    if step <= 0.0 || count > i32::MAX as u32 {
        return Err(SphereSweepError::InvalidGrid);
    }
    let inverse = div(1.0, step)?;
    let index = |v, shift| {
        let v = add(mul(sub(v, base)?, inverse)?, shift)?;
        if !(-2147483648.0..2147483648.0).contains(&v) {
            return Err(SphereSweepError::NumericDomain);
        }
        let i = v as i32;
        crate::native_precision::record_precision(i as f32 != v);
        Ok(i)
    };
    Ok(index(lo, -1.0)?.max(0) as u32..(index(hi, 2.0)? as u32).min(count))
}

struct Sweep {
    query: SphereParam,
    hit: Option<DynamicCollisionKey>,
}

fn live_shape(
    world: &ActorWorld,
    key: DynamicCollisionKey,
    object: &DynamicCollisionObject,
) -> Result<bool, String> {
    if object.key() != key {
        return Err(format!("on-foot collision: foreign object {key:?}"));
    }
    let Some(DynamicCollisionMatrix::DoorInvMatrix(actor)) = object.inv_matrix else {
        return Ok(true);
    };
    if (DynamicCollisionKey::Actor { actor, slot: 0 }) != key
        || object.owner != Some(actor)
        || object.kind != DYNCOLL_OBB
    {
        return Err("invalid live door collision owner".into());
    }
    let leaf = world.door(actor).map_err(error)?;
    Ok(
        leaf.flags & (DOORF_IN_GAMEINIT | DOORF_NO_COLL) == DOORF_IN_GAMEINIT
            && !world.actor_dead(actor).map_err(error)?,
    )
}

fn first_contact(
    world: &ActorWorld,
    arena: &mut ModelArena,
    collision: &GameCollision,
    from: [f32; 3],
    probe: TestMoveCollProbe,
) -> Result<Option<DynamicCollisionKey>, String> {
    let Some(grid) = collision.dynamic_grid() else {
        return Ok(None);
    };
    let [body, head] = probe.torso_lifts.ok_or("missing walking posture")?;
    let legs_y = add(from[1], TEST_MOVE_COLL_LEGS_LIFT).map_err(error)?;
    let sweep = |lift, radius| -> Result<_, SphereSweepError> {
        let query = SphereParam::new(&SphereSweepRequest {
            origin: [from[0], add(legs_y, lift)?, from[2]],
            delta: probe.biased_dir,
            radius,
            selector: probe.flags as i32,
            reject_mask: probe.flags2,
        })?;
        Ok(Sweep { query, hit: None })
    };
    let [r0, r1, r2] = probe.radii;
    let sweeps = [
        sweep(0.0, r0).map_err(error)?,
        sweep(body, r1).map_err(error)?,
        sweep(head, r2).map_err(error)?,
    ];
    // All three share an XZ path. Visit the widest bounds once and keep
    // independent closest distances and cylinder aborts for each sphere.
    let legs = &sweeps[0].query;
    let xs = cells(
        legs.min_xz[0],
        legs.max_xz[0],
        grid.min_x,
        grid.cell_size_x,
        grid.width,
    )
    .map_err(error)?;
    let zs = cells(
        legs.min_xz[1],
        legs.max_xz[1],
        grid.min_z,
        grid.cell_size_z,
        grid.height,
    )
    .map_err(error)?;
    let mut sweeps = sweeps.map(Some);
    for z in zs {
        for x in xs.clone() {
            let Some(cell) = collision.dynamic_slot(x, z) else {
                continue;
            };
            for &key in &cell.objects {
                if collision.next_coll_owners().contains(&key) {
                    continue;
                }
                let object = world
                    .resolve_dynamic_collision_object(key)
                    .ok_or_else(|| format!("on-foot collision: missing object {key:?}"))?;
                if !object.in_cell()
                    || object.flags & probe.flags != 0
                    || !live_shape(world, key, object)?
                {
                    continue;
                }
                // mafia-re 2a0d9f5 game/collision/g_c_sph.cpp:119-304.
                // Keep the live narrow phase used by Do_Crouched, including
                // the rotated leaf inverse and actorless placement boxes.
                for slot in &mut sweeps {
                    let Some(sweep) = slot else { continue };
                    match headroom_hit(&mut sweep.query, object, || {
                        world.resolve_dynamic_collision_matrix(
                            arena,
                            object
                                .inv_matrix
                                .ok_or("on-foot collision: missing inverse")?,
                        )
                    })? {
                        DynamicSphereObjectResult::Miss => {}
                        DynamicSphereObjectResult::Hit => sweep.hit = Some(key),
                        DynamicSphereObjectResult::Abort => *slot = None,
                    }
                }
                if sweeps.iter().all(Option::is_none) {
                    return Ok(None);
                }
            }
        }
    }
    Ok(sweeps
        .into_iter()
        .flatten()
        .filter_map(|s| Some((s.query.best_distance_squared, s.hit?)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, key)| key))
}

impl MissionLoadSession {
    /// Passive dynamic query for an on-foot segment. Only the submitting
    /// movement owner may move the actor or request a door after contact.
    /// mafia-re 2a0d9f5 game/actors/C_human.cpp:5305-5354.
    pub(in crate::mission_load_session) fn on_foot_dynamic_hit(
        &mut self,
        walker: ActorReferenceId,
        from: [f32; 3],
        to: [f32; 3],
    ) -> Result<Option<DynamicCollisionKey>, String> {
        if self.collision.dynamic_grid().is_none() || from == to {
            return Ok(None);
        }
        let world = &self
            .loader
            .as_ref()
            .ok_or("missing pedestrian world")?
            .content
            .actors
            .world;
        let human = world.human(walker).map_err(error)?;
        let is_player = match self.game_inline.get_player() {
            Some(player) => walker == player,
            None => {
                world.actor_type_word(walker).map_err(error)? == crate::human_actor::ACTOR_PLAYER
            }
        };
        let crouching = if is_player {
            self.gameplay_tick.crouching
        } else {
            human.crouching()
        };
        let delta = difference(to, from).map_err(error)?;
        let probe = test_move_coll_prefix(true, crouching, is_player, from, delta);
        // The common case has at most two own keys and no ghost list.
        // Avoid a temporary Vec for each probed route segment.
        let mut keys = [DynamicCollisionKey::Actor {
            actor: walker,
            slot: 0,
        }; 2];
        let mut count = 0;
        for object in human.runtime.coll_objects.iter().flatten() {
            keys[count] = object.key();
            count += 1;
        }
        let own = &keys[..count];
        let ghosts = ghost_keys(
            world,
            &mut self.arena,
            walker,
            self.game_inline.get_game_time() as u32,
        )?;
        let merged = collect_next_coll_owners(own, &ghosts);
        let owners = merged.as_deref().unwrap_or(own);
        self.collision.dyn_set_next_coll_owner_mult(Some(owners), 0);
        let result = first_contact(world, &mut self.arena, &self.collision, from, probe);
        self.collision.dyn_set_next_coll_owner(None, 0);
        result
    }

    /// Player input has its own USE dispatch. Reject the blocked translation
    /// here, but let a jump continue vertically beside a wall if clear.
    pub(in crate::mission_load_session) fn player_dynamic_step(
        &mut self,
        player: Option<ActorReferenceId>,
        from: [f32; 3],
        to: [f32; 3],
        jumping: bool,
    ) -> Result<[f32; 3], String> {
        let Some(player) = player else { return Ok(to) };
        if self.on_foot_dynamic_hit(player, from, to)?.is_none() {
            return Ok(to);
        }
        let vertical = [from[0], to[1], from[2]];
        if jumping
            && vertical != from
            && vertical != to
            && self.on_foot_dynamic_hit(player, from, vertical)?.is_none()
        {
            return Ok(vertical);
        }
        Ok(from)
    }
}

impl ActorWorld {
    /// Publish an already placed pedestrian, including a stationary turn.
    /// mafia-re 2a0d9f5 game/actors/C_human.cpp:3691-3736. Process one
    /// slot at a time in reverse order so a bad later frame cannot undo
    /// an earlier DynUpdate. Vehicle-local spheres stay with their owner.
    pub(in crate::mission_load_session) fn sync_on_foot_collisions(
        &mut self,
        arena: &mut ModelArena,
        collision: &mut GameCollision,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        let human = match self.human_mut(actor) {
            Ok(human) => human,
            Err(ActorWorldError::NotHuman) => return Ok(()),
            Err(e) => return Err(error(e)),
        };
        if human.car().is_some() || (!human.runtime.colls_active && !human.runtime.dead) {
            return Ok(());
        }
        for index in (0..human.runtime.coll_objects.len()).rev() {
            let Some(object) = &human.runtime.coll_objects[index] else {
                continue;
            };
            if (human.runtime.lower_coll_off && object.flags & DYNCOLLF_LOWER != 0)
                || (!human.runtime.colls_active && object.flags & DYNCOLLF_UPPER == 0)
            {
                continue;
            }
            let key = DynamicCollisionKey::Actor {
                actor,
                slot: index as u32,
            };
            if object.owner != Some(actor) || object.key() != key {
                return Err("foreign human dynamic collision".into());
            }
            if let Some(root) = object.frame {
                live_frame_key(arena, root)?;
            }
            let frame =
                human.runtime.coll_frames[index].ok_or("missing human dynamic collision frame")?;
            let pos = arena.frame_world_position(frame).map_err(error)?;
            if !pos.into_iter().all(f32::is_finite) {
                return Err("non-finite human dynamic collision frame".into());
            }
            let mut slots = [None; 2];
            slots[index] = Some(DynCollUpdateSlot {
                flags: object.flags,
                frame_world_pos: pos,
                sphere_pos: object.sphere_pos,
            });
            let mut update = None;
            human.update_dyn_coll(&mut slots, None, None, &mut |_, p| update = Some(p));
            if let (Some(object), Some(position)) = (&mut human.runtime.coll_objects[index], update)
            {
                object.sphere_pos = position;
                // DynUpdate can insert an unlisted allocation. Only the
                // activation owner may reinsert a previously erased slot.
                if object.in_cell() {
                    collision.dyn_update(object).map_err(error)?;
                }
            }
        }
        Ok(())
    }
}
